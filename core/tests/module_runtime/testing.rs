//! `portulan module test`: the subcommand, the test API and the production path
//! (AC21 to AC24, AC35).

use super::common::*;
use portulan_core::module::manifest::Served;
use portulan_core::module::testrunner::load_recorded;
use portulan_core::module::{Answer, Parameters, SharedRunner, load_dir, run_collection, test_module};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn portulan(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_portulan"))
        .args(["module", "test"])
        .arg(dir)
        .output()
        .expect("run the portulan binary")
}

fn lines_of(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout).lines().map(str::to_owned).collect()
}

/// A module of the test's own: the evaluating script, one test file.
fn module_with_tests(temp: &Temp, tests: &str) -> std::path::PathBuf {
    let script = script_of(
        "const r = eval(input.text.untrusted_text); return { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(JSON.stringify(r === undefined ? null : r)) }] };",
    );
    let dir = make_module(temp.path(), "built", &base_manifest("built"), Some(&script));
    write(&dir.join("tests/main.test.js"), tests);
    dir
}

/// The run of a module in this process: the exit status and the printed lines.
fn run_in_process(dir: &Path) -> (bool, Vec<String>) {
    let mut out = Vec::new();
    let passed = test_module(dir, &mut out);
    let text = String::from_utf8(out).expect("the output is UTF-8");
    (passed, text.lines().map(str::to_owned).collect())
}

fn digest(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("read") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                out.insert(format!("{}/", path.strip_prefix(root).expect("prefix").display()), Vec::new());
                walk(root, &path, out);
            } else {
                out.insert(path.strip_prefix(root).expect("prefix").display().to_string(), fs::read(&path).expect("read"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn module_test_subcommand_passes_example() {
    let before = digest(&example_dir());
    let output = portulan(&example_dir());
    let lines = lines_of(&output);
    assert!(output.status.success(), "{lines:#?}\n{}", String::from_utf8_lossy(&output.stderr));
    let passed = lines.iter().filter(|l| l.starts_with("PASS ")).count();
    assert!(passed >= 5, "{lines:#?}");
    assert!(lines.iter().all(|l| !l.starts_with("FAIL")), "{lines:#?}");
    let last = lines.last().expect("a last line");
    assert_eq!(last, &format!("module test: PASS ({passed} tests)"));
    assert_eq!(digest(&example_dir()), before, "the run leaves the module untouched");
}

#[test]
fn module_test_subcommand_reports_failures() {
    // A failing assertion, a throwing test and a looping one.
    let temp = Temp::new();
    let dir = module_with_tests(
        &temp,
        "test(\"fails\", (t) => { t.equal(1, 2, \"numbers\"); });\n\
         test(\"throws\", (t) => { throw new Error(\"boom\"); });\n\
         test(\"loops\", (t) => { while (true) {} });\n\
         test(\"passes\", (t) => { t.assert(true, \"fine\"); });\n\
         test(\"escape \\u001b[31m in a name\", (t) => { t.fail(\"x\"); });\n",
    );
    let started = Instant::now();
    let output = portulan(&dir);
    let elapsed = started.elapsed();
    let lines = lines_of(&output);
    assert!(!output.status.success(), "{lines:#?}");
    for name in ["fails", "throws", "loops"] {
        assert!(lines.iter().any(|l| l.starts_with(&format!("FAIL {name}"))), "{name}: {lines:#?}");
    }
    assert!(lines.iter().any(|l| l.starts_with("FAIL loops: script_timeout")), "{lines:#?}");
    assert!(lines.iter().any(|l| l == "PASS passes"), "{lines:#?}");
    assert!(elapsed < Duration::from_secs(10) + Duration::from_secs(1) + Duration::from_secs(4), "{elapsed:?}");
    assert_eq!(lines.last().map(String::as_str), Some("module test: FAIL (4 of 5 failed)"));
    let raw = String::from_utf8_lossy(&output.stdout);
    assert!(
        raw.chars().all(|c| c == '\n' || !c.is_control()),
        "no control character reaches the output: {raw:?}"
    );
    assert!(lines.iter().any(|l| l.starts_with("FAIL escape ")));

    // A refused module.
    let empty = Temp::new();
    let refused = empty.path().join("nothing");
    fs::create_dir_all(&refused).expect("mkdir");
    let output = portulan(&refused);
    assert!(!output.status.success());
    assert!(lines_of(&output).iter().any(|l| l == "REFUSED manifest_missing"), "{:?}", lines_of(&output));

    // A module with no test.
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", &base_manifest("built"), Some(&script_of("return null;")));
    let output = portulan(&dir);
    assert!(!output.status.success());
    assert_eq!(lines_of(&output).last().map(String::as_str), Some("module test: FAIL (no tests)"));

    // A missing argument is a usage error, not a pass.
    let output = Command::new(env!("CARGO_BIN_EXE_portulan")).output().expect("run");
    assert!(!output.status.success());
}

#[test]
fn module_folders_that_are_links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let sentinel = "SENTINEL-4d1e7a";
    let temp = Temp::new();
    let outside = temp.path().join("outside");
    let answer = json!({
        "about": { "collection": "served", "synthesised": true, "source": "Invented by a test." },
        "text": sentinel
    });
    write(&outside.join("testdata/leak.json"), &answer.to_string());
    write(
        &outside.join("tests/outside.test.js"),
        &format!("test(\"outside {sentinel}\", (t) => {{ t.assert(true, \"fine\"); }});\n"),
    );

    // A `testdata/` that is a link to another folder: not read by the static checks, and
    // not by `t.collect`.
    let dir = module_with_tests(
        &temp,
        "test(\"reads\", (t) => { t.collect(\"served\", { testdata: \"leak.json\" }); });\n",
    );
    fs::remove_dir_all(dir.join("testdata")).expect("remove");
    symlink(outside.join("testdata"), dir.join("testdata")).expect("symlink");
    let findings = portulan_core::module::static_check(&dir);
    assert!(findings.iter().all(|f| !f.detail.contains(sentinel)), "{findings:?}");
    assert!(
        findings.iter().any(|f| f.code == "collection_without_recorded_answer"),
        "the linked folder holds nothing: {findings:?}"
    );
    let (passed, lines) = run_in_process(&dir);
    assert!(!passed);
    assert!(lines.iter().any(|l| l.starts_with("FAIL reads") && l.contains("testdata_missing")), "{lines:#?}");
    assert!(lines.iter().all(|l| !l.contains(sentinel)), "{lines:#?}");

    // A `tests/` that is a link to another folder: its files are not run.
    let other = Temp::new();
    let dir = make_module(other.path(), "built", &base_manifest("built"), Some(&script_of("return null;")));
    symlink(outside.join("tests"), dir.join("tests")).expect("symlink");
    let (passed, lines) = run_in_process(&dir);
    assert!(!passed);
    assert!(lines.iter().all(|l| !l.starts_with("PASS")), "{lines:#?}");
    assert_eq!(lines.last().map(String::as_str), Some("module test: FAIL (no tests)"));
}

const OTHER_JS: &str = "'host.collect(\"other\", { node: \"abc\", count: 3 })'";

fn api_tests(globals: &[String]) -> String {
    let mut all = globals.to_vec();
    all.push("test".to_owned());
    all.sort();
    format!(
        r#"
const run = (t, source) => t.collect("served", {{ text: source }});
const name = (result) => JSON.parse(result.output.entities[0].name.untrusted_text);
const arrange = (t, answer) => t.answer("other", {{ node: "abc", count: 3 }}, answer);
const OTHER = {OTHER_JS};

test("ok keys", (t) => {{
  t.equal(Object.keys(t).sort(), ["answer", "assert", "collect", "equal", "fail", "manifest", "requests"], "keys");
}});
test("ok globals", (t) => {{
  t.equal(Object.getOwnPropertyNames(globalThis).sort(), {all}, "globals");
}});
test("bad parent", (t) => {{ t.collect("served", {{ testdata: "../manifest.json" }}); }});
test("bad absolute", (t) => {{ t.collect("served", {{ testdata: "/etc/hostname" }}); }});
test("bad separator", (t) => {{ t.collect("served", {{ testdata: "a/b" }}); }});
test("bad missing", (t) => {{ t.collect("served", {{ testdata: "nothing.json" }}); }});
test("bad answer name", (t) => {{ arrange(t, {{ testdata: "../x" }}); }});
test("ok answers", (t) => {{
  arrange(t, {{ json: {{ k: 1 }} }});
  const got = name(run(t, OTHER));
  t.equal(got.outcome, "collected", "outcome");
  t.equal(got.json, {{ k: 1 }}, "json");
  arrange(t, {{ text: "{{}}", exit_code: 4 }});
  t.equal(name(run(t, OTHER)).exit_code, 4, "exit code");
  arrange(t, {{ refused: "policy_refused" }});
  t.equal(name(run(t, OTHER)), {{ outcome: "refused", code: "policy_refused" }}, "refused");
  arrange(t, {{ failed: "boom" }});
  t.equal(name(run(t, OTHER)), {{ outcome: "failed", code: "boom" }}, "failed");
  arrange(t, {{ testdata: "other.json" }});
  t.equal(name(run(t, OTHER)).json, {{}}, "recorded");
}});
test("bad arrangement does not survive", (t) => {{ run(t, OTHER); }});
test("bad undeclared collection", (t) => {{ t.answer("nope", {{}}, {{ text: "x" }}); }});
test("bad parameters", (t) => {{ t.answer("other", {{ node: "abc" }}, {{ text: "x" }}); }});
test("bad unarranged request", (t) => {{ run(t, OTHER); }});
test("bad collect parameters", (t) => {{ t.collect("served", {{ text: "1", parameters: {{ node: "abc" }} }}); }});
test("ok requests in order", (t) => {{
  t.equal(t.requests(), [], "none yet");
  t.answer("other", {{ node: "abc", count: 3 }}, {{ text: "{{}}" }});
  t.answer("second", {{}}, {{ text: "b" }});
  run(t, '[host.collect("second", {{}}), host.collect("other", {{ node: "abc", count: 3 }})]');
  t.equal(t.requests(), [
    {{ collection: "second", parameters: {{}} }},
    {{ collection: "other", parameters: {{ node: "abc", count: 3 }} }}
  ], "requests");
}});
"#,
        all = serde_json::to_string(&all).expect("json")
    )
}

#[test]
fn module_test_api_is_closed() {
    let globals = doc_bullets("Globals");
    let temp = Temp::new();
    let dir = module_with_tests(&temp, &api_tests(&globals));
    let before = digest(&dir);
    let (passed, lines) = run_in_process(&dir);
    assert!(!passed, "the `bad` tests fail on purpose");
    let result = |name: &str| lines.iter().find(|l| l.contains(&format!(" {name}"))).cloned();
    for name in ["ok keys", "ok globals", "ok answers", "ok requests in order"] {
        assert_eq!(result(name), Some(format!("PASS {name}")), "{lines:#?}");
    }
    for (name, code) in [
        ("bad parent", "testdata_name_invalid"),
        ("bad absolute", "testdata_name_invalid"),
        ("bad separator", "testdata_name_invalid"),
        ("bad missing", "testdata_missing"),
        ("bad answer name", "testdata_name_invalid"),
        ("bad arrangement does not survive", "answer_not_arranged"),
        ("bad undeclared collection", "answer_arrangement_invalid"),
        ("bad parameters", "answer_arrangement_invalid"),
        ("bad unarranged request", "answer_not_arranged"),
        ("bad collect parameters", "request_parameters_invalid"),
    ] {
        assert_eq!(result(name), Some(format!("FAIL {name}: {code}")), "{lines:#?}");
    }
    assert_eq!(digest(&dir), before, "the run leaves the module untouched");
}

#[test]
fn test_api_gives_the_manifest() {
    let temp = Temp::new();
    let probe_dir = module_with_tests(&temp, "");
    let module = load_dir(&probe_dir).expect("loads");
    let expected = serde_json::to_string(&module.manifest).expect("json");
    let tests = format!(
        r#"
const EXPECTED = {expected};
const run = (t) => t.collect("served", {{ text: "1" }});
test("manifest equals the loaded one", (t) => {{
  t.equal(t.manifest(), EXPECTED, "manifest");
  t.assert(typeof t.manifest === "function", "a function");
}});
test("changing it changes nothing", (t) => {{
  const m = t.manifest();
  m.name = "changed";
  m.collections.length = 0;
  delete m.touches;
  t.equal(run(t).outcome, "ok", "a later collect");
  t.equal(t.manifest(), EXPECTED, "a later manifest");
}});
test("it gives no file and no other module", (t) => {{
  t.equal(Object.keys(t).filter((k) => /file|read|module|path|dir/i.test(k)), [], "members");
  t.equal(typeof globalThis.require, "undefined", "require");
}});
"#
    );
    write(&probe_dir.join("tests/main.test.js"), &tests);
    let (passed, lines) = run_in_process(&probe_dir);
    assert!(passed, "{lines:#?}");
    assert_eq!(lines.iter().filter(|l| l.starts_with("PASS ")).count(), 3);
}

fn about_of(path: &Path) -> Option<String> {
    let value: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    value.get("about")?.get("collection")?.as_str().map(str::to_owned)
}

#[test]
fn runner_uses_production_path() {
    let module = load_dir(&example_dir()).expect("the example loads");
    let temp = Temp::new();
    let copy = temp.path().join("example_appliance");
    copy_dir(&example_dir(), &copy);
    fs::remove_dir_all(copy.join("tests")).expect("remove the module's own tests");

    let mut files: Vec<(String, String)> = Vec::new();
    for entry in fs::read_dir(example_dir().join("testdata")).expect("read") {
        let path = entry.expect("entry").path();
        let Some(collection) = about_of(&path) else { continue };
        let Some(declared) = module.manifest.collection(&collection) else { continue };
        if declared.served_by() == Served::RequestOnly {
            continue;
        }
        files.push((collection, path.file_name().expect("name").to_string_lossy().into_owned()));
    }
    files.sort();
    assert!(files.len() >= 3, "{files:?}");

    let mut tests = String::new();
    for (index, (collection, file)) in files.iter().enumerate() {
        // The production side: the arranged answers are the ones the test arranges.
        let runner = runner();
        runner.borrow_mut().arrange(
            "node_role",
            [("node".to_owned(), portulan_core::module::ParamValue::Text("unit01".to_owned()))].into_iter().collect(),
            Answer::Collected(load_recorded(&example_dir(), "node_role_primary.json").expect("recorded")),
        );
        let shared: SharedRunner = runner.clone();
        let own = load_recorded(&example_dir(), file).expect("recorded");
        let call = run_collection(&module, collection, &own, &Parameters::new(), &shared, AT);
        let output = call.output.as_ref().map_or(Value::Null, |o| serde_json::to_value(o).expect("json"));
        let requests: Vec<Value> = runner
            .borrow()
            .requests()
            .iter()
            .map(|(c, p)| json!({ "collection": c, "parameters": portulan_core::module::run::parameters_to_json(p) }))
            .collect();
        tests.push_str(&format!(
            "test(\"same {index} {collection} {file}\", (t) => {{\n\
             t.answer(\"node_role\", {{ node: \"unit01\" }}, {{ testdata: \"node_role_primary.json\" }});\n\
             const got = t.collect({collection:?}, {{ testdata: {file:?} }});\n\
             t.equal(got.outcome, {outcome:?}, \"outcome\");\n\
             t.equal(got.output, {output}, \"document\");\n\
             t.equal(t.requests(), {requests}, \"requests\");\n\
             }});\n",
            outcome = call.outcome.as_str(),
            output = output,
            requests = Value::Array(requests),
        ));
    }
    write(&copy.join("tests/same.test.js"), &tests);
    let (passed, lines) = run_in_process(&copy);
    assert!(passed, "{lines:#?}");
    assert_eq!(lines.iter().filter(|l| l.starts_with("PASS same ")).count(), files.len(), "{lines:#?}");
}

/// The body of a `served` function that returns 12 000 records of about 1.8 KB of JSON each.
const BIG_BODY: &str = r#"
const text = "x".repeat(1700);
const entities = [];
for (let i = 0; i < 12000; i++) {
  entities.push({ type: "equipment", coverage: "module_in_read", name: host.untrusted(text), measures: [{ name: "x.y", value: i, unit: "1" }] });
}
return { entities };"#;

#[test]
fn test_file_receives_large_output() {
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", &base_manifest("built"), Some(&script_of(BIG_BODY)));
    write(
        &dir.join("tests/main.test.js"),
        r#"
test("a full batch reaches the test", (t) => {
  const got = t.collect("served", { text: "x" });
  t.equal(got.outcome, "ok", "outcome");
  t.equal(got.output.entities.length, 12000, "count");
  t.equal(got.output.entities[0].measures[0].value, 0, "first");
  t.equal(got.output.entities[11999].measures[0].value, 11999, "last");
  // All records have the same shape: one record's JSON size times the count is the document size.
  t.equal(JSON.stringify(got.output.entities[0]).length * 12000 > 20e6, true, "output exceeds 20 MB of JSON");
});
"#,
    );
    let (passed, lines) = run_in_process(&dir);
    assert!(passed, "{lines:#?}");
    assert!(lines.iter().any(|l| l == "PASS a full batch reaches the test"), "{lines:#?}");
}

#[test]
fn module_call_keeps_its_heap_under_test() {
    let temp = Temp::new();
    let body = "const a = []; for (let i = 0; i < 40; i++) { a.push('y'.repeat(1 << 20) + i); } return { entities: [] };";
    let dir = make_module(temp.path(), "built", &base_manifest("built"), Some(&script_of(body)));
    write(
        &dir.join("tests/main.test.js"),
        r#"
test("a module call is still bounded", (t) => {
  const got = t.collect("served", { text: "x" });
  t.equal(got.outcome, "script_memory_exceeded", "outcome");
});
"#,
    );
    let (passed, lines) = run_in_process(&dir);
    assert!(passed, "{lines:#?}");
    assert!(lines.iter().any(|l| l == "PASS a module call is still bounded"), "{lines:#?}");
}
