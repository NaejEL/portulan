//! The touches report, activation, the opt-in beyond the default method, revisions and the
//! shape of the API (AC7, AC10 to AC12, AC21, AC24).

use super::common::*;
use portulan_core::auth::{Argon2idHasher, MemoryStore as AccountStore};
use portulan_core::clock::{Moment, VirtualClock};
use portulan_core::enrolment::api::routes::routes;
use portulan_core::enrolment::{Code, Config, ModuleCatalog, shell_policy};
use portulan_core::http::{Api, Config as LoginConfig, Request};
use portulan_core::module::Status;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

fn names(policy: &Value) -> BTreeSet<String> {
    policy["policy"]["capabilities"]
        .as_array()
        .expect("capabilities")
        .iter()
        .filter_map(|c| c["name"].as_str().map(str::to_owned))
        .collect()
}

fn method_of(policy: &Value, name: &str) -> String {
    let capability = policy["policy"]["capabilities"]
        .as_array()
        .expect("capabilities")
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("no capability {name}"));
    capability["steps"][0]["http_request"]["method"].as_str().expect("a method").to_owned()
}

fn manifest_json(name: &str) -> Value {
    let text = fs::read_to_string(demo_modules_dir().join(name).join("manifest.json")).expect("a manifest");
    serde_json::from_str(&text).expect("JSON")
}

// ---------------------------------------------------------------- AC7

#[test]
fn methods_beyond_get_need_opt_in() {
    let rig = Rig::new();
    let report = rig.touches("demo_api");
    assert_eq!(report["opt_in_methods"], json!(["HEAD", "POST"]));
    assert_eq!(report["opted_in_methods"], json!([]));
    assert_eq!(rig.get("/api/v1/modules/demo_api/methods").1["opt_in_methods"], json!(["HEAD", "POST"]));

    let appliance = rig.appliance("192.0.2.20");
    rig.activate_ok(&appliance, "demo_api");
    rig.pin_appliance(&appliance, "ab");
    let before = rig.http_policy();
    assert!(!names(&before).contains("demo_api/restart") && !names(&before).contains("demo_api/ping"));
    let revision = before["proposed_revision"].as_u64().expect("a revision");

    let (status, view) = rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["POST"] }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["opted_in_methods"], json!(["POST"]));
    let after = rig.http_policy();
    assert_eq!(after["proposed_revision"].as_u64(), Some(revision + 1));
    assert_eq!(method_of(&after, "demo_api/restart"), "POST");
    assert!(!names(&after).contains("demo_api/ping"), "no HEAD capability");
    assert_eq!(rig.touches("demo_api")["opted_in_methods"], json!(["POST"]));

    expect(&rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["DELETE"] })), 400, "method_not_declared");
    expect(&rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["GET"] })), 400, "method_needs_no_opt_in");
    expect(&rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["post"] })), 400, "invalid_request");
    expect(&rig.put("/api/v1/modules/nothing/methods", &json!({ "methods": [] })), 404, "module_not_loaded");
    // A refused request changes nothing.
    assert_eq!(rig.http_policy()["proposed_revision"], after["proposed_revision"]);

    let (status, _) = rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": [] }));
    assert_eq!(status, 200);
    let cleared = rig.http_policy();
    assert_eq!(cleared["proposed_revision"].as_u64(), Some(revision + 2));
    assert!(!names(&cleared).contains("demo_api/restart"));

    // Both methods.
    rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["HEAD", "POST"] }));
    let both = rig.http_policy();
    assert_eq!(method_of(&both, "demo_api/ping"), "HEAD");
    assert_eq!(method_of(&both, "demo_api/restart"), "POST");
    let added = both["diff"]["methods"]["added"].as_array().expect("methods");
    assert!(added.contains(&json!("HEAD")) && added.contains(&json!("POST")));

    // The method word is written in the core only where the default method is set aside.
    let mut files = Vec::new();
    source_files(&crate_dir().join("src"), &mut files);
    for file in files {
        let text = fs::read_to_string(&file).unwrap_or_default();
        if !text.contains("\"GET\"") {
            continue;
        }
        let shown = file.to_string_lossy().into_owned();
        // The opt-in rule of the loader and the login layer's own routing. The route table
        // of this API spells no method word whole (see its header).
        let allowed = ["module/manifest.rs", "src/http/api.rs"].iter().any(|f| shown.ends_with(f));
        assert!(allowed, "the method word is in {shown}");
    }
}

// ---------------------------------------------------------------- AC10

#[test]
fn touches_report_lists_everything() {
    let rig = Rig::new();
    for name in ["demo_host", "demo_privileged", "demo_api", "demo_basic_api"] {
        let manifest = manifest_json(name);
        let report = rig.touches(name);
        assert_eq!(report["module"], name);
        let touches = &manifest["touches"];
        let listed: Vec<&str> = report["collections"].as_array().expect("collections").iter().filter_map(|c| c["name"].as_str()).collect();
        let declared: Vec<&str> = manifest["collections"].as_array().expect("collections").iter().filter_map(|c| c["name"].as_str()).collect();
        assert_eq!(listed, declared, "{name}");
        for collection in report["collections"].as_array().expect("collections") {
            assert!(!collection["request"].is_null(), "{name}: {collection}");
        }
        assert_eq!(report["files_read"], touches.get("files_read").cloned().unwrap_or(json!([])), "{name}");
        assert_eq!(report["commands_run"], touches.get("commands_run").cloned().unwrap_or(json!([])), "{name}");
        let wanted: Vec<(&Value, &Value)> =
            touches["http"].as_array().into_iter().flatten().map(|h| (&h["method"], &h["path"])).collect();
        let got: Vec<(&Value, &Value)> =
            report["http"].as_array().expect("http").iter().map(|h| (&h["method"], &h["path"])).collect();
        assert_eq!(got, wanted, "{name}");
        let internet: Vec<(&Value, &Value)> =
            touches["internet"].as_array().into_iter().flatten().map(|d| (&d["name"], &d["base_url"])).collect();
        let got: Vec<(&Value, &Value)> =
            report["internet"].as_array().expect("internet").iter().map(|d| (&d["name"], &d["base_url"])).collect();
        assert_eq!(got, internet, "{name}");
        let credentials = touches["credentials"].as_array().cloned().unwrap_or_default();
        let reported = report["credentials"].as_array().expect("credentials");
        assert_eq!(reported.len(), credentials.len(), "{name}");
        for (shown, declared) in reported.iter().zip(&credentials) {
            assert_eq!(shown["kind"], declared["kind"]);
            assert_eq!(shown["read_only"], declared["read_only"]);
            assert_eq!(shown["weaker_than_ssh_key"], true);
        }
        let installs = touches["installs"].as_array().cloned().unwrap_or_default();
        let shown = report["installs"].as_array().expect("installs");
        assert_eq!(shown.len(), installs.len(), "{name}");
        for (shown, declared) in shown.iter().zip(&installs) {
            assert_eq!(shown["path"], declared["path"]);
            assert_eq!(shown["content"], declared["content"], "byte for byte");
        }
    }
    let privileged = rig.touches("demo_privileged");
    assert_eq!(privileged["installs"][0]["runs_as_root"], true);
    assert_eq!(privileged["installs"][1]["runs_as_root"], false);

    // The request of a collection is shown with its words.
    let host = rig.touches("demo_host").to_string();
    assert!(host.contains("/proc/sys/kernel/hostname") && host.contains("thermal_zone*") && host.contains("-P"));
    let api = rig.touches("demo_api").to_string();
    assert!(api.contains("/api/nodes/{node}/status?detail=1") && api.contains("feed.example") && api.contains("X-Demo-Key"));

    // A credential that may write is listed as such.
    add_module(
        &rig,
        "zqx_writer",
        &json!({
            "manifest_version": 1, "name": "zqx_writer", "version": "1",
            "description": "A fictional HTTP module built by a test.",
            "coverage": { "equipment": "module_in_read" },
            "touches": {
                "http": [ { "method": "GET", "path": "/zqx/status" } ],
                "credentials": [ { "kind": "token", "read_only": false, "header": { "name": "X-Zqx", "form": "value" } } ]
            },
            "collections": [
                { "name": "status", "capability": "http", "request": { "http": { "method": "GET", "path": "/zqx/status" } }, "extract": "whole", "decode": "text", "request_only": true }
            ]
        }),
    );
    assert_eq!(rig.touches("zqx_writer")["credentials"][0]["read_only"], false);

    // An unknown module and a refused one.
    expect(&rig.get("/api/v1/modules/no_such_module/touches"), 404, "module_not_loaded");
    write(&rig.modules.path().join("zqx_refused").join("manifest.json"), "{ \"not\": \"a manifest\" }");
    rig.reload();
    let answer = rig.get("/api/v1/modules/zqx_refused/touches");
    expect(&answer, 409, "module_refused");
    let loader_code = rig
        .catalog
        .entries()
        .into_iter()
        .find(|e| e.directory == "zqx_refused")
        .and_then(|e| match e.status {
            Status::Refused(refusal) => Some(refusal.code.as_str().to_owned()),
            Status::Loaded(_) => None,
        })
        .expect("the loader refuses the module");
    assert_eq!(answer.1["refusal"], loader_code.as_str());

    // The listing tells loaded from refused, with the kind.
    let (status, listing) = rig.get("/api/v1/modules");
    assert_eq!(status, 200);
    let entry = |name: &str| listing["modules"].as_array().expect("modules").iter().find(|m| m["module"] == name).cloned().expect("listed");
    assert_eq!((entry("demo_host")["kind"].clone(), entry("demo_host")["status"].clone()), (json!("base"), json!("loaded")));
    assert_eq!(entry("demo_api")["kind"], "http");
    assert_eq!(entry("zqx_refused")["status"], "refused");
}

// ---------------------------------------------------------------- AC11

fn mixed_module() -> Value {
    json!({
        "manifest_version": 1, "name": "zqx_mixed", "version": "1",
        "description": "A fictional module built by a test.",
        "coverage": { "equipment": "module_in_read" },
        "touches": { "files_read": ["/etc/example-file"], "http": [ { "method": "GET", "path": "/zqx/status" } ] },
        "collections": [
            { "name": "one", "capability": "base", "request": { "read_file": "/etc/example-file" }, "extract": "whole", "decode": "text", "request_only": true },
            { "name": "two", "capability": "http", "request": { "http": { "method": "GET", "path": "/zqx/status" } }, "extract": "whole", "decode": "text", "request_only": true }
        ]
    })
}

#[test]
fn activation_requires_acknowledged_touches() {
    let rig = Rig::new();
    let target = rig.executor();
    let url = format!("/api/v1/targets/{target}/modules");
    let before = rig.get(&format!("/api/v1/targets/{target}")).1;

    expect(&rig.post(&url, &json!({ "module": "demo_host" })), 400, "touches_required");
    let mut changed = rig.touches("demo_host");
    let content = changed["installs"][0]["content"].as_str().expect("content").to_owned();
    changed["installs"][0]["content"] = json!(format!("{content}x"));
    expect(&rig.post(&url, &json!({ "module": "demo_host", "touches": changed })), 409, "touches_changed");
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["modules"], json!([]));

    let (status, view) = rig.activate(&target, "demo_host");
    assert_eq!(status, 201, "{view}");
    assert_eq!(view["proposed_revision"].as_u64(), before["proposed_revision"].as_u64().map(|r| r + 1));
    assert_eq!(view["applied_revision"], before["applied_revision"]);
    assert_eq!(view["modules"][0]["module"], "demo_host");
    assert_eq!(view["modules"][0]["review_required"], false);

    expect(&rig.activate(&target, "demo_host"), 409, "module_already_active");
    expect(&rig.post(&url, &json!({ "module": "no_such_module", "touches": {} })), 404, "module_not_loaded");
    expect(&rig.post("/api/v1/targets/t99/modules", &json!({ "module": "demo_host", "touches": {} })), 404, "not_found");

    // The kind of the module and the kind of the target.
    let appliance = rig.appliance("192.0.2.20");
    expect(&rig.activate(&target, "demo_api"), 409, "module_kind_mismatch");
    expect(&rig.activate(&appliance, "demo_host"), 409, "module_kind_mismatch");
    add_module(&rig, "zqx_mixed", &mixed_module());
    expect(&rig.activate(&target, "zqx_mixed"), 409, "module_kind_mismatch");
    expect(&rig.activate(&appliance, "zqx_mixed"), 409, "module_kind_mismatch");

    // Deactivation.
    expect(&rig.send("DELETE", &format!("{url}/demo_privileged"), None), 409, "module_not_active");
    let (status, view) = rig.send("DELETE", &format!("{url}/demo_host"), None);
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["modules"], json!([]));
}

// ---------------------------------------------------------------- AC12

#[test]
fn changed_touches_require_review() {
    let rig = Rig::new();
    let target = rig.executor();
    rig.activate_ok(&target, "demo_host");
    let before = rig.policy(&target);
    assert!(!names(&before).contains("demo_host/kernel"));

    edit_manifest(&rig, "demo_host", |m| {
        m["touches"]["commands_run"].as_array_mut().expect("commands").push(json!(["uname", "-r"]));
        m["collections"].as_array_mut().expect("collections").push(json!({
            "name": "kernel", "capability": "base", "request": { "run": ["uname", "-r"] },
            "extract": "whole", "decode": "text", "request_only": true
        }));
        m["touches"]["installs"][0]["content"] = json!("# Fictional demo module.\nowner {account}\nextra {account}\n");
    });
    let view = rig.get(&format!("/api/v1/targets/{target}")).1;
    assert_eq!(view["modules"][0]["review_required"], true);
    let kept = rig.policy(&target);
    assert_eq!(kept["policy"], before["policy"], "the acknowledged capabilities stay");
    assert_eq!(kept["proposed_revision"], before["proposed_revision"]);
    assert!(!kept["command"].as_str().expect("a command").contains("extra portulan"), "the acknowledged installs stay");

    // Without the new report, the module is not acknowledged again.
    expect(&rig.post(&format!("/api/v1/targets/{target}/modules"), &json!({ "module": "demo_host" })), 400, "touches_required");
    let (status, view) = rig.activate(&target, "demo_host");
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["modules"][0]["review_required"], false);
    let now = rig.policy(&target);
    assert!(names(&now).contains("demo_host/kernel"));
    assert!(now["command"].as_str().expect("a command").contains("extra portulan"));
}

// ---------------------------------------------------------------- AC21

#[test]
fn revision_diff_and_confirmation() {
    let rig = Rig::new();
    let target = rig.executor();
    rig.activate_ok(&target, "demo_host");
    let proposal = rig.policy(&target);
    assert_eq!(proposal["pending"], true);
    assert_eq!(proposal["command_kind"], "enrolment");
    let added: BTreeSet<String> =
        proposal["diff"]["capabilities"]["added"].as_array().expect("added").iter().filter_map(|n| n.as_str().map(str::to_owned)).collect();
    assert_eq!(
        added,
        ["demo_host/echo_text", "demo_host/filesystems", "demo_host/hostname", "demo_host/release", "demo_host/thermal"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    );
    assert_eq!(proposal["diff"]["installs"]["added"][0]["path"], "/etc/demo-tool/portulan-demo_host.conf");
    let revision = proposal["proposed_revision"].clone();

    // Another revision cannot be confirmed.
    let url = format!("/api/v1/targets/{target}/policy/confirm");
    expect(&rig.post(&url, &json!({ "revision": proposal["proposed_revision"].as_u64().expect("revision") + 5 })), 409, "revision_mismatch");
    expect(&rig.post(&url, &json!({ "revision": 0 })), 409, "revision_mismatch");
    assert_eq!(rig.policy(&target)["applied_revision"], proposal["applied_revision"]);

    let (status, view) = rig.confirm(&target);
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["applied_revision"], revision);
    let applied = rig.policy(&target);
    assert_eq!(applied["pending"], false);
    assert!(applied["command"].is_null() && applied["command_kind"].is_null());
    assert_eq!(applied["applied_revision"], applied["proposed_revision"]);
    expect(&rig.post(&url, &json!({ "revision": 1 })), 409, "revision_mismatch");

    // A change to one collection.
    let path = rig.modules.path().join("demo_host").join("manifest.json");
    let text = fs::read_to_string(&path).expect("a manifest").replace("/proc/sys/kernel/hostname", "/etc/hostname");
    write(&path, &text);
    rig.reload();
    rig.activate_ok(&target, "demo_host");
    let changed = rig.policy(&target);
    assert_eq!(changed["pending"], true);
    assert_eq!(changed["command_kind"], "update");
    assert_eq!(changed["diff"]["capabilities"]["changed"], json!(["demo_host/hostname"]));
    assert_eq!(changed["diff"]["capabilities"]["added"], json!([]));
    assert_eq!(changed["diff"]["capabilities"]["removed"], json!([]));
    assert_eq!(changed["diff"]["installs"]["added"], json!([]));
    assert_eq!(changed["diff"]["installs"]["changed"], json!([]));
    // An update carries the policy only: not the executor, not the key.
    let command = changed["command"].as_str().expect("a command");
    assert!(command.contains("/etc/portulan/policy.json") && !command.contains("authorized_keys"));
}

// ---------------------------------------------------------------- AC24

const ROUTES: [(&str, &str); 21] = [
    ("GET", "/api/v1/modules"),
    ("GET", "/api/v1/modules/{module}/touches"),
    ("GET", "/api/v1/modules/{module}/methods"),
    ("PUT", "/api/v1/modules/{module}/methods"),
    ("POST", "/api/v1/targets"),
    ("GET", "/api/v1/targets"),
    ("GET", "/api/v1/targets/{target}"),
    ("POST", "/api/v1/targets/{target}/modules"),
    ("DELETE", "/api/v1/targets/{target}/modules/{module}"),
    ("PUT", "/api/v1/targets/{target}/grant-values"),
    ("PUT", "/api/v1/targets/{target}/parameters"),
    ("POST", "/api/v1/targets/{target}/host-keys"),
    ("PUT", "/api/v1/targets/{target}/credential"),
    ("PUT", "/api/v1/targets/{target}/tls-pin"),
    ("GET", "/api/v1/targets/{target}/policy"),
    ("POST", "/api/v1/targets/{target}/policy/confirm"),
    ("GET", "/api/v1/http-executor/policy"),
    ("POST", "/api/v1/http-executor/policy/confirm"),
    ("GET", "/api/v1/targets/{target}/modules/{module}/listening"),
    ("PUT", "/api/v1/targets/{target}/modules/{module}/listening"),
    ("GET", "/api/v1/stream-receiver/policy"),
];

const CODES: [&str; 30] = [
    "invalid_request",
    "not_found",
    "module_not_loaded",
    "module_refused",
    "module_kind_mismatch",
    "module_already_active",
    "module_not_active",
    "touches_required",
    "touches_changed",
    "method_not_declared",
    "method_needs_no_opt_in",
    "install_invalid",
    "install_not_allowed",
    "sudo_rule_not_exact",
    "parameter_invalid",
    "capability_name_invalid",
    "fingerprint_invalid",
    "pin_already_set",
    "credential_invalid",
    "credential_not_applicable",
    "no_command_for_appliance",
    "revision_mismatch",
    "listen_not_declared",
    "bind_invalid",
    "port_invalid",
    "sender_invalid",
    "listener_conflict",
    "sender_conflict",
    "setting_incomplete",
    "internal_error",
];

/// A server fault answers 500 `internal_error` and the body names no internal detail: the
/// shipped executor script cannot be read.
fn internal_error_is_produced() {
    let rig = Rig::with(|cfg| cfg.executor_script = PathBuf::from("/nonexistent/portulan/executor.sh"));
    let target = rig.executor();
    let answer = rig.get(&format!("/api/v1/targets/{target}/policy"));
    expect(&answer, 500, "internal_error");
    let text = answer.1.to_string();
    for forbidden in ["nonexistent", "executor.sh", "/"] {
        assert!(!text.contains(forbidden), "{text}");
    }
}

/// Runs the tests of this suite that answer with an error, so that the codes they really
/// produce are recorded (`send_raw` records every error answer).
fn run_error_scenarios() {
    methods_beyond_get_need_opt_in();
    touches_report_lists_everything();
    activation_requires_acknowledged_touches();
    changed_touches_require_review();
    revision_diff_and_confirmation();
    internal_error_is_produced();
    super::commands::hostile_manifest_cannot_inject_shell();
    super::commands::sudo_rules_must_be_exact();
    super::targets::grant_values_expand_install_lines();
    super::targets::reserved_placeholders_expand_from_the_target();
    super::targets::host_key_pinning();
    super::targets::http_appliance_enrolment();
    super::targets::target_parameters_validated();
    super::listening::listening_settings_validation();
}

#[test]
fn internal_error_hides_detail() {
    internal_error_is_produced();
}

#[test]
fn api_routes_and_codes_are_closed() {
    assert_eq!(routes(), ROUTES.to_vec());
    let codes: Vec<&str> = Code::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(codes.iter().collect::<BTreeSet<_>>(), CODES.iter().collect::<BTreeSet<_>>());
    assert_eq!(codes.len(), CODES.len());

    // A capability name the executor refuses cannot come from a loaded module (a module and
    // a collection name are at most 48 characters, so `module/collection` is at most 97),
    // so no request reaches `capability_name_invalid`: the generator is called with a
    // manifest whose name was changed, and the error it returns is the one the API would
    // send (the same `ApiError` body).
    let mut odd = demo_manifest("demo_host");
    odd.name = "not a name".to_owned();
    let error = shell_policy(&Config::default(), &[&odd]).expect_err("the name is refused");
    assert_eq!(error.code.as_str(), "capability_name_invalid");
    assert_eq!(error.status, 409);
    assert_eq!(error.body()["code"], "capability_name_invalid");
    record_produced(error.code.as_str(), error.status);

    // Every other code is answered by the API in an exercised path, with the status of the
    // closed list.
    run_error_scenarios();
    let produced = produced_codes();
    for code in Code::ALL {
        let status = produced.get(code.as_str()).unwrap_or_else(|| panic!("no test produces the code {code}"));
        assert_eq!(*status, code.status(), "{code}");
    }

    // The activation of every demo module adds no route.
    let rig = Rig::new();
    let target = rig.executor();
    let appliance = rig.appliance("192.0.2.20");
    for module in ["demo_host", "demo_privileged"] {
        rig.activate_ok(&target, module);
    }
    rig.activate_ok(&appliance, "demo_api");
    assert_eq!(routes(), ROUTES.to_vec());
    expect(&rig.get("/api/v1/demo_host/status"), 404, "not_found");
    expect(&rig.get("/api/v1/targets/t1/policy/extra"), 404, "not_found");
    expect(&rig.send("PATCH", "/api/v1/targets", None), 404, "not_found");
    expect(&rig.get("/elsewhere"), 404, "not_found");
    expect(&rig.get("/api/v1/targets/t99"), 404, "not_found");

    // A body that is not strict JSON.
    let duplicate = br#"{"kind":"executor","kind":"appliance","label":"x","address":"192.0.2.9"}"#;
    expect(&rig.send_raw("POST", "/api/v1/targets", duplicate), 400, "invalid_request");
    let trailing = br#"{"kind":"executor","label":"x","address":"192.0.2.9"} x"#;
    expect(&rig.send_raw("POST", "/api/v1/targets", trailing), 400, "invalid_request");
    expect(&rig.send_raw("POST", "/api/v1/targets", b"\xff\xfe"), 400, "invalid_request");
    expect(&rig.send_raw("POST", "/api/v1/targets", br#"{"kind":"executor","label":"x","address":"192.0.2.9","extra":1}"#), 400, "invalid_request");
    expect(&rig.post("/api/v1/targets", &json!({ "kind": "robot", "label": "x", "address": "192.0.2.9" })), 400, "invalid_request");
    expect(&rig.post("/api/v1/targets", &json!({ "kind": "executor", "label": "", "address": "192.0.2.9" })), 400, "invalid_request");
    expect(&rig.post("/api/v1/targets", &json!({ "kind": "executor", "label": "x", "address": "not an address" })), 400, "invalid_request");
    expect(&rig.post("/api/v1/targets", &json!({ "kind": "executor", "label": "x", "address": "192.0.2.9", "account": "Root!" })), 400, "invalid_request");
    expect(&rig.post("/api/v1/targets", &json!({ "kind": "executor", "label": "x", "address": "192.0.2.9", "port": 0 })), 400, "invalid_request");
    // Nothing was made by the refused requests.
    assert_eq!(rig.get("/api/v1/targets").1["targets"].as_array().map(Vec::len), Some(2));

}

// ---------------------------------------------------------------- AC24, behind the session

#[test]
fn enrolment_api_is_mounted_behind_the_session() {
    let rig = Rig::new();
    let accounts = Arc::new(AccountStore::new());
    let clock = VirtualClock::new(Moment::from_secs(1_800_000_000));
    let mut log = Vec::new();
    let hasher = Argon2idHasher::with_costs(8, 1, 1).expect("cheap costs");
    let mut api = Api::start(accounts, clock, Arc::new(hasher), LoginConfig::default(), &mut log).expect("start");
    Arc::clone(&rig.service).mount(&mut api).expect("mount");
    let token = String::from_utf8(log).expect("utf-8").strip_prefix("setup token: ").expect("a token").trim_end().to_owned();

    let request = |method: &str, path: &str, cookie: Option<&str>, body: Option<&Value>| {
        let mut headers = vec![("Host".to_owned(), "portulan.example".to_owned())];
        if let Some(cookie) = cookie {
            headers.push(("Cookie".to_owned(), cookie.to_owned()));
        }
        if body.is_some() {
            headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        Request {
            method: method.to_owned(),
            path: path.to_owned(),
            headers,
            body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
            remote: "192.0.2.1".to_owned(),
        }
    };

    let refused = api.handle(&request("GET", "/api/v1/targets", None, None));
    assert_eq!(refused.status, 401);
    let body: Value = serde_json::from_slice(&refused.body).expect("JSON");
    assert_eq!(body["code"], "auth.required");
    let refused = api.handle(&request("POST", "/api/v1/targets", None, Some(&json!({ "kind": "executor", "label": "x", "address": "192.0.2.9" }))));
    assert_eq!(refused.status, 401);
    assert_eq!(rig.get("/api/v1/targets").1["targets"], json!([]), "the handler was not called");

    let setup = api.handle(&request(
        "POST",
        "/api/v1/setup",
        None,
        Some(&json!({ "setup_token": token, "username": "alice", "password": "correct horse battery staple" })),
    ));
    assert_eq!(setup.status, 201);
    let cookie = setup.header("set-cookie").expect("a cookie").split(';').next().expect("a pair").to_owned();

    let listed = api.handle(&request("GET", "/api/v1/targets", Some(&cookie), None));
    assert_eq!(listed.status, 200);
    let body: Value = serde_json::from_slice(&listed.body).expect("JSON");
    assert_eq!(body, json!({ "targets": [] }));
    let made = api.handle(&request("POST", "/api/v1/targets", Some(&cookie), Some(&json!({ "kind": "executor", "label": "Host", "address": "192.0.2.9" }))));
    assert_eq!(made.status, 201, "{}", made.text());
    let missing = api.handle(&request("GET", "/api/v1/modules/no_such_module/touches", Some(&cookie), None));
    assert_eq!(missing.status, 404);
    assert_eq!(missing.header("content-type"), Some("application/problem+json"));
    assert_eq!(rig.get("/api/v1/targets").1["targets"].as_array().map(Vec::len), Some(1));
}
