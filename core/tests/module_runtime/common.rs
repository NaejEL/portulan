//! Helpers shared by the module runtime tests: temporary directories, modules built by
//! a test, and small comparisons.

use portulan_core::module::manifest::Manifest;
use portulan_core::module::{
    ArrangedRunner, Call, Collected, Module, Parameters, RefusalCode, SharedRunner, load_dir,
    run_collection,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The instant tests pass to a collection.
pub const AT: &str = "2026-12-10T08:30:00Z";

/// The root of the `portulan-core` crate.
pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The root of the repository.
pub fn repo_dir() -> PathBuf {
    crate_dir().join("..")
}

/// The example module.
pub fn example_dir() -> PathBuf {
    crate_dir().join("tests/modules/example_appliance")
}

/// A directory that is removed when it goes out of scope.
pub struct Temp(PathBuf);

static COUNTER: AtomicUsize = AtomicUsize::new(0);

impl Temp {
    pub fn new() -> Temp {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("portulan-test-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).expect("create a temporary directory");
        Temp(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes a file, creating its directories.
pub fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create directories");
    }
    fs::write(path, text).expect("write a file");
}

/// Copies a directory tree.
pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create the copy");
    for entry in fs::read_dir(from).expect("read a directory") {
        let entry = entry.expect("read an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

/// A JSON number comparison by value, as the golden tests do.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// A manifest built by a test: a script-served collection `served`, a second
/// script-served collection `second` that declares a measure of its own, and a
/// request-only collection `other` with two typed parameters.
pub fn base_manifest(name: &str) -> Value {
    json!({
        "manifest_version": 1,
        "name": name,
        "version": "1",
        "description": "A fictional module built by a test.",
        "script": "script.js",
        "coverage": { "equipment": "module_in_read" },
        "touches": {
            "files_read": ["/etc/example"],
            "http": [{ "method": "GET", "path": "/api/example" }]
        },
        "collections": [
            {
                "name": "served",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "returns": {
                    "measures": [{ "name": "x.y", "unit": "1" }],
                    "states": [{ "name": "mode", "type": "word", "words": ["a", "b"] }]
                }
            },
            {
                "name": "second",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "returns": { "measures": [{ "name": "only.second", "unit": "1" }] }
            },
            {
                "name": "other",
                "capability": "http",
                "request": { "http": { "method": "GET", "path": "/api/example" } },
                "decode": "json",
                "request_only": true,
                "parameters": [
                    { "name": "node", "type": "string", "pattern": "^[a-z]{1,8}$" },
                    { "name": "count", "type": "integer" }
                ]
            }
        ]
    })
}

/// The JavaScript of a document that passes every check of `served`.
pub const VALID: &str = r#"{ entities: [{ type: "equipment", coverage: "module_in_read", name: host.untrusted("n"), measures: [{ name: "x.y", value: 1, unit: "1" }] }] }"#;

/// A script whose `served` function has this body.
pub fn script_of(body: &str) -> String {
    format!("exports.served = function (host, input) {{\n{body}\n}};\nexports.second = function (host, input) {{ globalThis.sentinel = \"set\"; return {{ entities: [] }}; }};\n")
}

/// Writes a module of the given name into `root`: the manifest as JSON, the script and
/// one recorded answer per collection (so that the static checks pass).
pub fn make_module(root: &Path, name: &str, manifest: &Value, script: Option<&str>) -> PathBuf {
    let dir = root.join(name);
    write(&dir.join("manifest.json"), &serde_json::to_string_pretty(manifest).expect("serialise"));
    if let Some(script) = script {
        write(&dir.join("script.js"), script);
    }
    if let Some(collections) = manifest.get("collections").and_then(Value::as_array) {
        for c in collections {
            let Some(collection) = c.get("name").and_then(Value::as_str) else { continue };
            let json_answer = c.get("decode").and_then(Value::as_str) == Some("json");
            let mut answer = json!({
                "about": { "collection": collection, "synthesised": true, "source": "Invented by a test." }
            });
            if json_answer {
                answer["json"] = json!({});
            } else {
                answer["text"] = json!("x");
            }
            write(&dir.join("testdata").join(format!("{collection}.json")), &answer.to_string());
        }
    }
    dir
}

/// A loaded module with the given script, in a fresh temporary directory.
pub struct Built {
    pub _temp: Temp,
    pub module: Module,
}

pub fn build(name: &str, manifest: &Value, script: &str) -> Built {
    let temp = Temp::new();
    let dir = make_module(temp.path(), name, manifest, Some(script));
    let module = load_dir(&dir).unwrap_or_else(|e| panic!("the module must load: {e}"));
    Built { _temp: temp, module }
}

/// A module whose `served` function has this body.
pub fn scripted(body: &str) -> Built {
    build("built", &base_manifest("built"), &script_of(body))
}

/// The code with which a directory is refused.
pub fn refusal_of(dir: &Path) -> RefusalCode {
    load_dir(dir).expect_err("the module must be refused").code
}

pub fn runner() -> Rc<RefCell<ArrangedRunner>> {
    Rc::new(RefCell::new(ArrangedRunner::new()))
}

/// Runs a collection of a module on a text answer, with no parameters.
pub fn run_text(module: &Module, collection: &str, text: &str, runner: &Rc<RefCell<ArrangedRunner>>) -> Call {
    let shared: SharedRunner = runner.clone();
    run_collection(module, collection, &Collected::text(text), &Parameters::new(), &shared, AT)
}

/// The manifest of a JSON text.
pub fn manifest_of(value: &Value) -> Result<Manifest, RefusalCode> {
    Manifest::from_json(&value.to_string()).map_err(|r| r.code)
}

/// The body of a section of `docs/modules.md` (without its heading).
pub fn doc_section(heading: &str) -> String {
    let text = fs::read_to_string(repo_dir().join("docs/modules.md")).expect("docs/modules.md exists");
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            inside = rest.trim() == heading;
            continue;
        }
        if inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The backticked items that start the bullets of a section: ``- `item` ...``.
pub fn doc_bullets(heading: &str) -> Vec<String> {
    doc_section(heading)
        .lines()
        .filter_map(|l| l.strip_prefix("- `"))
        .filter_map(|l| l.split('`').next())
        .map(str::to_owned)
        .collect()
}
