//! The core against the real executors, run as local child processes (AC25, AC26).

use super::helpers::*;
use portulan_core::availability::{RunOutcome, Status};
use portulan_core::collect::{CommandLauncher, LauncherSpec};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The address of this host: a port that nothing listens on is looked for here.
fn loopback() -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::LOCALHOST
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn command(program: &str, args: &[String]) -> LauncherSpec {
    let mut spec = LauncherSpec::command(program);
    spec.args = args.to_vec();
    spec
}

#[test]
fn end_to_end_shell_executor() {
    let rig = Rig::new();
    let work = Temp::new();
    let value = work.path().join("value.json");
    let policy = work.path().join("policy.json");
    fs::write(&value, "{\"heat\":21.5}\n").expect("write the value");
    let document = json!({
        "policy_version": "0.1",
        "generated_at": "2026-12-12T08:00:00Z",
        "posture": "observation_only",
        "limits": { "max_output_bytes": 65536, "timeout_s": 5 },
        "capabilities": [{
            "name": format!("{MODULE}/served"),
            "kind": "collect",
            "steps": [{ "read_file": value.display().to_string() }, { "extract": { "kind": "line", "n": 1 } }]
        }]
    });
    fs::write(&policy, document.to_string()).expect("write the policy");

    let script = repo().join("executors/shell/executor.sh").display().to_string();
    let spec = command("/bin/sh", &[script, "--policy".to_owned(), policy.display().to_string()]);
    let id = rig.source("t1", &rig.fake());
    rig.factory.add("t1", Arc::new(CommandLauncher::from_spec(&spec)));

    let served = |at_seconds: u64| {
        let rows = rig.runs(id);
        rows.into_iter().filter(|r| r.0 == "served").find(|r| r.1 == i64::try_from(at_seconds).expect("small")).expect("a run")
    };

    // Two runs, the value changed between them: a series of two points.
    rig.run_to(0);
    assert_eq!((served(0).2, served(0).3), (RunOutcome::Ok, Status::Available));
    fs::write(&value, "{\"heat\":22.5}\n").expect("change the value");
    rig.run_to(60);
    assert_eq!((served(60).2, served(60).3), (RunOutcome::Ok, Status::Available));
    let entity = rig
        .store
        .entities()
        .expect("list")
        .into_iter()
        .map(|i| view(&rig.store, i))
        .find(|v| v.observations.iter().any(|o| o.collection == "served"))
        .expect("the entity of the served collection");
    let points = rig.store.series(entity.id, "gizmo.heat", None, at(0), at(60)).expect("series");
    let seen: Vec<(i64, f64)> = points.iter().map(|p| ((p.at.millis() - t0().millis()) / 1000, p.value)).collect();
    assert_eq!(seen, [(0, 21.5), (60, 22.5)]);
    let identity = rig.store.executor(id).expect("read").expect("the executor said hello");
    assert_eq!((identity.name.as_str(), identity.implementation.as_str()), ("portulan-executor-sh", "posix-sh"));

    // Without the policy file the executor says so in its hello: nothing is collected.
    fs::remove_file(&policy).expect("remove the policy");
    rig.run_to(120);
    let run = served(120);
    assert!(
        (run.2 == RunOutcome::ExecutorUnsuitable || run.2 == RunOutcome::ExecutorError) && run.3 == Status::Error,
        "{run:?}"
    );
    let latest = rig.store.runs(id).expect("runs").into_iter().rfind(|r| r.collection == "served").expect("a run");
    assert!(matches!(latest.code.as_deref(), Some("policy_state" | "executor.policy_unavailable")), "{:?}", latest.code);
    assert_eq!(rig.store.series(entity.id, "gizmo.heat", None, at(0), at(200)).expect("series").len(), 2);

    // A launcher command that does not exist: unreachable, and the points remain.
    let missing = command("/nonexistent/executor.sh", &[]);
    rig.factory.add("t1", Arc::new(CommandLauncher::from_spec(&missing)));
    rig.run_to(180);
    let run = served(180);
    assert_eq!((run.2, run.3), (RunOutcome::LaunchFailed, Status::Unreachable));
    assert_eq!(rig.store.series(entity.id, "gizmo.heat", None, at(0), at(200)).expect("series").len(), 2);
}

/// The http executor's program: Cargo builds it for the workspace next to the test programs.
fn http_executor() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of this program");
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join("portulan-executor-http"))
        .find(|program| program.is_file())
        .unwrap_or_else(|| panic!("portulan-executor-http is not near {}: build the workspace first", exe.display()))
}

#[test]
fn end_to_end_http_executor_unreachable() {
    let rig = Rig::new();
    let work = Temp::new();
    // A port that nothing listens on.
    let port = {
        let listener = std::net::TcpListener::bind((loopback(), 0)).expect("bind");
        listener.local_addr().expect("address").port()
    };
    let policy = work.path().join("policy.json");
    let document = json!({
        "policy_version": "0.1",
        "targets": [{
            "name": "t1",
            "base_url": format!("https://{}:{port}/base", loopback()),
            "tls": { "trust": "pin", "pin": format!("sha256:{}", "ab".repeat(32)) }
        }],
        "capabilities": [{
            "name": format!("{MODULE}/web"),
            "kind": "collect",
            "targets": ["t1"],
            "params": [],
            "steps": [{ "http_request": { "method": "GET", "path": "/api/example" } }]
        }]
    });
    fs::write(&policy, document.to_string()).expect("write the policy");
    let spec = command(&http_executor().display().to_string(), &["--policy".to_owned(), policy.display().to_string()]);
    let id = rig.source("t1", &rig.fake());
    rig.factory.add("t1", Arc::new(CommandLauncher::from_spec(&spec)));

    // Data stored earlier for the source x collection.
    let earlier = t0().minus(Duration::from_secs(3600));
    let record = rig.store.source(id).expect("read").expect("the source");
    let doc = Doc::new(MODULE, "web");
    let entity = doc.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-1")], "module_in_read");
    put(&rig.store, &record, "web", earlier, doc.output(&earlier.to_rfc3339(), vec![entity], vec![]));
    let stored = view(&rig.store, rig.store.entities().expect("list")[0]);

    rig.run_to(0);
    let run = rig.store.runs(id).expect("runs").into_iter().rfind(|r| r.collection == "web").expect("a run of web");
    assert_eq!(run.outcome, RunOutcome::ExecutorError);
    assert_eq!(run.code.as_deref(), Some("http.connect_failed"));
    assert_eq!(run.status, Status::Unreachable);

    let after = view(&rig.store, stored.id);
    assert_eq!(after.observations.len(), 1);
    assert_eq!(after.observations[0].entity, stored.observations[0].entity);
    assert_eq!(after.observations[0].observed_at, earlier);
}
