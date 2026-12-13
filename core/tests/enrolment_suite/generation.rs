//! The policies generated from manifests, and the executors that accept them (AC3 to AC6,
//! AC8, AC9, AC26, AC27).

use super::common::*;
use portulan_core::enrolment::{Appliance, Config, http_policy, shell_policy};
use portulan_core::module::generic::violations;
use portulan_core::module::manifest::Manifest;
use portulan_core::module::load_dir;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn pin(digit: char) -> String {
    format!("sha256:{}", digit.to_string().repeat(64))
}

fn expected(name: &str) -> String {
    fs::read_to_string(data_dir().join("expected").join(name)).expect("an expected file")
}

fn policy_value(text: &str) -> Value {
    serde_json::from_str(text).expect("a policy is JSON")
}

// ---------------------------------------------------------------- sessions with the executors

/// Runs the shipped shell executor in stream mode over a policy. The first answer is the
/// opening `hello`.
fn shell_session(policy: &str, bodies: &[Value]) -> Vec<Value> {
    let temp = Temp::new();
    let file = temp.path().join("policy.json");
    write(&file, policy);
    let mut command = Command::new("sh");
    command.arg(executor_script()).arg("--policy").arg(&file);
    let lines: Vec<String> = bodies.iter().enumerate().map(|(i, b)| collect_line(&format!("c-{i}"), b)).collect();
    let answers = converse(command, &lines);
    assert_eq!(answers.len(), bodies.len() + 1, "one answer per request and the opening hello");
    answers
}

fn http_binary() -> PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| repo_dir().join("target"));
    let binary = target.join("debug/portulan-executor-http");
    assert!(binary.exists(), "the http executor binary is missing: {}", binary.display());
    binary
}

fn http_session(policy: &str, bodies: &[Value]) -> Vec<Value> {
    let temp = Temp::new();
    let file = temp.path().join("policy.json");
    write(&file, policy);
    let mut command = Command::new(http_binary());
    command.arg("--policy").arg(&file);
    let lines: Vec<String> = bodies.iter().enumerate().map(|(i, b)| collect_line(&format!("c-{i}"), b)).collect();
    let answers = converse(command, &lines);
    assert_eq!(answers.len(), bodies.len() + 1, "one answer per request and the opening hello");
    answers
}

fn params_for(capability: &Value, only_without: bool) -> Option<Map<String, Value>> {
    let mut params = Map::new();
    if let Some(list) = capability["params"].as_array() {
        if only_without {
            return None;
        }
        for p in list {
            // Every parameter value travels as a JSON string (EB-30).
            let value = if p["type"] == "integer" { "3" } else { "abc" };
            params.insert(p["name"].as_str().expect("a name").to_owned(), json!(value));
        }
    }
    Some(params)
}

/// The shell executor must accept a policy: `hello` says `ok`, each capability answers
/// `collected` (a missing program ends with the exit code 127, still `collected`), and an
/// unknown name is refused. With `with_params`, the capabilities that take parameters are
/// called with values that match the patterns of the tests; without it, they are skipped.
fn assert_shell_accepts(label: &str, policy: &str, with_params: bool) {
    let value = policy_value(policy);
    let mut bodies = Vec::new();
    let mut names = Vec::new();
    for capability in value["capabilities"].as_array().expect("capabilities") {
        let Some(params) = params_for(capability, !with_params) else { continue };
        let name = capability["name"].as_str().expect("a name").to_owned();
        let mut body = json!({ "collection": name });
        if !params.is_empty() {
            body["params"] = Value::Object(params);
        }
        bodies.push(body);
        names.push(name);
    }
    bodies.push(json!({ "collection": "no_such_module/no_such_collection" }));
    let answers = shell_session(policy, &bodies);
    let hello = &answers[0];
    assert_eq!(hello["type"], "hello", "{label}");
    assert_eq!(hello["body"]["policy"]["state"], "ok", "{label}: {hello}");
    assert_eq!(hello["body"]["posture"], "observation_only", "{label}");
    for (i, name) in names.iter().enumerate() {
        let answer = &answers[i + 1];
        assert_eq!(answer["type"], "collected", "{label}: {name}: {answer}");
    }
    let last = &answers[bodies.len()];
    assert_eq!(last["type"], "refused", "{label}: {last}");
    assert_eq!(last["body"]["code"], "policy.action_not_permitted", "{label}");
}

/// The http executor must accept a policy: `hello` says `ok`, and each capability, called
/// with valid parameters and a credential of the declared form, answers an `http.` error
/// (the targets are unreachable under `--network none`), never a `policy.` one.
fn assert_http_accepts(label: &str, policy: &str) {
    let value = policy_value(policy);
    let targets: BTreeMap<String, Value> = value["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .map(|t| (t["name"].as_str().expect("a name").to_owned(), t.clone()))
        .collect();
    let mut bodies = Vec::new();
    let mut names = Vec::new();
    for capability in value["capabilities"].as_array().expect("capabilities") {
        let name = capability["name"].as_str().expect("a name").to_owned();
        let target = capability["targets"][0].as_str().expect("a target").to_owned();
        let mut body = json!({ "collection": name, "target": target });
        if let Some(params) = params_for(capability, false)
            && !params.is_empty()
        {
            body["params"] = Value::Object(params);
        }
        match targets[&target]["credential_header"]["form"].as_str() {
            Some("value") => body["credential"] = json!({ "value": "key-1" }),
            Some("basic") => body["credential"] = json!({ "user_id": "user-1", "password": "word-1" }),
            _ => {}
        }
        bodies.push(body);
        names.push(name);
    }
    let first_target = targets.keys().next().cloned().unwrap_or_else(|| "t1".to_owned());
    bodies.push(json!({ "collection": "no_such_module/no_such_collection", "target": first_target }));
    let answers = http_session(policy, &bodies);
    let hello = &answers[0];
    assert_eq!(hello["type"], "hello", "{label}");
    assert_eq!(hello["body"]["policy"]["state"], "ok", "{label}: {hello}");
    for (i, name) in names.iter().enumerate() {
        let answer = &answers[i + 1];
        let code = answer["body"]["code"].as_str().unwrap_or_default();
        assert_eq!(answer["type"], "error", "{label}: {name}: {answer}");
        assert!(code.starts_with("http."), "{label}: {name}: {answer}");
    }
    let last = &answers[bodies.len()];
    assert_eq!(last["type"], "refused", "{label}: {last}");
    assert_eq!(last["body"]["code"], "policy.action_not_permitted", "{label}");
}

// ---------------------------------------------------------------- AC3, AC4

#[test]
fn shell_policy_from_manifest() {
    let cfg = Config::default();
    let host = demo_manifest("demo_host");
    let policy = shell_policy(&cfg, &[&host]).expect("a policy");
    assert_eq!(policy.text, expected("demo_host.policy.json"));
    assert!(policy.text.ends_with('\n') && policy.text.matches('\n').count() == 1, "one line ending with LF");

    let value = policy_value(&policy.text);
    assert_eq!(value["posture"], "observation_only");
    assert_eq!(value["policy_version"], "0.1");
    assert_eq!(value["limits"], json!({ "max_output_bytes": 1_048_576, "timeout_s": 60 }));
    let names: Vec<&str> = value["capabilities"].as_array().expect("capabilities").iter().filter_map(|c| c["name"].as_str()).collect();
    assert_eq!(
        names,
        ["demo_host/echo_text", "demo_host/filesystems", "demo_host/hostname", "demo_host/release", "demo_host/thermal"]
    );
    assert!(value["capabilities"].as_array().expect("capabilities").iter().all(|c| c["kind"] == "collect"));
    // No grants and no install content in the policy.
    assert!(!policy.text.contains("grants") && !policy.text.contains("owner") && !policy.text.contains("portulan-demo_host"));
    // One read_file with `*` is a glob, one without is a plain file.
    assert_eq!(policy.capabilities["demo_host/thermal"]["steps"][0]["glob"], true);
    assert!(policy.capabilities["demo_host/hostname"]["steps"][0].get("glob").is_none());
    // The typed parameters and the extractors come from the manifest.
    assert_eq!(policy.capabilities["demo_host/echo_text"]["params"][1], json!({ "name": "count", "type": "integer" }));
    assert_eq!(policy.capabilities["demo_host/release"]["steps"][1], json!({ "extract": { "kind": "line", "n": 1 } }));
}

#[test]
fn generated_shell_policy_accepted_by_shell_executor() {
    let cfg = Config::default();
    let host = demo_manifest("demo_host");
    let policy = shell_policy(&cfg, &[&host]).expect("a policy");
    assert_shell_accepts("demo_host", &policy.text, true);

    // Every module of the repository whose collections are all `base`.
    let modules = repo_dir().join("modules");
    let Ok(read) = fs::read_dir(&modules) else { return };
    let mut dirs: Vec<PathBuf> = read.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for dir in dirs {
        let module = load_dir(&dir).unwrap_or_else(|e| panic!("{} does not load: {e:?}", dir.display()));
        let manifest = module.manifest;
        if !manifest.collections.iter().all(|c| c.capability == portulan_core::module::manifest::Capability::Base) {
            continue;
        }
        let generated = shell_policy(&cfg, &[&manifest]).expect("a policy for a shipped module");
        assert_shell_accepts(&manifest.name, &generated.text, false);
    }
}

// ---------------------------------------------------------------- AC5, AC6

fn appliance<'a>(id: &str, address: &str, digit: char, modules: Vec<&'a Manifest>) -> Appliance<'a> {
    Appliance { id: id.to_owned(), address: address.to_owned(), port: 443, pin: Some(pin(digit)), modules }
}

#[test]
fn http_policy_from_manifest() {
    let cfg = Config::default();
    let api = demo_manifest("demo_api");
    let basic = demo_manifest("demo_basic_api");
    let appliances = vec![
        appliance("t1", "192.0.2.10", '1', vec![&api]),
        appliance("t2", "192.0.2.11", '2', vec![&api]),
        appliance("t3", "192.0.2.12", '3', vec![&basic]),
    ];
    let policy = http_policy(&cfg, &appliances, &BTreeMap::new()).expect("a policy");
    assert_eq!(policy.text, expected("http.policy.json"));

    let value = policy_value(&policy.text);
    assert_eq!(value["public_roots_file"], cfg.public_roots_file.as_str());
    for target in value["targets"].as_array().expect("targets") {
        let name = target["name"].as_str().expect("a name");
        if name.starts_with('t') {
            assert_eq!(target["tls"]["trust"], "pin");
            assert!(target["tls"]["pin"].as_str().is_some_and(|p| p.starts_with("sha256:")));
            assert!(target.get("credential_header").is_some());
        } else {
            assert_eq!(target["tls"], json!({ "trust": "public_roots" }));
            assert!(target.get("credential_header").is_none());
        }
    }
    let methods: BTreeSet<&str> = value["capabilities"]
        .as_array()
        .expect("capabilities")
        .iter()
        .filter_map(|c| c["steps"][0]["http_request"]["method"].as_str())
        .collect();
    assert_eq!(methods.len(), 1, "only the default method: {methods:?}");
    assert!(policy.capabilities.keys().all(|n| n != "demo_api/restart" && n != "demo_api/ping"));
    assert_eq!(policy.capabilities["demo_api/status"]["targets"], json!(["t1", "t2"]));
    assert_eq!(policy.capabilities["demo_basic_api/info"]["targets"], json!(["t3"]));
}

#[test]
fn generated_http_policy_accepted_by_http_executor() {
    let cfg = Config { public_roots_file: roots_file(), ..Config::default() };
    let api = demo_manifest("demo_api");
    let basic = demo_manifest("demo_basic_api");
    let appliances = vec![
        appliance("t1", "192.0.2.10", '1', vec![&api]),
        appliance("t2", "192.0.2.11", '2', vec![&api]),
        appliance("t3", "192.0.2.12", '3', vec![&basic]),
    ];
    let plain = http_policy(&cfg, &appliances, &BTreeMap::new()).expect("a policy");
    assert_http_accepts("no opt-in", &plain.text);

    let mut opted = BTreeMap::new();
    opted.insert("demo_api".to_owned(), ["HEAD".to_owned(), "POST".to_owned()].into_iter().collect::<BTreeSet<String>>());
    let beyond = http_policy(&cfg, &appliances, &opted).expect("a policy");
    assert!(beyond.capabilities.contains_key("demo_api/restart") && beyond.capabilities.contains_key("demo_api/ping"));
    assert_http_accepts("opted in", &beyond.text);
}

// ---------------------------------------------------------------- AC26

#[test]
fn credential_header_and_destinations_reach_the_policy() {
    // The demo module loads through the loader unchanged.
    let module = load_dir(&demo_modules_dir().join("demo_api")).expect("demo_api loads");
    let cfg = Config { public_roots_file: roots_file(), ..Config::default() };
    let api = module.manifest;
    let appliances = vec![appliance("t1", "192.0.2.10", '1', vec![&api])];
    let policy = http_policy(&cfg, &appliances, &BTreeMap::new()).expect("a policy");

    // The credential header of the module is the one of its appliance targets.
    assert_eq!(policy.targets["t1"]["credential_header"], json!({ "form": "value", "name": "X-Demo-Key" }));
    // The internet destination is a public-roots target with no credential header.
    assert_eq!(
        policy.targets["demo_api.feed"],
        json!({ "base_url": "https://feed.example", "name": "demo_api.feed", "tls": { "trust": "public_roots" } })
    );
    // A request with a destination is allowed on that target only.
    assert_eq!(policy.capabilities["demo_api/feed"]["targets"], json!(["demo_api.feed"]));
    assert_eq!(policy.capabilities["demo_api/status"]["targets"], json!(["t1"]));
    // A path with `?` gives the template and the query list.
    let step = &policy.capabilities["demo_api/node_status"]["steps"][0]["http_request"];
    assert_eq!(step["path"], "/api/nodes/{node}/status");
    assert_eq!(step["query"], json!([{ "name": "detail", "value": "1" }, { "name": "who", "param": "node" }]));
    // The stream object is copied as it is.
    let stream = &policy.capabilities["demo_api/cpu_events"]["steps"][0]["http_request"]["stream"];
    assert_eq!(*stream, json!({ "discard": 1, "events": 1, "within_seconds": 5 }));
    assert_eq!(policy.capabilities["demo_api/cpu_events"]["steps"][1], json!({ "extract": { "kind": "whole" } }));
    // The http executor's own policy check accepts it.
    assert_http_accepts("demo_api", &policy.text);
}

// ---------------------------------------------------------------- AC8

/// Words that identify the modules this test builds. None of them is in `core/src`.
const UNKNOWN_WORDS: [&str; 15] = [
    "zqx_unit",
    "zqx_web",
    "zqx_wibble",
    "zqx_frobnicate",
    "zqx-tool",
    "--zqxflag",
    "zqx_arg",
    "/var/zqx/wibble.dat",
    "X-Zqx-Token",
    "Zqx ",
    "zqx-feed.example",
    "zqx_get",
    "zqx_dest",
    "zqxfeed",
    "/zqx/v9/thing",
];

#[test]
fn unknown_module_generates_valid_policies() {
    let sources = core_sources();
    for word in UNKNOWN_WORDS {
        assert!(!sources.contains(word), "core/src names `{word}`");
    }
    let lowered = sources.to_lowercase();
    for word in [
        "opnsense", "proxmox", "openwrt", "openmediavault", "snapraid", "smartctl", "lidarr", "navidrome", "slskd",
        "endoflife", "pbsapitoken", "pveapitoken",
    ] {
        assert!(!lowered.contains(word), "core/src names a service: {word}");
    }

    let temp = Temp::new();
    write_module(
        temp.path(),
        "zqx_unit",
        &json!({
            "manifest_version": 1, "name": "zqx_unit", "version": "1",
            "description": "A fictional module built by a test.",
            "coverage": { "equipment": "module_in_read" },
            "touches": { "files_read": ["/var/zqx/wibble.dat"], "commands_run": [["zqx-tool", "--zqxflag", "{zqx_arg}"]] },
            "collections": [
                { "name": "zqx_wibble", "capability": "base", "request": { "read_file": "/var/zqx/wibble.dat" }, "extract": "whole", "decode": "text", "request_only": true },
                {
                    "name": "zqx_frobnicate", "capability": "base",
                    "request": { "run": ["zqx-tool", "--zqxflag", "{zqx_arg}"] },
                    "extract": "whole", "decode": "text", "request_only": true,
                    "parameters": [ { "name": "zqx_arg", "type": "string", "pattern": "^[a-z]{1,8}$" } ]
                }
            ]
        }),
    );
    write_module(
        temp.path(),
        "zqx_web",
        &json!({
            "manifest_version": 1, "name": "zqx_web", "version": "1",
            "description": "A fictional HTTP module built by a test.",
            "coverage": { "equipment": "module_in_read" },
            "touches": {
                "http": [
                    { "method": "GET", "path": "/zqx/v9/thing?fmt=1" },
                    { "method": "GET", "path": "/zqx/feed.json", "destination": "zqxfeed" }
                ],
                "credentials": [ { "kind": "token", "read_only": true, "header": { "name": "X-Zqx-Token", "prefix": "Zqx ", "form": "value" } } ],
                "internet": [ { "name": "zqxfeed", "base_url": "https://zqx-feed.example" } ]
            },
            "collections": [
                { "name": "zqx_get", "capability": "http", "request": { "http": { "method": "GET", "path": "/zqx/v9/thing?fmt=1" } }, "extract": "whole", "decode": "text", "request_only": true },
                { "name": "zqx_dest", "capability": "http", "request": { "http": { "method": "GET", "path": "/zqx/feed.json", "destination": "zqxfeed" } }, "extract": "whole", "decode": "text", "request_only": true }
            ]
        }),
    );
    let rig = Rig::on(temp, |c| c.public_roots_file = roots_file());

    let target = rig.executor();
    rig.activate_ok(&target, "zqx_unit");
    let shell = format!("{}\n", serde_json::to_string(&rig.policy(&target)["policy"]).expect("serialise"));
    assert!(shell.contains("zqx_unit/zqx_frobnicate"));
    assert_shell_accepts("zqx_unit", &shell, true);

    let appliance = rig.appliance("192.0.2.30");
    rig.activate_ok(&appliance, "zqx_web");
    rig.pin_appliance(&appliance, "ab");
    let http = format!("{}\n", serde_json::to_string(&rig.http_policy()["policy"]).expect("serialise"));
    assert!(http.contains("\"name\":\"Zqx \"") || http.contains("\"prefix\":\"Zqx \""));
    assert!(http.contains("zqx-feed.example"));
    assert_http_accepts("zqx_web", &http);
}

// ---------------------------------------------------------------- AC9

#[test]
fn generation_is_deterministic() {
    let cfg = Config::default();
    let host = demo_manifest("demo_host");
    let privileged = demo_manifest("demo_privileged");
    let forward = shell_policy(&cfg, &[&host, &privileged]).expect("a policy");
    let backward = shell_policy(&cfg, &[&privileged, &host]).expect("a policy");
    assert_eq!(forward, backward);

    let api = demo_manifest("demo_api");
    let basic = demo_manifest("demo_basic_api");
    let appliances = vec![
        appliance("t1", "192.0.2.10", '1', vec![&api, &basic]),
        appliance("t2", "192.0.2.11", '2', vec![&basic, &api]),
    ];
    let reversed = vec![
        appliance("t2", "192.0.2.11", '2', vec![&api, &basic]),
        appliance("t1", "192.0.2.10", '1', vec![&basic, &api]),
    ];
    // The two modules declare different headers: both orders refuse them in the same way.
    assert_eq!(
        http_policy(&cfg, &appliances, &BTreeMap::new()).map(|p| p.text).map_err(|e| e.code),
        http_policy(&cfg, &reversed, &BTreeMap::new()).map(|p| p.text).map_err(|e| e.code)
    );
    let one = vec![appliance("t1", "192.0.2.10", '1', vec![&api]), appliance("t2", "192.0.2.11", '2', vec![&api])];
    let two = vec![appliance("t2", "192.0.2.11", '2', vec![&api]), appliance("t1", "192.0.2.10", '1', vec![&api])];
    assert_eq!(
        http_policy(&cfg, &one, &BTreeMap::new()).expect("a policy"),
        http_policy(&cfg, &two, &BTreeMap::new()).expect("a policy")
    );

    // The same commands, whatever the order of the activations.
    let make = |first: &str, second: &str| {
        let rig = Rig::new();
        let target = rig.executor();
        rig.activate_ok(&target, first);
        rig.activate_ok(&target, second);
        let (status, _) = rig.put(&format!("/api/v1/targets/{target}/grant-values"), &json!({ "values": { "disk": ["/dev/sdb", "/dev/sda"] } }));
        assert_eq!(status, 200);
        let policy = rig.policy(&target);
        // Each rig has a root of its own: it is the one thing that may differ.
        let command = policy["command"].as_str().expect("a command").replace(&*rig.root.path().to_string_lossy(), "<root>");
        (command, policy["policy"].clone())
    };
    assert_eq!(make("demo_host", "demo_privileged"), make("demo_privileged", "demo_host"));
}

// ---------------------------------------------------------------- AC27

#[test]
fn enrolment_examples_are_generic() {
    let mut files = Vec::new();
    source_files(&data_dir(), &mut files);
    assert!(files.len() >= 7, "the demo modules, the expected policies and the key");
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let found = violations(&text);
        assert!(found.is_empty(), "{}: {found:?}", path.display());
        let shown = path.to_string_lossy().to_lowercase();
        assert!(!shown.contains("fixture"), "{shown}");
    }
    for name in ["demo_host", "demo_privileged", "demo_api", "demo_basic_api"] {
        let manifest = demo_manifest(name);
        assert!(manifest.description.to_lowercase().contains("fictional"), "{name}");
    }
}
