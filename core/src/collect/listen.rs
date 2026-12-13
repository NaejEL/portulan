//! One run of a source x `listen` collection (SPEC-stream-ingestion-and-event-storage): open
//! a session with the receiver, ask for the batch after the cursor, hand each batch to the
//! module's function, and write the rows with the cursor in one transaction. It goes on
//! while the receiver says `more`, at most [`MAX_BATCHES`] times.

use super::execute::{Conn, Deadlines, ExecutorIdentity, HelloFault, RunResult, SessionRunner, http_success, settle};
use super::session::Launcher;
use super::source::{CredentialProvider, SourceRecord, TARGET_KEY};
use super::wire::{self, StreamAnswer};
use crate::availability::{CoreCode, RunOutcome};
use crate::clock::{Clock, Moment};
use crate::module::manifest::{Collection, parse_span};
use crate::module::run::{Answer, CollectionRunner, Parameters, SharedRunner, check_parameters, run_collection_with_state};
use crate::module::{Module, Outcome};
use crate::store::{BatchWrite, GapReason, ListenerInForce, ListeningRecord, StateUpdate, Store, StreamCursor};
use crate::stream::TransportSettings;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The interval of a `listen` collection that declares none and has no override: 10
/// seconds. The receiver holds the messages between two runs.
pub const DEFAULT_LISTEN_INTERVAL_SECS: u64 = 10;

/// The most batches one run reads. The next run goes on from the cursor.
pub const MAX_BATCHES: usize = 20;

/// Everything one run of a `listen` collection needs.
pub struct ListenSetup {
    pub module: Arc<Module>,
    pub source: SourceRecord,
    pub collection: String,
    /// The launcher of the receiver, kept running between runs.
    pub receiver: Arc<dyn Launcher>,
    /// The launcher of the source's own executor, for the requests of the function
    /// (`host.collect`). It is opened only when the function makes one.
    pub host: Option<Arc<dyn Launcher>>,
    pub credentials: Arc<dyn CredentialProvider>,
    pub clock: Arc<dyn Clock>,
    pub deadlines: Deadlines,
    pub cancel: Arc<AtomicBool>,
    pub store: Arc<Store>,
    /// The settings the user confirmed for the module on the target.
    pub settings: TransportSettings,
}

/// How a run ended, and what the receiver said of its listening.
pub struct ListenRun {
    pub result: RunResult,
    pub listening: Option<ListeningRecord>,
}

/// Gives the function's `host.collect` requests a session with the source's own executor,
/// opened at the first request and closed at the end of the run.
struct HostRunner {
    launcher: Option<Arc<dyn Launcher>>,
    module: Arc<Module>,
    source: SourceRecord,
    credentials: Arc<dyn CredentialProvider>,
    clock: Arc<dyn Clock>,
    started: Moment,
    deadlines: Deadlines,
    cancel: Arc<AtomicBool>,
    conn: Option<Rc<RefCell<Conn>>>,
    /// Why the session could not be used: every later request answers with it.
    broken: Option<String>,
}

impl HostRunner {
    fn connect(&mut self) -> Result<Rc<RefCell<Conn>>, String> {
        if let Some(code) = &self.broken {
            return Err(code.clone());
        }
        if let Some(conn) = &self.conn {
            return Ok(conn.clone());
        }
        let broke = |me: &mut HostRunner, code: &str| {
            me.broken = Some(code.to_owned());
            Err(code.to_owned())
        };
        let Some(launcher) = self.launcher.clone() else { return broke(self, RunOutcome::LaunchFailed.as_str()) };
        let Ok(session) = launcher.open() else { return broke(self, RunOutcome::LaunchFailed.as_str()) };
        let conn = Rc::new(RefCell::new(Conn::new(session, self.clock.clone(), self.started, self.deadlines, self.cancel.clone())));
        self.conn = Some(conn.clone());
        let hello = conn.borrow_mut().read_hello();
        match hello {
            Err(HelloFault::Session(fail)) => broke(self, fail.outcome().as_str()),
            Err(HelloFault::Invalid) => {
                conn.borrow_mut().session.abandon();
                broke(self, RunOutcome::AnswerInvalid.as_str())
            }
            Ok(hello) => {
                if !hello.contract_versions.iter().any(|v| v == wire::VERSION) || hello.policy_state != "ok" {
                    conn.borrow_mut().session.abandon();
                    return broke(self, RunOutcome::ExecutorUnsuitable.as_str());
                }
                conn.borrow_mut().hello = Some(hello);
                Ok(conn)
            }
        }
    }

    fn finish(&mut self) {
        if let Some(conn) = self.conn.take() {
            conn.borrow_mut().session.close();
        }
    }
}

impl CollectionRunner for HostRunner {
    fn run(&mut self, collection: &str, parameters: &Parameters) -> Answer {
        match self.connect() {
            Err(code) => Answer::Failed { code },
            Ok(conn) => SessionRunner {
                conn,
                module: self.module.clone(),
                source: self.source.clone(),
                credentials: self.credentials.clone(),
            }
            .run(collection, parameters),
        }
    }
}

/// The instant a message was received, from the item the receiver wrote it in.
fn received_at(item: &crate::module::run::Item) -> Option<Moment> {
    let value: Value = serde_json::from_str(&item.value).ok()?;
    value.get("received_at").and_then(Value::as_str).and_then(Moment::parse)
}

fn listening_record(coll: &Collection, setup: &ListenSetup, answer: &StreamAnswer) -> ListeningRecord {
    let transports = crate::stream::settings::transports_of(coll);
    let listeners: Vec<ListenerInForce> = transports
        .iter()
        .filter_map(|t| {
            setup.settings.get(t).map(|s| ListenerInForce { transport: t.clone(), bind: s.bind, port: s.port, in_clear: true })
        })
        .collect();
    ListeningRecord {
        listening: answer.listening,
        since: answer.since,
        counters: answer.counters.clone(),
        refused: answer.refused.iter().map(|(a, _)| *a).collect(),
        loss_detectable: !listeners.iter().any(|l| l.transport == "udp"),
        listeners,
    }
}

/// Ends the run because the database refused a write: the cursor stays where it was, so the
/// receiver gives the batch again at the next run.
fn storage_failed(result: &mut RunResult) {
    result.end(RunOutcome::ModuleOutcome, Some(CoreCode::StorageFailed.as_str()));
}

/// Runs one collection that listens, against the receiver, and reports how it ended. The
/// rows of each batch are written here, with the cursor; the run's own record is written by
/// the caller.
pub fn execute_listen(setup: &ListenSetup) -> ListenRun {
    let started = setup.clock.now();
    let mut result = RunResult::new(started);
    let mut listening = None;
    let Some(coll) = setup.module.manifest.collection(&setup.collection).filter(|c| c.is_listen()) else {
        result.end(RunOutcome::ModuleOutcome, Some("request_undeclared"));
        return ListenRun { result: settle(result, setup.clock.as_ref(), false), listening };
    };
    let params = setup.source.parameters.get(&setup.collection).cloned().unwrap_or_default();
    if check_parameters(&coll.parameters, &params).is_err() {
        result.end(RunOutcome::ParametersMissing, None);
        return ListenRun { result: settle(result, setup.clock.as_ref(), false), listening };
    }
    let session = match setup.receiver.open() {
        Ok(session) => session,
        Err(_) => {
            result.end(RunOutcome::LaunchFailed, None);
            return ListenRun { result: settle(result, setup.clock.as_ref(), false), listening };
        }
    };
    let conn = Rc::new(RefCell::new(Conn::new(session, setup.clock.clone(), started, setup.deadlines, setup.cancel.clone())));
    let host = Rc::new(RefCell::new(HostRunner {
        launcher: setup.host.clone(),
        module: setup.module.clone(),
        source: setup.source.clone(),
        credentials: setup.credentials.clone(),
        clock: setup.clock.clone(),
        started,
        deadlines: setup.deadlines,
        cancel: setup.cancel.clone(),
        conn: None,
        broken: None,
    }));
    drive(setup, coll, &params, &conn, &host, &mut result, &mut listening);
    host.borrow_mut().finish();
    conn.borrow_mut().session.close();
    let stale = result.outcome == RunOutcome::Ok && silent(setup, coll, setup.clock.now());
    if stale {
        result.code = Some(CoreCode::NoRecordReceived.as_str().to_owned());
    }
    ListenRun { result: settle(result, setup.clock.as_ref(), stale), listening }
}

/// Whether nothing was received for longer than the collection's `stale_after`, counted from
/// the last record or from the first drain, whichever is later.
fn silent(setup: &ListenSetup, coll: &Collection, now: Moment) -> bool {
    let Some(after) = coll.stale_after.as_deref().and_then(parse_span) else { return false };
    let Ok(Some(cursor)) = setup.store.stream_cursor(setup.source.id, &setup.collection) else { return false };
    let Some(reference) = [cursor.last_record_at, cursor.first_drain_at].into_iter().flatten().max() else { return false };
    now.since(reference).is_some_and(|age| age > std::time::Duration::from_secs(after))
}

fn drive(
    setup: &ListenSetup,
    coll: &Collection,
    params: &Parameters,
    conn: &Rc<RefCell<Conn>>,
    host: &Rc<RefCell<HostRunner>>,
    result: &mut RunResult,
    listening: &mut Option<ListeningRecord>,
) {
    let opening = conn.borrow_mut().read_hello();
    let hello = match opening {
        Ok(hello) => hello,
        Err(HelloFault::Session(fail)) => return result.fail(&fail),
        Err(HelloFault::Invalid) => return result.end(RunOutcome::AnswerInvalid, None),
    };
    result.executor = Some(ExecutorIdentity::of(&hello));
    let unsuitable = if !hello.contract_versions.iter().any(|v| v == wire::VERSION) {
        Some(CoreCode::ContractVersion)
    } else if !hello.capabilities.iter().any(|c| c == "streams") {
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

    let mut cursor = match setup.store.stream_cursor(setup.source.id, &setup.collection) {
        Ok(cursor) => cursor.unwrap_or_default(),
        Err(_) => return storage_failed(result),
    };
    let events = setup.module.manifest.declaration_of(coll).events;
    let mut first_failure: Option<String> = None;
    for _ in 0..MAX_BATCHES {
        let mut body = json!({
            "collection": format!("{}/{}", setup.module.manifest.name, coll.name),
            "params": { "epoch": cursor.epoch.clone().unwrap_or_default(), "after": cursor.last.to_string() },
        });
        // The receiver names its senders by the target's name.
        body[TARGET_KEY] = json!(setup.source.target);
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
        let at = setup.clock.now();
        result.collected_at = Some(at);
        if matches!(frame.kind.as_str(), "refused" | "error") {
            let Ok(code) = wire::parse_code(&frame.body) else {
                return result.end(RunOutcome::AnswerInvalid, None);
            };
            let outcome = if frame.kind == "refused" { RunOutcome::ExecutorRefused } else { RunOutcome::ExecutorError };
            return result.end(outcome, Some(&code));
        }
        let answer = match wire::parse_collected(&frame.body) {
            Ok(answer) => answer,
            Err(_) => return result.end(RunOutcome::AnswerInvalid, None),
        };
        if !http_success(answer.http_status) {
            return result.end(RunOutcome::AnswerInvalid, None);
        }
        let Some(stream) = answer.collected.stream.as_ref().and_then(|s| wire::parse_stream(s).ok()) else {
            return result.end(RunOutcome::AnswerInvalid, None);
        };
        *listening = Some(listening_record(coll, setup, &stream));

        let same_epoch = cursor.epoch.as_deref() == Some(stream.epoch.as_str());
        let mut gaps = Vec::new();
        let since = cursor.drained_at.unwrap_or(at);
        if cursor.epoch.is_some() && !same_epoch {
            // From the last successful drain to the instant the new process began to listen:
            // what it received since is in the batch.
            gaps.push((since, stream.since.max(since), GapReason::ReceiverRestarted));
        }
        let baseline = if same_epoch || cursor.epoch.is_none() { cursor.buffer_full } else { 0 };
        let buffer_full = stream.counters.get("buffer_full").copied().unwrap_or(0);
        if buffer_full > baseline {
            gaps.push((since, at, GapReason::BufferFull));
        }
        let items = &answer.collected.items;
        let last = if !items.is_empty() {
            stream.last
        } else if same_epoch {
            cursor.last
        } else {
            0
        };

        let mut output = None;
        let mut state = StateUpdate::Keep;
        if !items.is_empty() {
            let shared: SharedRunner = host.clone();
            let call = run_collection_with_state(
                &setup.module,
                &setup.collection,
                &answer.collected,
                params,
                &shared,
                &at.to_rfc3339(),
                cursor.state.as_ref(),
            );
            drop(shared);
            if call.outcome == Outcome::Ok {
                output = call.output;
                state = StateUpdate::Set(call.state);
            } else {
                // The batch is skipped, not retried: the cursor moves past it and the
                // function's state stays as it was.
                let times: Vec<Moment> = items.iter().filter_map(received_at).collect();
                let from = times.iter().copied().min().unwrap_or(at);
                let to = times.iter().copied().max().unwrap_or(at);
                gaps.push((from, to, GapReason::ScriptFailed));
                first_failure.get_or_insert_with(|| call.outcome.as_str().to_owned());
            }
        }
        let write = BatchWrite {
            at,
            epoch: &stream.epoch,
            last,
            state: state.clone(),
            gaps,
            buffer_full,
            output: output.as_ref(),
            events: &events,
            listening: stream.listening,
        };
        let Ok(record_stored) = setup.store.write_batch(&setup.source, &coll.name, &write) else {
            return storage_failed(result);
        };
        next_cursor(&mut cursor, &stream, last, at, state, buffer_full, record_stored);
        if !stream.more {
            break;
        }
    }
    match first_failure {
        Some(code) => result.end(RunOutcome::ModuleOutcome, Some(&code)),
        None => result.end(RunOutcome::Ok, None),
    }
}

fn next_cursor(cursor: &mut StreamCursor, stream: &StreamAnswer, last: u64, at: Moment, state: StateUpdate, buffer_full: u64, record: bool) {
    cursor.epoch = Some(stream.epoch.clone());
    cursor.last = last;
    if let StateUpdate::Set(value) = state {
        cursor.state = value;
    }
    cursor.drained_at = Some(at);
    cursor.first_drain_at.get_or_insert(at);
    if record {
        cursor.last_record_at = Some(at);
    }
    cursor.buffer_full = buffer_full;
    cursor.failing_since = None;
}
