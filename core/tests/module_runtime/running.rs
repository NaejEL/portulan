//! Running a collection: mappings, the bounded engine, the host API, requests and
//! output validation (AC13, AC15 to AC20, AC31, AC36, AC40).

use super::common::*;
use portulan_core::CollectorOutput;
use portulan_core::module::testrunner::load_recorded;
use portulan_core::module::{
    Answer, Call, Collected, CollectionRunner, Item, Outcome, ParamValue, Parameters, Sample,
    SharedRunner, load_dir, run_collection,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn doc(call: &Call) -> Value {
    serde_json::to_value(call.output.as_ref().expect("the call has an output")).expect("serialise")
}

fn name_text(call: &Call) -> String {
    doc(call)
        .pointer("/entities/0/name/untrusted_text")
        .and_then(Value::as_str)
        .expect("the entity has a name")
        .to_owned()
}

fn outcome(call: &Call) -> &'static str {
    call.outcome.as_str()
}

fn envelopes(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            if map.contains_key("untrusted_text") {
                out.push(value.clone());
            }
            map.values().for_each(|v| envelopes(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| envelopes(v, out)),
        _ => {}
    }
}

/// A document returned with the value of `expr` as the entity's name.
fn carrying(expr: &str) -> String {
    format!(
        "return {{ entities: [{{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(JSON.stringify({expr})) }}] }};"
    )
}

/// The value of an expression, evaluated inside a script.
fn probe(expr: &str) -> Value {
    let built = scripted(&carrying(expr));
    let call = run_text(&built.module, "served", "x", &runner());
    assert_eq!(outcome(&call), "ok", "{expr}: {:?}", call.detail);
    serde_json::from_str(&name_text(&call)).expect("the probe is JSON")
}

fn params(pairs: &[(&str, ParamValue)]) -> Parameters {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
}

fn text_param(value: &str) -> ParamValue {
    ParamValue::Text(value.to_owned())
}

#[test]
fn mapping_produces_collector_output() {
    let module = load_dir(&example_dir()).expect("the example loads");
    let runner = runner();
    let shared: SharedRunner = runner.clone();
    let provenance = json!({ "module": "example_appliance", "collection": "system" });
    for file in ["system_full.json", "system_partial.json"] {
        let own = load_recorded(&example_dir(), file).expect("recorded answer");
        let call = run_collection(&module, "system", &own, &Parameters::new(), &shared, AT);
        assert_eq!(outcome(&call), "ok", "{file}: {:?}", call.detail);
        let written = doc(&call);
        let back: CollectorOutput = portulan_core::from_str(&written.to_string()).expect("strict deserialiser");
        assert_eq!(serde_json::to_value(&back).expect("serialise"), written);
        let mut found = Vec::new();
        envelopes(&written, &mut found);
        assert!(!found.is_empty());
        for envelope in found {
            assert_eq!(envelope["provenance"], provenance, "{file}");
        }
        assert_eq!(written.pointer("/entities/0/coverage"), Some(&json!("module_in_read")));
    }
    // A pointer that resolves to nothing: the measure is absent and listed.
    let own = load_recorded(&example_dir(), "system_partial.json").expect("recorded answer");
    let call = run_collection(&module, "system", &own, &Parameters::new(), &shared, AT);
    let written = doc(&call);
    assert!(written.pointer("/entities/0/measures").is_none());
    let listed = written.pointer("/entities/0/not_provided").and_then(Value::as_array).expect("not_provided");
    assert!(listed.contains(&json!("measures.cpu.load")));
    // A pointer that resolves to a non-number for a measure.
    let call = run_collection(
        &module,
        "system",
        &Collected::text(json!({ "hostname": "unit01.example", "load": "high" }).to_string()),
        &Parameters::new(),
        &shared,
        AT,
    );
    assert_eq!(outcome(&call), "input_invalid");
    assert!(call.output.is_none());
    assert!(runner.borrow().requests().is_empty(), "a mapping never requests");
}

const SWITCH: &str = r#"
const mode = input.text.untrusted_text;
if (mode === "loop") { while (true) {} }
if (mode === "grow") { const a = []; for (;;) { a.push(new Array(10000).fill(1)); } }
if (mode === "recurse") { const f = function () { return f() + 1; }; return f(); }
if (mode === "regex") { /(a+)+$/.test("a".repeat(40) + "b"); }
if (mode === "fake") { throw new Error("out of memory"); }
if (mode === "forge") { try { f(); function f() { f(); } } catch (e) { throw new e.constructor("out of memory"); } }
return "#;

#[test]
fn script_bounds_hold() {
    let body = format!("{SWITCH}{VALID};");
    let built = scripted(&body);
    let runner = runner();
    let within = Duration::from_secs(3);
    for (mode, want) in [
        ("loop", "script_timeout"),
        ("grow", "script_memory_exceeded"),
        ("recurse", "script_failed"),
        ("regex", "script_timeout"),
        // A script cannot fake the outcome of an exhausted heap by throwing its message.
        ("fake", "script_failed"),
        ("forge", "script_failed"),
    ] {
        let started = Instant::now();
        let call = run_text(&built.module, "served", mode, &runner);
        assert_eq!(outcome(&call), want, "{mode}: {:?}", call.detail);
        if want == "script_timeout" {
            assert!(started.elapsed() < within, "{mode} took {:?}", started.elapsed());
        }
        let after = run_text(&built.module, "served", "fine", &runner);
        assert_eq!(outcome(&after), "ok", "after {mode}: {:?}", after.detail);
    }
}

#[test]
fn script_state_does_not_persist() {
    let built = scripted(
        "const before = typeof globalThis.leak; globalThis.leak = \"set\"; return { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(before) }] };",
    );
    let runner = runner();
    for _ in 0..2 {
        let call = run_text(&built.module, "served", "x", &runner);
        assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
        assert_eq!(name_text(&call), "undefined");
    }
}

#[test]
fn script_globals_are_the_documented_list() {
    let mut documented = doc_bullets("Globals");
    documented.sort();
    assert!(!documented.is_empty(), "docs/modules.md lists the globals");
    let actual: Vec<String> = serde_json::from_value(probe("Object.getOwnPropertyNames(globalThis).sort()")).expect("list");
    assert_eq!(actual, documented);

    let types = probe(
        "[typeof require, typeof print, typeof console, typeof std, typeof os, typeof fetch, typeof setTimeout, typeof XMLHttpRequest, typeof Math.random]",
    );
    assert_eq!(types, json!(vec!["undefined"; 9]));

    // A static import does not compile.
    let temp = Temp::new();
    let script = format!("import x from \"y\";\n{}", script_of("return null;"));
    let dir = make_module(temp.path(), "built", &base_manifest("built"), Some(&script));
    assert_eq!(refusal_of(&dir), portulan_core::module::RefusalCode::ScriptDoesNotCompile);

    // A dynamic import loads nothing and ends the call.
    let built = scripted(&format!("import(\"x\");\n{}", carrying("1")));
    let call = run_text(&built.module, "served", "x", &runner());
    assert_eq!(outcome(&call), "script_failed", "{:?}", call.detail);

    // The clock is the instant of the collection.
    let ms = 1_796_891_400_000_i64;
    assert_eq!(probe("[Date.now(), new Date().getTime()]"), json!([ms, ms]));
}

#[test]
fn host_api_is_the_closed_list() {
    let mut keys: Vec<String> = serde_json::from_value(probe("Object.keys(host).sort()")).expect("list");
    keys.sort();
    assert_eq!(keys, ["collect", "collected_at", "collection", "module", "untrusted"]);
    assert_eq!(probe("Object.isFrozen(host)"), json!(true));
    assert_eq!(
        probe("host.untrusted(\"x\")"),
        json!({ "untrusted_text": "x", "provenance": { "module": "built", "collection": "served" } })
    );
    assert_eq!(probe("[host.module, host.collection, host.collected_at]"), json!(["built", "served", AT]));
    let built = scripted(&carrying("1"));
    let runner = runner();
    let call = run_text(&built.module, "served", "x", &runner);
    assert_eq!(outcome(&call), "ok");
    assert!(runner.borrow().requests().is_empty(), "only host.collect reaches the runner");
}

/// A module whose `served` function evaluates the text it receives and returns the
/// result as the entity's name.
fn scenarios() -> Built {
    scripted(
        "const r = eval(input.text.untrusted_text); return { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(JSON.stringify(r === undefined ? null : r)) }] };",
    )
}

fn scenario(built: &Built, runner: &Rc<RefCell<portulan_core::module::ArrangedRunner>>, source: &str) -> Call {
    run_text(&built.module, "served", source, runner)
}

fn arranged_other(runner: &Rc<RefCell<portulan_core::module::ArrangedRunner>>, answer: Answer) {
    runner
        .borrow_mut()
        .arrange("other", params(&[("node", text_param("abc")), ("count", ParamValue::Integer(3))]), answer);
}

const OTHER: &str = "host.collect(\"other\", { node: \"abc\", count: 3 })";

#[test]
fn host_collect_requests_declared_collections() {
    let built = scenarios();
    let runner = runner();

    // Declared only, also inside try/catch.
    for source in [
        "host.collect(\"nope\", {})".to_owned(),
        "(function () { try { return host.collect(\"nope\", {}); } catch (e) { return \"caught\"; } })()".to_owned(),
    ] {
        let call = scenario(&built, &runner, &source);
        assert_eq!(outcome(&call), "request_undeclared", "{source}");
    }
    assert!(runner.borrow().requests().is_empty());

    // A caught fault still ends the call: a valid request made after it never reaches
    // the runner, though the engine polls its interrupt handler only now and then.
    arranged_other(&runner, Answer::Collected(Collected::text("{\"k\": 1}")));
    for source in [
        format!("(function () {{ try {{ host.collect(\"nope\", {{}}); }} catch (e) {{}} {OTHER}; return 1; }})()"),
        format!("(function () {{ try {{ host.collect(\"other\", {{}}); }} catch (e) {{}} {OTHER}; return 1; }})()"),
    ] {
        let call = scenario(&built, &runner, &source);
        let want = if source.contains("\"nope\"") { "request_undeclared" } else { "request_parameters_invalid" };
        assert_eq!(outcome(&call), want, "{source}");
        assert!(runner.borrow().requests().is_empty(), "the runner recorded a request after a caught fault");
    }

    // Parameters are checked first.
    for source in [
        "host.collect(\"other\", { node: \"abc\", count: 1, extra: 1 })",
        "host.collect(\"other\", { node: \"abc\" })",
        "host.collect(\"other\", { node: \"abc\", count: \"1\" })",
        "host.collect(\"other\", { node: \"abc\", count: 1.5 })",
        "host.collect(\"other\", { node: \"abc\", count: 9007199254740992 })",
        "host.collect(\"other\", { node: \"ABC\", count: 1 })",
        "host.collect(\"other\", { node: \"abc\", count: 1 }.__proto__ = [])",
        "host.collect(\"other\", [])",
        "host.collect(\"other\", null)",
        "host.collect(\"other\", \"x\")",
        "host.collect(\"other\")",
        "(function () { try { return host.collect(\"other\", { node: 1, count: 1 }); } catch (e) { return 1; } })()",
    ] {
        let call = scenario(&built, &runner, source);
        assert_eq!(outcome(&call), "request_parameters_invalid", "{source}: {:?}", call.detail);
    }
    assert!(runner.borrow().requests().is_empty());

    // What reaches the runner, and what comes back as data.
    arranged_other(&runner, Answer::Collected(Collected::text("{\"k\": 1}")));
    let call = scenario(&built, &runner, OTHER);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let got: Value = serde_json::from_str(&name_text(&call)).expect("json");
    let envelope = |text: &str| json!({ "untrusted_text": text, "provenance": { "module": "built", "collection": "served" } });
    assert_eq!(got["outcome"], "collected");
    assert_eq!(got["text"], envelope("{\"k\": 1}"));
    assert_eq!(got["json"], json!({ "k": 1 }));
    assert_eq!(
        runner.borrow().requests(),
        [("other".to_owned(), params(&[("node", text_param("abc")), ("count", ParamValue::Integer(3))]))]
    );
    for (answer, want) in [
        (Answer::Refused { code: "policy_refused".to_owned() }, json!({ "outcome": "refused", "code": "policy_refused" })),
        (Answer::Failed { code: "boom".to_owned() }, json!({ "outcome": "failed", "code": "boom" })),
        (Answer::Collected(Collected::text("{")), json!({ "outcome": "failed", "code": "input_invalid" })),
        (Answer::Collected(Collected::text("{\"a\":1,\"a\":2}")), json!({ "outcome": "failed", "code": "input_invalid" })),
        (
            Answer::Collected(Collected::text(" ".repeat(8 * 1024 * 1024 + 1))),
            json!({ "outcome": "failed", "code": "answer_too_large" }),
        ),
        (Answer::Refused { code: "Bad Code".to_owned() }, json!({ "outcome": "failed", "code": "answer_invalid" })),
        (Answer::Failed { code: String::new() }, json!({ "outcome": "failed", "code": "answer_invalid" })),
        (Answer::Failed { code: "a".repeat(65) }, json!({ "outcome": "failed", "code": "answer_invalid" })),
    ] {
        arranged_other(&runner, answer);
        let call = scenario(&built, &runner, OTHER);
        assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
        let got: Value = serde_json::from_str(&name_text(&call)).expect("json");
        assert_eq!(got, want);
    }

    // No script of the requested collection runs.
    runner.borrow_mut().arrange("second", Parameters::new(), Answer::Collected(Collected::text("x")));
    let call = scenario(
        &built,
        &runner,
        "(function () { const r = host.collect(\"second\", {}); return [r.outcome, typeof globalThis.sentinel]; })()",
    );
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    assert_eq!(name_text(&call), "[\"collected\",\"undefined\"]");

    // Bounded count, the wait for an answer, and a mapping that never requests.
    bounded_in_count_and_in_time();
}

/// A parameter pattern that backtracks without end is checked in the script's own time:
/// a script that keeps requesting ends in `script_timeout`, not after 100 checks.
fn pattern_checks_count_against_the_time_limit() {
    let mut manifest = base_manifest("built");
    manifest["collections"][2]["parameters"][0]["pattern"] = json!("^(a+)+$");
    let script = script_of(
        "for (;;) { try { host.collect(\"other\", { node: \"a\".repeat(40) + \"b\", count: 1 }); } catch (e) {} }",
    );
    let built = build("built", &manifest, &script);
    let started = Instant::now();
    let call = run_text(&built.module, "served", "x", &runner());
    assert_eq!(outcome(&call), "script_timeout", "{:?}", call.detail);
    assert!(started.elapsed() < Duration::from_secs(3), "took {:?}", started.elapsed());
}

fn bounded_in_count_and_in_time() {
    pattern_checks_count_against_the_time_limit();
    let built = scenarios();
    let runner = runner();
    runner.borrow_mut().arrange("second", Parameters::new(), Answer::Collected(Collected::text("x")));
    let call = scenario(&built, &runner, "(function () { for (;;) { host.collect(\"second\", {}); } })()");
    assert_eq!(outcome(&call), "request_limit_exceeded");
    assert_eq!(runner.borrow().requests().len(), 100);

    // The wait for an answer does not count against the script's time.
    struct Slow(Duration);
    impl CollectionRunner for Slow {
        fn run(&mut self, _: &str, _: &Parameters) -> Answer {
            std::thread::sleep(self.0);
            Answer::Collected(Collected::text("x"))
        }
    }
    let slow: SharedRunner = Rc::new(RefCell::new(Slow(Duration::from_millis(2500))));
    let run = |source: &str| run_collection(&built.module, "served", &Collected::text(source), &Parameters::new(), &slow, AT);
    let call = run("(function () { host.collect(\"second\", {}); return 1; })()");    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let started = Instant::now();
    let call = run("(function () { host.collect(\"second\", {}); while (true) {} })()");
    assert_eq!(outcome(&call), "script_timeout");
    assert!(started.elapsed() < Duration::from_millis(2500 + 2000 + 1000), "took {:?}", started.elapsed());

    // A mapping never requests.
    let module = load_dir(&example_dir()).expect("loads");
    let own = load_recorded(&example_dir(), "system_full.json").expect("recorded");
    let quiet = super::common::runner();
    let shared: SharedRunner = quiet.clone();
    let call = run_collection(&module, "system", &own, &Parameters::new(), &shared, AT);
    assert_eq!(outcome(&call), "ok");
    assert!(quiet.borrow().requests().is_empty());
}

#[test]
fn outcomes_are_the_closed_list() {
    let got: BTreeSet<&str> = Outcome::ALL.iter().map(|o| o.as_str()).collect();
    let want: BTreeSet<&str> = [
        "ok",
        "input_invalid",
        "output_invalid",
        "script_failed",
        "script_timeout",
        "script_memory_exceeded",
        "request_undeclared",
        "request_parameters_invalid",
        "request_limit_exceeded",
        "answer_truncated",
        "answer_timed_out",
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want);
    assert_eq!(Outcome::ALL.len(), want.len());
}

fn entity(extra: &str) -> String {
    format!("return {{ entities: [{{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(\"n\"){extra} }}] }};")
}

#[test]
fn script_output_validated() {
    let other_provenance = |module: &str, collection: &str| {
        format!(
            "return {{ entities: [{{ type: \"equipment\", coverage: \"module_in_read\", name: {{ untrusted_text: \"n\", provenance: {{ module: \"{module}\", collection: \"{collection}\" }} }} }}] }};"
        )
    };
    let cases: Vec<(&str, String)> = vec![
        ("a bare string", "return { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: \"plain\" }] };".to_owned()),
        ("another module", other_provenance("other", "served")),
        ("another collection", other_provenance("built", "second")),
        ("an undeclared measure", entity(", measures: [{ name: \"no.such\", value: 1, unit: \"1\" }]")),
        ("another unit", entity(", measures: [{ name: \"x.y\", value: 1, unit: \"By\" }]")),
        ("an undeclared state", entity(", states: [{ name: \"zzz\", type: \"word\", value: \"a\" }]")),
        ("an undeclared word", entity(", states: [{ name: \"mode\", type: \"word\", value: \"zzz\" }]")),
        ("an undeclared dataset", entity(", records: [{ dataset: \"zzz\", fields: {} }]")),
        ("an undeclared scheme", entity(", identifiers: [{ scheme: \"zzz\", value: host.untrusted(\"1\") }]")),
        (
            "an undeclared link type",
            "return { entities: [{ type: \"equipment\", key: \"a\", coverage: \"module_in_read\", name: host.untrusted(\"n\") }, { type: \"equipment\", key: \"b\", coverage: \"module_in_read\", name: host.untrusted(\"m\") }], links: [{ type: \"zzz\", from: \"a\", to: \"b\" }] };".to_owned(),
        ),
        (
            "a measure that only a requested collection declares",
            format!("host.collect(\"second\", {{}});\n{}", entity(", measures: [{ name: \"only.second\", value: 1, unit: \"1\" }]")),
        ),
        (
            "a type with no declared coverage",
            "return { entities: [{ type: \"service\", coverage: \"module_in_read\", name: host.untrusted(\"n\") }] };".to_owned(),
        ),
        (
            "another coverage",
            "return { entities: [{ type: \"equipment\", coverage: \"declared\", name: host.untrusted(\"n\") }] };".to_owned(),
        ),
        ("an extra key of the document", format!("{} ", entity("")).replace("] };", "], extra: 1 };")),
        ("an extra key of an entity", entity(", zzz: 1")),
        ("undefined", entity(", measures: [{ name: \"x.y\", value: undefined, unit: \"1\" }]")),
        ("a function", entity(", measures: [{ name: \"x.y\", value: function () {}, unit: \"1\" }]")),
        ("NaN", entity(", measures: [{ name: \"x.y\", value: NaN, unit: \"1\" }]")),
        ("Infinity", entity(", measures: [{ name: \"x.y\", value: Infinity, unit: \"1\" }]")),
        ("a BigInt", entity(", measures: [{ name: \"x.y\", value: 1n, unit: \"1\" }]")),
        ("a cycle", format!("const o = {{}}; o.self = o;\n{}", entity(", measures: [o]"))),
        ("a Promise", format!("return Promise.resolve({VALID});")),
        ("not an object", "return 5;".to_owned()),
        ("nothing", "return undefined;".to_owned()),
    ];
    let runner = runner();
    runner.borrow_mut().arrange("second", Parameters::new(), Answer::Collected(Collected::text("x")));
    for (what, body) in cases {
        let built = scripted(&body);
        let call = run_text(&built.module, "served", "x", &runner);
        assert_eq!(outcome(&call), "output_invalid", "{what}: {:?}", call.detail);
        assert!(call.output.is_none(), "{what}: no partial output");
    }

    let built = scripted(&format!("return {VALID};"));
    let call = run_text(&built.module, "served", "x", &runner);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let want = json!({
        "module": "built",
        "collection": "served",
        "collected_at": AT,
        "entities": [{
            "type": "equipment",
            "coverage": "module_in_read",
            "name": { "untrusted_text": "n", "provenance": { "module": "built", "collection": "served" } },
            "measures": [{ "name": "x.y", "value": 1, "unit": "1" }]
        }]
    });
    assert!(same(&doc(&call), &want), "{} != {want}", doc(&call));
}

#[test]
fn invalid_input_never_reaches_script() {
    let mut manifest = base_manifest("built");
    manifest["collections"][0]["decode"] = json!("json");
    let script = script_of(&format!("host.collect(\"second\", {{}}); return {VALID};"));
    let built = build("built", &manifest, &script);
    let runner = runner();
    runner.borrow_mut().arrange("second", Parameters::new(), Answer::Collected(Collected::text("x")));
    for input in ["not json", "{\"a\": 1, \"a\": 2}", "{", "", "[1,] "] {
        let call = run_text(&built.module, "served", input, &runner);
        assert_eq!(outcome(&call), "input_invalid", "{input}");
        assert!(runner.borrow().requests().is_empty(), "the function ran on {input}");
    }
    let call = run_text(&built.module, "served", "{}", &runner);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    assert_eq!(runner.borrow().requests().len(), 1, "the function ran on valid input");
}

fn with_parameters() -> Built {
    let mut manifest = base_manifest("built");
    manifest["collections"][0]["parameters"] = json!([
        { "name": "node", "type": "string", "pattern": "^[a-z]{1,8}$" },
        { "name": "count", "type": "integer" }
    ]);
    let script = script_of(
        "const got = input.parameters.node === undefined ? null : host.collect(\"other\", { node: input.parameters.node, count: input.parameters.count });\nreturn { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(JSON.stringify({ input: input, got: got })) }] };",
    );
    build("built", &manifest, &script)
}

#[test]
fn script_input_carries_parameters_and_items() {
    let built = with_parameters();
    let runner = runner();
    let shared: SharedRunner = runner.clone();
    let env = |text: &str| json!({ "untrusted_text": text, "provenance": { "module": "built", "collection": "served" } });
    let given = params(&[("node", text_param("abc")), ("count", ParamValue::Integer(3))]);
    let two = Collected {
        items: vec![
            Item { value: "1".to_owned(), path: Some("/p/a".to_owned()) },
            Item::text("2"),
        ],
        ..Collected::default()
    };
    arranged_other(&runner, Answer::Collected(two.clone()));
    let call = run_collection(&built.module, "served", &two, &given, &shared, AT);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let seen: Value = serde_json::from_str(&name_text(&call)).expect("json");
    let items = json!([{ "value": env("1"), "path": env("/p/a") }, { "value": env("2") }]);
    assert_eq!(seen["input"]["items"], items);
    assert_eq!(seen["input"]["parameters"], json!({ "node": "abc", "count": 3 }));
    assert!(seen["input"].get("text").is_none(), "no text with two items");
    assert!(seen["input"].get("json").is_none());
    assert_eq!(seen["got"]["items"], items);
    assert!(seen["got"].get("text").is_none());

    // One item gives `text`; none gives `items: []`, and is not a failure.
    let one = Collected::text("1");
    arranged_other(&runner, Answer::Collected(one.clone()));
    let call = run_collection(&built.module, "served", &one, &given, &shared, AT);
    let seen: Value = serde_json::from_str(&name_text(&call)).expect("json");
    assert_eq!(seen["input"]["text"], env("1"));
    assert_eq!(seen["got"]["text"], env("1"));
    assert_eq!(seen["got"]["json"], json!(1));
    let none = Collected::default();
    arranged_other(&runner, Answer::Collected(none.clone()));
    let call = run_collection(&built.module, "served", &none, &given, &shared, AT);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let seen: Value = serde_json::from_str(&name_text(&call)).expect("json");
    assert_eq!(seen["input"]["items"], json!([]));
    assert!(seen["input"].get("text").is_none());

    // No parameters declared: `{}`.
    let plain = scripted(&carrying("input.parameters"));
    let call = run_text(&plain.module, "served", "x", &runner);
    assert_eq!(name_text(&call), "{}");

    // A value that does not match the declaration is refused before the script runs.
    for bad in [
        params(&[("node", text_param("abc"))]),
        params(&[("node", text_param("ABC")), ("count", ParamValue::Integer(1))]),
        params(&[("node", ParamValue::Integer(1)), ("count", ParamValue::Integer(1))]),
        Parameters::new(),
    ] {
        let call = run_collection(&built.module, "served", &one, &bad, &shared, AT);
        assert_eq!(outcome(&call), "request_parameters_invalid");
    }
}

#[test]
fn result_flags_reach_the_script_as_decided() {
    let built = with_parameters();
    let runner = runner();
    let shared: SharedRunner = runner.clone();
    let given = params(&[("node", text_param("abc")), ("count", ParamValue::Integer(3))]);
    let own = Collected::text("x");
    let seen_of = |call: &Call| -> Value { serde_json::from_str(&name_text(call)).expect("json") };

    for (flagged, code) in [
        (Collected { truncated: true, ..Collected::text("cut") }, "answer_truncated"),
        (Collected { timed_out: true, ..Collected::text("late") }, "answer_timed_out"),
    ] {
        arranged_other(&runner, Answer::Collected(flagged));
        let call = run_collection(&built.module, "served", &own, &given, &shared, AT);
        assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
        assert_eq!(seen_of(&call)["got"], json!({ "outcome": "failed", "code": code }));
    }

    // The collection's own request cut or timed out: the function is not called.
    runner.borrow_mut().arrange("second", Parameters::new(), Answer::Collected(Collected::text("x")));
    let watching = scripted(&format!("host.collect(\"second\", {{}}); return {VALID};"));
    let shared_watch: SharedRunner = runner.clone();
    let before = runner.borrow().requests().len();
    for (flagged, want) in [
        (Collected { truncated: true, ..Collected::text("cut") }, "answer_truncated"),
        (Collected { timed_out: true, ..Collected::text("late") }, "answer_timed_out"),
    ] {
        let call = run_collection(&watching.module, "served", &flagged, &Parameters::new(), &shared_watch, AT);
        assert_eq!(outcome(&call), want);
    }
    assert_eq!(runner.borrow().requests().len(), before, "the function did not run");

    // The exit code is an integer, present only when the executor gave one.
    let with_code = Collected { exit_code: Some(3), ..Collected::text("x") };
    arranged_other(&runner, Answer::Collected(Collected { exit_code: Some(5), ..Collected::text("1") }));
    let call = run_collection(&built.module, "served", &with_code, &given, &shared, AT);
    assert_eq!(outcome(&call), "ok", "a non-zero exit code is not a failure: {:?}", call.detail);
    let seen = seen_of(&call);
    assert_eq!(seen["input"]["exit_code"], json!(3));
    assert_eq!(seen["got"]["exit_code"], json!(5));
    arranged_other(&runner, Answer::Collected(Collected::text("1")));
    let call = run_collection(&built.module, "served", &own, &given, &shared, AT);
    let seen = seen_of(&call);
    assert!(seen["input"].get("exit_code").is_none());
    assert!(seen["got"].get("exit_code").is_none());

    // A sample reaches the script and is not turned into a failure.
    let sampled = Collected {
        sample: Some(Sample { events: 2, discarded: 1, ended_by: "count".to_owned() }),
        ..Collected::text("1")
    };
    arranged_other(&runner, Answer::Collected(sampled.clone()));
    let call = run_collection(&built.module, "served", &sampled, &given, &shared, AT);
    assert_eq!(outcome(&call), "ok", "{:?}", call.detail);
    let seen = seen_of(&call);
    let want = json!({ "events": 2, "discarded": 1, "ended_by": "count" });
    assert_eq!(seen["input"]["sample"], want);
    assert_eq!(seen["got"]["sample"], want);
}
