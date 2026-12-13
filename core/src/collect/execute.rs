//! One run of a source x collection: open one session, check the executor's `hello`, send
//! the collection's `collect` request, hand the answer to the module runtime, and end in
//! one outcome of the closed list (Q6).

use super::session::{Launcher, RecvError, Session};
use super::source::{CredentialProvider, SourceRecord};
use super::wire::{self, Frame, Hello};
use crate::availability::{CoreCode, RunOutcome, Status, status_of};
use crate::clock::{Clock, Moment};
use crate::module::manifest::{Capability, Collection, Request};
use crate::module::run::{Answer, CollectionRunner, Parameters, SharedRunner, check_parameters, parameters_to_json, run_collection};
use crate::module::Module;
use crate::output::CollectorOutput;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The core's own deadlines (Q10): per `collect` answer, and per run. The core enforces
/// them by closing the session and ending the child process (ADR 0036 point 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deadlines {
    pub answer: Duration,
    pub run: Duration,
}

impl Default for Deadlines {
    fn default() -> Deadlines {
        Deadlines { answer: Duration::from_secs(60), run: Duration::from_secs(300) }
    }
}

/// What an executor declared of itself in its `hello`, kept for the source (ADR 0011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutorIdentity {
    pub name: String,
    pub version: String,
    pub implementation: String,
    pub policy_state: String,
    pub policy_digest: Option<String>,
}

/// Everything one run needs.
pub struct RunSetup {
    pub module: Arc<Module>,
    pub source: SourceRecord,
    pub collection: String,
    pub launcher: Arc<dyn Launcher>,
    pub credentials: Arc<dyn CredentialProvider>,
    pub clock: Arc<dyn Clock>,
    pub deadlines: Deadlines,
    pub cancel: Arc<AtomicBool>,
}

/// How a run ended.
#[derive(Clone, Debug)]
pub struct RunResult {
    pub outcome: RunOutcome,
    pub code: Option<String>,
    pub http_status: Option<u16>,
    pub status: Status,
    pub started_at: Moment,
    pub finished_at: Moment,
    pub executor: Option<ExecutorIdentity>,
    /// The validated output, present only for an `ok` run.
    pub output: Option<CollectorOutput>,
    /// The core's clock when the answer to the collection's own request arrived.
    pub collected_at: Option<Moment>,
    /// The scheduler was stopped during the run: nothing is recorded.
    pub cancelled: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Fail {
    Closed,
    Deadline,
    Invalid,
    Cancelled,
}

impl Fail {
    pub(super) fn outcome(&self) -> RunOutcome {
        match self {
            Fail::Closed | Fail::Cancelled => RunOutcome::SessionClosed,
            Fail::Deadline => RunOutcome::CoreDeadline,
            Fail::Invalid => RunOutcome::AnswerInvalid,
        }
    }
}

/// The session of one run, shared by the run's own request and the script's requests
/// (ADR 0032): one executor session per run.
pub(super) struct Conn {
    pub(super) session: Box<dyn Session>,
    counter: u32,
    pub(super) hello: Option<Hello>,
    clock: Arc<dyn Clock>,
    started: Moment,
    deadlines: Deadlines,
    cancel: Arc<AtomicBool>,
    /// A failure of the session: the run cannot end `ok`.
    pub(super) fatal: Option<Fail>,
}

/// Why the opening `hello` could not be read.
pub(super) enum HelloFault {
    /// The session failed or the deadline passed.
    Session(Fail),
    /// The first line is not a valid `hello`.
    Invalid,
}

impl Conn {
    pub(super) fn new(
        session: Box<dyn Session>,
        clock: Arc<dyn Clock>,
        started: Moment,
        deadlines: Deadlines,
        cancel: Arc<AtomicBool>,
    ) -> Conn {
        Conn { session, counter: 0, hello: None, clock, started, deadlines, cancel, fatal: None }
    }

    /// Reads the `hello` that the executor writes when the session opens (EB-2).
    pub(super) fn read_hello(&mut self) -> Result<Hello, HelloFault> {
        let line = match self.next_line() {
            Ok(line) => line,
            Err(fail) => {
                self.note(&fail);
                return Err(HelloFault::Session(fail));
            }
        };
        match wire::parse_answer(&line) {
            Ok(frame) if frame.kind == "hello" && frame.re.is_none() => wire::parse_hello(&frame.body).map_err(|_| HelloFault::Invalid),
            _ => Err(HelloFault::Invalid),
        }
    }

    fn within(&self) -> Result<Duration, Fail> {
        let elapsed = self.clock.now().since(self.started).unwrap_or(Duration::ZERO);
        let left = self.deadlines.run.saturating_sub(elapsed);
        if left.is_zero() { Err(Fail::Deadline) } else { Ok(left.min(self.deadlines.answer)) }
    }

    fn next_line(&mut self) -> Result<String, Fail> {
        let within = self.within()?;
        self.recv(within)
    }

    fn recv(&mut self, within: Duration) -> Result<String, Fail> {
        self.session.recv_line(within, &self.cancel).map_err(fail_of)
    }

    pub(super) fn ask(&mut self, body: Value) -> Result<Frame, Fail> {
        self.counter += 1;
        let id = format!("c-{}", self.counter);
        // A shared session may have to wait for another run's request. The deadline is read
        // again once the session is ours, so that a request is never sent that could not be
        // answered in time.
        let wait = self.within()?;
        self.session.acquire(wait, &self.cancel).map_err(fail_of)?;
        let within = self.within()?;
        if self.session.send_line(&wire::request(&id, "collect", body)).is_err() {
            return Err(Fail::Closed);
        }
        let line = self.recv(within)?;
        let frame = wire::parse_answer(&line).map_err(|_| Fail::Invalid)?;
        let ours = match frame.kind.as_str() {
            "collected" => frame.re.as_deref() == Some(id.as_str()),
            "refused" | "error" => frame.re.is_none() || frame.re.as_deref() == Some(id.as_str()),
            _ => false,
        };
        if ours { Ok(frame) } else { Err(Fail::Invalid) }
    }

    /// Records a failure of the session and ends it: a session that timed out or broke is
    /// never used again.
    pub(super) fn note(&mut self, fail: &Fail) {
        self.session.abandon();
        self.fatal = Some(*fail);
    }
}

fn fail_of(e: RecvError) -> Fail {
    match e {
        RecvError::Closed => Fail::Closed,
        RecvError::TimedOut => Fail::Deadline,
        RecvError::Cancelled => Fail::Cancelled,
    }
}

/// Whether the executor lacks a capability that the collection needs (ADR 0025).
fn lacks_capability(hello: &Hello, collection: &Collection) -> bool {
    let has = |name: &str| hello.capabilities.iter().any(|c| c == name);
    if collection.capability == Capability::Http && !has("http") {
        return true;
    }
    matches!(&collection.request, Request::Http { stream: Some(_), .. }) && !has("streams")
}

/// The member of an `http` `collect` body that names the target of the executor's policy
/// (EH-2). It is the wire's word, not the document-key convention of the source module.
const HTTP_TARGET_KEY: &str = "target";

/// The body of a `collect` request: only the collection's name (`<module>/<name>`) and its
/// typed parameters, plus, for the `http` capability, the target's name and the credential
/// for this request (ADR 0017, ADR 0023). Nothing of the manifest's content goes out.
fn collect_body(
    module: &str,
    collection: &Collection,
    params: &Parameters,
    source: &SourceRecord,
    credentials: &dyn CredentialProvider,
) -> Value {
    let mut body = json!({
        "collection": format!("{module}/{}", collection.name),
        "params": parameters_to_json(params),
    });
    if collection.capability == Capability::Http {
        body[HTTP_TARGET_KEY] = json!(source.target);
        if let Some(credential) = credentials.credential(source) {
            body["credential"] = credential;
        }
    }
    body
}

pub(super) fn http_success(status: Option<u16>) -> bool {
    status.is_none_or(|s| (200..300).contains(&s))
}

impl ExecutorIdentity {
    /// What a `hello` declares, kept for the source.
    pub(super) fn of(hello: &Hello) -> ExecutorIdentity {
        ExecutorIdentity {
            name: hello.name.clone(),
            version: hello.version.clone(),
            implementation: hello.implementation.clone(),
            policy_state: hello.policy_state.clone(),
            policy_digest: hello.policy_digest.clone(),
        }
    }
}

/// Gives the script's `host.collect` requests a session.
pub(super) struct SessionRunner {
    pub(super) conn: Rc<RefCell<Conn>>,
    pub(super) module: Arc<Module>,
    pub(super) source: SourceRecord,
    pub(super) credentials: Arc<dyn CredentialProvider>,
}

impl CollectionRunner for SessionRunner {
    fn run(&mut self, collection: &str, parameters: &Parameters) -> Answer {
        let failed = |code: &str| Answer::Failed { code: code.to_owned() };
        let Some(coll) = self.module.manifest.collection(collection) else {
            return failed("request_undeclared");
        };
        let mut conn = self.conn.borrow_mut();
        if conn.fatal.is_some() {
            return failed(RunOutcome::SessionClosed.as_str());
        }
        if conn.hello.as_ref().is_none_or(|h| lacks_capability(h, coll)) {
            return failed(CoreCode::CapabilityMissing.as_str());
        }
        let body = collect_body(&self.module.manifest.name, coll, parameters, &self.source, self.credentials.as_ref());
        let frame = match conn.ask(body) {
            Ok(frame) => frame,
            Err(fail) => {
                conn.note(&fail);
                return failed(fail.outcome().as_str());
            }
        };
        match frame.kind.as_str() {
            "collected" => match wire::parse_collected(&frame.body) {
                Ok(answer) if http_success(answer.http_status) => Answer::Collected(answer.collected),
                Ok(_) => failed(RunOutcome::HttpStatusNotSuccess.as_str()),
                Err(_) => {
                    conn.note(&Fail::Invalid);
                    failed(RunOutcome::AnswerInvalid.as_str())
                }
            },
            kind => match wire::parse_code(&frame.body) {
                Ok(code) if kind == "refused" => Answer::Refused { code },
                Ok(code) => Answer::Failed { code },
                Err(_) => {
                    conn.note(&Fail::Invalid);
                    failed(RunOutcome::AnswerInvalid.as_str())
                }
            },
        }
    }
}

impl RunResult {
    /// A run that ended at once, in this outcome, with no code.
    pub fn failed(outcome: RunOutcome, now: Moment) -> RunResult {
        let mut result = RunResult::new(now);
        result.end(outcome, None);
        result.status = status_of(outcome, None, None, false);
        result
    }

    pub(super) fn new(started_at: Moment) -> RunResult {
        RunResult {
            outcome: RunOutcome::Ok,
            code: None,
            http_status: None,
            status: Status::Pending,
            started_at,
            finished_at: started_at,
            executor: None,
            output: None,
            collected_at: None,
            cancelled: false,
        }
    }

    pub(super) fn end(&mut self, outcome: RunOutcome, code: Option<&str>) {
        self.outcome = outcome;
        self.code = code.map(str::to_owned);
        self.output = None;
    }

    pub(super) fn fail(&mut self, fail: &Fail) {
        if matches!(fail, Fail::Cancelled) {
            self.cancelled = true;
        }
        self.end(fail.outcome(), None);
    }
}

/// Runs one collection of one source against its executor and reports how it ended. It
/// does not touch the store.
pub fn execute(setup: &RunSetup) -> RunResult {
    let started = setup.clock.now();
    let mut result = RunResult::new(started);
    let Some(coll) = setup.module.manifest.collection(&setup.collection) else {
        result.end(RunOutcome::ModuleOutcome, Some("request_undeclared"));
        return finish(setup, result, false);
    };
    let params = setup.source.parameters.get(&setup.collection).cloned().unwrap_or_default();
    if check_parameters(&coll.parameters, &params).is_err() {
        result.end(RunOutcome::ParametersMissing, None);
        return finish(setup, result, false);
    }
    let session = match setup.launcher.open() {
        Ok(session) => session,
        Err(_) => {
            result.end(RunOutcome::LaunchFailed, None);
            return finish(setup, result, false);
        }
    };
    let conn = Rc::new(RefCell::new(Conn {
        session,
        counter: 0,
        hello: None,
        clock: setup.clock.clone(),
        started,
        deadlines: setup.deadlines,
        cancel: setup.cancel.clone(),
        fatal: None,
    }));
    drive(setup, coll, &params, &conn, &mut result);
    conn.borrow_mut().session.close();
    let stale = result.outcome == RunOutcome::Ok && is_stale(coll, &result);
    finish(setup, result, stale)
}

fn finish(setup: &RunSetup, mut result: RunResult, stale: bool) -> RunResult {
    result.finished_at = setup.clock.now();
    result.status = status_of(result.outcome, result.code.as_deref(), result.http_status, stale);
    result
}

/// Gives a run that is over its end instant and its status.
pub(super) fn settle(mut result: RunResult, clock: &dyn Clock, stale: bool) -> RunResult {
    result.finished_at = clock.now();
    result.status = status_of(result.outcome, result.code.as_deref(), result.http_status, stale);
    result
}

/// A source that answers, but whose data is older than the collection's `stale_after`
/// (ADR 0020, Q8).
fn is_stale(coll: &Collection, result: &RunResult) -> bool {
    let (Some(output), Some(collected_at), Some(after)) =
        (&result.output, result.collected_at, coll.stale_after.as_deref().and_then(crate::module::manifest::parse_span))
    else {
        return false;
    };
    let Some(data_time) = output.data_time.as_ref().and_then(|t| Moment::parse(t.as_str())) else {
        return false;
    };
    collected_at.since(data_time).is_some_and(|age| age > Duration::from_secs(after))
}

fn drive(setup: &RunSetup, coll: &Collection, params: &Parameters, conn: &Rc<RefCell<Conn>>, result: &mut RunResult) {
    // The executor writes its `hello` when the session opens (EB-2).
    let opening = conn.borrow_mut().read_hello();
    let hello = match opening {
        Ok(hello) => hello,
        Err(HelloFault::Session(fail)) => return result.fail(&fail),
        Err(HelloFault::Invalid) => return result.end(RunOutcome::AnswerInvalid, None),
    };
    result.executor = Some(ExecutorIdentity::of(&hello));
    let unsuitable = if !hello.contract_versions.iter().any(|v| v == wire::VERSION) {
        Some(CoreCode::ContractVersion)
    } else if lacks_capability(&hello, coll) {
        Some(CoreCode::CapabilityMissing)
    } else if hello.policy_state != "ok" {
        Some(CoreCode::PolicyState)
    } else {
        None
    };
    if let Some(code) = unsuitable {
        return result.end(RunOutcome::ExecutorUnsuitable, Some(code.as_str()));
    }
    conn.borrow_mut().hello = Some(hello);

    let body = collect_body(&setup.module.manifest.name, coll, params, &setup.source, setup.credentials.as_ref());
    let asked = {
        let mut c = conn.borrow_mut();
        let asked = c.ask(body);
        if let Err(fail) = &asked {
            c.note(fail);
        }
        asked
    };
    let frame = match asked {
        Ok(frame) => frame,
        Err(fail) => return result.fail(&fail),
    };
    let collected_at = setup.clock.now();
    result.collected_at = Some(collected_at);
    let answer = match frame.kind.as_str() {
        "refused" | "error" => {
            let Ok(code) = wire::parse_code(&frame.body) else {
                return result.end(RunOutcome::AnswerInvalid, None);
            };
            let outcome = if frame.kind == "refused" { RunOutcome::ExecutorRefused } else { RunOutcome::ExecutorError };
            return result.end(outcome, Some(&code));
        }
        _ => match wire::parse_collected(&frame.body) {
            Ok(answer) => answer,
            Err(_) => return result.end(RunOutcome::AnswerInvalid, None),
        },
    };
    if !http_success(answer.http_status) {
        result.http_status = answer.http_status;
        return result.end(RunOutcome::HttpStatusNotSuccess, None);
    }

    let runner = SessionRunner {
        conn: conn.clone(),
        module: setup.module.clone(),
        source: setup.source.clone(),
        credentials: setup.credentials.clone(),
    };
    let shared: SharedRunner = Rc::new(RefCell::new(runner));
    let call = run_collection(&setup.module, &setup.collection, &answer.collected, params, &shared, &collected_at.to_rfc3339());
    drop(shared);
    // A request of the script that hit the deadline or broke the session decides the run:
    // what the script made of the failed answer is never taken for a complete result.
    if let Some(fail) = &conn.borrow().fatal {
        return result.fail(fail);
    }
    let Some(output) = call.output.filter(|_| call.outcome == crate::module::Outcome::Ok) else {
        return result.end(RunOutcome::ModuleOutcome, Some(call.outcome.as_str()));
    };
    if let Some(data_time) = output.data_time.as_ref().and_then(|t| Moment::parse(t.as_str()))
        && data_time > collected_at
    {
        return result.end(RunOutcome::AnswerInvalid, Some(CoreCode::DataTimeInFuture.as_str()));
    }
    result.end(RunOutcome::Ok, None);
    result.output = Some(output);
}
