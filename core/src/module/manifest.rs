//! The module manifest (ADR 0004, ADR 0022, ADR 0025, ADR 0030): reading, strict
//! validation of a closed key set, and the in-memory form. Names are checked for form
//! only: the manifest declares them, the core holds no list.

use super::codes::{Refusal, RefusalCode as C};
use super::yaml;
use crate::declaration::{Declaration, EventMarker, ValueDecl};
use crate::entity::{Coverage, EntityType};
use crate::names::{Ident, Name};
use crate::software::SoftwareLevel;
use crate::unit::Unit;
use crate::value::ValueKind;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, Refusal>;

/// The identifier schemes ADR 0006 names. A module declares any other one.
pub const ADR_SCHEMES: [&str; 5] =
    ["mac_address", "ip_address", "hostname", "machine_id", "serial_number"];

/// The keys that would turn a mapping into an expression language. They are refused as
/// a mapping error, not as an unknown key (ADR 0027: no query language).
pub const EXPRESSION_KEYS: [&str; 6] = ["expr", "sum", "if", "for_each", "template", "function"];

/// The closed key set of `map`, level by level (SPEC-module-runtime Q6).
pub const MAP_LEVELS: [(&str, &[&str]); 8] = [
    ("map", &["entity_type", "name", "identifiers", "measures", "states", "software"]),
    ("map.name", &["from"]),
    ("map.identifiers[]", &["scheme", "from"]),
    ("map.measures[]", &["name", "from", "unit"]),
    ("map.states[]", &["name", "type", "from", "words"]),
    ("map.software[]", &["level", "name", "installed_version", "latest_version"]),
    ("map.software[].name", &["from", "value"]),
    ("map.software[].installed_version / latest_version", &["from"]),
];

/// The top-level keys.
pub const TOP_KEYS: [&str; 8] =
    ["manifest_version", "name", "version", "description", "script", "coverage", "touches", "collections"];

/// The smallest and largest `interval` and `stale_after`, in seconds.
pub const SPAN_MIN: u64 = 10;
pub const SPAN_MAX: u64 = 7 * 86_400;

/// How a collection reaches its target (ADR 0025).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Base,
    Http,
    Streams,
}

/// The form in which a `listen` request hands a message to the script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenAs {
    Text,
    Base64,
}

impl ListenAs {
    /// The word as written in the manifest.
    pub fn as_str(self) -> &'static str {
        match self {
            ListenAs::Text => "text",
            ListenAs::Base64 => "base64",
        }
    }
}

/// The server-sent event stream read of an `http` request (ADR 0040).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Stream {
    pub events: u32,
    pub within_seconds: u32,
    pub discard: u32,
}

/// The one request of a collection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    ReadFile(String),
    Run(Vec<String>),
    Http {
        method: String,
        path: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        destination: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stream: Option<Stream>,
    },
    /// Messages pushed to the host (ADR 0042). The words are the executor's: the loader
    /// checks their form only.
    Listen {
        transports: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        framing: Option<String>,
        r#as: ListenAs,
        #[serde(skip_serializing_if = "Option::is_none")]
        proposed_port: Option<u16>,
    },
}

impl Request {
    /// The kind of the request, as written in the manifest.
    pub fn kind(&self) -> &'static str {
        match self {
            Request::ReadFile(_) => "read_file",
            Request::Run(_) => "run",
            Request::Http { .. } => "http",
            Request::Listen { .. } => "listen",
        }
    }
}

/// The executor's extractors (ADR 0025). The arguments are checked for type only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Extract {
    Whole,
    Line(u64),
    Field(u64),
    KeyValue(String),
}

/// What the answer is decoded as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decode {
    Json,
    Text,
}

/// The type of a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    Integer,
    String,
}

/// A typed parameter of a collection (ADR 0017).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ParamKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MeasureDecl {
    pub name: String,
    pub unit: Unit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StateDecl {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ValueKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldDecl {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ValueKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DatasetDecl {
    pub name: String,
    pub fields: Vec<FieldDecl>,
    /// Set when the records of the dataset are events (SPEC-stream-collections).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<EventDecl>,
}

/// The marker of a dataset of events: the field that holds each record's instant, and
/// the optional keeping period, as written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EventDecl {
    pub time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_for: Option<String>,
}

/// What a collection declares it returns (ADR 0005, ADR 0022).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Returns {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<MeasureDecl>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateDecl>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub datasets: Vec<DatasetDecl>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub identifier_schemes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub software: Vec<SoftwareLevel>,
}

/// A name that is a constant or read from the answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSource {
    From(String),
    Value(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IdentifierMap {
    pub scheme: String,
    pub from: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MeasureMap {
    pub name: String,
    pub from: String,
    pub unit: Unit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StateMap {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ValueKind,
    pub from: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub words: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SoftwareMap {
    pub level: SoftwareLevel,
    pub name: NameSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
}

/// The declarative mapping of one answer to one entity (Q6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mapping {
    pub entity_type: EntityType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub identifiers: Vec<IdentifierMap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<MeasureMap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateMap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub software: Vec<SoftwareMap>,
}

/// How a collection is served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Served {
    Map,
    Script,
    RequestOnly,
}

/// A named collection (ADR 0017, ADR 0022).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Collection {
    pub name: String,
    pub capability: Capability,
    pub request: Request,
    pub extract: Extract,
    pub decode: Decode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_after: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    pub returns: Returns,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<Mapping>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub request_only: bool,
}

impl Collection {
    /// Whether the collection is fed by pushed messages.
    pub fn is_listen(&self) -> bool {
        matches!(self.request, Request::Listen { .. })
    }

    /// Which of the three ways serves this collection.
    pub fn served_by(&self) -> Served {
        if self.request_only {
            Served::RequestOnly
        } else if self.map.is_some() {
            Served::Map
        } else {
            Served::Script
        }
    }
}

/// The form of a credential header (ADR 0034).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderForm {
    Value,
    Basic,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Header {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    pub form: HeaderForm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Credential {
    pub kind: String,
    pub read_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
}

/// One `{method, path}` pair a module sends (ADR 0034, ADR 0037).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HttpTouch {
    pub method: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<Stream>,
}

/// What a module makes the host listen for (ADR 0004, ADR 0042). The transports are
/// sorted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ListenTouch {
    pub transports: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framing: Option<String>,
    pub r#as: ListenAs,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Install {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Destination {
    pub name: String,
    pub base_url: String,
}

/// Everything the module touches (ADR 0004).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Touches {
    pub files_read: Vec<String>,
    pub commands_run: Vec<Vec<String>>,
    pub http: Vec<HttpTouch>,
    pub listens: Vec<ListenTouch>,
    pub credentials: Vec<Credential>,
    pub installs: Vec<Install>,
    pub internet: Vec<Destination>,
}

/// A validated manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Manifest {
    pub manifest_version: u32,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    pub coverage: BTreeMap<EntityType, Coverage>,
    pub touches: Touches,
    pub collections: Vec<Collection>,
}

impl Manifest {
    /// Reads a JSON manifest strictly: a duplicate key and data after the value are
    /// refused.
    pub fn from_json(text: &str) -> R<Manifest> {
        let value: Value = crate::strict::from_str(text)
            .map_err(|e| Refusal::new(C::ManifestInvalid, format!("not valid JSON: {e}")))?;
        parse_manifest(value)
    }

    /// Reads a YAML manifest (ADR 0031).
    pub fn from_yaml(text: &str) -> R<Manifest> {
        let value = yaml::parse(text).map_err(|e| Refusal::new(C::ManifestInvalid, e))?;
        parse_manifest(value)
    }

    /// The collection of this name.
    pub fn collection(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|c| c.name == name)
    }

    /// What the collection declares, with the coverage degrees of the module.
    pub fn declaration_of(&self, collection: &Collection) -> Declaration {
        let r = &collection.returns;
        let mut d = Declaration { coverage: self.coverage.clone(), ..Declaration::default() };
        for m in &r.measures {
            if let Ok(name) = Name::new(&m.name) {
                d.measures.insert(name, m.unit);
            }
        }
        for s in &r.states {
            if let Ok(name) = Name::new(&s.name) {
                d.states.insert(name, value_decl(s.kind, &s.words, None));
            }
        }
        for set in &r.datasets {
            let Ok(name) = Name::new(&set.name) else { continue };
            let mut fields = BTreeMap::new();
            for f in &set.fields {
                if let Ok(field) = Ident::new(&f.name) {
                    fields.insert(field, value_decl(f.kind, &f.words, f.unit));
                }
            }
            if let Some(event) = &set.event
                && let Ok(time) = Ident::new(&event.time)
            {
                let keep_for = event.keep_for.as_deref().and_then(parse_duration);
                d.events.insert(name.clone(), EventMarker { time, keep_for });
            }
            d.datasets.insert(name, fields);
        }
        d.link_types = r.links.iter().filter_map(|l| Ident::new(l).ok()).collect();
        d.software_levels = r.software.iter().copied().collect();
        d
    }

    /// The identifier schemes a collection may emit: ADR 0006's five and its own.
    pub fn schemes_of(&self, collection: &Collection) -> BTreeSet<String> {
        ADR_SCHEMES
            .iter()
            .map(|s| (*s).to_owned())
            .chain(collection.returns.identifier_schemes.iter().cloned())
            .collect()
    }

    /// The distinct methods of `touches.http` other than the default one, sorted
    /// (ADR 0037): the methods that need the user's opt-in.
    pub fn opt_in_methods(&self) -> Vec<String> {
        let set: BTreeSet<&str> = self
            .touches
            .http
            .iter()
            .map(|h| h.method.as_str())
            .filter(|m| *m != "GET")
            .collect();
        set.into_iter().map(str::to_owned).collect()
    }

    /// The distinct methods of `touches.http`, sorted.
    pub fn methods(&self) -> Vec<String> {
        let set: BTreeSet<&str> = self.touches.http.iter().map(|h| h.method.as_str()).collect();
        set.into_iter().map(str::to_owned).collect()
    }
}

fn value_decl(kind: ValueKind, words: &[String], unit: Option<Unit>) -> ValueDecl {
    ValueDecl {
        kind,
        words: words.iter().filter_map(|w| Ident::new(w).ok()).collect(),
        unit,
    }
}

// ---------------------------------------------------------------- helpers

fn invalid(detail: impl AsRef<str>) -> Refusal {
    Refusal::new(C::ManifestInvalid, detail)
}

/// A mapping with a closed key set: every key taken is removed, `done` refuses the rest.
struct Obj {
    map: Map<String, Value>,
    what: String,
}

impl Obj {
    fn new(value: Value, what: impl Into<String>) -> R<Obj> {
        let what = what.into();
        match value {
            Value::Object(map) => Ok(Obj { map, what }),
            _ => Err(invalid(format!("{what} must be a mapping"))),
        }
    }

    fn opt(&mut self, key: &str) -> Option<Value> {
        self.map.remove(key)
    }

    fn req(&mut self, key: &str) -> R<Value> {
        self.map
            .remove(key)
            .ok_or_else(|| invalid(format!("{}: the key `{key}` is missing", self.what)))
    }

    fn string(&mut self, key: &str) -> R<String> {
        let what = format!("{}.{key}", self.what);
        as_string(self.req(key)?, &what)
    }

    fn opt_string(&mut self, key: &str) -> R<Option<String>> {
        let what = format!("{}.{key}", self.what);
        self.opt(key).map(|v| as_string(v, &what)).transpose()
    }

    fn done(self) -> R<()> {
        match self.map.keys().next() {
            Some(key) => Err(invalid(format!("{}: unknown key `{key}`", self.what))),
            None => Ok(()),
        }
    }
}

fn as_string(value: Value, what: &str) -> R<String> {
    match value {
        Value::String(s) => Ok(s),
        _ => Err(invalid(format!("{what} must be a string"))),
    }
}

fn as_list(value: Value, what: &str) -> R<Vec<Value>> {
    match value {
        Value::Array(items) => Ok(items),
        _ => Err(invalid(format!("{what} must be a list"))),
    }
}

fn as_bool(value: Value, what: &str) -> R<bool> {
    match value {
        Value::Bool(b) => Ok(b),
        _ => Err(invalid(format!("{what} must be true or false"))),
    }
}

fn as_uint(value: &Value) -> Option<u64> {
    value.as_u64()
}

fn string_list(value: Value, what: &str) -> R<Vec<String>> {
    as_list(value, what)?
        .into_iter()
        .map(|v| as_string(v, what))
        .collect()
}

/// `[a-z][a-z0-9_]{0,47}` with no double underscore: the grammar of a module, a
/// collection and a parameter name.
pub fn is_module_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    text.len() <= 48
        && matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        && !text.contains("__")
}

/// `[A-Z]{1,16}`: the form of a request method. The core holds no list of methods.
pub fn is_method_word(text: &str) -> bool {
    (1..=16).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_uppercase())
}

/// An RFC 9110 field name: a token.
fn is_field_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^'
                        | b'_' | b'`' | b'|' | b'~'
                )
        })
}

fn is_absolute(path: &str) -> bool {
    path.starts_with('/') && !path.contains('\0') && path.len() <= 4096
}

/// `<positive integer><unit>`, the unit one of `s`, `min`, `h`, `d`, within the bounds.
/// Returns the span in seconds.
pub fn parse_span(text: &str) -> Option<u64> {
    parse_duration(text).filter(|seconds| (SPAN_MIN..=SPAN_MAX).contains(seconds))
}

/// The smallest and largest `keep_for` of an event dataset, in seconds: 1 h to 400 d.
pub const KEEP_MIN: u64 = 3600;
pub const KEEP_MAX: u64 = 400 * 86_400;

/// `<positive integer><unit>` with no bound on the span, in seconds.
pub fn parse_duration(text: &str) -> Option<u64> {
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let (digits, unit) = text.split_at(split);
    if digits.is_empty() || digits.starts_with('0') || digits.len() > 9 {
        return None;
    }
    let n: u64 = digits.parse().ok()?;
    Some(
        n * match unit {
            "s" => 1,
            "min" => 60,
            "h" => 3600,
            "d" => 86_400,
            _ => return None,
        },
    )
}

/// A transport or framing word: `[a-z][a-z0-9_]{0,31}`. The core holds no list of them.
pub fn is_stream_word(text: &str) -> bool {
    let mut bytes = text.bytes();
    text.len() <= 32
        && matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

/// Checks an RFC 6901 JSON Pointer: empty, or `/`-led with `~` only before `0` or `1`.
pub fn is_json_pointer(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    if !text.starts_with('/') {
        return false;
    }
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------- top level

fn parse_manifest(value: Value) -> R<Manifest> {
    let mut o = Obj::new(value, "the manifest")?;
    let version = o.req("manifest_version")?;
    let version = match as_uint(&version) {
        Some(1) => 1,
        Some(other) => {
            return Err(Refusal::new(
                C::UnsupportedManifestVersion,
                format!("manifest_version {other} is not supported"),
            ));
        }
        None => return Err(invalid("manifest_version must be an integer")),
    };
    let name = o.string("name")?;
    if !is_module_name(&name) {
        return Err(Refusal::new(C::NameInvalid, format!("`{name}` is not a module name")));
    }
    let module_version = o.string("version")?;
    let description = o.string("description")?;
    let script = o.opt_string("script")?;
    if let Some(file) = &script {
        let plain = file.ends_with(".js")
            && file.len() <= 64
            && !file.starts_with('.')
            && !file.contains(['/', '\\', '\0'])
            && !file.contains("..")
            && !file.chars().any(char::is_control);
        if !plain {
            return Err(invalid("script must be a plain file name ending in .js"));
        }
    }
    let coverage = parse_coverage(o.req("coverage")?)?;
    let touches = match o.opt("touches") {
        Some(v) => parse_touches(v)?,
        None => Touches::default(),
    };
    let collections = as_list(o.req("collections")?, "collections")?;
    o.done()?;
    if collections.is_empty() {
        return Err(Refusal::new(C::CollectionInvalid, "the module declares no collection"));
    }
    let mut parsed = Vec::new();
    for (i, c) in collections.into_iter().enumerate() {
        parsed.push(parse_collection(c, i)?);
    }
    let mut seen = BTreeSet::new();
    for c in &parsed {
        if !seen.insert(c.name.as_str()) {
            return Err(Refusal::new(
                C::CollectionInvalid,
                format!("two collections are named `{}`", c.name),
            ));
        }
    }
    let manifest = Manifest {
        manifest_version: version,
        name,
        version: module_version,
        description,
        script,
        coverage,
        touches,
        collections: parsed,
    };
    check_touches(&manifest)?;
    check_mappings(&manifest)?;
    Ok(manifest)
}

fn parse_coverage(value: Value) -> R<BTreeMap<EntityType, Coverage>> {
    let Value::Object(map) = value else {
        return Err(invalid("coverage must be a mapping"));
    };
    let mut out = BTreeMap::new();
    for (key, degree) in map {
        let kind: EntityType = serde_json::from_value(Value::String(key.clone()))
            .map_err(|_| Refusal::new(C::CoverageInvalid, format!("`{key}` is not an entity type")))?;
        let degree: Coverage = serde_json::from_value(degree)
            .map_err(|_| Refusal::new(C::CoverageInvalid, format!("`{key}` has no valid degree")))?;
        out.insert(kind, degree);
    }
    Ok(out)
}

// ---------------------------------------------------------------- touches

fn parse_stream(value: Value) -> Result<Stream, String> {
    let Value::Object(mut map) = value else {
        return Err("stream must be a mapping".to_owned());
    };
    let mut take = |key: &str, min: u64, max: u64| -> Result<u32, String> {
        let v = map.remove(key).ok_or_else(|| format!("stream: the key `{key}` is missing"))?;
        match as_uint(&v) {
            Some(n) if (min..=max).contains(&n) => Ok(n as u32),
            _ => Err(format!("stream.{key} must be an integer from {min} to {max}")),
        }
    };
    let events = take("events", 1, 64)?;
    let within_seconds = take("within_seconds", 1, 30)?;
    let discard = take("discard", 0, 8)?;
    if let Some(key) = map.keys().next() {
        return Err(format!("stream: unknown key `{key}`"));
    }
    Ok(Stream { events, within_seconds, discard })
}

fn parse_touches(value: Value) -> R<Touches> {
    let mut o = Obj::new(value, "touches")?;
    let mut touches = Touches::default();
    if let Some(v) = o.opt("files_read") {
        touches.files_read = string_list(v, "touches.files_read")?;
    }
    if let Some(v) = o.opt("commands_run") {
        for argv in as_list(v, "touches.commands_run")? {
            touches.commands_run.push(string_list(argv, "touches.commands_run entry")?);
        }
    }
    if let Some(v) = o.opt("http") {
        for (i, entry) in as_list(v, "touches.http")?.into_iter().enumerate() {
            let mut e = Obj::new(entry, format!("touches.http[{i}]"))?;
            let method = e.string("method")?;
            let path = e.string("path")?;
            let destination = e.opt_string("destination")?;
            let stream = match e.opt("stream") {
                Some(s) => Some(parse_stream(s).map_err(invalid)?),
                None => None,
            };
            e.done()?;
            touches.http.push(HttpTouch { method, path, destination, stream });
        }
    }
    if let Some(v) = o.opt("listens") {
        for (i, entry) in as_list(v, "touches.listens")?.into_iter().enumerate() {
            let mut e = Obj::new(entry, format!("touches.listens[{i}]"))?;
            let (transports, framing, r#as) = listen_form(&mut e).map_err(invalid)?;
            e.done()?;
            touches.listens.push(ListenTouch { transports, framing, r#as });
        }
    }
    if let Some(v) = o.opt("credentials") {
        for (i, entry) in as_list(v, "touches.credentials")?.into_iter().enumerate() {
            let what = format!("touches.credentials[{i}]");
            let mut e = Obj::new(entry, what.clone())?;
            let kind = e.string("kind")?;
            let read_only = match e.opt("read_only") {
                Some(v) => as_bool(v, &format!("{what}.read_only"))?,
                None => true,
            };
            let header = match e.opt("header") {
                Some(h) => Some(parse_header(h, &what)?),
                None => None,
            };
            e.done()?;
            touches.credentials.push(Credential { kind, read_only, header });
        }
    }
    if let Some(v) = o.opt("installs") {
        for (i, entry) in as_list(v, "touches.installs")?.into_iter().enumerate() {
            let mut e = Obj::new(entry, format!("touches.installs[{i}]"))?;
            let path = e.string("path")?;
            let content = e.string("content")?;
            e.done()?;
            if !is_absolute(&path) || content.len() > 4096 {
                return Err(invalid(format!("touches.installs[{i}]: an absolute path and at most 4 KiB")));
            }
            touches.installs.push(Install { path, content });
        }
    }
    if let Some(v) = o.opt("internet") {
        for (i, entry) in as_list(v, "touches.internet")?.into_iter().enumerate() {
            let mut e = Obj::new(entry, format!("touches.internet[{i}]"))?;
            let name = e.string("name")?;
            let base_url = e.string("base_url")?;
            e.done()?;
            if !is_module_name(&name) {
                return Err(invalid(format!("touches.internet[{i}]: `{name}` is not a name")));
            }
            if !base_url.starts_with("https://")
                || base_url.len() == "https://".len()
                || base_url.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(invalid(format!("touches.internet[{i}]: base_url must start with https://")));
            }
            if touches.internet.iter().any(|d| d.name == name) {
                return Err(invalid(format!("touches.internet: two entries are named `{name}`")));
            }
            touches.internet.push(Destination { name, base_url });
        }
    }
    o.done()?;
    Ok(touches)
}

/// Reads `{transports, framing, as}` from a mapping: the part that a `listen` request and
/// a `touches.listens` entry share. The words are checked for form only; the transports
/// are returned sorted.
fn listen_form(o: &mut Obj) -> Result<(Vec<String>, Option<String>, ListenAs), String> {
    let what = o.what.clone();
    let fail = |detail: String| Err(format!("{what}: {detail}"));
    let Some(Value::Array(items)) = o.opt("transports") else {
        return fail("transports must be a non-empty list of words".to_owned());
    };
    let mut transports = Vec::new();
    for item in items {
        match item {
            Value::String(word) if is_stream_word(&word) => transports.push(word),
            _ => return fail("a transport is a word of the form [a-z][a-z0-9_]{0,31}".to_owned()),
        }
    }
    transports.sort();
    if transports.is_empty() || transports.windows(2).any(|w| w[0] == w[1]) {
        return fail("transports is a non-empty list with no repeated word".to_owned());
    }
    let framing = match o.opt("framing") {
        None => None,
        Some(Value::String(word)) if is_stream_word(&word) => Some(word),
        Some(_) => return fail("framing is a word of the form [a-z][a-z0-9_]{0,31}".to_owned()),
    };
    let r#as = match o.opt("as") {
        Some(Value::String(word)) if word == "text" => ListenAs::Text,
        Some(Value::String(word)) if word == "base64" => ListenAs::Base64,
        _ => return fail("as must be text or base64".to_owned()),
    };
    Ok((transports, framing, r#as))
}

fn parse_header(value: Value, what: &str) -> R<Header> {
    let mut h = Obj::new(value, format!("{what}.header"))?;
    let name = h.string("name")?;
    let prefix = h.opt_string("prefix")?;
    let form = h.string("form")?;
    h.done()?;
    if !is_field_name(&name) {
        return Err(invalid(format!("{what}.header.name is not a field name")));
    }
    let form = match form.as_str() {
        "value" => HeaderForm::Value,
        "basic" => HeaderForm::Basic,
        _ => return Err(invalid(format!("{what}.header.form must be value or basic"))),
    };
    Ok(Header { name, prefix, form })
}

/// Every request of a collection appears in `touches` (ADR 0004).
fn check_touches(manifest: &Manifest) -> R<()> {
    let t = &manifest.touches;
    let incomplete = |detail: String| Err(Refusal::new(C::TouchesIncomplete, detail));
    for c in &manifest.collections {
        match &c.request {
            Request::ReadFile(path) => {
                if !t.files_read.contains(path) {
                    return incomplete(format!("collection `{}` reads a file that touches.files_read lacks", c.name));
                }
            }
            Request::Run(argv) => {
                if !t.commands_run.contains(argv) {
                    return incomplete(format!("collection `{}` runs a command that touches.commands_run lacks", c.name));
                }
            }
            Request::Listen { transports, framing, r#as, .. } => {
                let listed = t
                    .listens
                    .iter()
                    .any(|l| l.transports == *transports && l.framing == *framing && l.r#as == *r#as);
                if !listed {
                    return incomplete(format!(
                        "collection `{}` listens for something that touches.listens lacks (transports, framing and as must match)",
                        c.name
                    ));
                }
            }
            Request::Http { method, path, destination, stream } => {
                if let Some(d) = destination
                    && !t.internet.iter().any(|i| &i.name == d)
                {
                    return incomplete(format!("collection `{}` names a destination that touches.internet lacks", c.name));
                }
                let listed = t.http.iter().any(|h| {
                    h.method == *method
                        && h.path == *path
                        && h.destination == *destination
                        && h.stream == *stream
                });
                if !listed {
                    return incomplete(format!(
                        "collection `{}` sends a request that touches.http lacks (method, path, destination and stream must match)",
                        c.name
                    ));
                }
            }
        }
    }
    for l in &t.listens {
        let used = manifest.collections.iter().any(|c| {
            matches!(&c.request, Request::Listen { transports, framing, r#as, .. }
                if *transports == l.transports && *framing == l.framing && *r#as == l.r#as)
        });
        if !used {
            return incomplete("a touches.listens entry is used by no request".to_owned());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- collections

fn parse_collection(value: Value, index: usize) -> R<Collection> {
    let what = format!("collections[{index}]");
    let mut o = Obj::new(value, what.clone())?;
    let name = o.string("name")?;
    let bad = |detail: String| Err(Refusal::new(C::CollectionInvalid, detail));
    if !is_module_name(&name) {
        return bad(format!("`{name}` is not a collection name"));
    }
    let capability = match o.string("capability")?.as_str() {
        "base" => Capability::Base,
        "http" => Capability::Http,
        "streams" => Capability::Streams,
        other => {
            return Err(invalid(format!("{what}.capability: `{other}` is not base, http or streams")));
        }
    };
    let request = parse_request(o.req("request")?, &what, capability)?;
    let extract = match o.opt("extract") {
        None => Extract::Whole,
        Some(v) => parse_extract(v, &what)?,
    };
    let decode = match o.opt_string("decode")?.as_deref() {
        None | Some("text") => Decode::Text,
        Some("json") => Decode::Json,
        Some(other) => return Err(invalid(format!("{what}.decode: `{other}` is not json or text"))),
    };
    let mut span = |key: &str| -> R<Option<String>> {
        match o.opt_string(key)? {
            None => Ok(None),
            Some(text) if parse_span(&text).is_some() => Ok(Some(text)),
            Some(text) => Err(invalid(format!(
                "{what}.{key}: `{text}` is not <n>s, <n>min, <n>h or <n>d between 10s and 7d"
            ))),
        }
    };
    let interval = span("interval")?;
    let stale_after = span("stale_after")?;
    let mut parameters = Vec::new();
    if let Some(v) = o.opt("parameters") {
        for (i, p) in as_list(v, &format!("{what}.parameters"))?.into_iter().enumerate() {
            parameters.push(parse_parameter(p, &format!("{what}.parameters[{i}]"))?);
        }
    }
    let mut seen = BTreeSet::new();
    for p in &parameters {
        if !seen.insert(p.name.as_str()) {
            return bad(format!("collection `{name}`: two parameters are named `{}`", p.name));
        }
    }
    let returns = o.opt("returns");
    let map = o.opt("map");
    let request_only = match o.opt("request_only") {
        Some(v) => as_bool(v, &format!("{what}.request_only"))?,
        None => false,
    };
    o.done()?;
    if request_only {
        if map.is_some() || returns.is_some() {
            return bad(format!("collection `{name}` is request_only and also has map or returns"));
        }
        if interval.is_some() {
            return bad(format!("collection `{name}` is request_only and has an interval"));
        }
    }
    if matches!(request, Request::Listen { .. }) {
        if map.is_some() || request_only {
            return bad(format!("collection `{name}` listens: it is served by a script function, not a map or request_only"));
        }
        if decode != Decode::Text || extract != Extract::Whole || !parameters.is_empty() {
            return bad(format!("collection `{name}` listens: decode text, extract whole and no parameters only"));
        }
    }
    if let Request::Http { stream: Some(_), .. } = &request
        && (decode != Decode::Text || extract != Extract::Whole)
    {
        return bad(format!("collection `{name}` reads a stream: decode text and extract whole only"));
    }
    if map.is_some() && decode != Decode::Json {
        return bad(format!("collection `{name}` has a map, which needs decode json"));
    }
    let returns = match returns {
        Some(v) => parse_returns(v, &what)?,
        None => Returns::default(),
    };
    let map = match map {
        Some(v) => Some(parse_mapping(v, &what)?),
        None => None,
    };
    Ok(Collection {
        name,
        capability,
        request,
        extract,
        decode,
        interval,
        stale_after,
        parameters,
        returns,
        map,
        request_only,
    })
}

fn collection_invalid(detail: impl AsRef<str>) -> Refusal {
    Refusal::new(C::CollectionInvalid, detail)
}

fn parse_request(value: Value, what: &str, capability: Capability) -> R<Request> {
    let what = format!("{what}.request");
    let mut o = Obj::new(value, what.clone())?;
    let read_file = o.opt("read_file");
    let run = o.opt("run");
    let http = o.opt("http");
    let stream = o.opt("stream");
    let listen = o.opt("listen");
    o.done()?;
    let kinds = [read_file.is_some(), run.is_some(), http.is_some(), listen.is_some()];
    if kinds.iter().filter(|k| **k).count() != 1 {
        return Err(invalid(format!("{what} must hold exactly one of read_file, run, http and listen")));
    }
    if stream.is_some() {
        return Err(collection_invalid(format!("{what}: stream belongs inside an http request")));
    }
    let expect = |wanted: Capability| {
        if capability == wanted {
            Ok(())
        } else {
            Err(collection_invalid(format!("{what}: the capability does not match the request")))
        }
    };
    if let Some(v) = listen {
        let at = format!("{what}.listen");
        let mut l = Obj::new(v, at.clone()).map_err(|r| collection_invalid(r.detail))?;
        let (transports, framing, r#as) = listen_form(&mut l).map_err(collection_invalid)?;
        let proposed_port = match l.opt("proposed_port") {
            None => None,
            Some(v) => match as_uint(&v) {
                Some(n @ 1024..=65535) => Some(n as u16),
                _ => {
                    return Err(collection_invalid(format!(
                        "{at}.proposed_port must be an integer from 1024 to 65535"
                    )));
                }
            },
        };
        l.done().map_err(|r| collection_invalid(r.detail))?;
        expect(Capability::Streams)?;
        return Ok(Request::Listen { transports, framing, r#as, proposed_port });
    }
    if let Some(v) = read_file {
        let path = as_string(v, &format!("{what}.read_file"))?;
        if !is_absolute(&path) {
            return Err(collection_invalid(format!("{what}.read_file must be an absolute path")));
        }
        expect(Capability::Base)?;
        return Ok(Request::ReadFile(path));
    }
    if let Some(v) = run {
        let argv = string_list(v, &format!("{what}.run"))?;
        if argv.is_empty() || argv.iter().any(|a| a.contains('\0')) {
            return Err(collection_invalid(format!("{what}.run must be a non-empty argument list")));
        }
        expect(Capability::Base)?;
        return Ok(Request::Run(argv));
    }
    let mut h = Obj::new(http.unwrap_or(Value::Null), format!("{what}.http"))?;
    let method = h.string("method")?;
    let path = h.string("path")?;
    let destination = h.opt_string("destination")?;
    let stream = h.opt("stream");
    h.done()?;
    if !is_method_word(&method) {
        return Err(collection_invalid(format!("{what}.http.method `{method}` does not match [A-Z]{{1,16}}")));
    }
    if !path.starts_with('/') {
        return Err(collection_invalid(format!("{what}.http.path must start with /")));
    }
    if let Some(d) = &destination
        && !is_module_name(d)
    {
        return Err(collection_invalid(format!("{what}.http.destination `{d}` is not a name")));
    }
    let stream = match stream {
        Some(s) => Some(parse_stream(s).map_err(collection_invalid)?),
        None => None,
    };
    expect(Capability::Http)?;
    Ok(Request::Http { method, path, destination, stream })
}

fn parse_extract(value: Value, what: &str) -> R<Extract> {
    let what = format!("{what}.extract");
    match value {
        Value::String(s) if s == "whole" => Ok(Extract::Whole),
        Value::Object(map) if map.len() == 1 => {
            let (key, arg) = map.into_iter().next().unwrap_or_default();
            match key.as_str() {
                "line" | "field" => match as_uint(&arg) {
                    Some(n) if n >= 1 => {
                        Ok(if key == "line" { Extract::Line(n) } else { Extract::Field(n) })
                    }
                    _ => Err(invalid(format!("{what}.{key} must be a positive integer"))),
                },
                "key_value" => match arg {
                    Value::String(s) if !s.is_empty() => Ok(Extract::KeyValue(s)),
                    _ => Err(invalid(format!("{what}.key_value must be a non-empty string"))),
                },
                _ => Err(invalid(format!("{what}: `{key}` is not an extractor"))),
            }
        }
        _ => Err(invalid(format!("{what} must be whole, line, field or key_value"))),
    }
}

fn parse_parameter(value: Value, what: &str) -> R<Parameter> {
    let mut o = Obj::new(value, what)?;
    let name = o.string("name")?;
    let kind = o.string("type")?;
    let pattern = o.opt_string("pattern")?;
    o.done()?;
    if !is_module_name(&name) {
        return Err(collection_invalid(format!("{what}: `{name}` is not a parameter name")));
    }
    match (kind.as_str(), pattern) {
        ("integer", None) => Ok(Parameter { name, kind: ParamKind::Integer, pattern: None }),
        ("integer", Some(_)) => {
            Err(collection_invalid(format!("{what}: an integer parameter has no pattern")))
        }
        ("string", Some(p)) => {
            super::engine::compile_pattern(&p)
                .map_err(|e| collection_invalid(format!("{what}: the pattern does not compile: {e}")))?;
            Ok(Parameter { name, kind: ParamKind::String, pattern: Some(p) })
        }
        ("string", None) => {
            Err(collection_invalid(format!("{what}: a string parameter needs a pattern")))
        }
        (other, _) => Err(invalid(format!("{what}.type: `{other}` is not integer or string"))),
    }
}

// ---------------------------------------------------------------- returns

fn returns_invalid(detail: impl AsRef<str>) -> Refusal {
    Refusal::new(C::ReturnsInvalid, detail)
}

fn ident_list(value: Value, what: &str) -> R<Vec<String>> {
    let names = string_list(value, what)?;
    let mut seen = BTreeSet::new();
    for n in &names {
        if Ident::new(n).is_err() {
            return Err(returns_invalid(format!("{what}: `{n}` does not follow [a-z][a-z0-9_]*")));
        }
        if !seen.insert(n.as_str()) {
            return Err(returns_invalid(format!("{what}: `{n}` is listed twice")));
        }
    }
    Ok(names)
}

fn parse_unit(text: &str, what: &str) -> R<Unit> {
    serde_json::from_value(Value::String(text.to_owned()))
        .map_err(|_| returns_invalid(format!("{what}: `{text}` is not a unit of the closed list")))
}

fn parse_kind(text: &str, allowed: &[ValueKind], what: &str) -> R<ValueKind> {
    serde_json::from_value::<ValueKind>(Value::String(text.to_owned()))
        .ok()
        .filter(|k| allowed.contains(k))
        .ok_or_else(|| returns_invalid(format!("{what}: `{text}` is not an accepted value type")))
}

fn parse_words(value: Option<Value>, kind: ValueKind, what: &str) -> R<Vec<String>> {
    match (kind, value) {
        (ValueKind::Word, Some(v)) => {
            let words = ident_list(v, &format!("{what}.words"))?;
            if words.is_empty() {
                return Err(returns_invalid(format!("{what}: a word declares at least one word")));
            }
            Ok(words)
        }
        (ValueKind::Word, None) => Err(returns_invalid(format!("{what}: a word declares its words"))),
        (_, Some(_)) => Err(returns_invalid(format!("{what}: only a word has words"))),
        (_, None) => Ok(Vec::new()),
    }
}

/// `event: {time, keep_for}` of a dataset: `time` names a `timestamp` field of the
/// dataset, `keep_for` is optional and goes from 1 h to 400 d. Every fault is
/// `returns_invalid`.
fn parse_event(value: Value, at: &str, fields: &[FieldDecl]) -> R<EventDecl> {
    let at = format!("{at}.event");
    let Value::Object(mut map) = value else {
        return Err(returns_invalid(format!("{at} must be a mapping")));
    };
    let Some(Value::String(time)) = map.remove("time") else {
        return Err(returns_invalid(format!("{at}.time must name a field of the dataset")));
    };
    let keep_for = match map.remove("keep_for") {
        None => None,
        Some(Value::String(text))
            if parse_duration(&text).is_some_and(|s| (KEEP_MIN..=KEEP_MAX).contains(&s)) =>
        {
            Some(text)
        }
        Some(_) => {
            return Err(returns_invalid(format!("{at}.keep_for must be from 1h to 400d, as <n>h or <n>d")));
        }
    };
    if let Some(key) = map.keys().next() {
        return Err(returns_invalid(format!("{at}: unknown key `{key}`")));
    }
    match fields.iter().find(|f| f.name == time) {
        Some(f) if f.kind == ValueKind::Timestamp => Ok(EventDecl { time, keep_for }),
        Some(_) => Err(returns_invalid(format!("{at}.time: the field `{time}` is not a timestamp"))),
        None => Err(returns_invalid(format!("{at}.time: `{time}` is not a field of the dataset"))),
    }
}

fn parse_returns(value: Value, what: &str) -> R<Returns> {
    let what = format!("{what}.returns");
    let mut o = Obj::new(value, what.clone())?;
    let mut r = Returns::default();
    if let Some(v) = o.opt("measures") {
        for (i, m) in as_list(v, &format!("{what}.measures"))?.into_iter().enumerate() {
            let at = format!("{what}.measures[{i}]");
            let mut e = Obj::new(m, at.clone())?;
            let name = e.string("name")?;
            let unit = e.string("unit")?;
            e.done()?;
            if Name::new(&name).is_err() {
                return Err(returns_invalid(format!("{at}: `{name}` is not a dotted name")));
            }
            if r.measures.iter().any(|d| d.name == name) {
                return Err(returns_invalid(format!("{at}: `{name}` is declared twice")));
            }
            r.measures.push(MeasureDecl { name, unit: parse_unit(&unit, &at)? });
        }
    }
    if let Some(v) = o.opt("states") {
        for (i, s) in as_list(v, &format!("{what}.states"))?.into_iter().enumerate() {
            let at = format!("{what}.states[{i}]");
            let mut e = Obj::new(s, at.clone())?;
            let name = e.string("name")?;
            let kind = e.string("type")?;
            let words = e.opt("words");
            e.done()?;
            if Name::new(&name).is_err() {
                return Err(returns_invalid(format!("{at}: `{name}` is not a dotted name")));
            }
            if r.states.iter().any(|d| d.name == name) {
                return Err(returns_invalid(format!("{at}: `{name}` is declared twice")));
            }
            let kind = parse_kind(&kind, &ValueKind::STATE_KINDS, &at)?;
            let words = parse_words(words, kind, &at)?;
            r.states.push(StateDecl { name, kind, words });
        }
    }
    if let Some(v) = o.opt("datasets") {
        for (i, d) in as_list(v, &format!("{what}.datasets"))?.into_iter().enumerate() {
            let at = format!("{what}.datasets[{i}]");
            let mut e = Obj::new(d, at.clone())?;
            let name = e.string("name")?;
            let fields = as_list(e.req("fields")?, &format!("{at}.fields"))?;
            let event = e.opt("event");
            e.done()?;
            if Name::new(&name).is_err() {
                return Err(returns_invalid(format!("{at}: `{name}` is not a dotted name")));
            }
            if r.datasets.iter().any(|d| d.name == name) {
                return Err(returns_invalid(format!("{at}: `{name}` is declared twice")));
            }
            let mut decls: Vec<FieldDecl> = Vec::new();
            for (j, f) in fields.into_iter().enumerate() {
                let fat = format!("{at}.fields[{j}]");
                let mut fe = Obj::new(f, fat.clone())?;
                let field = fe.string("name")?;
                let kind = fe.string("type")?;
                let unit = fe.opt_string("unit")?;
                let words = fe.opt("words");
                fe.done()?;
                if Ident::new(&field).is_err() {
                    return Err(returns_invalid(format!("{fat}: `{field}` does not follow [a-z][a-z0-9_]*")));
                }
                if decls.iter().any(|d| d.name == field) {
                    return Err(returns_invalid(format!("{fat}: `{field}` is declared twice")));
                }
                let kind = parse_kind(&kind, &ValueKind::FIELD_KINDS, &fat)?;
                let unit = match (kind, unit) {
                    (ValueKind::Quantity, Some(u)) => Some(parse_unit(&u, &fat)?),
                    (ValueKind::Quantity, None) => {
                        return Err(returns_invalid(format!("{fat}: a quantity declares its unit")));
                    }
                    (_, Some(_)) => {
                        return Err(returns_invalid(format!("{fat}: only a quantity has a unit")));
                    }
                    (_, None) => None,
                };
                let words = parse_words(words, kind, &fat)?;
                decls.push(FieldDecl { name: field, kind, unit, words });
            }
            if decls.is_empty() {
                return Err(returns_invalid(format!("{at}: a dataset declares at least one field")));
            }
            let event = match event {
                Some(v) => Some(parse_event(v, &at, &decls)?),
                None => None,
            };
            r.datasets.push(DatasetDecl { name, fields: decls, event });
        }
    }
    if let Some(v) = o.opt("links") {
        r.links = ident_list(v, &format!("{what}.links"))?;
    }
    if let Some(v) = o.opt("identifier_schemes") {
        r.identifier_schemes = ident_list(v, &format!("{what}.identifier_schemes"))?;
    }
    if let Some(v) = o.opt("software") {
        for level in string_list(v, &format!("{what}.software"))? {
            let level: SoftwareLevel = serde_json::from_value(Value::String(level.clone()))
                .map_err(|_| returns_invalid(format!("{what}.software: `{level}` is not a software level")))?;
            if r.software.contains(&level) {
                return Err(returns_invalid(format!("{what}.software: a level is listed twice")));
            }
            r.software.push(level);
        }
    }
    o.done()?;
    Ok(r)
}

// ---------------------------------------------------------------- mapping

fn mapping_invalid(detail: impl AsRef<str>) -> Refusal {
    Refusal::new(C::MappingInvalid, detail)
}

impl Obj {
    /// Like `done`, for a level of `map`: a key that would make the mapping an
    /// expression language is a mapping error.
    fn done_mapping(self) -> R<()> {
        let first = self.map.keys().next().cloned();
        match first {
            Some(key) if EXPRESSION_KEYS.contains(&key.as_str()) => Err(mapping_invalid(format!(
                "{}: `{key}` is not a mapping form (no expressions, iteration, conditions or templates)",
                self.what
            ))),
            _ => self.done(),
        }
    }
}

fn pointer_of(o: &mut Obj, key: &str) -> R<String> {
    let at = format!("{}.{key}", o.what);
    let p = o.string(key)?;
    if !is_json_pointer(&p) {
        return Err(mapping_invalid(format!("{at}: `{p}` is not an RFC 6901 JSON Pointer")));
    }
    Ok(p)
}

fn from_of(value: Value, what: &str) -> R<String> {
    let mut o = Obj::new(value, what)?;
    let from = pointer_of(&mut o, "from")?;
    o.done_mapping()?;
    Ok(from)
}

fn parse_mapping(value: Value, what: &str) -> R<Mapping> {
    let what = format!("{what}.map");
    let mut o = Obj::new(value, what.clone())?;
    let entity_type = o.string("entity_type")?;
    let entity_type: EntityType = serde_json::from_value(Value::String(entity_type.clone()))
        .map_err(|_| mapping_invalid(format!("{what}.entity_type: `{entity_type}` is not an entity type")))?;
    let name = match o.opt("name") {
        Some(v) => Some(from_of(v, &format!("{what}.name"))?),
        None => None,
    };
    let mut m = Mapping {
        entity_type,
        name,
        identifiers: Vec::new(),
        measures: Vec::new(),
        states: Vec::new(),
        software: Vec::new(),
    };
    if let Some(v) = o.opt("identifiers") {
        for (i, e) in as_list(v, &format!("{what}.identifiers"))?.into_iter().enumerate() {
            let mut e = Obj::new(e, format!("{what}.identifiers[{i}]"))?;
            let scheme = e.string("scheme")?;
            let from = pointer_of(&mut e, "from")?;
            e.done_mapping()?;
            m.identifiers.push(IdentifierMap { scheme, from });
        }
    }
    if let Some(v) = o.opt("measures") {
        for (i, e) in as_list(v, &format!("{what}.measures"))?.into_iter().enumerate() {
            let at = format!("{what}.measures[{i}]");
            let mut e = Obj::new(e, at.clone())?;
            let name = e.string("name")?;
            let from = pointer_of(&mut e, "from")?;
            let unit = e.string("unit")?;
            e.done_mapping()?;
            let unit = serde_json::from_value(Value::String(unit.clone()))
                .map_err(|_| mapping_invalid(format!("{at}: `{unit}` is not a unit of the closed list")))?;
            m.measures.push(MeasureMap { name, from, unit });
        }
    }
    if let Some(v) = o.opt("states") {
        for (i, e) in as_list(v, &format!("{what}.states"))?.into_iter().enumerate() {
            let at = format!("{what}.states[{i}]");
            let mut e = Obj::new(e, at.clone())?;
            let name = e.string("name")?;
            let kind = e.string("type")?;
            let from = pointer_of(&mut e, "from")?;
            let words = e.opt("words");
            e.done_mapping()?;
            let kind = serde_json::from_value::<ValueKind>(Value::String(kind.clone()))
                .ok()
                .filter(|k| ValueKind::STATE_KINDS.contains(k))
                .ok_or_else(|| mapping_invalid(format!("{at}: `{kind}` is not a state type")))?;
            let words = match (kind, words) {
                (ValueKind::Word, Some(Value::Object(map))) if !map.is_empty() => {
                    let mut out = BTreeMap::new();
                    for (raw, word) in map {
                        let Value::String(word) = word else {
                            return Err(mapping_invalid(format!("{at}.words: each target is a word")));
                        };
                        out.insert(raw, word);
                    }
                    out
                }
                (ValueKind::Word, _) => {
                    return Err(mapping_invalid(format!("{at}: a word state maps its raw values with `words`")));
                }
                (_, Some(_)) => return Err(mapping_invalid(format!("{at}: only a word has `words`"))),
                (_, None) => BTreeMap::new(),
            };
            m.states.push(StateMap { name, kind, from, words });
        }
    }
    if let Some(v) = o.opt("software") {
        for (i, e) in as_list(v, &format!("{what}.software"))?.into_iter().enumerate() {
            let at = format!("{what}.software[{i}]");
            let mut e = Obj::new(e, at.clone())?;
            let level = e.string("level")?;
            let level: SoftwareLevel = serde_json::from_value(Value::String(level.clone()))
                .map_err(|_| mapping_invalid(format!("{at}: `{level}` is not a software level")))?;
            let name = {
                let mut n = Obj::new(e.req("name")?, format!("{at}.name"))?;
                let from = n.opt("from");
                let value = n.opt("value");
                let source = match (from, value) {
                    (Some(f), None) => {
                        let p = as_string(f, &format!("{at}.name.from"))?;
                        if !is_json_pointer(&p) {
                            return Err(mapping_invalid(format!("{at}.name.from: `{p}` is not an RFC 6901 JSON Pointer")));
                        }
                        NameSource::From(p)
                    }
                    (None, Some(v)) => NameSource::Value(as_string(v, &format!("{at}.name.value"))?),
                    _ => return Err(invalid(format!("{at}.name holds exactly one of from and value"))),
                };
                n.done_mapping()?;
                source
            };
            let installed_version = match e.opt("installed_version") {
                Some(v) => Some(from_of(v, &format!("{at}.installed_version"))?),
                None => None,
            };
            let latest_version = match e.opt("latest_version") {
                Some(v) => Some(from_of(v, &format!("{at}.latest_version"))?),
                None => None,
            };
            e.done_mapping()?;
            m.software.push(SoftwareMap { level, name, installed_version, latest_version });
        }
    }
    o.done_mapping()?;
    Ok(m)
}

/// A mapping names only what its collection declares (SPEC-module-runtime scope 4).
fn check_mappings(manifest: &Manifest) -> R<()> {
    for c in &manifest.collections {
        let Some(m) = &c.map else { continue };
        let at = |detail: String| mapping_invalid(format!("collection `{}`: {detail}", c.name));
        if !manifest.coverage.contains_key(&m.entity_type) {
            return Err(at("the entity type has no declared coverage".to_owned()));
        }
        let schemes = manifest.schemes_of(c);
        for i in &m.identifiers {
            if !schemes.contains(&i.scheme) {
                return Err(at(format!("identifier scheme `{}` is not declared", i.scheme)));
            }
        }
        for measure in &m.measures {
            match c.returns.measures.iter().find(|d| d.name == measure.name) {
                None => return Err(at(format!("measure `{}` is not declared in returns", measure.name))),
                Some(d) if d.unit != measure.unit => {
                    return Err(at(format!("measure `{}` has another unit than returns", measure.name)));
                }
                Some(_) => {}
            }
        }
        for state in &m.states {
            let Some(d) = c.returns.states.iter().find(|d| d.name == state.name) else {
                return Err(at(format!("state `{}` is not declared in returns", state.name)));
            };
            if d.kind != state.kind {
                return Err(at(format!("state `{}` has another type than returns", state.name)));
            }
            for word in state.words.values() {
                if !d.words.contains(word) {
                    return Err(at(format!("state `{}`: `{word}` is not one of its declared words", state.name)));
                }
            }
        }
        for item in &m.software {
            if !c.returns.software.contains(&item.level) {
                return Err(at("a software level is not declared in returns".to_owned()));
            }
        }
    }
    Ok(())
}
