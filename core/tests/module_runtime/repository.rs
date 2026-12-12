//! Checks that apply to the repository's module directories and to its documentation
//! (AC25, AC26, AC28, AC34).

use super::common::*;
use portulan_core::module::generic::violations;
use portulan_core::module::manifest::MAP_LEVELS;
use portulan_core::module::static_check::FINDING_CODES;
use portulan_core::module::{Outcome, RefusalCode, static_check};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(read) = fs::read_dir(root) else { return out };
    for entry in read.filter_map(Result::ok) {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            out.extend(files_under(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// Q16: a file is Rust code when its name ends in `.rs` in any letter case, or is named
/// `Cargo.toml` or `Cargo.lock`.
fn rust_files(root: &Path) -> Vec<PathBuf> {
    files_under(root)
        .into_iter()
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name.to_ascii_lowercase().ends_with(".rs") || name == "Cargo.toml" || name == "Cargo.lock"
        })
        .collect()
}

#[test]
fn module_directories_hold_no_rust() {
    for root in [repo_dir().join("modules"), crate_dir().join("tests/modules")] {
        assert_eq!(rust_files(&root), Vec::<PathBuf>::new(), "{}", root.display());
    }
    let temp = Temp::new();
    for name in ["lib.rs", "UPPER.RS", "Cargo.toml", "Cargo.lock"] {
        write(&temp.path().join("sub").join(name), "");
    }
    write(&temp.path().join("sub/fine.js"), "");
    assert_eq!(rust_files(temp.path()).len(), 4);
}

#[test]
fn module_examples_are_generic() {
    let root = crate_dir().join("tests/modules");
    let files = files_under(&root);
    assert!(!files.is_empty());
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        assert_eq!(violations(&text), [], "{}", path.display());
    }
    let manifest = fs::read_to_string(example_dir().join("manifest.yaml")).expect("read");
    let loaded = portulan_core::module::Manifest::from_yaml(&manifest).expect("loads");
    assert!(loaded.description.to_lowercase().contains("fictional"), "{}", loaded.description);

    // The rule itself.
    for (rule, text) in [
        ("ipv4", "{\"a\": \"10.1.2.3\"}"),
        ("ipv6", "{\"a\": \"2001:4860:4860::8888\"}"),
        ("mac", "{\"a\": \"aa:bb:cc:dd:ee:ff\"}"),
        ("hostname", "{\"hostname\": \"router.corp.local\"}"),
    ] {
        let found: Vec<&str> = violations(text).iter().map(|v| v.rule).collect();
        assert_eq!(found, [rule], "{text}");
    }
    // A name that only ends with the letters of a reserved name is not under it.
    for host in ["notexample.com", "myexample.net", "xexample.org", "a.notexample.org", "example.com.evil.test.corp"] {
        let text = json!({ "hostname": host }).to_string();
        let found: Vec<&str> = violations(&text).iter().map(|v| v.rule).collect();
        assert_eq!(found, ["hostname"], "{host}");
    }
    for host in ["example.com", "example.net", "example.org", "www.example.com", "a.b.example.org", "Example.COM"] {
        let text = json!({ "hostname": host }).to_string();
        assert_eq!(violations(&text), [], "{host}");
    }
    for text in [
        "{\"a\": \"192.0.2.1\"}",
        "{\"a\": \"198.51.100.7\"}",
        "{\"a\": \"203.0.113.9\"}",
        "{\"a\": \"2001:db8::1\"}",
        "{\"a\": \"00:00:5e:00:53:01\"}",
        "{\"hostname\": \"unit01.example\"}",
        "{\"hostname\": \"a.example.org\"}",
    ] {
        assert_eq!(violations(text), [], "{text}");
    }
}

fn bullets_of(heading: &str) -> BTreeSet<String> {
    doc_bullets(heading).into_iter().collect()
}

#[test]
fn docs_list_every_code() {
    let text = fs::read_to_string(repo_dir().join("docs/modules.md")).expect("docs/modules.md exists");
    for heading in [
        "Directory",
        "Manifest",
        "Collections",
        "Mapping forms",
        "Script",
        "Host API",
        "Globals",
        "Bounds",
        "Outcomes",
        "Refusals",
        "Testing a module",
    ] {
        assert!(text.lines().any(|l| l == format!("## {heading}")), "the section `{heading}` is missing");
    }
    let refusals: BTreeSet<String> = RefusalCode::ALL.iter().map(|c| c.as_str().to_owned()).collect();
    assert_eq!(bullets_of("Refusals"), refusals);
    let outcomes: BTreeSet<String> = Outcome::ALL.iter().map(|c| c.as_str().to_owned()).collect();
    assert_eq!(bullets_of("Outcomes"), outcomes);
    let keys: BTreeSet<String> = MAP_LEVELS.iter().flat_map(|(_, keys)| keys.iter().map(|k| (*k).to_owned())).collect();
    assert_eq!(bullets_of("Mapping forms"), keys);
    for word in refusals.iter().chain(&outcomes).chain(&keys) {
        assert!(text.contains(&format!("`{word}`")), "`{word}` is not in docs/modules.md");
    }
    // No code is named outside its section: the other sections hold no refusal code or
    // outcome that the lists do not give.
    let known: BTreeSet<&String> = refusals.iter().chain(&outcomes).collect();
    for line in text.lines().filter(|l| l.starts_with("- `")) {
        let word = line.strip_prefix("- `").and_then(|l| l.split('`').next()).unwrap_or("");
        let looks_like_code = word.starts_with("name_")
            || word.starts_with("manifest_")
            || word.starts_with("script_")
            || word.starts_with("request_")
            || word.starts_with("answer_")
            || word.ends_with("_invalid")
            || word.ends_with("_incomplete");
        if looks_like_code && !word.contains('.') {
            let listed = known.iter().any(|k| k.as_str() == word);
            let documented_elsewhere = ["testdata_name_invalid", "testdata_missing", "testdata_invalid", "collect_invalid", "answer_arrangement_invalid", "answer_not_arranged", "answer_too_large", "answer_invalid", "request_parameters_invalid"].contains(&word);
            assert!(listed || documented_elsewhere, "`{word}` is not a refusal code or an outcome");
        }
    }
}

fn module_with(mutate: impl FnOnce(&mut Value)) -> (Temp, PathBuf) {
    let mut manifest = base_manifest("built");
    mutate(&mut manifest);
    let temp = Temp::new();
    let dir = make_module(temp.path(), "built", &manifest, Some(&script_of("return null;")));
    (temp, dir)
}

fn codes_of(dir: &Path) -> Vec<&'static str> {
    static_check(dir).iter().map(|f| f.code).collect()
}

fn extra_answer(about: Value, body: Value) -> impl FnOnce(&Path) {
    move |dir: &Path| {
        let mut doc = json!({ "about": about });
        for (k, v) in body.as_object().expect("object") {
            doc[k] = v.clone();
        }
        write(&dir.join("testdata/extra.json"), &doc.to_string());
    }
}

fn origin(collection: &str) -> Value {
    json!({ "collection": collection, "synthesised": true, "source": "Invented by a test." })
}

#[test]
fn static_check_findings() {
    assert_eq!(codes_of(&example_dir()), Vec::<&str>::new(), "the example has no finding");
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut expect = |what: &str, dir: &Path, code: &'static str| {
        assert_eq!(codes_of(dir), [code], "{what}: {:?}", static_check(dir));
        seen.insert(code);
    };

    // The manifest does not load.
    let temp = Temp::new();
    let empty = temp.path().join("empty");
    fs::create_dir_all(&empty).expect("mkdir");
    expect("no manifest", &empty, "module_not_loaded");
    let findings = static_check(&empty);
    assert_eq!(findings[0].refusal, Some(RefusalCode::ManifestMissing));

    // A collection with no recorded answer.
    let (_t, dir) = module_with(|_| {});
    assert!(codes_of(&dir).is_empty(), "{:?}", static_check(&dir));
    fs::remove_file(dir.join("testdata/second.json")).expect("remove");
    expect("no recorded answer", &dir, "collection_without_recorded_answer");

    // A recorded answer of an unknown collection.
    let (_t, dir) = module_with(|_| {});
    extra_answer(origin("nope"), json!({ "text": "x" }))(&dir);
    expect("unknown collection", &dir, "recorded_answer_unknown_collection");

    // A recorded answer with no origin.
    for about in [
        json!({ "collection": "second", "synthesised": true }),
        json!({ "collection": "second", "synthesised": true, "source": "" }),
        json!({ "collection": "second", "synthesised": true, "source": "  " }),
        json!({ "collection": "second", "source": "Invented." }),
        json!({ "collection": "second", "synthesised": "yes", "source": "Invented." }),
    ] {
        let (_t, dir) = module_with(|_| {});
        extra_answer(about.clone(), json!({ "text": "x" }))(&dir);
        expect(&about.to_string(), &dir, "recorded_answer_without_origin");
    }

    // A recorded answer that is not generic, one case per rule.
    for (rule, body) in [
        ("ipv4", json!({ "text": "from 10.1.2.3 today" })),
        ("ipv6", json!({ "text": "from 2001:4860:4860::8888 today" })),
        ("mac", json!({ "text": "aa:bb:cc:dd:ee:ff" })),
        ("hostname", json!({ "json": { "hostname": "router.corp.local" } })),
    ] {
        let (_t, dir) = module_with(|_| {});
        extra_answer(origin("second"), body)(&dir);
        expect(rule, &dir, "recorded_answer_not_generic");
    }

    // A string parameter whose pattern is not anchored.
    for pattern in ["[a-z]{1,8}", "^[a-z]{1,8}", "[a-z]{1,8}$"] {
        let (_t, dir) = module_with(|m| m["collections"][2]["parameters"][0]["pattern"] = json!(pattern));
        expect(pattern, &dir, "parameter_pattern_not_anchored");
    }

    // A pattern that lets a traversal, an empty string or a control character through.
    for pattern in ["^.*$", "^[a-z./]+$", "^[a-z]*$", "^[^\\n]+$"] {
        let (_t, dir) = module_with(|m| m["collections"][2]["parameters"][0]["pattern"] = json!(pattern));
        expect(pattern, &dir, "parameter_pattern_allows_traversal");
    }

    let all: BTreeSet<&str> = FINDING_CODES.into_iter().collect();
    assert_eq!(seen, all, "every finding code is shown");
}
