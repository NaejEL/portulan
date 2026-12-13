//! What the user sees before activating a module (the touches report, ADR 0004,
//! ADR 0024, ADR 0038) and what changes between two revisions (the diff, ADR 0025).
//! The report holds data and flags; the sentences belong to the front end (Q24).

use super::model::{InstallPlan, Snapshot};
use crate::module::manifest::{Capability, Manifest};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The directory of the sudo rules: an install there runs as root.
const SUDOERS_DIR: &str = "/etc/sudoers.d/";

/// The kind of a module: the capability of all its collections, or `mixed`.
pub fn kind_of(manifest: &Manifest) -> &'static str {
    let all = |wanted: Capability| manifest.collections.iter().all(|c| c.capability == wanted);
    if all(Capability::Base) {
        "base"
    } else if all(Capability::Http) {
        "http"
    } else if all(Capability::Streams) {
        "streams"
    } else {
        "mixed"
    }
}

/// The part of the report that comes from the manifest alone.
pub fn manifest_report(manifest: &Manifest) -> Value {
    let touches = &manifest.touches;
    let collections: Vec<Value> = manifest
        .collections
        .iter()
        .map(|c| {
            json!({
                "capability": c.capability,
                "name": c.name,
                "parameters": c.parameters,
                "request": c.request,
            })
        })
        .collect();
    let credentials: Vec<Value> = touches
        .credentials
        .iter()
        .map(|c| {
            json!({
                "header": c.header,
                "kind": c.kind,
                "read_only": c.read_only,
                "weaker_than_ssh_key": true,
            })
        })
        .collect();
    let installs: Vec<Value> = touches
        .installs
        .iter()
        .map(|i| json!({ "content": i.content, "path": i.path, "runs_as_root": i.path.starts_with(SUDOERS_DIR) }))
        .collect();
    json!({
        "collections": collections,
        "commands_run": touches.commands_run,
        "coverage": manifest.coverage,
        "credentials": credentials,
        "description": manifest.description,
        "files_read": touches.files_read,
        "http": touches.http,
        "installs": installs,
        "internet": touches.internet,
        "listens": touches.listens,
        "module": manifest.name,
        "opt_in_methods": manifest.opt_in_methods(),
        "version": manifest.version,
    })
}

/// The touches report of a module: the manifest part and the methods the user accepted.
pub fn touches_report(manifest: &Manifest, opted_in: &BTreeSet<String>) -> Value {
    let mut report = manifest_report(manifest);
    report["opted_in_methods"] = json!(opted_in);
    report
}

fn names<V>(map: &BTreeMap<String, V>, other: &BTreeMap<String, V>, keep: impl Fn(&V, &V) -> bool) -> (Vec<String>, Vec<String>, Vec<String>) {
    let added = map.keys().filter(|k| !other.contains_key(*k)).cloned().collect();
    let removed = other.keys().filter(|k| !map.contains_key(*k)).cloned().collect();
    let changed = map
        .iter()
        .filter(|(k, v)| other.get(*k).is_some_and(|o| !keep(v, o)))
        .map(|(k, _)| k.clone())
        .collect();
    (added, removed, changed)
}

fn install_value(plan: &InstallPlan) -> Value {
    json!({ "lines": plan.lines, "path": plan.path, "whole": plan.whole })
}

/// The structured difference between the applied snapshot and a proposed one (scope 6).
pub fn diff(applied: Option<&Snapshot>, proposed: &Snapshot) -> Value {
    let empty = Snapshot::default();
    let before = applied.unwrap_or(&empty);
    let (added, removed, changed) = names(&proposed.capabilities, &before.capabilities, |a, b| a == b);
    let (target_added, target_removed, target_changed) = names(&proposed.targets, &before.targets, |a, b| a == b);

    let mut installs_added = Vec::new();
    let mut installs_changed = Vec::new();
    let mut installs_removed = Vec::new();
    let mut left_in_place = Vec::new();
    for (path, plan) in &proposed.installs {
        match before.installs.get(path) {
            None => installs_added.push(install_value(plan)),
            Some(old) if old.lines != plan.lines || old.whole != plan.whole => {
                let new_lines: Vec<&String> = plan.lines.iter().filter(|l| !old.lines.contains(*l)).collect();
                installs_changed.push(json!({ "lines": plan.lines, "lines_added": new_lines, "path": path, "whole": plan.whole }));
            }
            Some(_) => {}
        }
    }
    for (path, old) in &before.installs {
        let now = proposed.installs.get(path);
        if old.whole && now.is_none() {
            installs_removed.push(json!({ "path": path }));
        } else if !old.whole {
            let gone: Vec<&String> = old
                .lines
                .iter()
                .filter(|l| !now.is_some_and(|p| p.lines.contains(*l)))
                .collect();
            if !gone.is_empty() {
                left_in_place.push(json!({ "lines": gone, "path": path }));
            }
        }
    }
    json!({
        "capabilities": { "added": added, "changed": changed, "removed": removed },
        "installs": {
            "added": installs_added,
            "changed": installs_changed,
            "left_in_place": left_in_place,
            "removed": installs_removed,
        },
        "methods": {
            "added": proposed.methods.difference(&before.methods).collect::<Vec<_>>(),
            "removed": before.methods.difference(&proposed.methods).collect::<Vec<_>>(),
        },
        "targets": { "added": target_added, "changed": target_changed, "removed": target_removed },
    })
}

/// What the command of an update writes: the installs that are new or changed since the
/// applied snapshot (appended files keep only their new lines), and the files that a
/// deactivated module owned whole. A first command writes every install.
pub fn pending_installs(applied: Option<&Snapshot>, proposed: &Snapshot) -> (Vec<InstallPlan>, Vec<String>) {
    let Some(before) = applied else {
        return (proposed.installs.values().cloned().collect(), Vec::new());
    };
    let mut writes = Vec::new();
    for (path, plan) in &proposed.installs {
        match before.installs.get(path) {
            Some(old) if old == plan => {}
            Some(old) if !plan.whole && !old.whole => {
                let lines: Vec<String> = plan.lines.iter().filter(|l| !old.lines.contains(*l)).cloned().collect();
                if !lines.is_empty() {
                    writes.push(InstallPlan { lines, ..plan.clone() });
                }
            }
            _ => writes.push(plan.clone()),
        }
    }
    let removals = before
        .installs
        .iter()
        .filter(|(path, old)| old.whole && !proposed.installs.contains_key(*path))
        .map(|(path, _)| path.clone())
        .collect();
    (writes, removals)
}
