//! The manifest loader: reading, strict validation, discovery and the closed refusal
//! list (AC6 to AC12, AC14, AC30, AC32, AC37, AC38).

use super::common::*;
use portulan_core::module::manifest::{MAP_LEVELS, Manifest};
use portulan_core::module::{
    Answer, Collected, Origin, Parameters, RefusalCode, SharedRunner, Status, load_dir, load_roots,
    run_collection,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::time::{Duration, Instant};

fn example_json() -> Value {
    let text = fs::read_to_string(crate_dir().join("tests/modules/example_appliance.json")).expect("read");
    serde_json::from_str(&text).expect("the committed JSON translation is JSON")
}

fn with(base: &Value, change: impl FnOnce(&mut Value)) -> Value {
    let mut v = base.clone();
    change(&mut v);
    v
}

fn json_code(value: &Value) -> RefusalCode {
    manifest_of(value).expect_err("the manifest must be refused")
}

const MINIMAL_YAML: &str = "manifest_version: 1
name: m
version: \"1\"
description: d
coverage:
  equipment: declared
touches:
  files_read: [/etc/example]
collections:
  - name: c
    capability: base
    request:
      read_file: /etc/example
    request_only: true
";

fn yaml_code(text: &str) -> RefusalCode {
    Manifest::from_yaml(text).expect_err("the manifest must be refused").code
}

#[test]
fn yaml_and_json_manifests_are_equivalent() {
    let yaml = fs::read_to_string(example_dir().join("manifest.yaml")).expect("read");
    let json = fs::read_to_string(crate_dir().join("tests/modules/example_appliance.json")).expect("read");
    let from_yaml = Manifest::from_yaml(&yaml).expect("the example YAML loads");
    let from_json = Manifest::from_json(&json).expect("the example JSON loads");
    assert_eq!(from_yaml, from_json);
    // YAML 1.2 plain scalars: `no` is a string, not a boolean.
    assert!(Manifest::from_yaml(MINIMAL_YAML).is_ok());
    let no = Manifest::from_yaml(&MINIMAL_YAML.replace("description: d", "description: no")).expect("loads");
    assert_eq!(no.description, "no");
}

#[test]
fn manifest_read_strictly() {
    let base = example_json();
    assert!(manifest_of(&base).is_ok());
    let refused = [
        ("unknown key at the top", with(&base, |v| v["zzz"] = json!(1))),
        ("unknown key in a collection", with(&base, |v| v["collections"][0]["zzz"] = json!(1))),
        ("unknown key in a map", with(&base, |v| v["collections"][0]["map"]["zzz"] = json!(1))),
        ("missing collections", with(&base, |v| drop(v.as_object_mut().and_then(|m| m.remove("collections"))))),
        ("missing name", with(&base, |v| drop(v.as_object_mut().and_then(|m| m.remove("name"))))),
        ("version of the wrong type", with(&base, |v| v["version"] = json!(5))),
        ("decode of the wrong type", with(&base, |v| v["collections"][0]["decode"] = json!(3))),
        ("coverage of the wrong type", with(&base, |v| v["coverage"] = json!([]))),
    ];
    for (what, value) in refused {
        assert_eq!(json_code(&value), RefusalCode::ManifestInvalid, "{what}");
    }
    let text = base.to_string();
    let duplicate = text.replacen('{', "{\"name\":\"zz\",", 1);
    assert_eq!(Manifest::from_json(&duplicate).expect_err("dup").code, RefusalCode::ManifestInvalid);
    let after = format!("{text} {{}}");
    assert_eq!(Manifest::from_json(&after).expect_err("trailing").code, RefusalCode::ManifestInvalid);
    let garbage = format!("{text}x");
    assert_eq!(Manifest::from_json(&garbage).expect_err("trailing").code, RefusalCode::ManifestInvalid);

    let yaml_cases = [
        ("an anchor", MINIMAL_YAML.replace("description: d", "description: &a d")),
        ("an alias", MINIMAL_YAML.replace("version: \"1\"", "version: *a")),
        ("a tag", MINIMAL_YAML.replace("description: d", "description: !!str d")),
        ("a merge key", format!("{MINIMAL_YAML}<<: {{a: 1}}\n")),
        ("two documents", format!("{MINIMAL_YAML}---\n{MINIMAL_YAML}")),
        ("a duplicate key", format!("{MINIMAL_YAML}name: other\n")),
        ("an unknown key", format!("{MINIMAL_YAML}zzz: 1\n")),
        ("an empty document", String::new()),
    ];
    for (what, text) in yaml_cases {
        assert_eq!(yaml_code(&text), RefusalCode::ManifestInvalid, "{what}");
    }

    // A manifest that is not UTF-8 is unreadable, in JSON and in YAML.
    let temp = Temp::new();
    for file in ["manifest.json", "manifest.yaml"] {
        let dir = temp.path().join(file.replace('.', "_"));
        write(&dir.join(file), "");
        fs::write(dir.join(file), [0x7b, 0xff, 0xfe, 0x7d]).expect("write");
        assert_eq!(refusal_of(&dir), RefusalCode::ManifestUnreadable, "{file} that is not UTF-8");
    }
}

#[test]
fn refusal_codes_are_the_closed_list() {
    let codes: BTreeSet<&str> = RefusalCode::ALL.iter().map(|c| c.as_str()).collect();
    let expected: BTreeSet<&str> = [
        "manifest_missing",
        "manifest_ambiguous",
        "manifest_unreadable",
        "manifest_invalid",
        "unsupported_manifest_version",
        "name_invalid",
        "name_mismatch",
        "name_collision",
        "coverage_invalid",
        "collection_invalid",
        "touches_incomplete",
        "returns_invalid",
        "mapping_invalid",
        "script_missing",
        "script_does_not_compile",
        "script_missing_function",
    ]
    .into_iter()
    .collect();
    assert_eq!(codes, expected);
    assert_eq!(RefusalCode::ALL.len(), expected.len());
}

fn refused_root() -> std::path::PathBuf {
    crate_dir().join("tests/modules/refused")
}

fn expected_code(dir: &std::path::Path) -> String {
    fs::read_to_string(dir.join("expected_refusal.txt")).expect("expected_refusal.txt").trim().to_owned()
}

#[test]
fn each_refusal_code_is_produced() {
    let mut produced: BTreeSet<RefusalCode> = BTreeSet::new();
    // Committed modules, through the listing.
    let entries = load_roots(None, Some(&refused_root()));
    assert!(!entries.is_empty());
    for entry in &entries {
        let expected = expected_code(&refused_root().join(&entry.directory));
        let code = entry.code().unwrap_or_else(|| panic!("{} was not refused", entry.directory));
        assert_eq!(code.as_str(), expected, "{}", entry.directory);
        produced.insert(code);
    }
    // Built here: a manifest that is not UTF-8, and a name that two roots claim.
    let temp = Temp::new();
    let dir = temp.path().join("bad_bytes");
    write(&dir.join("manifest.json"), "");
    fs::write(dir.join("manifest.json"), [0xff, 0xfe, 0x7b]).expect("write");
    let listing = load_roots(None, Some(temp.path()));
    assert_eq!(listing[0].code(), Some(RefusalCode::ManifestUnreadable));
    produced.insert(RefusalCode::ManifestUnreadable);

    let shipped = Temp::new();
    let third = Temp::new();
    make_module(shipped.path(), "taken", &base_manifest("taken"), Some(&script_of("return null;")));
    make_module(third.path(), "taken", &base_manifest("taken"), Some(&script_of("return null;")));
    let listing = load_roots(Some(shipped.path()), Some(third.path()));
    let collision = listing.iter().find(|e| e.origin == Origin::ThirdParty).expect("entry");
    assert_eq!(collision.code(), Some(RefusalCode::NameCollision));
    produced.insert(RefusalCode::NameCollision);

    let all: BTreeSet<RefusalCode> = RefusalCode::ALL.iter().copied().collect();
    assert_eq!(produced, all);
}

#[test]
fn refused_module_does_not_stop_others() {
    let temp = Temp::new();
    copy_dir(&example_dir(), &temp.path().join("example_appliance"));
    let refused: Vec<String> = fs::read_dir(refused_root())
        .expect("read")
        .filter_map(Result::ok)
        .map(|e| e.file_name().into_string().expect("utf8"))
        .collect();
    for name in &refused {
        copy_dir(&refused_root().join(name), &temp.path().join(name));
    }
    let first = load_roots(None, Some(temp.path()));
    let second = load_roots(None, Some(temp.path()));
    assert_eq!(first, second, "two loads give the same listing");
    assert_eq!(first.len(), refused.len() + 1);
    for entry in &first {
        if entry.directory == "example_appliance" {
            assert!(matches!(entry.status, Status::Loaded(_)), "the example loads");
        } else {
            let expected = expected_code(&refused_root().join(&entry.directory));
            assert_eq!(entry.code().map(|c| c.as_str().to_owned()), Some(expected), "{}", entry.directory);
        }
        assert_eq!(entry.origin, Origin::ThirdParty);
    }
}

#[test]
fn shipped_module_wins_name_collision() {
    let shipped = Temp::new();
    let third = Temp::new();
    let manifest = base_manifest("dup");
    make_module(shipped.path(), "dup", &manifest, Some(&script_of("return null;")));
    make_module(third.path(), "dup", &manifest, Some(&script_of("return null;")));
    let listing = load_roots(Some(shipped.path()), Some(third.path()));
    assert_eq!(listing.len(), 2);
    assert_eq!(listing[0].origin, Origin::Shipped);
    assert!(matches!(listing[0].status, Status::Loaded(_)));
    assert_eq!(listing[1].origin, Origin::ThirdParty);
    assert_eq!(listing[1].code(), Some(RefusalCode::NameCollision));
    let alone = load_roots(None, Some(third.path()));
    assert!(matches!(alone[0].status, Status::Loaded(_)), "alone, the same module loads");
}

#[test]
fn module_files_must_be_plain() {
    use std::os::unix::fs::symlink;
    let sentinel = "SENTINEL-9f3b2c";
    let temp = Temp::new();
    let outside = temp.path().join("outside");
    write(&outside.join("manifest.json"), &format!("{{\"note\": \"{sentinel}\"}}"));
    write(&outside.join("script.js"), &format!("// {sentinel}\n"));

    // A manifest that is a symbolic link.
    let module = temp.path().join("linked_manifest");
    fs::create_dir_all(&module).expect("mkdir");
    symlink(outside.join("manifest.json"), module.join("manifest.json")).expect("symlink");
    let refusal = load_dir(&module).expect_err("refused");
    assert_eq!(refusal.code, RefusalCode::ManifestUnreadable);
    assert!(!refusal.detail.contains(sentinel));

    // A script that is a symbolic link.
    let module = make_module(temp.path(), "linked_script", &base_manifest("linked_script"), None);
    symlink(outside.join("script.js"), module.join("script.js")).expect("symlink");
    let refusal = load_dir(&module).expect_err("refused");
    assert_eq!(refusal.code, RefusalCode::ScriptMissing);
    assert!(!refusal.detail.contains(sentinel));

    // A script name with a separator or `..`.
    for name in ["dir/x.js", "a\\b.js", "../x.js", "a..b.js"] {
        let mut manifest = base_manifest("odd_script");
        manifest["script"] = json!(name);
        let t = Temp::new();
        let dir = make_module(t.path(), "odd_script", &manifest, Some("exports.served = 1;"));
        assert_eq!(refusal_of(&dir), RefusalCode::ManifestInvalid, "{name}");
    }

    // A manifest over its cap and a script over its cap.
    let big = make_module(temp.path(), "big_manifest", &base_manifest("big_manifest"), Some(&script_of("return null;")));
    write(&big.join("manifest.json"), &format!("{{\"padding\": \"{}\"}}", "x".repeat(300 * 1024)));
    assert_eq!(refusal_of(&big), RefusalCode::ManifestUnreadable);
    let big = make_module(temp.path(), "big_script", &base_manifest("big_script"), Some(&script_of("return null;")));
    write(&big.join("script.js"), &format!("// {}\n", "x".repeat(1024 * 1024)));
    assert_eq!(refusal_of(&big), RefusalCode::ScriptMissing);
}

const LEVEL_PATHS: [(&str, &str); 8] = [
    ("map", "/collections/0/map"),
    ("map.name", "/collections/0/map/name"),
    ("map.identifiers[]", "/collections/0/map/identifiers/0"),
    ("map.measures[]", "/collections/0/map/measures/0"),
    ("map.states[]", "/collections/0/map/states/0"),
    ("map.software[]", "/collections/0/map/software/0"),
    ("map.software[].name", "/collections/0/map/software/0/name"),
    ("map.software[].installed_version / latest_version", "/collections/0/map/software/0/installed_version"),
];

#[test]
fn mapping_forms_are_closed() {
    // The list of Q6, level by level.
    let q6: [(&str, &[&str]); 8] = [
        ("map", &["entity_type", "name", "identifiers", "measures", "states", "software"]),
        ("map.name", &["from"]),
        ("map.identifiers[]", &["scheme", "from"]),
        ("map.measures[]", &["name", "from", "unit"]),
        ("map.states[]", &["name", "type", "from", "words"]),
        ("map.software[]", &["level", "name", "installed_version", "latest_version"]),
        ("map.software[].name", &["from", "value"]),
        ("map.software[].installed_version / latest_version", &["from"]),
    ];
    for ((level, keys), (want_level, want_keys)) in MAP_LEVELS.iter().zip(q6.iter()) {
        assert_eq!(level, want_level);
        let got: BTreeSet<&&str> = keys.iter().collect();
        let want: BTreeSet<&&str> = want_keys.iter().collect();
        assert_eq!(got, want, "{level}");
    }
    let base = example_json();
    assert!(manifest_of(&base).is_ok());
    for (level, path) in LEVEL_PATHS {
        let unknown = with(&base, |v| v.pointer_mut(path).expect("level")["zzz"] = json!(1));
        assert_eq!(json_code(&unknown), RefusalCode::ManifestInvalid, "{level}: an unknown key");
        for key in ["expr", "sum", "if", "for_each", "template", "function"] {
            let value = with(&base, |v| v.pointer_mut(path).expect("level")[key] = json!("/x"));
            assert_eq!(json_code(&value), RefusalCode::MappingInvalid, "{level}: {key}");
        }
    }
    let bad_pointers = ["load", "/a~2b", "/a~"];
    for pointer in bad_pointers {
        let value = with(&base, |v| v["collections"][0]["map"]["measures"][0]["from"] = json!(pointer));
        assert_eq!(json_code(&value), RefusalCode::MappingInvalid, "{pointer}");
    }
    let undeclared = with(&base, |v| v["collections"][0]["map"]["measures"][0]["name"] = json!("no.such"));
    assert_eq!(json_code(&undeclared), RefusalCode::MappingInvalid);
    let other_unit = with(&base, |v| v["collections"][0]["map"]["measures"][0]["unit"] = json!("By"));
    assert_eq!(json_code(&other_unit), RefusalCode::MappingInvalid);
    let word = with(&base, |v| v["collections"][0]["map"]["states"][0]["words"]["1"] = json!("zzz"));
    assert_eq!(json_code(&word), RefusalCode::MappingInvalid);
    let no_words = with(&base, |v| {
        drop(v["collections"][0]["map"]["states"][0].as_object_mut().and_then(|m| m.remove("words")));
    });
    assert_eq!(json_code(&no_words), RefusalCode::MappingInvalid);

    // `returns`: a unit outside the closed list, a value type outside it, a bad name.
    let unit = with(&base, |v| v["collections"][0]["returns"]["measures"][0]["unit"] = json!("furlong"));
    assert_eq!(json_code(&unit), RefusalCode::ReturnsInvalid);
    let kind = with(&base, |v| v["collections"][0]["returns"]["states"][0]["type"] = json!("quantity"));
    assert_eq!(json_code(&kind), RefusalCode::ReturnsInvalid);
    let kind = with(&base, |v| v["collections"][0]["returns"]["states"][0]["type"] = json!("integer"));
    assert_eq!(json_code(&kind), RefusalCode::ReturnsInvalid);
    let name = with(&base, |v| v["collections"][0]["returns"]["measures"][0]["name"] = json!("Cpu.Load"));
    assert_eq!(json_code(&name), RefusalCode::ReturnsInvalid);

    // At run time, a raw value that `words` does not map is not a load refusal.
    let module = load_dir(&example_dir()).expect("the example loads");
    let call = run_text(&module, "system", &json!({ "hostname": "unit01.example", "power": 7 }).to_string(), &runner());
    assert_eq!(call.outcome.as_str(), "input_invalid");
}

const NAMES: [&str; 5] = ["zq9.flub", "blorb", "wibble", "zonk", "quux_id"];

fn source_files() -> Vec<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(dir).expect("read") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&crate_dir().join("src"), &mut out);
    out
}

fn unknown_names_manifest() -> Value {
    let mut m = base_manifest("built");
    m["collections"][0]["returns"] = json!({
        "measures": [{ "name": "zq9.flub", "unit": "1" }],
        "states": [{ "name": "blorb", "type": "word", "words": ["gleep", "snarf"] }],
        "datasets": [{
            "name": "wibble",
            "fields": [
                { "name": "frob", "type": "boolean" },
                { "name": "grok", "type": "text" },
                { "name": "plink", "type": "quantity", "unit": "By" }
            ]
        }],
        "links": ["zonk"],
        "identifier_schemes": ["quux_id"]
    });
    m
}

const UNKNOWN_NAMES_SCRIPT: &str = r#"
const u = host.untrusted;
return {
  entities: [
    {
      type: "equipment", key: "e1", coverage: "module_in_read", name: u("n"),
      identifiers: [{ scheme: "quux_id", value: u("id1") }],
      measures: [{ name: "zq9.flub", value: 1, unit: "1" }],
      states: [{ name: "blorb", type: "word", value: "gleep" }],
      records: [{ dataset: "wibble", fields: {
        frob: { type: "boolean", value: true },
        grok: { type: "text", value: u("t") },
        plink: { type: "quantity", value: 3, unit: "By" }
      } }]
    },
    { type: "equipment", key: "e2", coverage: "module_in_read", name: u("m") }
  ],
  links: [{ type: "zonk", from: "e1", to: "e2" }]
};
"#;

#[test]
fn loader_holds_no_name_list() {
    let sources: String = source_files()
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .collect::<Vec<_>>()
        .join("\n");
    for name in NAMES {
        assert!(!sources.contains(name), "`{name}` appears in core/src");
    }
    let built = build("built", &unknown_names_manifest(), &script_of(UNKNOWN_NAMES_SCRIPT));
    let call = run_text(&built.module, "served", "x", &runner());
    assert_eq!(call.outcome.as_str(), "ok", "{:?}", call.detail);

    let removals: [(&str, &str, usize); 5] = [
        ("zq9.flub", "measures", 0),
        ("blorb", "states", 0),
        ("wibble", "datasets", 0),
        ("zonk", "links", 0),
        ("quux_id", "identifier_schemes", 0),
    ];
    for (name, key, index) in removals {
        let mut manifest = unknown_names_manifest();
        let list = manifest["collections"][0]["returns"][key].as_array_mut().expect("list");
        list.remove(index);
        let built = build("built", &manifest, &script_of(UNKNOWN_NAMES_SCRIPT));
        let call = run_text(&built.module, "served", "x", &runner());
        assert_eq!(call.outcome.as_str(), "output_invalid", "{name}");
        assert!(call.detail.as_deref().is_some_and(|d| d.contains(name)), "{name}: {:?}", call.detail);
    }
}

fn words_in(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn http_request_method_is_declared() {
    let manifest = base_manifest("built");
    // A request with no method.
    let mut no_method = manifest.clone();
    drop(no_method["collections"][2]["request"]["http"].as_object_mut().and_then(|m| m.remove("method")));
    assert_eq!(json_code(&no_method), RefusalCode::ManifestInvalid);
    // A pair that touches.http does not list, and the same path with another method.
    let mut unlisted = manifest.clone();
    unlisted["touches"]["http"] = json!([]);
    assert_eq!(json_code(&unlisted), RefusalCode::TouchesIncomplete);
    let mut other_method = manifest.clone();
    other_method["touches"]["http"] = json!([{ "method": "FROBNICATE", "path": "/api/example" }]);
    assert_eq!(json_code(&other_method), RefusalCode::TouchesIncomplete);

    // The listing gives each collection's request kind and, for http, its method.
    let listing_of = |m: &Value| {
        let t = Temp::new();
        make_module(t.path(), "built", m, Some(&script_of("return null;")));
        let entries = load_roots(None, Some(t.path()));
        entries[0].module().expect("loaded").summary()
    };
    let summary = listing_of(&manifest);
    assert_eq!(summary.collections[0].request, "read_file");
    assert_eq!(summary.collections[0].method, None);
    assert_eq!(summary.collections[2].request, "http");
    assert_eq!(summary.collections[2].method.as_deref(), Some("GET"));
    assert!(summary.opt_in_methods.is_empty(), "GET and read_file only");

    // A method word that appears nowhere in core/src loads; it needs the opt-in.
    let mut odd = manifest.clone();
    odd["collections"][2]["request"]["http"]["method"] = json!("FROBNICATE");
    odd["touches"]["http"] = json!([{ "method": "FROBNICATE", "path": "/api/example" }]);
    let summary = listing_of(&odd);
    assert_eq!(summary.opt_in_methods, ["FROBNICATE"]);
    let sources: String = source_files().iter().filter_map(|p| fs::read_to_string(p).ok()).collect();
    assert!(!sources.contains("FROBNICATE"));

    // GET and POST together give exactly POST.
    let mut mixed = manifest.clone();
    mixed["touches"]["http"] = json!([
        { "method": "GET", "path": "/api/example" },
        { "method": "POST", "path": "/api/example" }
    ]);
    let summary = listing_of(&mixed);
    assert_eq!(summary.opt_in_methods, ["POST"]);
    assert_eq!(summary.methods, ["GET", "POST"]);

    // The runtime's own sources name no method but the default one, in one place.
    let methods = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
    let mut found = Vec::new();
    for path in source_files() {
        if path.components().any(|c| c.as_os_str() == "http") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        for word in words_in(&text) {
            if methods.contains(&word.as_str()) {
                found.push((path.file_name().expect("name").to_string_lossy().into_owned(), word));
            }
        }
    }
    assert_eq!(found, [("manifest.rs".to_owned(), "GET".to_owned())]);
}

fn listed(m: &Value) -> Result<portulan_core::module::Summary, RefusalCode> {
    let t = Temp::new();
    let dir = make_module(t.path(), "built", m, Some(&script_of("return null;")));
    load_dir(&dir).map(|module| module.summary()).map_err(|r| r.code)
}

#[test]
fn credential_read_only_marker() {
    let mut m = base_manifest("built");
    m["touches"]["credentials"] = json!([{ "kind": "api_key" }, { "kind": "legacy", "read_only": false }]);
    let summary = listed(&m).expect("loads");
    assert_eq!(summary.credentials[0].kind, "api_key");
    assert!(summary.credentials[0].read_only, "true when absent");
    assert!(!summary.credentials[1].read_only);
    for bad in [json!("no"), json!(0), json!(null)] {
        m["touches"]["credentials"] = json!([{ "kind": "k", "read_only": bad }]);
        assert_eq!(listed(&m).expect_err("refused"), RefusalCode::ManifestInvalid);
    }
}

#[test]
fn manifest_keys_for_later_specs() {
    let base = base_manifest("built");
    let runner = runner();

    // Credential header.
    let mut m = base.clone();
    m["touches"]["credentials"] = json!([
        { "kind": "a", "header": { "name": "X-Key", "prefix": "Bearer ", "form": "value" } },
        { "kind": "b", "header": { "name": "Authorization", "form": "basic" } }
    ]);
    let summary = listed(&m).expect("loads");
    let header = summary.credentials[0].header.as_ref().expect("header");
    assert_eq!((header.name.as_str(), header.prefix.as_deref()), ("X-Key", Some("Bearer ")));
    assert!(summary.credentials[1].header.as_ref().is_some_and(|h| h.prefix.is_none()));
    for bad in [
        json!({ "name": "X-Key", "form": "digest" }),
        json!({ "name": "bad name", "form": "value" }),
        json!({ "name": "X-Key", "form": "value", "zzz": 1 }),
        json!({ "form": "value" }),
    ] {
        m["touches"]["credentials"] = json!([{ "kind": "a", "header": bad }]);
        assert_eq!(listed(&m).expect_err("refused"), RefusalCode::ManifestInvalid);
    }

    // Internet destinations and the destination of a request.
    let mut m = base.clone();
    m["touches"]["internet"] = json!([{ "name": "upstream", "base_url": "https://api.example/" }]);
    assert!(listed(&m).is_ok());
    for bad in [
        json!([{ "name": "upstream", "base_url": "http://api.example/" }]),
        json!([{ "name": "Upstream", "base_url": "https://api.example/" }]),
        json!([{ "name": "u", "base_url": "https://a.example/" }, { "name": "u", "base_url": "https://b.example/" }]),
    ] {
        m["touches"]["internet"] = bad;
        assert_eq!(listed(&m).expect_err("refused"), RefusalCode::ManifestInvalid);
    }
    let mut m = base.clone();
    m["touches"]["internet"] = json!([{ "name": "upstream", "base_url": "https://api.example/" }]);
    m["collections"][2]["request"]["http"]["destination"] = json!("upstream");
    assert_eq!(listed(&m).expect_err("no destination in touches.http"), RefusalCode::TouchesIncomplete);
    m["touches"]["http"] = json!([{ "method": "GET", "path": "/api/example", "destination": "upstream" }]);
    let summary = listed(&m).expect("loads");
    assert_eq!(summary.collections[2].destination.as_deref(), Some("upstream"));
    m["collections"][2]["request"]["http"]["destination"] = json!("elsewhere");
    assert_eq!(listed(&m).expect_err("unknown destination"), RefusalCode::TouchesIncomplete);

    // Interval and staleness.
    for good in ["60s", "15min", "6h", "1d"] {
        let mut m = base.clone();
        m["collections"][0]["interval"] = json!(good);
        m["collections"][0]["stale_after"] = json!(good);
        let summary = listed(&m).expect(good);
        assert_eq!(summary.collections[0].interval.as_deref(), Some(good));
        assert_eq!(summary.collections[0].stale_after.as_deref(), Some(good));
    }
    for bad in [json!("0s"), json!("5s"), json!("8d"), json!("1.5h"), json!("60"), json!("60 s"), json!("1w"), json!("-1h"), json!(60)] {
        for key in ["interval", "stale_after"] {
            let mut m = base.clone();
            m["collections"][0][key] = bad.clone();
            assert_eq!(listed(&m).expect_err("refused"), RefusalCode::ManifestInvalid, "{key} {bad}");
        }
    }
    let mut m = base.clone();
    m["collections"][2]["interval"] = json!("60s");
    assert_eq!(listed(&m).expect_err("request_only"), RefusalCode::CollectionInvalid);

    // Stream read.
    let stream = json!({ "events": 3, "within_seconds": 5, "discard": 1 });
    let mut m = base.clone();
    m["collections"][2]["decode"] = json!("text");
    m["collections"][2]["request"]["http"]["stream"] = stream.clone();
    assert_eq!(listed(&m).expect_err("touches lacks the stream"), RefusalCode::TouchesIncomplete);
    m["touches"]["http"] = json!([{ "method": "GET", "path": "/api/example", "stream": stream }]);
    let summary = listed(&m).expect("loads");
    let shown = summary.collections[2].stream.as_ref().expect("stream");
    assert_eq!((shown.events, shown.within_seconds, shown.discard), (3, 5, 1));
    for bad in [
        json!({ "events": 0, "within_seconds": 5, "discard": 1 }),
        json!({ "events": 65, "within_seconds": 5, "discard": 1 }),
        json!({ "events": 3, "within_seconds": 0, "discard": 1 }),
        json!({ "events": 3, "within_seconds": 31, "discard": 1 }),
        json!({ "events": 3, "within_seconds": 5, "discard": 9 }),
        json!({ "events": 3, "within_seconds": 5 }),
        json!({ "events": 3, "within_seconds": 5, "discard": 1, "zzz": 1 }),
        json!({ "events": "3", "within_seconds": 5, "discard": 1 }),
    ] {
        let mut m = base.clone();
        m["collections"][2]["decode"] = json!("text");
        m["collections"][2]["request"]["http"]["stream"] = bad.clone();
        assert_eq!(listed(&m).expect_err("refused"), RefusalCode::CollectionInvalid, "{bad}");
    }
    let mut m = base.clone();
    m["collections"][0]["request"]["stream"] = stream.clone();
    assert_eq!(listed(&m).expect_err("stream on read_file"), RefusalCode::CollectionInvalid);
    let mut m = base.clone();
    m["collections"][2]["request"]["http"]["stream"] = stream.clone();
    assert_eq!(listed(&m).expect_err("decode json"), RefusalCode::CollectionInvalid);
    let mut m = base.clone();
    m["collections"][2]["decode"] = json!("text");
    m["collections"][2]["extract"] = json!({ "line": 1 });
    m["collections"][2]["request"]["http"]["stream"] = stream;
    assert_eq!(listed(&m).expect_err("extractor"), RefusalCode::CollectionInvalid);

    // A recorded answer with a sample reaches the script with it; it is no cut answer.
    let built = scripted("return { entities: [{ type: \"equipment\", coverage: \"module_in_read\", name: host.untrusted(JSON.stringify(input.sample)) }] };");
    let shared: SharedRunner = runner.clone();
    let own = Collected {
        items: vec![portulan_core::module::Item::text("data")],
        sample: Some(portulan_core::module::Sample { events: 2, discarded: 1, ended_by: "count".to_owned() }),
        ..Collected::default()
    };
    let call = run_collection(&built.module, "served", &own, &Parameters::new(), &shared, AT);
    assert_eq!(call.outcome.as_str(), "ok", "{:?}", call.detail);
    let name = call.output.expect("output").entities[0].name.clone().expect("name").untrusted_text;
    assert_eq!(serde_json::from_str::<Value>(&name).expect("json"), json!({ "events": 2, "discarded": 1, "ended_by": "count" }));

    // Loading sends nothing.
    let t = Temp::new();
    make_module(t.path(), "built", &base, Some(&script_of("return null;")));
    runner.borrow_mut().arrange("other", Parameters::new(), Answer::Failed { code: "unused".to_owned() });
    let _ = load_roots(None, Some(t.path()));
    assert!(runner.borrow().requests().is_empty());
}

fn refuse(manifest: &Value, script: &str) -> RefusalCode {
    let t = Temp::new();
    let dir = make_module(t.path(), "built", manifest, Some(script));
    refusal_of(&dir)
}

#[test]
fn script_loading_refusals() {
    let manifest = base_manifest("built");
    let ok = script_of("return null;");
    assert!(build("built", &manifest, &ok).module.script.is_some());

    assert_eq!(refuse(&manifest, "exports.served = function ( {"), RefusalCode::ScriptDoesNotCompile);
    assert_eq!(refuse(&manifest, "throw new Error('at load');"), RefusalCode::ScriptDoesNotCompile);
    let started = Instant::now();
    assert_eq!(refuse(&manifest, "while (true) {}"), RefusalCode::ScriptDoesNotCompile);
    assert!(started.elapsed() < Duration::from_secs(3), "the load ends within the limit plus 1 s");
    assert_eq!(
        refuse(&manifest, "exports.second = function () { return null; };"),
        RefusalCode::ScriptMissingFunction
    );
    let mut no_script = manifest.clone();
    drop(no_script.as_object_mut().and_then(|m| m.remove("script")));
    assert_eq!(refuse(&no_script, &ok), RefusalCode::ScriptMissing);

    // A collection with a map whose name the script also exports.
    let mapped = json!({
        "name": "mapped", "capability": "base", "request": { "read_file": "/etc/example" }, "decode": "json",
        "map": { "entity_type": "equipment", "name": { "from": "/n" } }
    });
    let mut with_map = manifest.clone();
    with_map["collections"].as_array_mut().expect("list").push(mapped);
    let t = Temp::new();
    let dir = make_module(t.path(), "built", &with_map, Some(&ok));
    assert!(load_dir(&dir).is_ok(), "a map collection the script does not export loads");
    let exporting = format!("{ok}exports.mapped = function (host, input) {{ return null; }};\n");
    assert_eq!(refuse(&with_map, &exporting), RefusalCode::CollectionInvalid);

    // A `request_only` collection that also has `map` or `returns`.
    let mut request_only_map = manifest.clone();
    request_only_map["collections"][2]["map"] = json!({ "entity_type": "equipment", "name": { "from": "/n" } });
    assert_eq!(refuse(&request_only_map, &ok), RefusalCode::CollectionInvalid, "request_only with map");
    let mut request_only_returns = manifest.clone();
    request_only_returns["collections"][2]["returns"] = json!({ "measures": [{ "name": "x.y", "unit": "1" }] });
    assert_eq!(refuse(&request_only_returns, &ok), RefusalCode::CollectionInvalid, "request_only with returns");

    // A `request_only` collection whose name the script exports.
    let exporting_other = format!("{ok}exports.other = function (host, input) {{ return null; }};\n");
    assert_eq!(refuse(&manifest, &exporting_other), RefusalCode::CollectionInvalid, "request_only exported");

    // An `http` request whose method is not `[A-Z]{1,16}`.
    for method in ["get", "Get", "", "GETGETGETGETGETGET", "GE T"] {
        let mut odd = manifest.clone();
        odd["collections"][2]["request"]["http"]["method"] = json!(method);
        odd["touches"]["http"][0]["method"] = json!(method);
        assert_eq!(refuse(&odd, &ok), RefusalCode::CollectionInvalid, "method {method:?}");
    }
}

#[test]
fn deeply_nested_yaml_is_refused_and_the_others_still_load() {
    // About 131000 levels of block sequence fit in the 256 KiB cap of a manifest.
    let nested = format!("{}x\n", "- ".repeat(130_000));
    assert!(nested.len() < 256 * 1024);
    assert_eq!(yaml_code(&nested), RefusalCode::ManifestInvalid);
    let flow = format!("{}x{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(yaml_code(&flow), RefusalCode::ManifestInvalid);
    let map_in_seq = format!("{}a: 1\n", "- ".repeat(100));
    assert_eq!(yaml_code(&map_in_seq), RefusalCode::ManifestInvalid);

    let temp = Temp::new();
    copy_dir(&example_dir(), &temp.path().join("example_appliance"));
    write(&temp.path().join("deep/manifest.yaml"), &nested);
    let listing = load_roots(None, Some(temp.path()));
    assert_eq!(listing.len(), 2);
    for entry in &listing {
        match entry.directory.as_str() {
            "deep" => assert_eq!(entry.code(), Some(RefusalCode::ManifestInvalid)),
            _ => assert!(matches!(entry.status, Status::Loaded(_)), "the example still loads"),
        }
    }
}
