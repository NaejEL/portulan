//! Pushed streams and events (SPEC-stream-collections): the `listen` request, `touches.listens`,
//! the event datasets, what a script receives for a collection that listens, and the state
//! kept between batches.

use super::common::*;
use portulan_core::module::manifest::Manifest;
use portulan_core::module::run::run_raw_with_state;
use portulan_core::module::testrunner::load_recorded;
use portulan_core::module::{
    Collected, Item, Module, Outcome, RefusalCode, SharedRunner, load_dir, run_collection_with_state,
    static_check,
};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn receiver_dir() -> PathBuf {
    crate_dir().join("tests/modules/example_receiver")
}

fn receiver() -> Module {
    load_dir(&receiver_dir()).unwrap_or_else(|e| panic!("the example receiver must load: {e}"))
}

fn recorded(name: &str) -> Collected {
    load_recorded(&receiver_dir(), name).unwrap_or_else(|e| panic!("{name}: {}", e.message))
}

fn call(
    module: &Module,
    collection: &str,
    own: &Collected,
    state: Option<&Value>,
) -> portulan_core::module::Call {
    let shared: SharedRunner = runner();
    run_collection_with_state(module, collection, own, &Default::default(), &shared, AT, state)
}

fn output_json(call: &portulan_core::module::Call) -> Value {
    serde_json::to_value(call.output.as_ref().expect("an output")).expect("serialise")
}

fn records(call: &portulan_core::module::Call) -> Vec<Value> {
    output_json(call)["entities"][0]["records"].as_array().cloned().unwrap_or_default()
}

fn message(text: &str, at: &str) -> Item {
    Item::text(json!({ "text": text, "sender": "192.0.2.1", "received_at": at }).to_string())
}

/// A copy of the example receiver whose script has this source appended.
fn receiver_with(extra: &str) -> (Temp, Module) {
    let temp = Temp::new();
    let dir = temp.path().join("example_receiver");
    copy_dir(&receiver_dir(), &dir);
    let script = fs::read_to_string(dir.join("script.js")).expect("read the script");
    write(&dir.join("script.js"), &format!("{script}\n{extra}\n"));
    let module = load_dir(&dir).unwrap_or_else(|e| panic!("the copy must load: {e}"));
    (temp, module)
}

/// A manifest built by a test with one collection that listens, `pushed`.
fn listen_manifest(request: Value, touches: Value) -> Value {
    json!({
        "manifest_version": 1,
        "name": "built",
        "version": "1",
        "description": "A fictional module built by a test.",
        "script": "script.js",
        "coverage": { "equipment": "module_in_read" },
        "touches": { "listens": touches },
        "collections": [{
            "name": "pushed",
            "capability": "streams",
            "request": { "listen": request },
            "returns": {}
        }]
    })
}

fn good_request() -> Value {
    json!({ "transports": ["udp", "tcp"], "framing": "lines", "as": "text" })
}

fn good_touches() -> Value {
    json!([{ "transports": ["tcp", "udp"], "framing": "lines", "as": "text" }])
}

const PUSHED: &str = "exports.pushed = function (host, input) { return { entities: [] }; };\n";

fn load_built(manifest: &Value) -> Result<Module, RefusalCode> {
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", manifest, Some(PUSHED));
    let loaded = load_dir(&dir).map_err(|r| r.code);
    drop(temp);
    loaded
}

fn code_of(manifest: &Value) -> RefusalCode {
    manifest_of(manifest).expect_err("the manifest must be refused")
}

fn source_text() -> String {
    fn walk(dir: &Path, out: &mut String) {
        for entry in fs::read_dir(dir).expect("read") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if let Ok(text) = fs::read_to_string(&path) {
                out.push_str(&text);
            }
        }
    }
    let mut out = String::new();
    walk(&crate_dir().join("src"), &mut out);
    out
}

#[test]
fn listen_collection_loads() {
    let module = receiver();
    let summary = module.summary();
    let listening: Vec<_> = summary.collections.iter().filter(|c| c.request == "listen").collect();
    assert_eq!(
        listening.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["log_lines", "log_lines_strict", "samples"]
    );
    for c in &listening {
        assert_eq!(c.capability, "streams", "{}", c.name);
        assert_eq!(c.served_by, "script", "{}", c.name);
    }
    let pulled = summary.collections.iter().find(|c| c.name == "recent_events").expect("recent_events");
    assert_eq!((pulled.capability, pulled.request), ("http", "http"));

    assert_eq!(summary.listens.len(), 3, "one entry for each request");
    let first = &summary.listens[0];
    assert_eq!(first.collection, "log_lines");
    assert_eq!(first.transports, ["tcp", "udp"], "sorted");
    assert_eq!(first.framing.as_deref(), Some("lines"));
    assert_eq!((first.r#as, first.proposed_port), ("text", Some(5514)));
    let last = &summary.listens[2];
    assert_eq!((last.collection.as_str(), last.transports.clone()), ("samples", vec!["udp".to_owned()]));
    assert_eq!((last.framing.clone(), last.r#as, last.proposed_port), (None, "base64", None));

    // The request as the manifest copy shows it, and the entries of touches.
    let manifest = &module.manifest;
    assert_eq!(manifest.touches.listens.len(), 2);
    let text = serde_json::to_value(manifest).expect("serialise");
    assert_eq!(text["collections"][0]["request"]["listen"]["proposed_port"], json!(5514));
    assert_eq!(text["collections"][0]["capability"], json!("streams"));
}

#[test]
fn listen_words_are_form_checked_only() {
    let request = json!({ "transports": ["zzcarrier"], "framing": "zzcut", "as": "base64" });
    let touches = json!([{ "transports": ["zzcarrier"], "framing": "zzcut", "as": "base64" }]);
    let module = load_built(&listen_manifest(request, touches)).expect("a word nobody knows loads");
    let summary = module.summary();
    assert_eq!(summary.listens[0].transports, ["zzcarrier"]);
    assert_eq!(summary.listens[0].framing.as_deref(), Some("zzcut"));

    let sources = source_text();
    assert!(!sources.contains("zzcarrier") && !sources.contains("zzcut"), "the words are in core/src");

    for request in [
        json!({ "transports": ["Udp 4"], "as": "text" }),
        json!({ "transports": [], "as": "text" }),
        json!({ "transports": ["udp"], "as": "hex" }),
        json!({ "transports": ["udp"], "framing": "Lines!", "as": "text" }),
        json!({ "transports": ["udp", "udp"], "as": "text" }),
        json!({ "transports": ["a_very_long_transport_word_of_33_ch"], "as": "text" }),
    ] {
        let manifest = listen_manifest(request.clone(), json!([{ "transports": ["udp"], "as": "text" }]));
        assert_eq!(code_of(&manifest), RefusalCode::CollectionInvalid, "{request}");
    }
}

#[test]
fn listen_refusals() {
    let valid = listen_manifest(good_request(), good_touches());
    assert!(manifest_of(&valid).is_ok());

    let invalid: Vec<(&str, Value)> = vec![
        ("map", {
            let mut m = valid.clone();
            m["collections"][0]["map"] = json!({ "entity_type": "equipment" });
            m
        }),
        ("request_only", {
            let mut m = valid.clone();
            m["collections"][0]["request_only"] = json!(true);
            m["collections"][0].as_object_mut().expect("object").remove("returns");
            m
        }),
        ("capability http", {
            let mut m = valid.clone();
            m["collections"][0]["capability"] = json!("http");
            m
        }),
        ("capability base", {
            let mut m = valid.clone();
            m["collections"][0]["capability"] = json!("base");
            m
        }),
        ("parameters", {
            let mut m = valid.clone();
            m["collections"][0]["parameters"] = json!([{ "name": "n", "type": "integer" }]);
            m
        }),
        ("decode json", {
            let mut m = valid.clone();
            m["collections"][0]["decode"] = json!("json");
            m
        }),
        ("extract", {
            let mut m = valid.clone();
            m["collections"][0]["extract"] = json!({ "line": 1 });
            m
        }),
        ("streams on http", {
            let mut m = valid.clone();
            m["collections"][0]["request"] = json!({ "http": { "method": "GET", "path": "/x" } });
            m["touches"]["http"] = json!([{ "method": "GET", "path": "/x" }]);
            m
        }),
        ("streams on read_file", {
            let mut m = valid.clone();
            m["collections"][0]["request"] = json!({ "read_file": "/etc/example" });
            m["touches"]["files_read"] = json!(["/etc/example"]);
            m
        }),
        ("port 514", {
            let mut m = valid.clone();
            m["collections"][0]["request"]["listen"]["proposed_port"] = json!(514);
            m
        }),
        ("port 70000", {
            let mut m = valid.clone();
            m["collections"][0]["request"]["listen"]["proposed_port"] = json!(70000);
            m
        }),
        ("unknown key", {
            let mut m = valid.clone();
            m["collections"][0]["request"]["listen"]["zzz"] = json!(1);
            m
        }),
    ];
    for (what, manifest) in &invalid {
        assert_eq!(code_of(manifest), RefusalCode::CollectionInvalid, "{what}");
    }

    // A port inside the range, and at both ends of it.
    for port in [1024, 5514, 65535] {
        let mut m = valid.clone();
        m["collections"][0]["request"]["listen"]["proposed_port"] = json!(port);
        assert!(manifest_of(&m).is_ok(), "{port}");
    }

    let mut absent = valid.clone();
    absent["touches"]["listens"] = json!([]);
    let mut unused = valid.clone();
    unused["touches"]["listens"] =
        json!([good_touches()[0].clone(), { "transports": ["udp"], "as": "base64" }]);
    let mut missing_transport = valid.clone();
    missing_transport["touches"]["listens"] = json!([{ "transports": ["udp"], "framing": "lines", "as": "text" }]);
    let mut other_framing = valid.clone();
    other_framing["touches"]["listens"] = json!([{ "transports": ["tcp", "udp"], "as": "text" }]);
    let mut other_form = valid.clone();
    other_form["touches"]["listens"] = json!([{ "transports": ["tcp", "udp"], "framing": "lines", "as": "base64" }]);
    for (what, manifest) in [
        ("a request absent from touches.listens", absent),
        ("an entry no request uses", unused),
        ("a transport missing from the entry", missing_transport),
        ("another framing", other_framing),
        ("another form", other_form),
    ] {
        assert_eq!(code_of(&manifest), RefusalCode::TouchesIncomplete, "{what}");
    }

    // No function of the collection's name.
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", &valid, Some("exports.other = function () { return null; };\n"));
    assert_eq!(refusal_of(&dir), RefusalCode::ScriptMissingFunction);
}

fn event_manifest(event: Value, fields: Value) -> Value {
    let mut m = base_manifest("built");
    m["collections"][0]["returns"]["datasets"] =
        json!([{ "name": "ev", "event": event, "fields": fields }]);
    m
}

fn event_fields() -> Value {
    json!([
        { "name": "time", "type": "timestamp" },
        { "name": "text", "type": "text" },
        { "name": "n", "type": "quantity", "unit": "1" }
    ])
}

#[test]
fn event_dataset_declaration() {
    for event in [json!({ "time": "time" }), json!({ "time": "time", "keep_for": "7d" })] {
        let manifest = manifest_of(&event_manifest(event.clone(), event_fields())).unwrap_or_else(|c| panic!("{event}: {c}"));
        let dataset = &manifest.collections[0].returns.datasets[0];
        assert_eq!(dataset.event.as_ref().map(|e| e.time.as_str()), Some("time"));
        let declaration = manifest.declaration_of(&manifest.collections[0]);
        assert_eq!(declaration.events.len(), 1);
    }
    for keep in ["1h", "400d", "36h", "9600h"] {
        let m = event_manifest(json!({ "time": "time", "keep_for": keep }), event_fields());
        assert!(manifest_of(&m).is_ok(), "{keep}");
    }
    let bad = [
        ("a time naming no field", event_manifest(json!({ "time": "when" }), event_fields())),
        ("a time field of type text", event_manifest(json!({ "time": "text" }), event_fields())),
        ("a time field that is a quantity", event_manifest(json!({ "time": "n" }), event_fields())),
        ("keep_for 30min", event_manifest(json!({ "time": "time", "keep_for": "30min" }), event_fields())),
        ("keep_for 401d", event_manifest(json!({ "time": "time", "keep_for": "401d" }), event_fields())),
        ("keep_for 0d", event_manifest(json!({ "time": "time", "keep_for": "0d" }), event_fields())),
        ("keep_for a number", event_manifest(json!({ "time": "time", "keep_for": 7 }), event_fields())),
        ("an unknown key", event_manifest(json!({ "time": "time", "zzz": 1 }), event_fields())),
        ("no time", event_manifest(json!({}), event_fields())),
        ("an event that is not a mapping", event_manifest(json!("time"), event_fields())),
    ];
    for (what, manifest) in bad {
        assert_eq!(code_of(&manifest), RefusalCode::ReturnsInvalid, "{what}");
    }

    // A pulled collection of the example module returns events: any request kind may.
    let pulled = receiver().manifest.collection("recent_events").cloned().expect("recent_events");
    assert!(pulled.returns.datasets[0].event.is_some());
}

#[test]
fn listen_input_shape() {
    let (_temp, probe) = receiver_with(
        "exports.log_lines = function (host, input) { return { seen: { count: input.items.length, \
         kinds: input.items.map((i) => typeof i.value), keys: Object.keys(input.items[0]).sort(), \
         parsed: input.items.map((i) => JSON.parse(i.value)), \
         stream: input.stream === undefined ? null : input.stream, state: input.state, \
         text: typeof input.text, json: typeof input.json, parameters: input.parameters, \
         names: Object.keys(input).sort() } }; };",
    );
    let shared: SharedRunner = runner();
    let seen = run_raw_with_state(&probe, "log_lines", &recorded("log_lines.json"), &Default::default(), &shared, AT, None)
        .expect("the probe runs");
    let seen = &seen["seen"];
    assert_eq!(seen["count"], json!(3));
    assert_eq!(seen["kinds"], json!(["string", "string", "string"]));
    assert_eq!(seen["keys"], json!(["value"]));
    for parsed in seen["parsed"].as_array().expect("array") {
        for key in ["text", "sender", "received_at"] {
            assert!(parsed.get(key).is_some(), "{key}");
        }
    }
    assert_eq!(seen["stream"]["first"], json!(4));
    assert_eq!(seen["stream"], json!({ "epoch": "1-1", "first": 4, "last": 6 }));
    assert_eq!(seen["state"], Value::Null);
    assert_eq!(seen["text"], json!("undefined"));
    assert_eq!(seen["json"], json!("undefined"));
    assert_eq!(seen["parameters"], json!({}));
    assert_eq!(seen["names"], json!(["items", "parameters", "state", "stream"]));

    // Even with one item, `text` and `json` stay absent.
    let one = Collected { items: vec![message("info x", "2026-12-10T08:30:00Z")], ..Collected::default() };
    let seen = run_raw_with_state(&probe, "log_lines", &one, &Default::default(), &shared, AT, None).expect("runs");
    assert_eq!(seen["seen"]["text"], json!("undefined"));
    assert_eq!(seen["seen"]["names"], json!(["items", "parameters", "state"]), "no stream given, none shown");

    // The real function reads the same batch into three records of the event dataset.
    let module = receiver();
    let done = call(&module, "log_lines", &recorded("log_lines.json"), None);
    assert_eq!(done.outcome, Outcome::Ok, "{:?}", done.detail);
    let found = records(&done);
    assert_eq!(found.len(), 3);
    for record in &found {
        assert_eq!(record["dataset"], json!("example_event"));
        let text = &record["fields"]["text"]["value"];
        assert!(text["untrusted_text"].is_string(), "{text}");
        assert_eq!(text["provenance"], json!({ "module": "example_receiver", "collection": "log_lines" }));
    }
}

#[test]
fn listen_state_round_trip() {
    let module = receiver();
    let first = call(&module, "samples", &recorded("samples_width.json"), None);
    assert_eq!(first.outcome, Outcome::Ok, "{:?}", first.detail);
    assert_eq!(first.state, Some(json!({ "width": 2 })));
    assert!(records(&first).is_empty(), "a width message holds no value");

    let second = call(&module, "samples", &recorded("samples_values.json"), first.state.as_ref());
    assert_eq!(second.outcome, Outcome::Ok, "{:?}", second.detail);
    let found = records(&second);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["dataset"], json!("example_sample"));
    assert_eq!(found[0]["fields"]["count"], json!({ "type": "quantity", "value": 3.0, "unit": "1" }));
    assert_eq!(found[0]["fields"]["first"], json!({ "type": "quantity", "value": 10.0, "unit": "1" }));
    assert_eq!(found[0]["fields"]["last"], json!({ "type": "quantity", "value": 30.0, "unit": "1" }));

    let lost = call(&module, "samples", &recorded("samples_values.json"), None);
    assert_eq!(lost.outcome, Outcome::Ok, "{:?}", lost.detail);
    assert!(records(&lost).is_empty(), "no width, nothing to read");
    assert_eq!(lost.state, None);

    // `state` is taken out before the validation: the output holds no such member.
    assert!(output_json(&first).get("state").is_none());
}

#[test]
fn listen_state_bounds() {
    let (_temp, module) = receiver_with(
        "exports.samples = function (host, input) { return { entities: [], state: { pad: \"x\".repeat(300 * 1024) } }; };\n\
         exports.log_lines_strict = function (host, input) { return { entities: [], state: { pad: \"x\".repeat(100 * 1024) } }; };\n\
         exports.log_lines = function (host, input) { return { entities: [], state: { when: new Date(0) } }; };\n\
         const original = exports.recent_events;\n\
         exports.recent_events = function (host, input) { const out = original(host, input); out.state = { width: 2 }; return out; };",
    );
    let big = call(&module, "samples", &recorded("samples_width.json"), None);
    assert_eq!(big.outcome, Outcome::OutputInvalid, "{:?}", big.detail);
    assert!(big.state.is_none() && big.output.is_none());

    let within = call(&module, "log_lines_strict", &recorded("log_lines_strict.json"), None);
    assert_eq!(within.outcome, Outcome::Ok, "{:?}", within.detail);
    assert!(within.state.is_some(), "100 KiB is within the bound");

    let not_plain = call(&module, "log_lines", &recorded("log_lines.json"), None);
    assert_eq!(not_plain.outcome, Outcome::OutputInvalid, "{:?}", not_plain.detail);

    let pulled = call(&module, "recent_events", &recorded("recent_events.json"), None);
    assert_eq!(pulled.outcome, Outcome::OutputInvalid, "a collection that does not listen has no state");
    assert!(pulled.state.is_none());

    // A function that returns no state leaves none.
    let plain = call(&receiver(), "log_lines", &recorded("log_lines.json"), Some(&json!({ "old": true })));
    assert_eq!(plain.outcome, Outcome::Ok, "{:?}", plain.detail);
    assert_eq!(plain.state, None);
}

#[test]
fn listen_empty_batch() {
    let module = receiver();
    for name in ["log_lines", "log_lines_strict", "samples"] {
        let done = call(&module, name, &Collected::default(), None);
        assert_eq!(done.outcome, Outcome::Ok, "{name}: {:?}", done.detail);
        let output = output_json(&done);
        assert_eq!(output["entities"].as_array().map(Vec::len), Some(1), "{name}");
        assert!(records(&done).is_empty(), "{name}");
    }
}

#[test]
fn listen_undecodable_item() {
    let module = receiver();
    let batch = Collected {
        items: vec![Item::text("not json"), message("error disk is full", "2026-12-10T08:30:00Z")],
        ..Collected::default()
    };
    let guarded = call(&module, "log_lines", &batch, None);
    assert_eq!(guarded.outcome, Outcome::Ok, "{:?}", guarded.detail);
    assert_eq!(records(&guarded).len(), 1, "the other record is kept");

    let unguarded = call(&module, "log_lines_strict", &batch, None);
    assert_eq!(unguarded.outcome, Outcome::ScriptFailed, "{:?}", unguarded.detail);
    assert!(unguarded.output.is_none());
}

/// Base64 with padding (RFC 4648 section 4), for the batches of this test.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[test]
fn full_batch_within_bounds() {
    // The receiver's ceiling: 500 messages (SPEC-stream-receiver), 1 400 octets each.
    let module = receiver();
    let mut payload = vec![2u8];
    payload.extend((0..1399).map(|i| (i % 251) as u8));
    let data = base64(&payload);
    let value = json!({
        "data": data, "listener": "push-udp", "transport": "udp",
        "sender": "192.0.2.1", "received_at": "2026-12-10T08:30:00.000Z"
    })
    .to_string();
    let batch = Collected {
        items: (0..500).map(|_| Item::text(value.clone())).collect(),
        stream: Some(json!({ "epoch": "1-1", "first": 1, "last": 500 })),
        ..Collected::default()
    };
    let size: usize = batch.items.iter().map(|i| i.value.len()).sum();
    let started = Instant::now();
    let done = call(&module, "samples", &batch, Some(&json!({ "width": 2 })));
    let elapsed = started.elapsed();
    // The bounds are those of SPEC-module-runtime, unchanged: if this ends in
    // `script_timeout` or `script_memory_exceeded`, the time and the size are in the message.
    assert_eq!(done.outcome, Outcome::Ok, "{size} octets of items in {elapsed:?}: {:?}", done.detail);
    assert_eq!(records(&done).len(), 500);
}

#[test]
fn pulled_event_dataset() {
    let module = receiver();
    let done = call(&module, "recent_events", &recorded("recent_events.json"), None);
    assert_eq!(done.outcome, Outcome::Ok, "{:?}", done.detail);
    let found = records(&done);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|r| r["dataset"] == json!("example_pulled_event")));
}

#[test]
fn example_receiver_module_tests_pass() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_portulan"))
        .args(["module", "test"])
        .arg(receiver_dir())
        .output()
        .expect("run the portulan binary");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{text}");
    let passed = text.lines().filter(|l| l.starts_with("PASS ")).count();
    assert!(passed >= 5, "{passed} tests passed: {text}");
    assert!(text.lines().any(|l| l.starts_with("PASS ") && l.contains("two batches")), "{text}");
    assert!(!text.contains("FAIL"), "{text}");
}

#[test]
fn static_check_stream_findings() {
    let manifest = listen_manifest(good_request(), good_touches());
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", &manifest, Some(PUSHED));
    assert!(static_check(&dir).is_empty(), "{:?}", static_check(&dir));
    fs::remove_file(dir.join("testdata/pushed.json")).expect("remove");
    let findings = static_check(&dir);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].code, "collection_without_recorded_answer");
    assert!(findings[0].detail.contains("pushed"), "{}", findings[0].detail);
}

/// The fenced block of `docs/modules.md` that starts with ```` ```yaml manifest: <name> ````.
fn doc_block(name: &str) -> String {
    let text = fs::read_to_string(repo_dir().join("docs/modules.md")).expect("docs/modules.md exists");
    let opening = format!("```yaml manifest: {name}");
    let mut inside = false;
    let mut out = String::new();
    for line in text.lines() {
        if inside {
            if line.trim_end() == "```" {
                return out;
            }
            out.push_str(line);
            out.push('\n');
        } else if line.trim_end() == opening {
            inside = true;
        }
    }
    panic!("no block `{name}` in docs/modules.md");
}

#[test]
fn documented_listen_example_loads() {
    let manifest = Manifest::from_yaml(&doc_block("example_receiver_doc")).unwrap_or_else(|r| panic!("{r}"));
    assert!(manifest.collections.iter().any(|c| c.is_listen()));
    assert!(!manifest.touches.listens.is_empty());
    assert!(manifest.collections.iter().any(|c| c.returns.datasets.iter().any(|d| d.event.is_some())));

    let section = doc_section("Pushed streams and events");
    for word in [
        "listen",
        "touches.listens",
        "event",
        "keep_for",
        "input.stream",
        "input.state",
        "Base64",
        "host.untrusted",
    ] {
        assert!(section.contains(word), "the section lacks `{word}`");
    }
}
