//! The messages of the executor base profile (ADR 0036): newline-delimited JSON, one
//! object per line with the keys `v`, `id`, `type`, `re` and `body`. The core builds
//! `collect` requests and reads `hello`, `collected`, `refused` and `error` answers. A
//! line that breaks the frame is refused; the core never repairs it.

use crate::availability::is_valid_code;
use crate::clock::Moment;
use crate::module::codes::clean;
use crate::module::run::{Collected, Item, Sample};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::net::IpAddr;

/// The contract version of the profile.
pub const VERSION: &str = "0.1";

/// A line that breaks the frame or the shape of its body. It carries no text of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

/// A request line.
pub fn request(id: &str, kind: &str, body: Value) -> String {
    json!({ "v": VERSION, "id": id, "type": kind, "re": null, "body": body }).to_string()
}

/// An answer that passed the frame checks.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub kind: String,
    pub re: Option<String>,
    pub body: Map<String, Value>,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'/' | b'-'))
}

/// Reads an answer line: strict JSON, exactly the five keys, the contract version, an
/// `id` of the profile, a `type` of the four answers, and `re` null or an `id`. The text
/// is not echoed in any error.
pub fn parse_answer(line: &str) -> Result<Frame, Malformed> {
    let value: Value = crate::strict::from_str(line).map_err(|_| Malformed)?;
    let Value::Object(mut map) = value else { return Err(Malformed) };
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort_unstable();
    if keys != ["body", "id", "re", "type", "v"] {
        return Err(Malformed);
    }
    if map.get("v").and_then(Value::as_str) != Some(VERSION) {
        return Err(Malformed);
    }
    if !map.get("id").and_then(Value::as_str).is_some_and(valid_id) {
        return Err(Malformed);
    }
    let kind = map.get("type").and_then(Value::as_str).ok_or(Malformed)?.to_owned();
    if !matches!(kind.as_str(), "hello" | "collected" | "refused" | "error") {
        return Err(Malformed);
    }
    let re = match map.get("re") {
        Some(Value::Null) => None,
        Some(Value::String(s)) if valid_id(s) => Some(s.clone()),
        _ => return Err(Malformed),
    };
    let Some(Value::Object(body)) = map.remove("body") else { return Err(Malformed) };
    Ok(Frame { kind, re, body })
}

/// What an executor declares of itself (ADR 0011, ADR 0036 point 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub name: String,
    pub version: String,
    pub implementation: String,
    pub contract_versions: Vec<String>,
    pub capabilities: Vec<String>,
    pub policy_state: String,
    pub policy_digest: Option<String>,
}

fn string_list(value: Option<&Value>) -> Result<Vec<String>, Malformed> {
    let Some(Value::Array(items)) = value else { return Err(Malformed) };
    items.iter().map(|v| v.as_str().map(str::to_owned).ok_or(Malformed)).collect()
}

/// Reads the body of a `hello`.
pub fn parse_hello(body: &Map<String, Value>) -> Result<Hello, Malformed> {
    let Some(Value::Object(executor)) = body.get("executor") else { return Err(Malformed) };
    let text = |key: &str| executor.get(key).and_then(Value::as_str).map(clean).ok_or(Malformed);
    let Some(Value::Object(policy)) = body.get("policy") else { return Err(Malformed) };
    let policy_state = policy.get("state").and_then(Value::as_str).ok_or(Malformed)?.to_owned();
    let policy_digest = match policy.get("digest") {
        Some(Value::String(s)) => Some(clean(s)),
        Some(Value::Null) | None => None,
        _ => return Err(Malformed),
    };
    Ok(Hello {
        name: text("name")?,
        version: text("version")?,
        implementation: text("implementation")?,
        contract_versions: string_list(body.get("contract_versions"))?,
        capabilities: string_list(body.get("capabilities"))?,
        policy_state,
        policy_digest,
    })
}

/// The answer to a `collect` whose result the executor produced.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectedAnswer {
    pub collected: Collected,
    /// The status of an HTTP response, when the executor read one.
    pub http_status: Option<u16>,
}

/// Reads the body of a `collected` answer. A body without `items`, `truncated` or
/// `timed_out` is refused, so that a cut result is never taken for a complete one.
pub fn parse_collected(body: &Map<String, Value>) -> Result<CollectedAnswer, Malformed> {
    let Some(Value::Array(raw_items)) = body.get("items") else { return Err(Malformed) };
    let mut items = Vec::new();
    for raw in raw_items {
        let Value::Object(o) = raw else { return Err(Malformed) };
        let value = o.get("value").and_then(Value::as_str).ok_or(Malformed)?.to_owned();
        let path = match o.get("path") {
            None => None,
            Some(Value::String(p)) => Some(p.clone()),
            Some(_) => return Err(Malformed),
        };
        items.push(Item { value, path });
    }
    let flag = |key: &str| body.get(key).and_then(Value::as_bool).ok_or(Malformed);
    let exit_code = match body.get("exit_code") {
        None | Some(Value::Null) => None,
        Some(v) => Some(i32::try_from(v.as_i64().ok_or(Malformed)?).map_err(|_| Malformed)?),
    };
    let http_status = match body.get("http_status") {
        None | Some(Value::Null) => None,
        Some(v) => Some(u16::try_from(v.as_u64().ok_or(Malformed)?).map_err(|_| Malformed)?),
    };
    let sample = match body.get("sample") {
        None | Some(Value::Null) => None,
        Some(Value::Object(s)) => {
            let n = |key: &str| {
                s.get(key).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).ok_or(Malformed)
            };
            Some(Sample {
                events: n("events")?,
                discarded: n("discarded")?,
                ended_by: s.get("ended_by").and_then(Value::as_str).ok_or(Malformed)?.to_owned(),
            })
        }
        Some(_) => return Err(Malformed),
    };
    // The `stream` object of a receiver's answer is handed on as it is; the run of a
    // `listen` collection reads it with `parse_stream`.
    let stream = match body.get("stream") {
        Some(v @ Value::Object(_)) => Some(v.clone()),
        _ => None,
    };
    Ok(CollectedAnswer {
        collected: Collected { items, exit_code, truncated: flag("truncated")?, timed_out: flag("timed_out")?, sample, stream },
        http_status,
    })
}

/// The `stream` object of a receiver's answer, read for the core's own use: the cursor, the
/// listening state and the counters (SPEC-stream-receiver ES-26).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamAnswer {
    pub epoch: String,
    pub last: u64,
    pub more: bool,
    pub listening: bool,
    pub since: Moment,
    pub counters: BTreeMap<String, u64>,
    /// At most 16 refused source addresses, with their counts.
    pub refused: Vec<(IpAddr, u64)>,
}

/// Reads the `stream` object of an answer. A member that is missing or ill-typed makes the
/// answer malformed.
pub fn parse_stream(stream: &Value) -> Result<StreamAnswer, Malformed> {
    let Value::Object(o) = stream else { return Err(Malformed) };
    let epoch = o.get("epoch").and_then(Value::as_str).ok_or(Malformed)?.to_owned();
    let last = o.get("last").and_then(Value::as_u64).ok_or(Malformed)?;
    let more = o.get("more").and_then(Value::as_bool).ok_or(Malformed)?;
    let listening = o.get("listening").and_then(Value::as_bool).ok_or(Malformed)?;
    let since = o.get("since").and_then(Value::as_str).and_then(Moment::parse).ok_or(Malformed)?;
    let mut counters = BTreeMap::new();
    let Some(Value::Object(raw)) = o.get("counters") else { return Err(Malformed) };
    for (name, value) in raw {
        counters.insert(name.clone(), value.as_u64().ok_or(Malformed)?);
    }
    let Some(Value::Array(listed)) = o.get("refused_senders") else { return Err(Malformed) };
    if listed.len() > MAX_REFUSED {
        return Err(Malformed);
    }
    let mut refused = Vec::new();
    for entry in listed {
        let address = entry.get("address").and_then(Value::as_str).and_then(|a| a.parse::<IpAddr>().ok()).ok_or(Malformed)?;
        refused.push((address, entry.get("count").and_then(Value::as_u64).ok_or(Malformed)?));
    }
    Ok(StreamAnswer { epoch, last, more, listening, since, counters, refused })
}

/// The most refused addresses an answer lists (ES-26).
pub const MAX_REFUSED: usize = 16;

/// The `code` of a `refused` or `error` body, when it is a valid code.
pub fn parse_code(body: &Map<String, Value>) -> Result<String, Malformed> {
    let code = body.get("code").and_then(Value::as_str).ok_or(Malformed)?;
    if is_valid_code(code) { Ok(code.to_owned()) } else { Err(Malformed) }
}
