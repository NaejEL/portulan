//! The local policy of an executor target, generated from the manifests of its active
//! modules (ADR 0008, ADR 0017, ADR 0025). The format is the shell executor's, written in
//! `docs/protocol/executor-base.md` section 13. The output is deterministic: one line of
//! compact JSON ending with LF, capabilities sorted by name.

use super::config::{Config, MAX_OUTPUT_BYTES, TIMEOUT_S};
use super::error::{ApiError, Code, R};
use crate::module::manifest::{Capability, Collection, Extract, Manifest, ParamKind, Parameter, Request, is_module_name};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The policy and the capabilities it holds, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellPolicy {
    pub text: String,
    pub capabilities: BTreeMap<String, Value>,
}

/// A capability name as the executors accept it: `[A-Za-z0-9._:/_-]{1,128}` (EB-28).
pub fn capability_name_ok(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'/' | b'-'))
}

/// The inside of a `{name}` slot, when the whole text is one slot.
pub fn slot_of(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('{')?.strip_suffix('}')?;
    is_module_name(inner).then_some(inner)
}

/// A parameter pattern of a manifest is anchored; the executors' dialect has no anchor
/// and matches the whole value (EB-31), so the anchors are dropped.
pub fn bare_pattern(pattern: &str) -> &str {
    let pattern = pattern.strip_prefix('^').unwrap_or(pattern);
    if pattern.ends_with('$') && !pattern.ends_with("\\$") { &pattern[..pattern.len() - 1] } else { pattern }
}

/// The typed parameters of a collection, as a policy lists them.
pub fn params_json(parameters: &[Parameter]) -> Vec<Value> {
    parameters
        .iter()
        .map(|p| match (p.kind, &p.pattern) {
            (ParamKind::String, Some(pattern)) => json!({ "name": p.name, "pattern": bare_pattern(pattern), "type": "string" }),
            (ParamKind::String, None) => json!({ "name": p.name, "type": "string" }),
            (ParamKind::Integer, _) => json!({ "name": p.name, "type": "integer" }),
        })
        .collect()
}

fn extractor(extract: &Extract) -> Value {
    match extract {
        Extract::Whole => json!({ "kind": "whole" }),
        Extract::Line(n) => json!({ "kind": "line", "n": n }),
        Extract::Field(n) => json!({ "kind": "field", "n": n, "separator": "whitespace" }),
        Extract::KeyValue(key) => json!({ "key": key, "kind": "key_value", "separator": "=" }),
    }
}

fn capability(manifest: &Manifest, collection: &Collection) -> Option<(String, Value)> {
    if collection.capability != Capability::Base {
        return None;
    }
    let name = format!("{}/{}", manifest.name, collection.name);
    let read = match &collection.request {
        Request::ReadFile(path) if path.contains('*') => json!({ "glob": true, "read_file": path }),
        Request::ReadFile(path) => json!({ "read_file": path }),
        Request::Run(argv) => {
            let declared: Vec<&str> = collection.parameters.iter().map(|p| p.name.as_str()).collect();
            let words: Vec<Value> = argv
                .iter()
                .map(|word| match slot_of(word) {
                    Some(slot) if declared.contains(&slot) => json!({ "param": slot }),
                    _ => json!(word),
                })
                .collect();
            json!({ "run": words })
        }
        _ => return None,
    };
    let mut value = json!({
        "kind": "collect",
        "name": name,
        "steps": [read, { "extract": extractor(&collection.extract) }],
    });
    if !collection.parameters.is_empty() {
        value["params"] = Value::Array(params_json(&collection.parameters));
    }
    Some((name, value))
}

/// The policy of a target for the manifests of its active modules (scope 1).
pub fn shell_policy(cfg: &Config, manifests: &[&Manifest]) -> R<ShellPolicy> {
    let mut capabilities = BTreeMap::new();
    for manifest in manifests {
        for collection in &manifest.collections {
            let Some((name, value)) = capability(manifest, collection) else { continue };
            if !capability_name_ok(&name) {
                return Err(ApiError::new(
                    Code::CapabilityNameInvalid,
                    format!("module `{}` gives a capability name the executor refuses", manifest.name),
                ));
            }
            capabilities.insert(name, value);
        }
    }
    let policy = json!({
        "capabilities": capabilities.values().cloned().collect::<Vec<Value>>(),
        "limits": { "max_output_bytes": MAX_OUTPUT_BYTES, "timeout_s": TIMEOUT_S },
        "log": { "keep": 2, "max_bytes": 65536, "path": format!("{}/executor.log", cfg.log_dir.trim_end_matches('/')) },
        "policy_version": "0.1",
        "posture": "observation_only",
    });
    let mut text = serde_json::to_string(&policy)
        .map_err(|_| ApiError::fault())?;
    text.push('\n');
    Ok(ShellPolicy { text, capabilities })
}
