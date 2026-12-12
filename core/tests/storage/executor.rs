//! What the core says to an executor and what it keeps of what it hears (AC21 to AC24).

use super::fakes::{Reply, collected, hello_body, refused};
use super::helpers::*;
use super::server;
use portulan_core::availability::{RunOutcome, Status};
use portulan_core::collect::{CredentialProvider, ExecutorIdentity, LauncherSpec, NewSource, SchedulerConfig, SourceRecord};
use portulan_core::store::StoreError;
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use std::sync::Arc;

fn hello_with_versions(versions: &[&str]) -> Value {
    let mut hello = hello_body(&["base", "http"], "ok");
    hello["contract_versions"] = json!(versions);
    hello
}

/// The `(outcome, code, status)` of the first run of a collection.
fn first_run(rig: &Rig, id: i64, collection: &str) -> (RunOutcome, Option<String>, Status) {
    let run = rig.store.runs(id).expect("runs").into_iter().find(|r| r.collection == collection).expect("a run");
    (run.outcome, run.code, run.status)
}

#[test]
fn executor_hello_is_checked() {
    let unsuitable = |code: &str| (RunOutcome::ExecutorUnsuitable, Some(code.to_owned()), Status::Error);

    for (hello, code) in [
        (hello_with_versions(&["0.2"]), "contract_version"),
        (hello_with_versions(&[]), "contract_version"),
        (hello_body(&["base", "http"], "missing"), "policy_state"),
        (hello_body(&["base", "http"], "invalid"), "policy_state"),
    ] {
        let rig = Rig::new();
        let fake = rig.fake();
        fake.set_hello(hello);
        let id = rig.source("t1", &fake);
        rig.run_to(0);
        assert_eq!(first_run(&rig, id, "served"), unsuitable(code), "{code}");
        assert!(fake.collect_bodies().is_empty(), "{code}: no collect is sent");
    }

    // An http collection on an executor without the capability.
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    rig.run_to(0);
    assert_eq!(first_run(&rig, id, "web"), unsuitable("capability_missing"));
    assert!(fake.collect_bodies().iter().all(|b| b["collection"] != "gizmo_probe/web"), "no collect is sent for it");
    assert_eq!(first_run(&rig, id, "served").2, Status::Available, "a base collection still runs");

    // After a valid hello, the store holds what the executor said of itself.
    let identity = rig.store.executor(id).expect("read").expect("an identity");
    assert_eq!(
        identity,
        ExecutorIdentity {
            name: "fake-executor".to_owned(),
            version: "1.2.3".to_owned(),
            implementation: "in-process".to_owned(),
            policy_state: "ok".to_owned(),
            policy_digest: Some("sha256:0000000000000000000000000000000000000000000000000000000000000000".to_owned()),
        }
    );
}

struct Sentinel(&'static str);

impl CredentialProvider for Sentinel {
    fn credential(&self, _: &SourceRecord) -> Option<Value> {
        Some(json!({ "value": self.0 }))
    }
}

#[test]
fn core_sends_only_name_and_parameters() {
    let rig = Rig::with(Arc::new(Sentinel("credential-for-the-test")), SchedulerConfig::default());
    let fake = rig.fake();
    fake.set_hello(hello_body(&["base", "http"], "ok"));
    rig.source_with("t1", &fake, |n| {
        n.parameters.insert("needs".to_owned(), needs_parameters());
    });
    rig.run_to(0);

    let bodies = fake.collect_bodies();
    assert_eq!(bodies.len(), 5, "one collect for each collection that runs");
    let of = |collection: &str| {
        bodies.iter().find(|b| b["collection"] == format!("{MODULE}/{collection}")).unwrap_or_else(|| panic!("no collect for {collection}"))
    };
    let keys = |body: &Value| -> Vec<String> { body.as_object().expect("an object").keys().cloned().collect() };

    // A base collection: its name and its parameters, nothing else.
    for name in ["served", "slow", "plain"] {
        assert_eq!(keys(of(name)), ["collection", "params"], "{name}");
        assert_eq!(of(name)["params"], json!({}));
    }
    let needs = of("needs");
    assert_eq!(keys(needs), ["collection", "params"]);
    assert_eq!(needs["params"]["node"], json!("n1"));
    assert!(needs["params"]["count"].is_i64(), "an integer is a JSON integer: {}", needs["params"]["count"]);
    assert_eq!(needs["params"]["count"], json!(3));
    // An http collection: the same keys, the credential and, as the http executor requires
    // (EH-2), the name of the target.
    let web = of("web");
    assert_eq!(keys(web), ["collection", "credential", "params", "target"]);
    assert_eq!(web["credential"], json!({ "value": "credential-for-the-test" }));
    assert_eq!(web["target"], json!("t1"));

    // Nothing of the manifest's content goes out.
    let everything = fake.sessions().concat().join("\n");
    for text in ["/etc/example", "/api/example", "read_file", "script", "function", "exports"] {
        assert!(!everything.contains(text), "{text} went to the executor");
    }
}

#[test]
fn source_target_name_follows_the_http_executor_charset() {
    let (store, _) = server::fresh();
    let create = |target: &str| store.create_source(&NewSource::new("gizmo_a", target, LauncherSpec::command("/nonexistent/launcher")), t0());
    let (long, too_long) = ("x".repeat(64), "x".repeat(65));
    for good in ["t1", "Nas-1.example_org", "a", long.as_str()] {
        assert!(create(good).is_ok(), "{good}");
    }
    for bad in ["", "has space", "host:8006", "a/b", "caf\u{e9}", too_long.as_str()] {
        let error = create(bad).expect_err(bad);
        assert!(matches!(error, StoreError::TargetInvalid), "{bad:?}: {error}");
        assert!(error.to_string().starts_with("target_invalid"), "{error}");
    }
    assert_eq!(store.sources().expect("list").len(), 4, "a refused source is not stored");
}

#[test]
fn script_requests_reuse_the_run_session() {
    let rig = Rig::new();
    let fake = rig.fake();
    let id = rig.source("t1", &fake);
    fake.answer_with(|request| {
        let text = if request["body"]["collection"] == "gizmo_probe/served" { r#"{"heat":1,"calls":2}"# } else { r#"{"heat":1}"# };
        collected(request, text)
    });
    rig.run_to(0);

    let requests = fake.requests();
    let sessions: Vec<_> = requests.iter().filter(|s| s.iter().any(|r| r["body"]["collection"] == "gizmo_probe/asked")).collect();
    assert_eq!(sessions.len(), 1, "exactly one session carries the script's requests");
    let names: Vec<&str> = sessions[0].iter().map(|r| r["body"]["collection"].as_str().expect("a name")).collect();
    assert_eq!(names, ["gizmo_probe/served", "gizmo_probe/asked", "gizmo_probe/asked"]);
    assert!(sessions[0].iter().all(|r| r["type"] == "collect"));
    let nodes: Vec<&str> = sessions[0][1..].iter().map(|r| r["body"]["params"]["node"].as_str().expect("a node")).collect();
    assert_eq!(nodes, ["n0", "n1"]);
    assert_eq!(first_run(&rig, id, "served"), (RunOutcome::Ok, None, Status::Available));
}

const SENTINEL: &str = "sentinel-credential-7f3a91c2";

#[test]
fn credential_never_persisted() {
    let rig = Rig::with(Arc::new(Sentinel(SENTINEL)), SchedulerConfig::default());
    let fake = rig.fake();
    fake.set_hello(hello_body(&["base", "http"], "ok"));
    let id = rig.source("t1", &fake);

    // A successful run, a refused run and a run that ends at the core deadline.
    fake.answer_text(r#"{"heat":1}"#);
    rig.run_to(0);
    fake.answer_with(|request| refused(request, "policy.action_not_permitted"));
    rig.run_to(60);
    fake.answer_with(|_| Reply::Never);
    rig.run_to(180);

    let web: Vec<RunOutcome> = rig.store.runs(id).expect("runs").into_iter().filter(|r| r.collection == "web").map(|r| r.outcome).collect();
    assert_eq!(web, [RunOutcome::Ok, RunOutcome::ExecutorRefused, RunOutcome::CoreDeadline]);
    let received: Vec<Value> = fake.collect_bodies().into_iter().filter(|b| b["collection"] == "gizmo_probe/web").collect();
    assert!(received.len() >= 3);
    assert!(received.iter().all(|b| b["credential"]["value"] == SENTINEL), "the executor receives it");

    let mut client = Client::connect(&server::connection(), NoTls).expect("connect");
    let tables: Vec<String> = client
        .query("SELECT table_name FROM information_schema.tables WHERE table_schema = $1 AND table_type = 'BASE TABLE'", &[&rig.schema])
        .expect("list the tables")
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert!(tables.len() > 5);
    let mut rows = 0;
    for table in &tables {
        let schema = &rig.schema;
        rows += client.query_one(&format!("SELECT count(*) FROM \"{schema}\".\"{table}\""), &[]).expect("count").get::<_, i64>(0);
        let found: i64 = client
            .query_one(&format!("SELECT count(*) FROM \"{schema}\".\"{table}\" r WHERE CAST(r AS TEXT) LIKE $1"), &[&format!("%{SENTINEL}%")])
            .expect("search the rows")
            .get(0);
        assert_eq!(found, 0, "the credential is in a row of {table}");
    }
    assert!(rows > 10, "the scan looked at real rows");
    assert!(!rig.log().contains(SENTINEL), "the log never holds it");
    assert!(!rig.log().is_empty());
}
