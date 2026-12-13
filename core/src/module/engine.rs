//! The embedded JavaScript engine (ADR 0030): QuickJS through `rquickjs`, with a memory
//! limit, a stack limit, a time limit and no access to the system. A new engine state is
//! built for each call. The only way out of the engine is a native function that this
//! module installs and the prelude wraps.

use super::codes::Outcome;
use super::copy::{self, Stop};
use rquickjs::context::{EvalOptions, intrinsic};
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Object, Runtime, Value};
use serde_json::{Value as Json, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The heap of one engine.
pub const MEMORY_LIMIT: usize = 32 << 20;
/// The heap of the engine that runs a module's JavaScript test files. A test file receives
/// the output of a module call in its own heap; only this engine gets the larger heap, the
/// engines that run module calls keep `MEMORY_LIMIT`.
pub const TEST_MEMORY_LIMIT: usize = 256 << 20;
/// The stack of one engine.
pub const STACK_LIMIT: usize = 512 << 10;
/// The time one call, or one load, may spend in the script's own code.
pub const TIME_LIMIT: Duration = Duration::from_secs(2);
/// The requests one call may make.
pub const REQUEST_LIMIT: usize = 100;
/// The largest answer a script receives.
pub const ANSWER_LIMIT: usize = 8 << 20;

const PRELUDE: &str = include_str!("prelude.js");

/// The ECMAScript built-ins the sandbox keeps. Performance and DOMException are left
/// out: they are not part of ECMAScript and the first one is a clock.
type Intrinsics = (
    intrinsic::Date,
    intrinsic::Eval,
    intrinsic::RegExpCompiler,
    intrinsic::RegExp,
    intrinsic::Json,
    intrinsic::Proxy,
    intrinsic::MapSet,
    intrinsic::TypedArrays,
    intrinsic::Promise,
    intrinsic::WeakRef,
);

/// Why a call into the engine ended without a value.
#[derive(Debug)]
pub(crate) enum Fail {
    Timeout,
    Memory,
    /// A fault of the call itself: an undeclared request, bad parameters, too many.
    Fault(Outcome),
    /// The script threw, or the engine reported an error.
    Script(String),
    /// The value the script returned is not plain data.
    Invalid(String),
}

/// What the prelude is told.
pub(crate) struct Config<'a> {
    pub module: &'a str,
    pub collection: &'a str,
    pub collected_at: &'a str,
    pub test: bool,
}

/// The host side of `host.collect`: gives the JSON of the answer, or the fault that
/// ends the call, and the time spent waiting for the executor, the only time that is not
/// counted against the script. `budget` is what is left of the script's time: the checks
/// of the parameters are counted against it.
pub(crate) trait Bridge {
    fn collect(&mut self, name: &str, parameters_json: &str, budget: Duration) -> (Result<Json, Outcome>, Duration);
}

/// A native function of the sandbox: one JSON text in, one JSON text out.
pub(crate) type Native = Rc<dyn Fn(&str) -> String>;

pub(crate) struct State {
    started: Cell<Instant>,
    waited: Cell<Duration>,
    limit: Duration,
    timed_out: Cell<bool>,
    /// The text of the returned value outgrew the size of the heap.
    overflowed: Cell<bool>,
    fault: RefCell<Option<Outcome>>,
    rejected: Cell<i64>,
}

impl State {
    /// Starts a new time budget.
    pub(crate) fn restart(&self) {
        self.started.set(Instant::now());
        self.waited.set(Duration::ZERO);
        self.timed_out.set(false);
        self.overflowed.set(false);
        *self.fault.borrow_mut() = None;
        self.rejected.set(0);
    }

    /// Excludes a span spent outside the script from the time budget.
    pub(crate) fn exclude(&self, span: Duration) {
        self.waited.set(self.waited.get() + span);
    }

    /// What is left of the time budget.
    fn remaining(&self) -> Duration {
        self.limit.saturating_sub(self.started.get().elapsed().saturating_sub(self.waited.get()))
    }

    /// Records that the returned value outgrew the size of the heap.
    pub(crate) fn overflow(&self) {
        self.overflowed.set(true);
    }

    /// Whether the call is over: out of time (recorded, as the interrupt handler does), out
    /// of size, or ended by a fault. Checked by the copy of the returned value, which runs
    /// outside the interpreter and so outside the interrupt handler.
    pub(crate) fn over(&self) -> bool {
        if self.remaining().is_zero() {
            self.timed_out.set(true);
        }
        self.timed_out.get() || self.overflowed.get() || self.fault.borrow().is_some()
    }
}

pub(crate) struct Sandbox {
    pub(crate) ctx: Context,
    pub(crate) state: Rc<State>,
    _runtime: Runtime,
}

fn script_error(e: impl std::fmt::Display) -> Fail {
    Fail::Script(format!("engine: {e}"))
}

impl Sandbox {
    pub(crate) fn new(limit: Duration) -> Result<Sandbox, Fail> {
        Sandbox::with_memory(limit, MEMORY_LIMIT)
    }

    /// An engine with its own heap limit: for the engine of the test files only.
    pub(crate) fn with_memory(limit: Duration, memory: usize) -> Result<Sandbox, Fail> {
        let runtime = Runtime::new().map_err(script_error)?;
        runtime.set_memory_limit(memory);
        runtime.set_max_stack_size(STACK_LIMIT);
        let state = Rc::new(State {
            started: Cell::new(Instant::now()),
            waited: Cell::new(Duration::ZERO),
            limit,
            timed_out: Cell::new(false),
            overflowed: Cell::new(false),
            fault: RefCell::new(None),
            rejected: Cell::new(0),
        });
        let watched = state.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            if watched.fault.borrow().is_some() || watched.overflowed.get() {
                return true;
            }
            let spent = watched.started.get().elapsed().saturating_sub(watched.waited.get());
            if spent > watched.limit {
                watched.timed_out.set(true);
                true
            } else {
                false
            }
        })));
        let tracked = state.clone();
        runtime.set_host_promise_rejection_tracker(Some(Box::new(
            move |_: Ctx<'_>, _: Value<'_>, _: Value<'_>, handled: bool| {
                tracked.rejected.set(tracked.rejected.get() + if handled { -1 } else { 1 });
            },
        )));
        let ctx = Context::custom::<Intrinsics>(&runtime).map_err(script_error)?;
        Ok(Sandbox { ctx, state, _runtime: runtime })
    }

    /// The failure that the state of the engine explains, if any, else the error.
    ///
    /// An exhausted heap is told from the prelude's own check of the thrown value (the
    /// engine's InternalError, which a script cannot construct), never from the message.
    pub(crate) fn classify<'js>(&self, ctx: &Ctx<'js>, api: Option<&Object<'js>>, error: rquickjs::Error) -> Fail {
        if let Some(outcome) = self.state.fault.borrow_mut().take() {
            return Fail::Fault(outcome);
        }
        if self.state.timed_out.get() {
            return Fail::Timeout;
        }
        if self.state.overflowed.get() {
            return Fail::Memory;
        }
        match Err::<(), _>(error).catch(ctx) {
            Err(caught) => {
                if let (Some(api), CaughtError::Exception(exception)) = (api, &caught) {
                    let asked = api
                        .get::<_, Function>("isOutOfMemory")
                        .and_then(|f| f.call::<_, bool>((exception.as_object().clone(),)));
                    if matches!(asked, Ok(true)) {
                        return Fail::Memory;
                    }
                }
                Fail::Script(caught.to_string().lines().next().unwrap_or_default().to_owned())
            }
            Ok(()) => Fail::Script(String::new()),
        }
    }

    /// The failure after a call that returned: a fault or a time-out that the script
    /// could not hide.
    pub(crate) fn residual(&self) -> Option<Fail> {
        if let Some(outcome) = self.state.fault.borrow_mut().take() {
            return Some(Fail::Fault(outcome));
        }
        if self.state.timed_out.get() {
            return Some(Fail::Timeout);
        }
        if self.state.overflowed.get() {
            return Some(Fail::Memory);
        }
        None
    }
}

/// Evaluates a script as global code, in sloppy mode.
pub(crate) fn eval_global<'js>(ctx: &Ctx<'js>, source: &str) -> rquickjs::Result<Value<'js>> {
    let mut options = EvalOptions::default();
    options.strict = false;
    ctx.eval_with_options(source, options)
}

/// Installs the natives, runs the prelude and returns its API object.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    config: &Config<'_>,
    natives: &[(&str, Native)],
) -> rquickjs::Result<Object<'js>> {
    let globals = ctx.globals();
    for (name, native) in natives {
        let native = native.clone();
        let function = Function::new(ctx.clone(), move |text: String| -> String { native(&text) })?;
        globals.set(format!("__native_{name}"), function)?;
    }
    let cfg = json!({
        "module": config.module,
        "collection": config.collection,
        "collected_at": config.collected_at,
        "test": config.test,
    })
    .to_string();
    let prelude: Function = ctx.eval(PRELUDE)?;
    prelude.call((cfg,))
}

/// Wraps a bridge as the `collect` native: a fault is recorded in the state, which ends
/// the call at the next interrupt poll whatever the script does with the exception. The
/// call is over from the moment a fault is recorded: a later request, made by a script
/// that caught the exception before the poll, is refused and never reaches the bridge.
pub(crate) fn collect_native(bridge: Rc<RefCell<dyn Bridge>>, state: Rc<State>) -> Native {
    Rc::new(move |request: &str| -> String {
        let recorded = *state.fault.borrow();
        if let Some(fault) = recorded {
            return json!({ "fault": fault.as_str() }).to_string();
        }
        if state.timed_out.get() {
            return json!({ "fault": Outcome::ScriptTimeout.as_str() }).to_string();
        }
        let parsed: Result<(String, String), _> = serde_json::from_str(request);
        let Ok((name, parameters)) = parsed else {
            *state.fault.borrow_mut() = Some(Outcome::RequestParametersInvalid);
            return json!({ "fault": Outcome::RequestParametersInvalid.as_str() }).to_string();
        };
        let (answer, waited) = bridge.borrow_mut().collect(&name, &parameters, state.remaining());
        state.exclude(waited);
        match answer {
            Ok(answer) => json!({ "answer": answer }).to_string(),
            Err(fault) => {
                if state.remaining().is_zero() {
                    // The check itself used up the script's time.
                    state.timed_out.set(true);
                } else {
                    *state.fault.borrow_mut() = Some(fault);
                }
                json!({ "fault": fault.as_str() }).to_string()
            }
        }
    })
}

/// Where the copy of the returned value is put: the value, or the message of the script
/// failure the value is.
type Slot = Rc<RefCell<Option<Result<Json, &'static str>>>>;

/// The `copy` native: reads the returned value into `slot`, or gives the reason it is refused
/// (an empty text when it is read, or when the state ends the call).
fn copy_native<'js>(
    ctx: &Ctx<'js>,
    state: Rc<State>,
    slot: Slot,
) -> rquickjs::Result<Function<'js>> {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, value: Value<'js>, plain: Object<'js>, is_array: Function<'js>| {
        match copy::copy(&ctx, &state, &plain, &is_array, value) {
            Ok(copied) => {
                *slot.borrow_mut() = Some(Ok(copied));
                Ok(String::new())
            }
            Err(Stop::Script(message)) => {
                *slot.borrow_mut() = Some(Err(message));
                Ok(String::new())
            }
            Err(Stop::Refuse(reason)) => Ok(reason.to_owned()),
            // The state says why; the host ends the call on it once the script returns.
            Err(Stop::Halt) => Ok(String::new()),
            Err(Stop::Raise(error)) => Err(error),
        }
    })
}

/// The names of the functions a script exports. The script runs once, with the limits.
pub(crate) fn list_exports(source: &str) -> Result<Vec<String>, Fail> {
    let sandbox = Sandbox::new(TIME_LIMIT)?;
    let config = Config { module: "load", collection: "load", collected_at: "2026-01-01T00:00:00Z", test: false };
    sandbox.state.restart();
    sandbox.ctx.with(|ctx| {
        let api = match install(&ctx, &config, &[]) {
            Ok(api) => api,
            Err(e) => return Err(sandbox.classify(&ctx, None, e)),
        };
        let run = || -> rquickjs::Result<String> {
            eval_global(&ctx, source)?;
            let list: Function = api.get("list")?;
            list.call(())
        };
        match run() {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
            Err(e) => Err(sandbox.classify(&ctx, Some(&api), e)),
        }
    })
}

/// Calls the function a script exports, in a fresh engine. Returns the plain value the
/// function returned.
pub(crate) fn call_function(
    source: &str,
    config: &Config<'_>,
    function: &str,
    input_json: &str,
    bridge: Rc<RefCell<dyn Bridge>>,
) -> Result<Json, Fail> {
    let sandbox = Sandbox::new(TIME_LIMIT)?;
    // The returned value is read by the host (see `copy`) into this slot, outside the engine's
    // heap and inside the call's time.
    let slot: Slot = Rc::new(RefCell::new(None));
    let natives = [("collect", collect_native(bridge, sandbox.state.clone()))];
    sandbox.state.restart();
    sandbox.ctx.with(|ctx| {
        let installed = copy_native(&ctx, sandbox.state.clone(), slot.clone())
            .and_then(|reader| ctx.globals().set("__native_copy", reader));
        let api = match installed.and_then(|()| install(&ctx, config, &natives)) {
            Ok(api) => api,
            Err(e) => return Err(sandbox.classify(&ctx, None, e)),
        };
        let run = || -> rquickjs::Result<String> {
            eval_global(&ctx, source)?;
            let run: Function = api.get("run")?;
            let text: String = run.call((function.to_owned(), input_json.to_owned()))?;
            // A rejected promise nobody handled is a failure: an `import()` ends here.
            let _ = ctx.drain_jobs();
            Ok(text)
        };
        match run() {
            Err(e) => Err(sandbox.classify(&ctx, Some(&api), e)),
            Ok(text) => {
                if let Some(fail) = sandbox.residual() {
                    return Err(fail);
                }
                if sandbox.state.rejected.get() > 0 {
                    return Err(Fail::Script("a promise was rejected and nobody handled it".to_owned()));
                }
                let reply: Json = serde_json::from_str(&text).map_err(script_error)?;
                if let Some(reason) = reply.get("invalid").and_then(Json::as_str) {
                    return Err(Fail::Invalid(reason.to_owned()));
                }
                if reply.get("ok").is_none() {
                    return Err(Fail::Script("the engine gave no value".to_owned()));
                }
                let copied = slot.borrow_mut().take();
                match copied {
                    Some(Ok(value)) => Ok(value),
                    Some(Err(message)) => Err(script_error(message)),
                    None => Err(Fail::Script("the engine gave no value".to_owned())),
                }
            }
        }
    })
}

/// Tests a regular expression (ECMAScript, `u` flag) against texts. An error means the
/// pattern does not compile, or the engine failed.
pub(crate) fn regex_test(pattern: &str, texts: &[String]) -> Result<Vec<bool>, String> {
    regex_test_within(pattern, texts, TIME_LIMIT)
}

/// [`regex_test`] with its own time limit.
pub(crate) fn regex_test_within(pattern: &str, texts: &[String], limit: Duration) -> Result<Vec<bool>, String> {
    const CODE: &str = "(function (pattern, texts) { \
        var re = new RegExp(pattern, 'u'); \
        return JSON.stringify(JSON.parse(texts).map(function (t) { return re.test(t); })); })";
    let sandbox = Sandbox::new(limit).map_err(|e| format!("{e:?}"))?;
    sandbox.state.restart();
    let texts_json = serde_json::to_string(texts).map_err(|e| e.to_string())?;
    sandbox.ctx.with(|ctx| {
        let run = || -> rquickjs::Result<String> {
            let function: Function = ctx.eval(CODE)?;
            function.call((pattern.to_owned(), texts_json))
        };
        match run() {
            Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
            Err(e) => Err(match sandbox.classify(&ctx, None, e) {
                Fail::Script(message) => message,
                Fail::Timeout => "the pattern ran out of time".to_owned(),
                other => format!("{other:?}"),
            }),
        }
    })
}

/// Checks that a pattern compiles.
pub(crate) fn compile_pattern(pattern: &str) -> Result<(), String> {
    regex_test(pattern, &[]).map(|_| ())
}
