//! Running a declarative mapping (SPEC-module-runtime scope 4): JSON Pointers into the
//! decoded answer, constants, and nothing else. The result is the `entities` part of a
//! collector output; the runtime adds the rest and validates it like a script's.

use super::manifest::{Collection, Manifest, Mapping, NameSource};
use crate::datetime::Timestamp;
use crate::value::ValueKind;
use serde_json::{Map, Value, json};

/// The envelope of an untrusted text read from an answer (ADR 0028).
pub(crate) fn envelope(text: &str, module: &str, collection: &str) -> Value {
    json!({
        "untrusted_text": text,
        "provenance": { "module": module, "collection": collection },
    })
}

/// Follows an RFC 6901 JSON Pointer. A pointer that resolves to nothing gives `None`.
pub fn resolve<'a>(document: &'a Value, pointer: &str) -> Option<&'a Value> {
    if pointer.is_empty() {
        return Some(document);
    }
    let mut current = document;
    for token in pointer.strip_prefix('/')?.split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        current = match current {
            Value::Object(map) => map.get(&token)?,
            Value::Array(items) => {
                let plain = token == "0"
                    || (!token.starts_with('0') && !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()));
                if !plain {
                    return None;
                }
                items.get(token.parse::<usize>().ok()?)?
            }
            _ => return None,
        };
    }
    Some(current)
}

/// A value that is present: a JSON `null` counts as absent (ADR 0028).
fn present<'a>(document: &'a Value, pointer: &str) -> Option<&'a Value> {
    resolve(document, pointer).filter(|v| !v.is_null())
}

fn describe(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn text_of<'a>(value: &'a Value, what: &str) -> Result<&'a str, String> {
    value.as_str().ok_or_else(|| format!("{what} is {}, not a string", describe(value)))
}

/// Applies a mapping to the decoded answer. The error is an input fault: the answer
/// does not have the type the mapping reads.
pub(crate) fn apply(
    manifest: &Manifest,
    collection: &Collection,
    mapping: &Mapping,
    document: &Value,
) -> Result<Value, String> {
    let env = |text: &str| envelope(text, &manifest.name, &collection.name);
    let coverage = manifest
        .coverage
        .get(&mapping.entity_type)
        .ok_or_else(|| "the entity type has no declared coverage".to_owned())?;
    let mut entity = Map::new();
    entity.insert("type".to_owned(), json!(mapping.entity_type));
    entity.insert("coverage".to_owned(), json!(coverage));
    let mut not_provided: Vec<String> = Vec::new();

    match mapping.name.as_deref().and_then(|p| present(document, p)) {
        Some(v) => {
            entity.insert("name".to_owned(), env(text_of(v, "the name")?));
        }
        None => not_provided.push("name".to_owned()),
    }

    let mut identifiers = Vec::new();
    for id in &mapping.identifiers {
        if let Some(v) = present(document, &id.from) {
            let text = text_of(v, &format!("the identifier `{}`", id.scheme))?;
            identifiers.push(json!({ "scheme": id.scheme, "value": env(text) }));
        }
    }
    if !identifiers.is_empty() {
        entity.insert("identifiers".to_owned(), Value::Array(identifiers));
    }

    let mut measures = Vec::new();
    for m in &mapping.measures {
        match present(document, &m.from) {
            None => not_provided.push(format!("measures.{}", m.name)),
            Some(Value::Number(n)) => {
                measures.push(json!({ "name": m.name, "value": n.as_f64(), "unit": m.unit }));
            }
            Some(other) => {
                return Err(format!("the measure `{}` is {}, not a number", m.name, describe(other)));
            }
        }
    }
    if !measures.is_empty() {
        entity.insert("measures".to_owned(), Value::Array(measures));
    }

    let mut states = Vec::new();
    for s in &mapping.states {
        let Some(v) = present(document, &s.from) else {
            not_provided.push(format!("states.{}", s.name));
            continue;
        };
        let what = format!("the state `{}`", s.name);
        let kind = json!(s.kind);
        let value = match s.kind {
            ValueKind::Boolean => v
                .as_bool()
                .map(Value::Bool)
                .ok_or_else(|| format!("{what} is {}, not a boolean", describe(v)))?,
            ValueKind::Word => {
                let raw = match v {
                    Value::String(text) => text.clone(),
                    Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
                    other => return Err(format!("{what} is {}, not a string or an integer", describe(other))),
                };
                let word = s
                    .words
                    .get(&raw)
                    .ok_or_else(|| format!("{what} has a raw value that `words` does not map"))?;
                Value::String(word.clone())
            }
            ValueKind::Text => env(text_of(v, &what)?),
            ValueKind::Timestamp => {
                let text = text_of(v, &what)?;
                Timestamp::new(text).map_err(|e| format!("{what}: {e}"))?;
                Value::String(text.to_owned())
            }
            ValueKind::Quantity => return Err(format!("{what} cannot be a quantity")),
        };
        states.push(json!({ "name": s.name, "type": kind, "value": value }));
    }
    if !states.is_empty() {
        entity.insert("states".to_owned(), Value::Array(states));
    }

    let mut software = Vec::new();
    for item in &mapping.software {
        let name = match &item.name {
            NameSource::Value(text) => Some(text.as_str()),
            NameSource::From(p) => match present(document, p) {
                Some(v) => Some(text_of(v, "the software name")?),
                None => None,
            },
        };
        let Some(name) = name else { continue };
        let version = |pointer: &Option<String>| -> Result<Option<Value>, String> {
            match pointer.as_deref().and_then(|p| present(document, p)) {
                Some(v) => Ok(Some(env(text_of(v, "a software version")?))),
                None => Ok(None),
            }
        };
        let installed = version(&item.installed_version)?;
        let latest = version(&item.latest_version)?;
        let mut missing = vec!["channel", "series.name", "series.maintenance"];
        let mut software_item = Map::new();
        software_item.insert("level".to_owned(), json!(item.level));
        software_item.insert("name".to_owned(), env(name));
        match installed {
            Some(v) => {
                software_item.insert("installed".to_owned(), json!({ "version": v }));
            }
            None => missing.push("installed.version"),
        }
        missing.extend(["installed.version_published", "installed.installed_at"]);
        match latest {
            Some(v) => {
                software_item.insert("latest".to_owned(), json!({ "version": v }));
            }
            None => missing.push("latest.version"),
        }
        missing.push("latest.version_published");
        software_item.insert("not_provided".to_owned(), json!(missing));
        software.push(Value::Object(software_item));
    }
    if !software.is_empty() {
        entity.insert("software".to_owned(), Value::Array(software));
    }

    if !not_provided.is_empty() {
        entity.insert("not_provided".to_owned(), json!(not_provided));
    }
    Ok(json!({ "entities": [Value::Object(entity)] }))
}
