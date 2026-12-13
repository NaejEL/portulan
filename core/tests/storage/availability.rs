//! Run outcomes, statuses, display states, stale data and the derived availability of a
//! source and a module (AC10 to AC15).

use super::fakes::{Fake, Reply, collected_body, failed, frame, refused};
use super::helpers::*;
use portulan_core::availability::{
    CODE_PIN_MISMATCH, CoreCode, Listing, RunOutcome, SourceStatus, Status, derive_source, display_state, is_valid_code,
    source_display_state, status_of,
};
use portulan_core::clock::{Moment, SystemClock};
use portulan_core::collect::{
    CommandLauncher, Deadlines, LauncherSpec, NoCredentials, RunResult, RunSetup, SourceRecord, execute,
};
use portulan_core::module::Module;
use portulan_core::store::{EntityView, ObservationView};
use portulan_core::{DisplayState, needs_attention, worst_of};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const COLLECTION_SERVED: &str = "served";

/// The observation of the `served` collection, if the source has reported one.
fn served(rig: &Rig) -> Option<ObservationView> {
    rig.store
        .entities()
        .expect("list the entities")
        .into_iter()
        .map(|id| view(&rig.store, id))
        .flat_map(|v: EntityView| v.observations)
        .find(|o| o.collection == COLLECTION_SERVED)
}

#[test]
fn empty_result_is_not_unreachable() {
    // Scenario A: rows, no rows, then the launcher fails.
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    fake.answer_text(r#"{"heat":1,"rows":2}"#);
    rig.run_to(0);
    let a = rig.store.collection_availability(id, "served", at(0)).expect("read");
    assert_eq!(a.status, Status::Available);
    assert_eq!(served(&rig).expect("an observation").entity.records.len(), 2);

    fake.answer_text(r#"{"heat":1,"rows":0}"#);
    rig.run_to(60);
    let a = rig.store.collection_availability(id, "served", at(60)).expect("read");
    assert_eq!(a.status, Status::Available);
    assert_eq!(a.age, Some(Duration::ZERO));
    assert_eq!(served(&rig).expect("an observation").entity.records.len(), 0, "an empty result empties the rows");

    fake.fail_open(true);
    rig.run_to(120);
    let a = rig.store.collection_availability(id, "served", at(150)).expect("read");
    assert_eq!(a.status, Status::Unreachable);
    assert_eq!(a.last_success, Some(at(60)), "the second run");
    assert_eq!(a.last_attempt, Some(at(120)), "the third run");
    assert_eq!(a.age, Some(Duration::from_secs(90)), "last known data of age 90 s");
    assert_eq!(a.display_state, Some(DisplayState::Unreachable));
    assert_eq!(served(&rig).expect("an observation").entity.records.len(), 0);

    // Scenario B: rows, then an executor that never answers before the deadline.
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    fake.answer_text(r#"{"heat":1,"rows":2}"#);
    rig.run_to(0);
    assert_eq!(rig.store.collection_availability(id, "served", at(0)).expect("read").status, Status::Available);
    fake.answer_with(|_| Reply::Never);
    rig.run_to(120);
    let a = rig.store.collection_availability(id, "served", at(130)).expect("read");
    assert_eq!(a.status, Status::Unreachable);
    assert_eq!(a.last_success, Some(at(0)));
    assert_eq!(a.age, Some(Duration::from_secs(130)));
    let o = served(&rig).expect("an observation");
    assert_eq!(o.entity.records.len(), 2, "the 2 rows remain");
    assert_eq!(o.observed_at, at(0));
    let rows = rig.runs(id);
    let second = rows.iter().filter(|r| r.0 == "served").nth(1).expect("the second run");
    assert_eq!((second.2, second.3), (RunOutcome::CoreDeadline, Status::Unreachable));
}

/// What a scenario of the table ends in.
struct Expect {
    outcome: RunOutcome,
    code: Option<&'static str>,
    status: Status,
    display: Option<DisplayState>,
}

fn collected_with_status(request: &Value, status: u16) -> Reply {
    let mut body = collected_body(&[r#"{"heat":1,"calls":1}"#]);
    body["http_status"] = json!(status);
    Reply::Line(frame(request, "collected", body))
}

/// One scenario: an ok run at the origin, then a run at 60 s that goes the way `arrange`
/// says. The second run of `served` must end as expected, and what the first stored stays.
fn scenario(name: &str, arrange: impl FnOnce(&Fake), expect: Expect) {
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    fake.answer_text(r#"{"heat":1,"rows":1}"#);
    rig.run_to(0);
    let before = served(&rig).expect("the first run stored data");
    arrange(&fake);
    rig.run_to(120);
    let runs = rig.store.runs(id).expect("read the runs");
    let row = runs.iter().filter(|r| r.collection == "served").nth(1).unwrap_or_else(|| panic!("{name}: no second run"));
    assert_eq!(row.outcome, expect.outcome, "{name}");
    assert_eq!(row.code.as_deref(), expect.code, "{name}");
    assert_eq!(row.status, expect.status, "{name}");
    let a = rig.store.collection_availability(id, "served", at(120)).expect("read");
    assert_eq!(a.display_state, expect.display, "{name}");
    let after = served(&rig).expect("the data is still there");
    assert_eq!((&after.entity, after.observed_at, after.absent_since), (&before.entity, before.observed_at, before.absent_since), "{name}");
    let sentinel = fake.collect_bodies().iter().any(|b| b["collection"] == "gizmo_probe/asked");
    assert!(!sentinel, "{name}: the script must not have run");
}

#[test]
fn run_outcome_maps_to_availability() {
    let unreachable = Some(DisplayState::Unreachable);
    let warning = Some(DisplayState::Warning);
    let bad = |outcome, code, status, display| Expect { outcome, code, status, display };

    scenario("launcher cannot open", |f| f.fail_open(true), bad(RunOutcome::LaunchFailed, None, Status::Unreachable, unreachable));
    scenario("closed before the answer", |f| f.answer_with(|_| Reply::Close), bad(RunOutcome::SessionClosed, None, Status::Unreachable, unreachable));
    scenario("no answer before the deadline", |f| f.answer_with(|_| Reply::Never), bad(RunOutcome::CoreDeadline, None, Status::Unreachable, unreachable));
    scenario(
        "connect failed",
        |f| f.answer_with(|r| failed(r, "http.connect_failed")),
        bad(RunOutcome::ExecutorError, Some("http.connect_failed"), Status::Unreachable, unreachable),
    );
    scenario(
        "pin mismatch",
        |f| f.answer_with(|r| failed(r, CODE_PIN_MISMATCH)),
        bad(RunOutcome::ExecutorError, Some("http.pin_mismatch"), Status::Refused, Some(DisplayState::Alert)),
    );
    scenario(
        "tls failed",
        |f| f.answer_with(|r| failed(r, "http.tls_failed")),
        bad(RunOutcome::ExecutorError, Some("http.tls_failed"), Status::Refused, warning),
    );
    scenario(
        "refused by policy",
        |f| f.answer_with(|r| refused(r, "policy.action_not_permitted")),
        bad(RunOutcome::ExecutorRefused, Some("policy.action_not_permitted"), Status::Refused, warning),
    );
    scenario(
        "policy unavailable",
        |f| f.answer_with(|r| failed(r, "executor.policy_unavailable")),
        bad(RunOutcome::ExecutorError, Some("executor.policy_unavailable"), Status::Error, warning),
    );
    scenario(
        "http 401",
        |f| f.answer_with(|r| collected_with_status(r, 401)),
        bad(RunOutcome::HttpStatusNotSuccess, None, Status::Refused, warning),
    );
    scenario(
        "http 500",
        |f| f.answer_with(|r| collected_with_status(r, 500)),
        bad(RunOutcome::HttpStatusNotSuccess, None, Status::Error, warning),
    );
    scenario(
        "output invalid",
        |f| f.answer_text(r#"{"invalid":true}"#),
        bad(RunOutcome::ModuleOutcome, Some("output_invalid"), Status::Error, warning),
    );
    scenario(
        "answer truncated",
        |f| {
            f.answer_with(|r| {
                let mut body = collected_body(&[r#"{"heat":1}"#]);
                body["truncated"] = json!(true);
                Reply::Line(frame(r, "collected", body))
            })
        },
        bad(RunOutcome::ModuleOutcome, Some("answer_truncated"), Status::Error, warning),
    );
    scenario(
        "script timeout",
        |f| f.answer_text(r#"{"spin":true}"#),
        bad(RunOutcome::ModuleOutcome, Some("script_timeout"), Status::Error, warning),
    );
    scenario(
        "wrong re",
        |f| {
            f.answer_with(|r| {
                let mut line: Value = serde_json::from_str(&frame(r, "collected", collected_body(&["{}"]))).expect("json");
                line["re"] = json!("c-99");
                Reply::Line(line.to_string())
            })
        },
        bad(RunOutcome::AnswerInvalid, None, Status::Error, warning),
    );
    scenario(
        "wrong version",
        |f| {
            f.answer_with(|r| {
                let mut line: Value = serde_json::from_str(&frame(r, "collected", collected_body(&["{}"]))).expect("json");
                line["v"] = json!("0.2");
                Reply::Line(line.to_string())
            })
        },
        bad(RunOutcome::AnswerInvalid, None, Status::Error, warning),
    );
    scenario("not json", |f| f.answer_with(|_| Reply::Line("this is not json".to_owned())), bad(RunOutcome::AnswerInvalid, None, Status::Error, warning));
    scenario(
        "a code outside the grammar",
        |f| f.answer_with(|r| failed(r, "Bad Code!")),
        bad(RunOutcome::AnswerInvalid, None, Status::Error, warning),
    );
    assert!(!is_valid_code("Bad Code!") && is_valid_code("http.connect_failed"));

    // The `executor_unsuitable` rows that depend on the hello of the second run.
    for (name, hello, code) in [
        ("contract version", with_versions(&["0.2"]), "contract_version"),
        ("policy state", super::fakes::hello_body(&["base", "http"], "missing"), "policy_state"),
    ] {
        scenario(
            name,
            |f| f.set_hello(hello),
            bad(RunOutcome::ExecutorUnsuitable, Some(code), Status::Error, warning),
        );
    }
    unsuitable_capability_and_missing_parameters();
    launcher_command_does_not_exist();
    core_deadline_ends_the_child_process();
}

fn with_versions(versions: &[&str]) -> Value {
    let mut hello = super::fakes::hello_body(&["base"], "ok");
    hello["contract_versions"] = json!(versions);
    hello
}

/// An executor with no `http` capability for an `http` collection (`capability_missing`),
/// and a collection whose parameters the source does not supply (`parameters_missing`):
/// the second opens no session. Both end in `error`, and a base collection still runs.
fn unsuitable_capability_and_missing_parameters() {
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    rig.run_to(0);
    let row = |collection: &str| {
        let run = rig.store.runs(id).expect("runs").into_iter().find(|r| r.collection == collection).expect("a run");
        (run.outcome, run.code, run.status)
    };
    assert_eq!(row("web"), (RunOutcome::ExecutorUnsuitable, Some("capability_missing".to_owned()), Status::Error));
    assert_eq!(row("needs"), (RunOutcome::ParametersMissing, None, Status::Error));
    assert_eq!(row("served").2, Status::Available);
    let a = rig.store.collection_availability(id, "needs", at(0)).expect("read");
    assert_eq!((a.status, a.display_state), (Status::Error, Some(DisplayState::Warning)));
    assert!(fake.collect_bodies().iter().all(|b| b["collection"] != "gizmo_probe/needs" && b["collection"] != "gizmo_probe/web"));
}

fn launcher_command_does_not_exist() {
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    rig.factory.add("t1", Arc::new(CommandLauncher::from_spec(&LauncherSpec::command("/nonexistent/launcher"))));
    rig.run_to(0);
    let row = rig.runs(id).into_iter().find(|r| r.0 == "served").expect("a run");
    assert_eq!((row.2, row.3), (RunOutcome::LaunchFailed, Status::Unreachable));
    assert_eq!(fake.opens(), 0);
}

/// A real child process that says `hello` and then never answers: the core's deadline ends
/// the session and the process.
fn core_deadline_ends_the_child_process() {
    let temp = Temp::new();
    let module: Module = load_module(&temp);
    let pid_file = temp.path().join("child.pid");
    let hello = json!({
        "v": "0.1", "id": "e-0001", "type": "hello", "re": null,
        "body": super::fakes::hello_body(&["base"], "ok")
    })
    .to_string();
    let mut spec = LauncherSpec::command("/bin/sh");
    spec.args = vec![
        "-c".to_owned(),
        "echo $$ > \"$1\"; printf '%s\\n' \"$2\"; exec /bin/sleep 1000".to_owned(),
        "sh".to_owned(),
        pid_file.display().to_string(),
        hello,
    ];
    let source = SourceRecord {
        id: 1,
        module: MODULE.to_owned(),
        target: "t1".to_owned(),
        address: None,
        base_url: None,
        launcher: spec.clone(),
        enabled: true,
        enabled_at: t0(),
        parameters: Default::default(),
        intervals: Default::default(),
    };
    let setup = RunSetup {
        module: Arc::new(module),
        source,
        collection: "served".to_owned(),
        launcher: Arc::new(CommandLauncher::from_spec(&spec)),
        credentials: Arc::new(NoCredentials),
        clock: Arc::new(SystemClock),
        deadlines: Deadlines { answer: Duration::from_millis(400), run: Duration::from_secs(5) },
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let result = execute(&setup);
    assert_eq!((result.outcome, result.status), (RunOutcome::CoreDeadline, Status::Unreachable));
    let pid = fs::read_to_string(&pid_file).expect("the child wrote its pid").trim().to_owned();
    assert!(!pid.is_empty());
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "the child process {pid} is gone");
}

#[test]
fn availability_statuses_are_the_closed_list() {
    let names: Vec<&str> = Status::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(names, ["pending", "available", "stale", "unreachable", "refused", "error", "disabled"]);
    let sources: Vec<&str> = SourceStatus::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(sources, ["disabled", "pending", "available", "stale", "unreachable", "degraded"]);
    for s in Status::ALL {
        assert_eq!(Status::parse(s.as_str()), Some(*s));
    }
    assert_eq!(Status::parse("degraded"), None, "a source status is not a collection status");
    assert_eq!(Status::parse("Available"), None);
}

#[test]
fn run_outcomes_are_the_closed_list() {
    let names: BTreeSet<&str> = RunOutcome::ALL.iter().map(|s| s.as_str()).collect();
    let listed: BTreeSet<&str> = [
        "ok",
        "launch_failed",
        "session_closed",
        "core_deadline",
        "executor_error",
        "executor_refused",
        "executor_unsuitable",
        "http_status_not_success",
        "answer_invalid",
        "parameters_missing",
        "module_outcome",
    ]
    .into_iter()
    .collect();
    assert_eq!(names, listed);
    assert_eq!(RunOutcome::ALL.len(), 11);
    for o in RunOutcome::ALL {
        assert_eq!(RunOutcome::parse(o.as_str()), Some(*o));
    }
    let codes: Vec<&str> = CoreCode::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(
        codes,
        [
            "contract_version",
            "capability_missing",
            "policy_state",
            "data_time_in_future",
            "interval_invalid",
            "parameters_invalid",
            "schema_too_new",
            "listening_not_enabled",
            "no_record_received",
            "storage_failed"
        ]
    );
    // The mapping of every outcome to a status is total and never gives `pending`/`disabled`.
    for o in RunOutcome::ALL {
        let status = status_of(*o, None, None, false);
        assert!(!matches!(status, Status::Pending | Status::Disabled), "{o}");
    }
}

#[test]
fn availability_display_state() {
    let expected = |status: Status| match status {
        Status::Unreachable => Some(DisplayState::Unreachable),
        Status::Stale => Some(DisplayState::Stale),
        Status::Refused | Status::Error => Some(DisplayState::Warning),
        Status::Pending => Some(DisplayState::Unknown),
        Status::Available | Status::Disabled => None,
    };
    for s in Status::ALL {
        assert_eq!(display_state(*s, None), expected(*s), "{s}");
    }
    assert_eq!(display_state(Status::Refused, Some(CODE_PIN_MISMATCH)), Some(DisplayState::Alert));
    assert_eq!(display_state(Status::Refused, Some("http.tls_failed")), Some(DisplayState::Warning));
    assert_eq!(display_state(Status::Unreachable, Some(CODE_PIN_MISMATCH)), Some(DisplayState::Unreachable));
    assert_eq!(source_display_state(SourceStatus::Degraded), Some(DisplayState::Warning));
    assert_eq!(source_display_state(SourceStatus::Unreachable), Some(DisplayState::Unreachable));
    assert_eq!(source_display_state(SourceStatus::Stale), Some(DisplayState::Stale));
    assert_eq!(source_display_state(SourceStatus::Pending), Some(DisplayState::Unknown));
    assert_eq!(source_display_state(SourceStatus::Available), None);
    assert_eq!(source_display_state(SourceStatus::Disabled), None);
}

fn data_time_text(collected: Moment, before: i64) -> String {
    format!(r#"{{"heat":1,"data_time":"{}"}}"#, Moment::from_millis(collected.millis() - before * 1000).to_rfc3339())
}

#[test]
fn stale_source_answers_but_data_old() {
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    let hours = |n: i64| n * 3600;
    let status_of_run = |collection: &str, n: usize| {
        let rows: Vec<_> = rig.store.runs(id).expect("runs").into_iter().filter(|r| r.collection == collection).collect();
        let r = &rows[n];
        (r.outcome, r.code.clone(), r.status)
    };

    // 26 h old, 24 h allowed: stale, and it still answers.
    fake.answer_text(&data_time_text(at(0), hours(26)));
    rig.run_to(0);
    assert_eq!(status_of_run("served", 0), (RunOutcome::Ok, None, Status::Stale));
    assert!(Status::Stale.is_answering());
    let a = rig.store.collection_availability(id, "served", at(0)).expect("read");
    assert_eq!((a.status, a.display_state), (Status::Stale, Some(DisplayState::Stale)));
    assert!(needs_attention(DisplayState::Stale));
    // The collections that declare no `stale_after` are never stale.
    assert_eq!(status_of_run("slow", 0).2, Status::Available);
    assert_eq!(status_of_run("plain", 0).2, Status::Available);

    // 1 h old: available.
    fake.answer_text(&data_time_text(at(60), hours(1)));
    rig.run_to(60);
    assert_eq!(status_of_run("served", 1), (RunOutcome::Ok, None, Status::Available));

    // No data time: never stale.
    fake.answer_text(r#"{"heat":1}"#);
    rig.run_to(120);
    assert_eq!(status_of_run("served", 2).2, Status::Available);

    // A data time later than the collection time is an error.
    fake.answer_text(&data_time_text(at(180), -hours(1)));
    rig.run_to(180);
    assert_eq!(status_of_run("served", 3), (RunOutcome::AnswerInvalid, Some("data_time_in_future".to_owned()), Status::Error));

    // A failed run is never stale.
    fake.fail_open(true);
    rig.run_to(240);
    assert_eq!(status_of_run("served", 4).2, Status::Unreachable);
}

/// A run that ended in the given status, recorded at once.
fn synthetic(status: Status, when: Moment) -> RunResult {
    let outcome = match status {
        Status::Available | Status::Stale => RunOutcome::Ok,
        Status::Unreachable => RunOutcome::LaunchFailed,
        Status::Refused => RunOutcome::ExecutorRefused,
        _ => RunOutcome::AnswerInvalid,
    };
    let mut result = RunResult::failed(outcome, when);
    result.status = status;
    result
}

#[test]
fn source_and_module_availability_are_derived() {
    use Status::{Available, Error, Pending, Refused, Stale, Unreachable};
    // The rules of Q5, as a function.
    for (statuses, enabled, expected) in [
        (vec![], true, SourceStatus::Pending),
        (vec![Pending, Pending], true, SourceStatus::Pending),
        (vec![Available, Available], true, SourceStatus::Available),
        (vec![Available, Pending], true, SourceStatus::Available),
        (vec![Available, Stale], true, SourceStatus::Stale),
        (vec![Stale], true, SourceStatus::Stale),
        (vec![Unreachable, Unreachable], true, SourceStatus::Unreachable),
        (vec![Unreachable, Available], true, SourceStatus::Degraded),
        (vec![Error, Available], true, SourceStatus::Degraded),
        (vec![Refused], true, SourceStatus::Degraded),
        (vec![Unreachable, Stale], true, SourceStatus::Degraded),
        (vec![Available, Available], false, SourceStatus::Disabled),
    ] {
        assert_eq!(derive_source(enabled, &statuses), expected, "{statuses:?} enabled={enabled}");
    }

    // The same, read from the store.
    let rig = Rig::new();
    let fake = rig.fake();
    let record = |id: i64, collection: &str, status: Status, n: u64| {
        let source = rig.store.source(id).expect("read").expect("the source exists");
        rig.store.record_run(&source, collection, &synthetic(status, at(n))).expect("record");
    };
    let ids: Vec<i64> = (0..6).map(|i| rig.source(&format!("t{i}"), &fake)).collect();
    let read = |id: i64| rig.store.source_availability(id, at(100)).expect("read");
    assert_eq!(read(ids[0]).status, SourceStatus::Pending);
    assert_eq!(read(ids[0]).display_state, Some(DisplayState::Unknown));

    record(ids[1], "served", Available, 1);
    record(ids[1], "slow", Available, 1);
    assert_eq!(read(ids[1]).status, SourceStatus::Available);
    assert_eq!(read(ids[1]).display_state, None);

    record(ids[2], "served", Unreachable, 1);
    record(ids[2], "slow", Available, 1);
    assert_eq!(read(ids[2]).status, SourceStatus::Degraded);
    assert_eq!(read(ids[2]).display_state, Some(DisplayState::Warning));

    record(ids[3], "served", Unreachable, 1);
    record(ids[3], "slow", Unreachable, 1);
    assert_eq!(read(ids[3]).status, SourceStatus::Unreachable);
    assert_eq!(read(ids[3]).display_state, Some(DisplayState::Unreachable));

    record(ids[4], "served", Stale, 1);
    assert_eq!(read(ids[4]).status, SourceStatus::Stale);

    record(ids[5], "served", Available, 1);
    rig.scheduler.set_enabled(ids[5], false).expect("disable");
    let disabled = read(ids[5]);
    assert_eq!(disabled.status, SourceStatus::Disabled);
    assert_eq!(disabled.collections[0].status, Status::Disabled);
    assert_eq!(disabled.display_state, None);

    // The module: its listing, its activation and the worst display state of its sources.
    let module = rig.scheduler.module_availability(MODULE).expect("read").expect("the module is listed");
    assert_eq!((module.listing, module.active), (Listing::Loaded, true));
    let states = [None, None, Some(DisplayState::Warning), Some(DisplayState::Unreachable), Some(DisplayState::Stale), None];
    assert_eq!(module.state, worst_of(states.into_iter().flatten()));
    assert_eq!(module.state, Some(DisplayState::Unreachable));
    assert!(rig.scheduler.set_module_active(MODULE, false));
    let module = rig.scheduler.module_availability(MODULE).expect("read").expect("listed");
    assert!(!module.active);
    assert!(rig.scheduler.module_availability("no_such_module").expect("read").is_none());
    let refused_module = rig.scheduler.module_availability(REFUSED_MODULE).expect("read").expect("listed");
    assert_eq!(refused_module.listing, Listing::Refused);
    assert_eq!(refused_module.state, None);
}
