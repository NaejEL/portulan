//! The http executor's policy, generated from the appliance targets, the modules active on
//! them and the user's opt-in beyond the default method (ADR 0023, ADR 0034, ADR 0037,
//! ADR 0038). The format is in `docs/protocol/executor-http.md` section 5.

use super::config::Config;
use super::error::{ApiError, Code, R};
use super::shell_policy::{capability_name_ok, params_json, slot_of};
use crate::module::manifest::{Capability, Collection, Header, HeaderForm, Manifest, Request};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// An appliance target and the modules active on it.
pub struct Appliance<'a> {
    pub id: String,
    pub address: String,
    pub port: u16,
    /// The pasted pin. An appliance without one is not in the policy yet.
    pub pin: Option<String>,
    pub modules: Vec<&'a Manifest>,
}

/// The policy and its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpPolicy {
    pub text: String,
    pub capabilities: BTreeMap<String, Value>,
    pub targets: BTreeMap<String, Value>,
    /// The methods of the capabilities the policy holds.
    pub methods: BTreeSet<String>,
}

/// The credential header an appliance's active modules declare: they must agree.
pub fn appliance_header(modules: &[&Manifest]) -> R<Option<Header>> {
    let mut found: Option<Header> = None;
    for manifest in modules {
        for credential in &manifest.touches.credentials {
            let Some(header) = &credential.header else { continue };
            match &found {
                Some(other) if other != header => {
                    return Err(ApiError::new(
                        Code::ModuleKindMismatch,
                        "the modules of one appliance declare different credential headers",
                    ));
                }
                _ => found = Some(header.clone()),
            }
        }
    }
    Ok(found)
}

fn header_json(header: &Header) -> Value {
    let form = match header.form {
        HeaderForm::Value => "value",
        HeaderForm::Basic => "basic",
    };
    match &header.prefix {
        Some(prefix) => json!({ "form": form, "name": header.name, "prefix": prefix }),
        None => json!({ "form": form, "name": header.name }),
    }
}

/// Splits a request path at `?`: the path template and the query entries (scope 11).
fn split_path(path: &str, collection: &Collection) -> (String, Vec<Value>) {
    let Some((template, query)) = path.split_once('?') else { return (path.to_owned(), Vec::new()) };
    let entries = query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            match slot_of(value) {
                Some(slot) if collection.parameters.iter().any(|p| p.name == slot) => json!({ "name": name, "param": slot }),
                _ => json!({ "name": name, "value": value }),
            }
        })
        .collect();
    (template.to_owned(), entries)
}

fn base_url(address: &str, port: u16) -> String {
    if address.contains(':') { format!("https://[{address}]:{port}") } else { format!("https://{address}:{port}") }
}

fn name_error(manifest: &Manifest) -> ApiError {
    ApiError::new(
        Code::CapabilityNameInvalid,
        format!("module `{}` gives a name the executor refuses", manifest.name),
    )
}

fn versions_error(manifest: &Manifest) -> ApiError {
    ApiError::new(
        Code::CapabilityNameInvalid,
        format!("two appliances hold versions of module `{}` that give one name different content", manifest.name),
    )
}

/// The http executor's policy (scope 2). `opt_ins` holds, by module, the methods beyond
/// the default one that the user accepted.
pub fn http_policy(
    cfg: &Config,
    appliances: &[Appliance<'_>],
    opt_ins: &BTreeMap<String, BTreeSet<String>>,
) -> R<HttpPolicy> {
    let mut targets: BTreeMap<String, Value> = BTreeMap::new();
    // Every acknowledged manifest active somewhere, each with the pinned appliances that
    // hold that very manifest: two appliances may hold different versions of a module.
    let mut modules: Vec<(&Manifest, BTreeSet<String>)> = Vec::new();
    for appliance in appliances {
        let header = appliance_header(&appliance.modules)?;
        for manifest in appliance.modules.iter().copied() {
            let index = match modules.iter().position(|(m, _)| *m == manifest) {
                Some(index) => index,
                None => {
                    modules.push((manifest, BTreeSet::new()));
                    modules.len() - 1
                }
            };
            if appliance.pin.is_some() {
                modules[index].1.insert(appliance.id.clone());
            }
        }
        let Some(pin) = &appliance.pin else { continue };
        let mut target = json!({
            "base_url": base_url(&appliance.address, appliance.port),
            "name": appliance.id,
            "tls": { "pin": pin, "trust": "pin" },
        });
        if let Some(header) = header {
            target["credential_header"] = header_json(&header);
        }
        targets.insert(appliance.id.clone(), target);
    }

    // Each capability without its targets, and its targets, merged across the versions
    // of a module that give it the same content.
    let mut bodies: BTreeMap<String, Value> = BTreeMap::new();
    let mut allowed_by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut methods = BTreeSet::new();
    for (manifest, pinned) in &modules {
        let module = manifest.name.as_str();
        let needs_opt_in = manifest.opt_in_methods();
        let mut destinations: BTreeMap<&str, String> = BTreeMap::new();
        for destination in &manifest.touches.internet {
            let name = format!("{module}.{}", destination.name);
            if name.len() > 64 {
                return Err(name_error(manifest));
            }
            let value = json!({ "base_url": destination.base_url, "name": name, "tls": { "trust": "public_roots" } });
            if targets.get(&name).is_some_and(|held| *held != value) {
                return Err(versions_error(manifest));
            }
            targets.insert(name.clone(), value);
            destinations.insert(destination.name.as_str(), name);
        }
        for collection in &manifest.collections {
            let Request::Http { method, path, destination, stream } = &collection.request else { continue };
            if collection.capability != Capability::Http {
                continue;
            }
            // A method beyond the default one is in the policy only after the opt-in (ADR 0037).
            if needs_opt_in.contains(method) && !opt_ins.get(module).is_some_and(|m| m.contains(method)) {
                continue;
            }
            let allowed: BTreeSet<String> = match destination {
                Some(d) => destinations.get(d.as_str()).cloned().into_iter().collect(),
                None => pinned.clone(),
            };
            if allowed.is_empty() {
                continue;
            }
            let name = format!("{module}/{}", collection.name);
            if !capability_name_ok(&name) {
                return Err(name_error(manifest));
            }
            let (template, query) = split_path(path, collection);
            let mut request = json!({ "method": method, "path": template });
            if !query.is_empty() {
                request["query"] = Value::Array(query);
            }
            if let Some(s) = stream {
                request["stream"] = json!({ "discard": s.discard, "events": s.events, "within_seconds": s.within_seconds });
            }
            let mut value = json!({
                "kind": "collect",
                "name": name,
                "steps": [{ "http_request": request }, { "extract": { "kind": "whole" } }],
            });
            if !collection.parameters.is_empty() {
                value["params"] = Value::Array(params_json(&collection.parameters));
            }
            // Two versions of a module that give one capability name different content
            // cannot both be in the policy: refused rather than granting one appliance
            // what it never acknowledged.
            if bodies.get(&name).is_some_and(|held| *held != value) {
                return Err(versions_error(manifest));
            }
            methods.insert(method.clone());
            allowed_by_name.entry(name.clone()).or_default().extend(allowed);
            bodies.insert(name, value);
        }
    }

    let capabilities: BTreeMap<String, Value> = bodies
        .into_iter()
        .map(|(name, mut value)| {
            let allowed: Vec<String> = allowed_by_name.remove(&name).unwrap_or_default().into_iter().collect();
            value["targets"] = json!(allowed);
            (name, value)
        })
        .collect();

    let policy = json!({
        "capabilities": capabilities.values().cloned().collect::<Vec<Value>>(),
        "log": { "keep": 2, "max_bytes": 65536, "path": format!("{}/executor-http.log", cfg.log_dir.trim_end_matches('/')) },
        "policy_version": "0.1",
        "posture": "observation_only",
        "public_roots_file": cfg.public_roots_file,
        "targets": targets.values().cloned().collect::<Vec<Value>>(),
    });
    let mut text = serde_json::to_string(&policy)
        .map_err(|_| ApiError::fault())?;
    text.push('\n');
    Ok(HttpPolicy { text, capabilities, targets, methods })
}
