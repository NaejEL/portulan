//! Running a collection of a loaded module: the answer of its request goes in, a
//! validated collector output comes out. A collection is served by a declarative
//! mapping or by a script function (ADR 0030). A script may request the collections its
//! own manifest declares, through a [`CollectionRunner`] that the caller supplies
//! (ADR 0032); this crate runs no executor.

use super::codes::Outcome;
use super::engine::{self, ANSWER_LIMIT, Bridge, Config, Fail, REQUEST_LIMIT};
use super::loader::Module;
use super::manifest::{Collection, Decode, Manifest, ParamKind, Parameter, Served};
use super::mapping;
use crate::datetime::Timestamp;
use crate::declaration::check;
use crate::output::CollectorOutput;
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The largest integer a JavaScript number holds exactly.
const SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// The value of one typed parameter (ADR 0017).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParamValue {
    Integer(i64),
    Text(String),
}

/// The parameters of one request, by name, already checked against the manifest.
pub type Parameters = BTreeMap<String, ParamValue>;

/// The JSON object of a set of parameters.
pub fn parameters_to_json(parameters: &Parameters) -> Value {
    let map: Map<String, Value> = parameters
        .iter()
        .map(|(k, v)| {
            let value = match v {
                ParamValue::Integer(n) => json!(n),
                ParamValue::Text(s) => json!(s),
            };
            (k.clone(), value)
        })
        .collect();
    Value::Object(map)
}

/// Reads parameters from a JSON object: an integer is a safe integer, a text a string.
pub fn parameters_from_json(value: &Value) -> Result<Parameters, String> {
    let Value::Object(map) = value else {
        return Err("the parameters are not a plain object".to_owned());
    };
    let mut out = Parameters::new();
    for (name, v) in map {
        let parsed = match v {
            Value::String(s) => ParamValue::Text(s.clone()),
            Value::Number(n) => match n.as_i64() {
                Some(i) if (-SAFE_INTEGER..=SAFE_INTEGER).contains(&i) => ParamValue::Integer(i),
                _ => return Err(format!("the parameter `{name}` is not a safe integer")),
            },
            _ => return Err(format!("the parameter `{name}` is neither an integer nor a string")),
        };
        out.insert(name.clone(), parsed);
    }
    Ok(out)
}

/// Checks parameters against a collection's typed declaration: the same names, the
/// declared types, and the declared pattern for a string.
pub fn check_parameters(declared: &[Parameter], values: &Parameters) -> Result<(), String> {
    check_parameters_within(declared, values, engine::TIME_LIMIT)
}

/// [`check_parameters`], where each pattern check may take at most `limit`.
fn check_parameters_within(declared: &[Parameter], values: &Parameters, limit: Duration) -> Result<(), String> {
    for name in values.keys() {
        if !declared.iter().any(|d| &d.name == name) {
            return Err(format!("`{name}` is not a declared parameter"));
        }
    }
    for d in declared {
        let Some(value) = values.get(&d.name) else {
            return Err(format!("the parameter `{}` is missing", d.name));
        };
        match (d.kind, value) {
            (ParamKind::Integer, ParamValue::Integer(n)) if (-SAFE_INTEGER..=SAFE_INTEGER).contains(n) => {}
            (ParamKind::Integer, _) => return Err(format!("`{}` must be a safe integer", d.name)),
            (ParamKind::String, ParamValue::Text(text)) => {
                let pattern = d.pattern.as_deref().unwrap_or("^$");
                let matched = engine::regex_test_within(pattern, std::slice::from_ref(text), limit)?;
                if matched != [true] {
                    return Err(format!("`{}` does not match its declared pattern", d.name));
                }
            }
            (ParamKind::String, _) => return Err(format!("`{}` must be a string", d.name)),
        }
    }
    Ok(())
}

/// One item of an executor's result: a `value`, with a `path` for a file (ADR 0036).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub value: String,
    pub path: Option<String>,
}

impl Item {
    /// An item with no path.
    pub fn text(value: impl Into<String>) -> Item {
        Item { value: value.into(), path: None }
    }
}

/// What an executor reports of a stream read (ADR 0040).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub events: u32,
    pub discarded: u32,
    pub ended_by: String,
}

/// The result of an executor that ran a request (ADR 0036).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collected {
    pub items: Vec<Item>,
    pub exit_code: Option<i32>,
    pub truncated: bool,
    pub timed_out: bool,
    pub sample: Option<Sample>,
    /// The `stream` object of a receiver's answer (`epoch`, `first`, `last`, ...), passed
    /// through to the script of a `listen` collection as it is. The runtime reads none of
    /// it.
    pub stream: Option<Value>,
}

impl Collected {
    /// A result with one item and nothing else.
    pub fn text(value: impl Into<String>) -> Collected {
        Collected { items: vec![Item::text(value)], ..Collected::default() }
    }
}

/// The answer to a request: a result, the executor's refusal, or its error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Collected(Collected),
    Refused { code: String },
    Failed { code: String },
}

/// What the caller supplies so that a script can request collections. Production wires
/// it to the executors and their local policies (ADR 0017, ADR 0023); a test arranges
/// the answers.
pub trait CollectionRunner {
    /// Runs the named collection of the module, with parameters already checked.
    fn run(&mut self, collection: &str, parameters: &Parameters) -> Answer;
}

/// A runner shared between the caller, who may inspect it, and the call.
pub type SharedRunner = Rc<RefCell<dyn CollectionRunner>>;

/// How a call ended, with the output when it ended in `ok`.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub outcome: Outcome,
    pub output: Option<CollectorOutput>,
    pub detail: Option<String>,
    /// What a `listen` function returned beside its output: handed back to the caller,
    /// who keeps it and gives it to the next call. Present only for `ok`.
    pub state: Option<Value>,
}

impl Call {
    fn failed(outcome: Outcome, detail: impl AsRef<str>) -> Call {
        Call { outcome, output: None, detail: Some(super::codes::clean(detail.as_ref())), state: None }
    }
}

/// The largest `state` a function may return, serialised, in bytes.
pub const STATE_LIMIT: usize = 256 << 10;

fn valid_code(code: &str) -> bool {
    let mut bytes = code.bytes();
    code.len() <= 64
        && matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.'))
}

/// The fields a script sees of a result: the items, wrapped as untrusted text, `text`
/// and `json` when there is exactly one item, `exit_code` and `sample` when given.
fn shape(
    result: &Collected,
    collection: &Collection,
    module: &str,
    served: &str,
) -> Result<Map<String, Value>, String> {
    let decode = collection.decode;
    let env = |text: &str| mapping::envelope(text, module, served);
    let mut out = Map::new();
    if collection.is_listen() {
        // A pushed message reaches the script as it came: the value is the message as JSON
        // text, a plain string that the script parses and wraps itself. No `text`, no
        // `json`, even with one item (SPEC-stream-collections scope 4).
        let items: Vec<Value> = result.items.iter().map(|i| json!({ "value": i.value })).collect();
        out.insert("items".to_owned(), Value::Array(items));
        if let Some(stream) = &result.stream {
            out.insert("stream".to_owned(), stream.clone());
        }
        return Ok(out);
    }
    let items: Vec<Value> = result
        .items
        .iter()
        .map(|i| {
            let mut o = Map::new();
            o.insert("value".to_owned(), env(&i.value));
            if let Some(path) = &i.path {
                o.insert("path".to_owned(), env(path));
            }
            Value::Object(o)
        })
        .collect();
    let mut parsed = Vec::new();
    if decode == Decode::Json {
        for item in &result.items {
            let json: Value = crate::strict::from_str(&item.value)
                .map_err(|e| format!("an answer is not strict JSON: {e}"))?;
            parsed.push(json);
        }
    }
    if let [only] = result.items.as_slice() {
        out.insert("text".to_owned(), env(&only.value));
        if let Some(json) = parsed.into_iter().next() {
            out.insert("json".to_owned(), json);
        }
    }
    out.insert("items".to_owned(), Value::Array(items));
    if let Some(code) = result.exit_code {
        out.insert("exit_code".to_owned(), json!(code));
    }
    if let Some(s) = &result.sample {
        out.insert(
            "sample".to_owned(),
            json!({ "events": s.events, "discarded": s.discarded, "ended_by": s.ended_by }),
        );
    }
    Ok(out)
}

/// What `host.collect` returns for an answer. Refusals, errors and answers that do not
/// pass the runtime's checks are data (ADR 0032).
fn answer_json(collection: &Collection, answer: &Answer, module: &str, served: &str) -> Value {
    let failed = |code: &str| json!({ "outcome": "failed", "code": code });
    match answer {
        Answer::Refused { code } if valid_code(code) => json!({ "outcome": "refused", "code": code }),
        Answer::Failed { code } if valid_code(code) => failed(code),
        Answer::Refused { .. } | Answer::Failed { .. } => failed("answer_invalid"),
        Answer::Collected(c) => {
            if c.truncated {
                return failed("answer_truncated");
            }
            if c.timed_out {
                return failed("answer_timed_out");
            }
            let size: usize = c.items.iter().map(|i| i.value.len() + i.path.as_ref().map_or(0, String::len)).sum();
            if size > ANSWER_LIMIT {
                return failed("answer_too_large");
            }
            match shape(c, collection, module, served) {
                Ok(mut map) => {
                    map.insert("outcome".to_owned(), json!("collected"));
                    Value::Object(map)
                }
                Err(_) => failed("input_invalid"),
            }
        }
    }
}

/// The host side of `host.collect` for one call.
struct HostBridge {
    module: String,
    served: String,
    collections: Vec<Collection>,
    runner: SharedRunner,
    requests: usize,
}

impl Bridge for HostBridge {
    fn collect(
        &mut self,
        name: &str,
        parameters_json: &str,
        budget: Duration,
    ) -> (Result<Value, Outcome>, Duration) {
        // A collection that listens is read by the receiver's batches, never requested.
        let Some(collection) = self.collections.iter().find(|c| c.name == name && !c.is_listen()) else {
            return (Err(Outcome::RequestUndeclared), Duration::ZERO);
        };
        // The pattern checks run here, in the script's own time: only the wait for the
        // executor is left out of the budget.
        let checked = serde_json::from_str::<Value>(parameters_json)
            .map_err(|e| e.to_string())
            .and_then(|v| parameters_from_json(&v))
            .and_then(|p| check_parameters_within(&collection.parameters, &p, budget.max(Duration::from_millis(1))).map(|()| p));
        let Ok(parameters) = checked else {
            return (Err(Outcome::RequestParametersInvalid), Duration::ZERO);
        };
        if self.requests >= REQUEST_LIMIT {
            return (Err(Outcome::RequestLimitExceeded), Duration::ZERO);
        }
        self.requests += 1;
        let before = Instant::now();
        let answer = self.runner.borrow_mut().run(name, &parameters);
        let waited = before.elapsed();
        (Ok(answer_json(collection, &answer, &self.module, &self.served)), waited)
    }
}

fn fail_outcome(fail: Fail) -> (Outcome, String) {
    match fail {
        Fail::Timeout => (Outcome::ScriptTimeout, "the script ran out of time".to_owned()),
        Fail::Memory => (Outcome::ScriptMemoryExceeded, "the script ran out of memory".to_owned()),
        Fail::Fault(outcome) => (outcome, "the script made a request that is not allowed".to_owned()),
        Fail::Script(message) => (Outcome::ScriptFailed, message),
        Fail::Invalid(reason) => (Outcome::OutputInvalid, reason),
    }
}

/// Runs the collection up to the value the mapping or the function returned, with no
/// validation. [`run_collection`] adds it. The error carries the outcome and a detail.
pub fn run_raw(
    module: &Module,
    collection: &str,
    own: &Collected,
    parameters: &Parameters,
    runner: &SharedRunner,
    collected_at: &str,
) -> Result<Value, (Outcome, String)> {
    run_raw_with_state(module, collection, own, parameters, runner, collected_at, None)
}

/// [`run_raw`] for a caller that keeps the state of a `listen` collection: `state` is
/// what the previous successful call returned, given to the function as `input.state`
/// (`null` when there is none).
pub fn run_raw_with_state(
    module: &Module,
    collection: &str,
    own: &Collected,
    parameters: &Parameters,
    runner: &SharedRunner,
    collected_at: &str,
    state: Option<&Value>,
) -> Result<Value, (Outcome, String)> {
    let manifest = &module.manifest;
    let Some(coll) = manifest.collection(collection) else {
        return Err((Outcome::RequestUndeclared, format!("`{collection}` is not declared")));
    };
    if coll.served_by() == Served::RequestOnly {
        return Err((Outcome::RequestUndeclared, format!("`{collection}` is request_only")));
    }
    check_parameters(&coll.parameters, parameters).map_err(|e| (Outcome::RequestParametersInvalid, e))?;
    if own.truncated {
        return Err((Outcome::AnswerTruncated, "the answer is cut".to_owned()));
    }
    if own.timed_out {
        return Err((Outcome::AnswerTimedOut, "the request timed out".to_owned()));
    }
    Timestamp::new(collected_at)
        .map_err(|e| (Outcome::InputInvalid, format!("collected_at: {e}")))?;
    match (&coll.map, coll.served_by()) {
        (Some(mapping), _) => {
            let document = match own.items.as_slice() {
                [only] => crate::strict::from_str::<Value>(&only.value)
                    .map_err(|e| (Outcome::InputInvalid, format!("the answer is not strict JSON: {e}")))?,
                _ => {
                    return Err((Outcome::InputInvalid, "a mapping reads exactly one answer".to_owned()));
                }
            };
            mapping::apply(manifest, coll, mapping, &document).map_err(|e| (Outcome::InputInvalid, e))
        }
        _ => {
            let Some(source) = &module.script else {
                return Err((Outcome::ScriptFailed, "the module has no script".to_owned()));
            };
            let mut input = shape(own, coll, &manifest.name, &coll.name)
                .map_err(|e| (Outcome::InputInvalid, e))?;
            input.insert("parameters".to_owned(), parameters_to_json(parameters));
            if coll.is_listen() {
                input.insert("state".to_owned(), state.cloned().unwrap_or(Value::Null));
            }
            let bridge: Rc<RefCell<dyn Bridge>> = Rc::new(RefCell::new(HostBridge {
                module: manifest.name.clone(),
                served: coll.name.clone(),
                collections: manifest.collections.clone(),
                runner: runner.clone(),
                requests: 0,
            }));
            let config = Config {
                module: &manifest.name,
                collection: &coll.name,
                collected_at,
                test: false,
            };
            engine::call_function(source, &config, &coll.name, &Value::Object(input).to_string(), bridge)
                .map_err(fail_outcome)
        }
    }
}

/// Whether every `untrusted_text` envelope of a document carries this provenance.
fn provenance_matches(value: &Value, module: &str, collection: &str) -> bool {
    match value {
        Value::Object(map) => {
            if map.contains_key("untrusted_text") {
                let p = map.get("provenance");
                let module_ok = p.and_then(|p| p.get("module")).and_then(Value::as_str) == Some(module);
                let collection_ok =
                    p.and_then(|p| p.get("collection")).and_then(Value::as_str) == Some(collection);
                if !(module_ok && collection_ok) {
                    return false;
                }
            }
            map.values().all(|v| provenance_matches(v, module, collection))
        }
        Value::Array(items) => items.iter().all(|v| provenance_matches(v, module, collection)),
        _ => true,
    }
}

/// Checks what a mapping or a function returned and builds the collector output: the
/// runtime adds `module`, `collection` and `collected_at`, the document goes through the
/// strict deserialiser, and it is checked against this collection's own declaration.
pub fn validate_output(
    manifest: &Manifest,
    collection: &Collection,
    collected_at: &str,
    returned: &Value,
) -> Result<CollectorOutput, String> {
    let Value::Object(map) = returned else {
        return Err("the function must return an object".to_owned());
    };
    if let Some(key) = map.keys().find(|k| *k != "entities" && *k != "links" && *k != "data_time") {
        return Err(format!("the returned object holds the extra key `{key}`"));
    }
    let mut document = map.clone();
    document.insert("module".to_owned(), json!(manifest.name));
    document.insert("collection".to_owned(), json!(collection.name));
    document.insert("collected_at".to_owned(), json!(collected_at));
    let text = Value::Object(document).to_string();
    let output: CollectorOutput = crate::strict::from_str(&text).map_err(|e| e.to_string())?;
    check(&output, &manifest.declaration_of(collection)).map_err(|m| m.to_string())?;
    let schemes = manifest.schemes_of(collection);
    for entity in &output.entities {
        for id in &entity.identifiers {
            if !schemes.contains(id.scheme.as_str()) {
                return Err(format!("undeclared identifier scheme `{}`", id.scheme));
            }
        }
    }
    let written = serde_json::to_value(&output).map_err(|e| e.to_string())?;
    if !provenance_matches(&written, &manifest.name, &collection.name) {
        return Err("an untrusted text carries another provenance than this module and collection".to_owned());
    }
    Ok(output)
}

/// Runs one collection on the answer of its own request and validates the result.
///
/// `parameters` are the checked values of the collection (`{}` when it declares none).
/// `runner` answers the requests of a script. The call ends in one outcome of the closed
/// list; the output is present only for `ok`.
pub fn run_collection(
    module: &Module,
    collection: &str,
    own: &Collected,
    parameters: &Parameters,
    runner: &SharedRunner,
    collected_at: &str,
) -> Call {
    run_collection_with_state(module, collection, own, parameters, runner, collected_at, None)
}

/// [`run_collection`] for a caller that keeps the state of a `listen` collection
/// (SPEC-stream-collections scope 5). `state` is the one the previous successful call of
/// the same source and collection returned, or `None`. The runtime neither reads nor
/// changes it. The `state` the function returns is taken out of its output before the
/// validation and given back in [`Call::state`]. A collection that does not listen has no
/// state: a function of it that returns one ends in `output_invalid`.
pub fn run_collection_with_state(
    module: &Module,
    collection: &str,
    own: &Collected,
    parameters: &Parameters,
    runner: &SharedRunner,
    collected_at: &str,
    state: Option<&Value>,
) -> Call {
    let mut returned = match run_raw_with_state(module, collection, own, parameters, runner, collected_at, state) {
        Ok(value) => value,
        Err((outcome, detail)) => return Call::failed(outcome, detail),
    };
    let Some(coll) = module.manifest.collection(collection) else {
        return Call::failed(Outcome::RequestUndeclared, "the collection is not declared");
    };
    let mut kept = None;
    if let Value::Object(map) = &mut returned
        && let Some(returned_state) = map.remove("state")
    {
        if !coll.is_listen() {
            return Call::failed(Outcome::OutputInvalid, "only a collection that listens may return a state");
        }
        if returned_state.to_string().len() > STATE_LIMIT {
            return Call::failed(Outcome::OutputInvalid, "the returned state is larger than 256 KiB");
        }
        if !returned_state.is_null() {
            kept = Some(returned_state);
        }
    }
    match validate_output(&module.manifest, coll, collected_at, &returned) {
        Ok(output) => Call { outcome: Outcome::Ok, output: Some(output), detail: None, state: kept },
        Err(detail) => Call::failed(Outcome::OutputInvalid, detail),
    }
}
