//! The static checks that apply to every module (SPEC-module-runtime Q25): the manifest
//! loads, every collection has a recorded answer, every recorded answer states its origin
//! and is generic, and every string parameter pattern is anchored and refuses path
//! traversal. They run in the repository test for every module directory and behind
//! `portulan module test`, so that a third-party module gets the same checks.

use super::codes::RefusalCode;
use super::engine;
use super::generic;
use super::loader::{TESTDATA_CAP, is_plain_dir, load_dir, read_plain};
use super::manifest::ParamKind;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The codes of a finding, closed.
pub const FINDING_CODES: [&str; 7] = [
    "module_not_loaded",
    "collection_without_recorded_answer",
    "recorded_answer_unknown_collection",
    "recorded_answer_without_origin",
    "recorded_answer_not_generic",
    "parameter_pattern_not_anchored",
    "parameter_pattern_allows_traversal",
];

/// One thing a static check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    pub detail: String,
    /// For `module_not_loaded`: the loader's refusal code.
    pub refusal: Option<RefusalCode>,
}

fn finding(code: &'static str, detail: impl AsRef<str>) -> Finding {
    Finding { code, detail: super::codes::clean(detail.as_ref()), refusal: None }
}

/// The strings a path parameter must not accept.
const TRAVERSAL: [&str; 8] = ["..", "../x", "a/../b", "/etc/passwd", "", "a\nb", "a\rb", "a\u{0}b"];

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(read) = fs::read_dir(&next) else { continue };
        for entry in read.filter_map(Result::ok) {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => pending.push(path),
                Ok(t) if t.is_file() => files.push(path),
                _ => {}
            }
        }
    }
    files.sort();
    files
}

/// Runs the static checks on one module directory. An empty list means the module
/// passes.
pub fn static_check(dir: &Path) -> Vec<Finding> {
    let module = match load_dir(dir) {
        Ok(module) => module,
        Err(refusal) => {
            return vec![Finding {
                code: "module_not_loaded",
                detail: refusal.to_string(),
                refusal: Some(refusal.code),
            }];
        }
    };
    let manifest = &module.manifest;
    let mut findings = Vec::new();
    let declared: BTreeSet<&str> = manifest.collections.iter().map(|c| c.name.as_str()).collect();
    let mut answered: BTreeSet<String> = BTreeSet::new();

    let testdata = dir.join("testdata");
    // A `testdata/` that is a link to another folder is not followed: it holds nothing.
    let recorded = if is_plain_dir(dir, "testdata") { files_under(&testdata) } else { Vec::new() };
    for path in recorded {
        let shown = path.strip_prefix(&testdata).unwrap_or(&path).display().to_string();
        let Ok(bytes) = read_plain(&path, TESTDATA_CAP) else { continue };
        let Ok(text) = String::from_utf8(bytes) else { continue };
        let mut seen = BTreeSet::new();
        for v in generic::violations(&text) {
            if seen.insert(v.rule) {
                findings.push(finding(
                    "recorded_answer_not_generic",
                    format!("{shown}: {} `{}` is not a documentation literal", v.rule, v.text),
                ));
            }
        }
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else { continue };
        let Some(about) = map.get("about") else { continue };
        let collection = about.get("collection").and_then(Value::as_str);
        match collection {
            Some(name) if declared.contains(name) => {
                answered.insert(name.to_owned());
            }
            other => findings.push(finding(
                "recorded_answer_unknown_collection",
                format!("{shown}: `{}` is not a declared collection", other.unwrap_or("")),
            )),
        }
        let source_ok = about.get("source").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
        let synthesised_ok = about.get("synthesised").is_some_and(Value::is_boolean);
        if !source_ok || !synthesised_ok {
            findings.push(finding(
                "recorded_answer_without_origin",
                format!("{shown}: about.source and about.synthesised must state the origin"),
            ));
        }
    }
    for c in &manifest.collections {
        if !answered.contains(&c.name) {
            findings.push(finding(
                "collection_without_recorded_answer",
                format!("no recorded answer names the collection `{}`", c.name),
            ));
        }
    }

    for c in &manifest.collections {
        for p in c.parameters.iter().filter(|p| p.kind == ParamKind::String) {
            let Some(pattern) = &p.pattern else { continue };
            let anchored = pattern.starts_with('^') && pattern.ends_with('$') && !pattern.ends_with("\\$");
            if !anchored {
                findings.push(finding(
                    "parameter_pattern_not_anchored",
                    format!("`{}` of `{}` must start with ^ and end with $", p.name, c.name),
                ));
                continue;
            }
            let texts: Vec<String> = TRAVERSAL.iter().map(|s| (*s).to_owned()).collect();
            match engine::regex_test(pattern, &texts) {
                Ok(results) => {
                    let accepted: Vec<String> = results
                        .iter()
                        .zip(&texts)
                        .filter(|(matched, _)| **matched)
                        .map(|(_, text)| format!("{text:?}"))
                        .collect();
                    if !accepted.is_empty() {
                        findings.push(finding(
                            "parameter_pattern_allows_traversal",
                            format!("`{}` of `{}` accepts {}", p.name, c.name, accepted.join(", ")),
                        ));
                    }
                }
                Err(e) => findings.push(finding(
                    "parameter_pattern_allows_traversal",
                    format!("`{}` of `{}` could not be tried: {e}", p.name, c.name),
                )),
            }
        }
    }
    findings
}

/// `<module>: methods <sorted list>; opt-in <sorted list>`: the declared request methods
/// and those beyond the default one, which need the user's opt-in (ADR 0037).
pub fn methods_line(dir: &Path) -> String {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("?");
    match load_dir(dir) {
        Ok(module) => format!(
            "{name}: methods [{}]; opt-in [{}]",
            module.manifest.methods().join(", "),
            module.manifest.opt_in_methods().join(", ")
        ),
        Err(refusal) => format!("{name}: refused {}", refusal.code),
    }
}
