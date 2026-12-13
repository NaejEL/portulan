//! The published schema of the API and the documentation (AC25, AC28).

use super::common::*;
use portulan_core::enrolment::Code;
use portulan_core::enrolment::api::routes::routes;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

fn schema() -> Value {
    let text = fs::read_to_string(repo_dir().join("schemas/enrolment-api.schema.json")).expect("the schema");
    portulan_core::from_str(&text).expect("the schema is strict JSON")
}

/// Every string of a JSON value, keys included.
fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
        Value::Object(map) => {
            for (k, v) in map {
                out.push(k.clone());
                strings(v, out);
            }
        }
        _ => {}
    }
}

/// The codes of the "Error codes (closed list)" line of the spec: the words in backticks
/// before the sentence that says who added the last ones.
///
/// The build container does not receive `specs/`, so the list is also committed as
/// `tests/enrolment/spec_error_codes.txt`; where the spec is present the two must agree.
fn spec_codes() -> BTreeSet<String> {
    let committed: BTreeSet<String> = fs::read_to_string(data_dir().join("spec_error_codes.txt"))
        .expect("the committed list of the spec's codes")
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    if let Ok(text) = fs::read_to_string(repo_dir().join("specs/SPEC-policy-generation-and-enrolment.md")) {
        let line = text.lines().find(|l| l.contains("Error codes (closed list):")).expect("the closed list of the spec");
        let list = line.split("The last two").next().unwrap_or(line);
        let in_spec: BTreeSet<String> = list.split('`').skip(1).step_by(2).map(str::to_owned).collect();
        assert_eq!(in_spec, committed, "tests/enrolment/spec_error_codes.txt differs from the spec's scope 9");
    }
    committed
}

/// The fenced blocks of a Markdown text that are tagged `json`.
fn json_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match &mut current {
            None if line.trim_start().starts_with("```json") => current = Some(String::new()),
            None => {}
            Some(_) if line.trim_start().starts_with("```") => blocks.extend(current.take()),
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
        }
    }
    blocks
}

#[test]
fn enrolment_schema_matches_api() {
    let schema = schema();
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");

    // The routes: the table, no more.
    let listed: Vec<(String, String)> = schema["x-routes"]
        .as_array()
        .expect("routes")
        .iter()
        .map(|r| (r["method"].as_str().expect("method").to_owned(), r["path"].as_str().expect("path").to_owned()))
        .collect();
    let table: Vec<(String, String)> = routes().into_iter().map(|(m, p)| (m.to_owned(), p.to_owned())).collect();
    assert_eq!(listed, table);
    let mut every = Vec::new();
    strings(&schema, &mut every);
    let paths: BTreeSet<&str> = every.iter().map(String::as_str).filter(|s| s.starts_with("/api/")).collect();
    assert_eq!(paths, table.iter().map(|(_, p)| p.as_str()).collect::<BTreeSet<_>>());

    // The codes: the list of the API, no more, and the routes use only those.
    let codes: Vec<&str> = Code::ALL.iter().map(|c| c.as_str()).collect();
    let declared: Vec<&str> = schema["$defs"]["error_code"]["enum"].as_array().expect("codes").iter().filter_map(Value::as_str).collect();
    assert_eq!(declared, codes);
    // The approved spec's closed list (scope 9) is the source of truth: the code, the schema
    // and the documentation name exactly its codes.
    let mut in_spec = spec_codes();
    assert!(in_spec.len() >= 23 && in_spec.contains("internal_error"), "{in_spec:?}");
    // SPEC-stream-ingestion-and-event-storage scope 2 adds seven codes to the closed list.
    in_spec.extend(
        [
            "listen_not_declared",
            "bind_invalid",
            "port_invalid",
            "sender_invalid",
            "listener_conflict",
            "sender_conflict",
            "setting_incomplete",
        ]
        .map(str::to_owned),
    );
    assert_eq!(declared.iter().copied().collect::<BTreeSet<_>>(), in_spec.iter().map(String::as_str).collect::<BTreeSet<_>>());
    assert_eq!(declared.len(), in_spec.len());
    for route in schema["x-routes"].as_array().expect("routes") {
        for code in route["errors"].as_array().expect("errors") {
            assert!(codes.contains(&code.as_str().expect("a code")), "{route}");
        }
    }
    let used: BTreeSet<&str> = schema["x-routes"]
        .as_array()
        .expect("routes")
        .iter()
        .flat_map(|r| r["errors"].as_array().into_iter().flatten().filter_map(Value::as_str))
        .collect();
    assert!(used.len() >= 15, "the routes name the codes they produce");

    // Every reference points inside the schema.
    for text in &every {
        if let Some(target) = text.strip_prefix("#/$defs/") {
            assert!(schema["$defs"].get(target).is_some(), "no definition {target}");
        }
    }

    // The documentation: strict JSON in every block, and the headings the spec requires.
    let doc = fs::read_to_string(repo_dir().join("docs/enrolment.md")).expect("docs/enrolment.md");
    let blocks = json_blocks(&doc);
    assert!(!blocks.is_empty(), "the documentation gives examples");
    for block in &blocks {
        assert!(portulan_core::from_str::<Value>(block).is_ok(), "not strict JSON:\n{block}");
    }
    for heading in [
        "## Executor targets",
        "## HTTP appliances",
        "## Touches before activation",
        "## Methods beyond GET",
        "## Policy generation",
        "## Pasted commands",
        "## Revisions",
        "## API",
        "## Error codes",
        "## Not verified on real devices",
    ] {
        assert!(doc.lines().any(|l| l == heading), "no heading {heading}");
    }
    for code in codes {
        assert!(doc.contains(&format!("`{code}`")), "the documentation does not name {code}");
    }
    for (method, path) in &table {
        assert!(doc.contains(&format!("`{method} {path}`")), "the documentation does not name {method} {path}");
    }
    for term in ["revision", "grant values", "review_required", "left_in_place", "U3", "U4", "ADR 0029"] {
        assert!(doc.contains(term), "the documentation lacks {term}");
    }
}
