//! `portulan module test <dir>`: runs the JavaScript tests of a module, offline, in the
//! same engine with the same bounds, through the same loader and the same collection
//! path as production (SPEC-module-runtime scope 8). No test reaches an executor or the
//! network: a request with no arranged answer fails the test.

use super::codes::clean;
use super::engine::{self, Config, Fail, Native, Sandbox};
use super::loader::{Module, SCRIPT_CAP, TESTDATA_CAP, is_plain_dir, load_dir, read_plain_below};
use super::run::{
    Answer, Collected, CollectionRunner, Item, Parameters, Sample, SharedRunner, check_parameters,
    parameters_from_json, parameters_to_json, run_collection_with_state,
};
use super::static_check::static_check;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The time one test may spend in its own code.
pub const TEST_LIMIT: Duration = Duration::from_secs(10);

/// The instant a test passes to a collection when it gives none.
pub const DEFAULT_COLLECTED_AT: &str = "2026-12-10T08:30:00Z";

/// The runner of the tests: it answers only what a test arranged, and records every
/// request. It holds no path to an executor.
#[derive(Clone, Debug, Default)]
pub struct ArrangedRunner {
    answers: Vec<(String, Parameters, Answer)>,
    requests: Vec<(String, Parameters)>,
    unarranged: Option<String>,
}

impl ArrangedRunner {
    /// A runner with nothing arranged.
    pub fn new() -> Self {
        Self::default()
    }

    /// Arranges the answer to a request: the collection and its parameters, matched by
    /// deep equality. A later arrangement of the same request replaces the earlier one.
    pub fn arrange(&mut self, collection: &str, parameters: Parameters, answer: Answer) {
        self.answers.retain(|(c, p, _)| !(c == collection && *p == parameters));
        self.answers.push((collection.to_owned(), parameters, answer));
    }

    /// The requests received, in order.
    pub fn requests(&self) -> &[(String, Parameters)] {
        &self.requests
    }

    /// Whether a request arrived that no arrangement answers.
    pub fn had_unarranged_request(&self) -> bool {
        self.unarranged.is_some()
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl CollectionRunner for ArrangedRunner {
    fn run(&mut self, collection: &str, parameters: &Parameters) -> Answer {
        self.requests.push((collection.to_owned(), parameters.clone()));
        let arranged = self.answers.iter().find(|(c, p, _)| c == collection && p == parameters);
        match arranged {
            Some((_, _, answer)) => answer.clone(),
            None => {
                self.unarranged.get_or_insert_with(|| collection.to_owned());
                Answer::Failed { code: "answer_not_arranged".to_owned() }
            }
        }
    }
}

/// A failure of the test API: a code and a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestError {
    pub code: &'static str,
    pub message: String,
}

fn error(code: &'static str, message: impl Into<String>) -> TestError {
    TestError { code, message: message.into() }
}

fn valid_recorded_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0'])
        && !name.contains("..")
        && !name.chars().any(char::is_control)
}

fn as_exit_code(value: &Value) -> Result<i32, TestError> {
    value
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| error("collect_invalid", "exit_code must be an integer"))
}

fn as_sample(value: &Value) -> Result<Sample, TestError> {
    let bad = || error("collect_invalid", "sample is {events, discarded, ended_by}");
    let events = value.get("events").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let discarded = value.get("discarded").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let ended_by = value.get("ended_by").and_then(Value::as_str);
    match (events, discarded, ended_by) {
        (Some(events), Some(discarded), Some(ended_by)) => {
            Ok(Sample { events, discarded, ended_by: ended_by.to_owned() })
        }
        _ => Err(bad()),
    }
}

/// Reads the answer part of a recorded answer or of a test's input: `text`, `json` or
/// `items`, with an optional `exit_code` and `sample`.
fn collected_from_payload(map: &Map<String, Value>) -> Result<Collected, TestError> {
    let present: Vec<&str> = ["text", "json", "items"].into_iter().filter(|k| map.contains_key(*k)).collect();
    let [kind] = present.as_slice() else {
        return Err(error("collect_invalid", "give exactly one of text, json and items"));
    };
    let mut collected = Collected::default();
    match (*kind, map.get(*kind)) {
        ("text", Some(Value::String(text))) => collected.items.push(Item::text(text.clone())),
        ("json", Some(json)) => collected.items.push(Item::text(json.to_string())),
        ("items", Some(Value::Array(items))) => {
            for item in items {
                let value = item.get("value").and_then(Value::as_str);
                let path = item.get("path");
                match (value, path) {
                    (Some(value), None) => collected.items.push(Item::text(value)),
                    (Some(value), Some(Value::String(path))) => {
                        collected.items.push(Item { value: value.to_owned(), path: Some(path.clone()) });
                    }
                    _ => return Err(error("collect_invalid", "an item is {value, path?} with strings")),
                }
            }
        }
        _ => return Err(error("collect_invalid", format!("`{kind}` has the wrong type"))),
    }
    if let Some(code) = map.get("exit_code") {
        collected.exit_code = Some(as_exit_code(code)?);
    }
    if let Some(sample) = map.get("sample") {
        collected.sample = Some(as_sample(sample)?);
    }
    if let Some(stream) = map.get("stream") {
        collected.stream = Some(as_stream(stream)?);
    }
    Ok(collected)
}

/// The `stream` object of a receiver's answer: passed through, not read.
fn as_stream(value: &Value) -> Result<Value, TestError> {
    if value.is_object() {
        Ok(value.clone())
    } else {
        Err(error("collect_invalid", "stream is an object"))
    }
}

/// Reads a recorded answer of the module's `testdata/` directory by file name.
pub fn load_recorded(module_dir: &Path, name: &str) -> Result<Collected, TestError> {
    if !valid_recorded_name(name) {
        return Err(error("testdata_name_invalid", "a recorded answer is a plain file name"));
    }
    let bytes = read_plain_below(module_dir, &["testdata", name], TESTDATA_CAP)
        .map_err(|_| error("testdata_missing", "no such recorded answer"))?;
    let text = String::from_utf8(bytes).map_err(|_| error("testdata_invalid", "not UTF-8"))?;
    let value: Value = crate::strict::from_str(&text)
        .map_err(|e| error("testdata_invalid", format!("not strict JSON: {e}")))?;
    let Value::Object(mut map) = value else {
        return Err(error("testdata_invalid", "a recorded answer is a JSON object"));
    };
    if map.remove("about").is_none() {
        return Err(error("testdata_invalid", "a recorded answer has an `about` key"));
    }
    collected_from_payload(&map).map_err(|e| error("testdata_invalid", e.message))
}

/// The answer part of a test's input, from a recorded answer or inline.
fn collected_from_spec(module_dir: &Path, spec: &mut Map<String, Value>) -> Result<Collected, TestError> {
    match spec.remove("testdata") {
        Some(Value::String(name)) => {
            let mut collected = load_recorded(module_dir, &name)?;
            if spec.keys().any(|k| ["text", "json", "items"].contains(&k.as_str())) {
                return Err(error("collect_invalid", "give testdata or the answer, not both"));
            }
            if let Some(code) = spec.remove("exit_code") {
                collected.exit_code = Some(as_exit_code(&code)?);
            }
            if let Some(stream) = spec.remove("stream") {
                collected.stream = Some(as_stream(&stream)?);
            }
            if let Some(extra) = spec.keys().next() {
                return Err(error("collect_invalid", format!("unknown key `{extra}`")));
            }
            Ok(collected)
        }
        Some(_) => Err(error("testdata_name_invalid", "testdata is a file name")),
        None => {
            if let Some(extra) =
                spec.keys().find(|k| {
                    !["text", "json", "items", "exit_code", "sample", "stream"].contains(&k.as_str())
                })
            {
                return Err(error("collect_invalid", format!("unknown key `{extra}`")));
            }
            collected_from_payload(spec)
        }
    }
}

struct Env {
    module: Module,
    runner: Rc<RefCell<ArrangedRunner>>,
    failure: RefCell<Option<String>>,
}

impl Env {
    fn shared(&self) -> SharedRunner {
        self.runner.clone()
    }

    fn check_request(&self, collection: &str, parameters: &Value, code: &'static str) -> Result<Parameters, TestError> {
        let Some(coll) = self.module.manifest.collection(collection) else {
            return Err(error(code, format!("`{collection}` is not a collection of this module")));
        };
        let parsed = parameters_from_json(parameters).map_err(|e| error(code, e))?;
        check_parameters(&coll.parameters, &parsed).map_err(|e| error(code, e))?;
        Ok(parsed)
    }

    fn t_collect(&self, args: &[Value]) -> Result<Value, TestError> {
        let [Value::String(collection), Value::Object(input)] = args else {
            return Err(error("collect_invalid", "t.collect(collection, input) takes a name and an object"));
        };
        let mut input = input.clone();
        let collected_at = match input.remove("collected_at") {
            None => DEFAULT_COLLECTED_AT.to_owned(),
            Some(Value::String(s)) => s,
            Some(_) => return Err(error("collect_invalid", "collected_at is a string")),
        };
        let parameters = input.remove("parameters").unwrap_or_else(|| json!({}));
        let parameters = self.check_request(collection, &parameters, "request_parameters_invalid")?;
        let state = match input.remove("state") {
            None | Some(Value::Null) => None,
            Some(state) => {
                let listens = self.module.manifest.collection(collection).is_some_and(|c| c.is_listen());
                if !listens {
                    return Err(error("collect_invalid", "state belongs to a collection that listens"));
                }
                Some(state)
            }
        };
        let own = collected_from_spec(&self.module.dir, &mut input)?;
        let call = run_collection_with_state(
            &self.module,
            collection,
            &own,
            &parameters,
            &self.shared(),
            &collected_at,
            state.as_ref(),
        );
        let output = match &call.output {
            Some(o) => serde_json::to_value(o).map_err(|e| error("collect_invalid", e.to_string()))?,
            None => Value::Null,
        };
        Ok(json!({
            "outcome": call.outcome.as_str(),
            "output": output,
            "error": call.detail,
            "state": call.state.unwrap_or(Value::Null),
        }))
    }

    fn t_answer(&self, args: &[Value]) -> Result<Value, TestError> {
        let [Value::String(collection), parameters, Value::Object(answer)] = args else {
            return Err(error(
                "answer_arrangement_invalid",
                "t.answer(collection, parameters, answer) takes a name, an object and an object",
            ));
        };
        let parameters = self.check_request(collection, parameters, "answer_arrangement_invalid")?;
        let mut answer = answer.clone();
        let arranged = if let Some(code) = answer.remove("refused") {
            code_answer(&answer, &code, true)?
        } else if let Some(code) = answer.remove("failed") {
            code_answer(&answer, &code, false)?
        } else {
            Answer::Collected(collected_from_spec(&self.module.dir, &mut answer)?)
        };
        self.runner.borrow_mut().arrange(collection, parameters, arranged);
        Ok(Value::Null)
    }

    fn t_requests(&self) -> Value {
        let requests: Vec<Value> = self
            .runner
            .borrow()
            .requests()
            .iter()
            .map(|(c, p)| json!({ "collection": c, "parameters": parameters_to_json(p) }))
            .collect();
        Value::Array(requests)
    }

    fn dispatch(&self, op: &str, payload: &str) -> Result<Value, TestError> {
        let args: Value = serde_json::from_str(payload).map_err(|e| error("collect_invalid", e.to_string()))?;
        let list = args.as_array().cloned().unwrap_or_default();
        match op {
            "t_collect" => self.t_collect(&list),
            "t_answer" => self.t_answer(&list),
            "t_requests" => Ok(self.t_requests()),
            "t_manifest" => serde_json::to_value(&self.module.manifest)
                .map_err(|e| error("collect_invalid", e.to_string())),
            _ => Err(error("collect_invalid", "unknown operation")),
        }
    }
}

fn code_answer(rest: &Map<String, Value>, code: &Value, refused: bool) -> Result<Answer, TestError> {
    let Value::String(code) = code else {
        return Err(error("answer_arrangement_invalid", "a refusal or an error is given by its code"));
    };
    if !rest.is_empty() {
        return Err(error("answer_arrangement_invalid", "give one kind of answer only"));
    }
    Ok(if refused { Answer::Refused { code: code.clone() } } else { Answer::Failed { code: code.clone() } })
}

fn native(env: &Rc<Env>, state: &Rc<engine::State>, op: &'static str) -> (&'static str, Native) {
    let env = env.clone();
    let state = state.clone();
    let function: Native = Rc::new(move |payload: &str| -> String {
        let before = Instant::now();
        let result = env.dispatch(op, payload);
        state.exclude(before.elapsed());
        match result {
            Ok(value) => json!({ "ok": value }).to_string(),
            Err(e) => {
                env.failure.borrow_mut().get_or_insert_with(|| e.code.to_owned());
                json!({ "fail": e.code, "message": e.message }).to_string()
            }
        }
    });
    (op, function)
}

fn say(out: &mut dyn Write, text: &str) {
    let _ = writeln!(out, "{}", clean(text));
}

/// Runs the tests of a module and prints one line per test, then a summary. Returns
/// whether the module passes: not refused, no static finding, at least one test, and
/// every test passed.
pub fn test_module(dir: &Path, out: &mut dyn Write) -> bool {
    let module = match load_dir(dir) {
        Ok(module) => module,
        Err(refusal) => {
            say(out, &format!("REFUSED {}", refusal.code));
            say(out, &format!("  {}", refusal.detail));
            return false;
        }
    };
    // Static findings are counted apart: `failed` and `total` count tests only.
    let mut static_failed = 0usize;
    let mut failed = 0usize;
    let mut total = 0usize;
    for finding in static_check(dir) {
        say(out, &format!("FAIL static {}: {}", finding.code, finding.detail));
        static_failed += 1;
    }

    let tests_dir = if is_plain_dir(dir, "tests") { fs::read_dir(dir.join("tests")).ok() } else { None };
    let mut files: Vec<_> = tests_dir
        .map(|read| {
            read.filter_map(Result::ok)
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| n.ends_with(".test.js") && !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    files.sort();

    let env = Rc::new(Env {
        module: module.clone(),
        runner: Rc::new(RefCell::new(ArrangedRunner::new())),
        failure: RefCell::new(None),
    });
    for file in files {
        let source = match read_plain_below(dir, &["tests", &file], SCRIPT_CAP)
            .map_err(|e| e.to_string())
            .and_then(|b| String::from_utf8(b).map_err(|_| "is not UTF-8".to_owned()))
        {
            Ok(source) => source,
            Err(reason) => {
                say(out, &format!("FAIL tests/{file}: {reason}"));
                failed += 1;
                total += 1;
                continue;
            }
        };
        let (ran, bad) = run_file(&env, &file, &source, out);
        total += ran;
        failed += bad;
    }
    if total == 0 {
        say(out, "module test: FAIL (no tests)");
        return false;
    }
    if failed > 0 || static_failed > 0 {
        let statics =
            if static_failed > 0 { format!(", {static_failed} static finding(s)") } else { String::new() };
        say(out, &format!("module test: FAIL ({failed} of {total} failed{statics})"));
        return false;
    }
    say(out, &format!("module test: PASS ({total} tests)"));
    true
}

/// Runs the tests of one file. Returns the tests run and the tests failed.
fn run_file(env: &Rc<Env>, file: &str, source: &str, out: &mut dyn Write) -> (usize, usize) {
    let sandbox = match Sandbox::with_memory(TEST_LIMIT, engine::TEST_MEMORY_LIMIT) {
        Ok(s) => s,
        Err(fail) => {
            say(out, &format!("FAIL tests/{file}: {fail:?}"));
            return (1, 1);
        }
    };
    let natives: Vec<(&str, Native)> = ["t_collect", "t_answer", "t_requests", "t_manifest"]
        .into_iter()
        .map(|op| native(env, &sandbox.state, op))
        .collect();
    let config = Config {
        module: &env.module.manifest.name,
        collection: "test",
        collected_at: DEFAULT_COLLECTED_AT,
        test: true,
    };
    let mut ran = 0;
    let mut failed = 0;
    sandbox.ctx.with(|ctx| {
        sandbox.state.restart();
        let (api, names) = match load_tests(&ctx, &config, &natives, source) {
            Ok(pair) => pair,
            Err(e) => {
                let detail = describe(&sandbox.classify(&ctx, None, e));
                say(out, &format!("FAIL tests/{file}: {detail}"));
                ran += 1;
                failed += 1;
                return;
            }
        };
        for (index, name) in names.iter().enumerate() {
            ran += 1;
            env.runner.borrow_mut().reset();
            *env.failure.borrow_mut() = None;
            sandbox.state.restart();
            let result = api
                .get::<_, rquickjs::Function>("runTest")
                .and_then(|run| run.call::<_, ()>((index as u32,)));
            let detail = match result {
                Err(e) => Some(describe(&sandbox.classify(&ctx, Some(&api), e))),
                Ok(()) => sandbox.residual().map(|f| describe(&f)),
            };
            let unarranged = env.runner.borrow().had_unarranged_request();
            let detail = match (env.failure.borrow().clone(), detail) {
                (Some(code), _) => Some(code),
                (None, None) if unarranged => Some("answer_not_arranged".to_owned()),
                (None, other) => other,
            };
            match detail {
                None => say(out, &format!("PASS {name}")),
                Some(detail) => {
                    failed += 1;
                    say(out, &format!("FAIL {name}: {detail}"));
                }
            }
        }
    });
    (ran, failed)
}

/// Installs the sandbox, evaluates a test file and lists the tests it registered.
fn load_tests<'js>(
    ctx: &rquickjs::Ctx<'js>,
    config: &Config<'_>,
    natives: &[(&str, Native)],
    source: &str,
) -> rquickjs::Result<(rquickjs::Object<'js>, Vec<String>)> {
    let api = engine::install(ctx, config, natives)?;
    engine::eval_global(ctx, source)?;
    let names: rquickjs::Function = api.get("testNames")?;
    let text: String = names.call(())?;
    Ok((api, serde_json::from_str(&text).unwrap_or_default()))
}

fn describe(fail: &Fail) -> String {
    match fail {
        Fail::Timeout => "script_timeout".to_owned(),
        Fail::Memory => "script_memory_exceeded".to_owned(),
        Fail::Fault(outcome) => outcome.as_str().to_owned(),
        Fail::Script(message) | Fail::Invalid(message) => message.clone(),
    }
}
