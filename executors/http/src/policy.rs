//! The local policy: one JSON file, read once at start (`docs/protocol/executor-base.md`
//! section 13 and `docs/protocol/executor-http.md`).
//!
//! The policy is read under the strict JSON profile. Any unknown key, any value of the
//! wrong type, any value outside its bounds makes the whole policy invalid, and an
//! invalid policy fails closed: nothing is collected.

use std::sync::Arc;

use rustls::client::WebPkiServerVerifier;

use crate::json::{self, Value};
use crate::pattern::Pattern;
use crate::text::{Extractor, Sep};
use crate::tls;
use crate::util;

/// The closed list of request methods (Q23: RFC 9110, RFC 5789).
pub const METHODS: [&str; 6] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

const MAX_POLICY_BYTES: usize = 4 * 1024 * 1024;
const MAX_STRING: usize = 4096;

/// Default and ceiling of the response size cap (Q11), in bytes.
pub const DEFAULT_RESPONSE_BYTES: usize = 1024 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Defaults and ceiling of the timeouts (Q12), in seconds.
pub const DEFAULT_CONNECT_S: u64 = 5;
pub const DEFAULT_TOTAL_S: u64 = 30;
pub const MAX_TIMEOUT_S: u64 = 120;

/// Names that the executor sends itself, or that change the framing of the request:
/// a credential header cannot use them (ADR 0034: the policy describes the header, within
/// limits).
const DENIED_HEADERS: [&str; 12] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "cookie",
    "accept-encoding",
    "upgrade",
    "expect",
    "te",
    "trailer",
    "keep-alive",
    "proxy-connection",
];

/// How a target is trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trust {
    /// SHA-256 of the end-entity certificate.
    Pin([u8; 32]),
    /// Ordinary validation against the root file.
    PublicRoots,
    /// A plain `http://` target that the policy states explicitly (`in_clear`).
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Value,
    Basic,
}

#[derive(Debug, Clone)]
pub struct CredentialHeader {
    pub name: String,
    pub prefix: String,
    pub form: Form,
}

#[derive(Debug, Clone)]
pub struct Target {
    pub name: String,
    pub host: String,
    pub port: u16,
    /// The base path, with no trailing slash (empty for the root).
    pub base_path: String,
    pub trust: Trust,
    pub credential: Option<CredentialHeader>,
}

impl Target {
    /// The value of the `Host` header.
    pub fn host_header(&self) -> String {
        let default = if self.trust == Trust::Clear { 80 } else { 443 };
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

#[derive(Debug, Clone)]
pub enum ParamKind {
    Integer,
    /// A string with its pattern; without a pattern every value is refused (EB-33).
    Text(Option<Pattern>),
}

#[derive(Debug, Clone)]
pub struct ParamDef {
    pub name: String,
    pub kind: ParamKind,
}

#[derive(Debug, Clone)]
pub enum Arg {
    Lit(String),
    Param(usize),
}

#[derive(Debug, Clone)]
pub enum PathPart {
    Lit(String),
    Slot(usize),
}

#[derive(Debug, Clone)]
pub enum QueryValue {
    Const(String),
    Param(usize),
}

#[derive(Debug, Clone)]
pub struct QueryEntry {
    pub name: String,
    pub value: QueryValue,
}

/// The bounded read of an event stream (scope 7a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamCfg {
    pub events: usize,
    pub within_seconds: u64,
    pub discard: usize,
}

#[derive(Debug, Clone)]
pub struct HttpStep {
    pub method: &'static str,
    pub path: Vec<PathPart>,
    pub query: Vec<QueryEntry>,
    pub max_response_bytes: usize,
    pub connect_timeout_s: u64,
    pub timeout_s: u64,
    pub stream: Option<StreamCfg>,
}

#[derive(Debug, Clone)]
pub enum Step {
    Run(Vec<Arg>),
    ReadFile(String),
    Http(HttpStep),
}

#[derive(Debug, Clone)]
pub struct Capability {
    pub name: String,
    pub params: Vec<ParamDef>,
    pub step: Step,
    pub extractor: Extractor,
    /// Indexes into `Policy::targets`; empty for a base step.
    pub targets: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct LogCfg {
    pub path: Option<String>,
    pub max_bytes: u64,
    pub keep: u32,
}

pub struct Policy {
    pub posture: Option<String>,
    pub max_output_bytes: usize,
    pub timeout_s: u64,
    pub log: Option<LogCfg>,
    pub targets: Vec<Target>,
    pub capabilities: Vec<Capability>,
    /// The verifier of the `public_roots` targets, built once from the root file.
    pub roots: Option<Arc<WebPkiServerVerifier>>,
}

/// The state shown by `hello` (EB-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Invalid,
    Missing,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Invalid => "invalid",
            State::Missing => "missing",
        }
    }
}

pub struct Loaded {
    pub state: State,
    pub digest: Option<String>,
    pub policy: Option<Policy>,
    /// Why the policy is invalid; for the operator on stderr, never on the wire.
    pub reason: String,
}

/// Reads and checks the policy file.
pub fn load(path: &str) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            return Loaded {
                state: State::Missing,
                digest: None,
                policy: None,
                reason: format!("cannot read the policy: {}", e.kind()),
            };
        }
    };
    let digest = Some(util::sha256_tag(&bytes));
    match parse(&bytes) {
        Ok(p) => Loaded {
            state: State::Ok,
            digest,
            policy: Some(p),
            reason: String::new(),
        },
        Err(reason) => Loaded {
            state: State::Invalid,
            digest,
            policy: None,
            reason,
        },
    }
}

type R<T> = Result<T, String>;

fn err<T>(msg: &str) -> R<T> {
    Err(msg.to_string())
}

/// The members of an object, after checking that every key is allowed.
fn members<'a>(v: &'a Value, allowed: &[&str], what: &str) -> R<&'a [(String, Value)]> {
    let m = v.as_object().ok_or(format!("{what}: not an object"))?;
    for (k, _) in m {
        if !allowed.contains(&k.as_str()) {
            return Err(format!("{what}: unknown key '{k}'"));
        }
    }
    Ok(m)
}

fn required<'a>(v: &'a Value, key: &str, what: &str) -> R<&'a Value> {
    v.get(key).ok_or(format!("{what}: '{key}' is required"))
}

/// A string with no control character, within the length bound.
fn text<'a>(v: &'a Value, what: &str) -> R<&'a str> {
    let s = v.as_str().ok_or(format!("{what}: not a string"))?;
    if s.len() > MAX_STRING || s.chars().any(char::is_control) {
        return Err(format!("{what}: bad characters or too long"));
    }
    Ok(s)
}

fn name_ok(s: &str, extra: &[u8], max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(&c))
}

fn int_in(v: &Value, lo: u64, hi: u64, what: &str) -> R<u64> {
    match v.as_u64() {
        Some(n) if (lo..=hi).contains(&n) => Ok(n),
        _ => Err(format!("{what}: not an integer in {lo}..{hi}")),
    }
}

fn opt_int(v: &Value, key: &str, lo: u64, hi: u64, default: u64, what: &str) -> R<u64> {
    match v.get(key) {
        None => Ok(default),
        Some(x) => int_in(x, lo, hi, &format!("{what}.{key}")),
    }
}

/// An RFC 9110 token.
fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|c| {
            c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c)
        })
}

/// Parses and checks a policy.
pub fn parse(bytes: &[u8]) -> R<Policy> {
    if bytes.len() > MAX_POLICY_BYTES {
        return err("policy too large");
    }
    let root = json::parse(bytes).map_err(|_| "not JSON under the strict profile".to_string())?;
    members(
        &root,
        &[
            "policy_version",
            "generated_at",
            "posture",
            "public_roots_file",
            "limits",
            "log",
            "targets",
            "capabilities",
        ],
        "policy",
    )?;
    if required(&root, "policy_version", "policy")?.as_str() != Some("0.1") {
        return err("policy_version must be \"0.1\"");
    }
    if let Some(g) = root.get("generated_at") {
        text(g, "generated_at")?;
    }
    let posture = match root.get("posture") {
        None => None,
        Some(p) => {
            let s = text(p, "posture")?;
            if !name_ok(s, b"_", 32) || s.bytes().any(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
            {
                return err("posture must match [a-z_]{1,32}");
            }
            Some(s.to_string())
        }
    };

    let (mut max_output_bytes, mut timeout_s) = (65_536usize, 10u64);
    if let Some(l) = root.get("limits") {
        members(l, &["max_output_bytes", "timeout_s"], "limits")?;
        max_output_bytes = usize::try_from(opt_int(
            l,
            "max_output_bytes",
            1,
            1_048_576,
            65_536,
            "limits",
        )?)
        .unwrap_or(65_536);
        timeout_s = opt_int(l, "timeout_s", 1, 3600, 10, "limits")?;
    }

    let log = match root.get("log") {
        None => None,
        Some(l) => {
            members(l, &["path", "max_bytes", "keep"], "log")?;
            let path = match l.get("path") {
                None => None,
                Some(p) => Some(text(p, "log.path")?.to_string()),
            };
            Some(LogCfg {
                path,
                max_bytes: opt_int(l, "max_bytes", 1, 1_073_741_824, 65_536, "log")?,
                keep: u32::try_from(opt_int(l, "keep", 0, 9, 2, "log")?).unwrap_or(2),
            })
        }
    };

    let mut targets: Vec<Target> = Vec::new();
    if let Some(t) = root.get("targets") {
        let arr = t.as_array().ok_or("targets: not an array")?;
        if arr.len() > 1024 {
            return err("too many targets");
        }
        for item in arr {
            let target = parse_target(item)?;
            if targets.iter().any(|x| x.name == target.name) {
                return err("targets: duplicate name");
            }
            targets.push(target);
        }
    }

    let roots = if targets.iter().any(|t| t.trust == Trust::PublicRoots) {
        let file = match root.get("public_roots_file") {
            Some(f) => text(f, "public_roots_file")?,
            None => return err("a public_roots target needs public_roots_file"),
        };
        Some(tls::load_roots(file)?)
    } else {
        if let Some(f) = root.get("public_roots_file") {
            text(f, "public_roots_file")?;
        }
        None
    };

    let caps_v = required(&root, "capabilities", "policy")?
        .as_array()
        .ok_or("capabilities: not an array")?;
    if caps_v.len() > 4096 {
        return err("too many capabilities");
    }
    let mut capabilities: Vec<Capability> = Vec::new();
    for item in caps_v {
        let cap = parse_capability(item, &targets)?;
        if capabilities.iter().any(|c| c.name == cap.name) {
            return err("capabilities: duplicate name");
        }
        capabilities.push(cap);
    }

    Ok(Policy {
        posture,
        max_output_bytes,
        timeout_s,
        log,
        targets,
        capabilities,
        roots,
    })
}

fn parse_target(v: &Value) -> R<Target> {
    members(
        v,
        &["name", "base_url", "tls", "credential_header", "in_clear"],
        "target",
    )?;
    let name = text(required(v, "name", "target")?, "target.name")?;
    if !name_ok(name, b"._-", 64) {
        return err("target.name must match [A-Za-z0-9._-]{1,64}");
    }
    let url = text(required(v, "base_url", "target")?, "target.base_url")?;
    let in_clear = match v.get("in_clear") {
        None => false,
        Some(b) => match b.as_bool() {
            Some(true) => true,
            _ => return err("target.in_clear must be true when present"),
        },
    };
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return err("target.base_url: only http:// and https:// are accepted");
    };
    if !secure && !in_clear {
        return err("an http:// target needs \"in_clear\": true");
    }
    if secure && in_clear {
        return err("in_clear applies to http:// targets only");
    }
    let (host, port, base_path) = parse_authority(rest, if secure { 443 } else { 80 })?;

    let trust = if secure {
        let tls_v = required(v, "tls", "target")?;
        members(tls_v, &["trust", "pin"], "tls")?;
        match required(tls_v, "trust", "tls")?.as_str() {
            Some("pin") => {
                let pin = tls_v
                    .get("pin")
                    .and_then(Value::as_str)
                    .ok_or("tls: pin mode needs a pin")?;
                Trust::Pin(parse_pin(pin)?)
            }
            Some("public_roots") => {
                if tls_v.get("pin").is_some() {
                    return err("tls: public_roots takes no pin");
                }
                Trust::PublicRoots
            }
            _ => return err("tls.trust must be \"pin\" or \"public_roots\""),
        }
    } else {
        if v.get("tls").is_some() {
            return err("an http:// target has no tls object");
        }
        Trust::Clear
    };

    let credential = match v.get("credential_header") {
        None => None,
        // A target in clear has no certificate check: when the policy gives it a
        // credential_header, the credential is sent in clear and the answer says so
        // (Q8, maintainer's decision of 12 December 2026).
        Some(c) => Some(parse_credential_header(c)?),
    };
    Ok(Target {
        name: name.to_string(),
        host,
        port,
        base_path,
        trust,
        credential,
    })
}

fn parse_pin(s: &str) -> R<[u8; 32]> {
    let hex = s.strip_prefix("sha256:").ok_or("pin: must start with sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
        return err("pin: 64 lower-case hexadecimal digits expected");
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// `host[:port][/path]` after the scheme. No user information, query or fragment.
fn parse_authority(rest: &str, default_port: u16) -> R<(String, u16, String)> {
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (h, after) = inner.split_once(']').ok_or("base_url: bad IPv6 literal")?;
        if !h.contains(':') || !h.bytes().all(|c| c.is_ascii_hexdigit() || c == b':' || c == b'.') {
            return err("base_url: bad IPv6 literal");
        }
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return err("base_url: bad authority"),
        };
        (h.to_string(), port)
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (authority.to_string(), None),
        }
    };
    if !authority.starts_with('[') && !name_ok(&host, b".-", 253) {
        return err("base_url: bad host");
    }
    let port = match port {
        None => default_port,
        Some(p) => {
            if p.is_empty() || p.len() > 5 || !p.bytes().all(|c| c.is_ascii_digit()) {
                return err("base_url: bad port");
            }
            match p.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => return err("base_url: bad port"),
            }
        }
    };
    let trimmed = path.trim_end_matches('/');
    if !trimmed
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"._~/-".contains(&c))
        || trimmed.split('/').any(|s| s == "..")
        || trimmed.contains("//")
    {
        return err("base_url: bad path");
    }
    Ok((host, port, trimmed.to_string()))
}

fn parse_credential_header(v: &Value) -> R<CredentialHeader> {
    members(v, &["name", "prefix", "form"], "credential_header")?;
    let name = text(required(v, "name", "credential_header")?, "credential_header.name")?;
    if !is_token(name) || DENIED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
        return err("credential_header.name: not allowed");
    }
    let prefix = match v.get("prefix") {
        None => "",
        Some(p) => text(p, "credential_header.prefix")?,
    };
    if prefix.len() > 128 {
        return err("credential_header.prefix: too long");
    }
    let form = match required(v, "form", "credential_header")?.as_str() {
        Some("value") => Form::Value,
        Some("basic") => Form::Basic,
        _ => return err("credential_header.form must be \"value\" or \"basic\""),
    };
    Ok(CredentialHeader {
        name: name.to_string(),
        prefix: prefix.to_string(),
        form,
    })
}

fn parse_capability(v: &Value, targets: &[Target]) -> R<Capability> {
    members(v, &["name", "kind", "params", "targets", "steps"], "capability")?;
    let name = text(required(v, "name", "capability")?, "capability.name")?;
    if !name_ok(name, b"._:/-", 128) {
        return err("capability.name must match [A-Za-z0-9._:/-]{1,128}");
    }
    if required(v, "kind", "capability")?.as_str() != Some("collect") {
        return err("capability.kind must be \"collect\"");
    }

    let mut params: Vec<ParamDef> = Vec::new();
    if let Some(p) = v.get("params") {
        for item in p.as_array().ok_or("params: not an array")? {
            members(item, &["name", "type", "pattern"], "param")?;
            let pname = text(required(item, "name", "param")?, "param.name")?;
            if !name_ok(pname, b"_-", 64) || params.iter().any(|d| d.name == pname) {
                return err("param.name: bad or duplicate");
            }
            let kind = match required(item, "type", "param")?.as_str() {
                Some("integer") => {
                    if item.get("pattern").is_some() {
                        return err("an integer parameter takes no pattern");
                    }
                    ParamKind::Integer
                }
                Some("string") => match item.get("pattern") {
                    None => ParamKind::Text(None),
                    Some(pt) => {
                        let src = text(pt, "param.pattern")?;
                        ParamKind::Text(Some(
                            Pattern::compile(src).ok_or("param.pattern: outside the subset")?,
                        ))
                    }
                },
                _ => return err("param.type must be \"integer\" or \"string\""),
            };
            params.push(ParamDef {
                name: pname.to_string(),
                kind,
            });
        }
    }
    let param_index = |n: &str| params.iter().position(|d| d.name == n);

    let steps = required(v, "steps", "capability")?
        .as_array()
        .ok_or("steps: not an array")?;
    if steps.is_empty() || steps.len() > 2 {
        return err("steps: one reading step and an optional extract step");
    }
    let step = parse_step(&steps[0], &param_index)?;
    let extractor = match steps.get(1) {
        None => Extractor::Whole,
        Some(s) => {
            members(s, &["extract"], "step")?;
            parse_extractor(required(s, "extract", "step")?)?
        }
    };

    let mut target_ids = Vec::new();
    match (&step, v.get("targets")) {
        (Step::Http(h), Some(t)) => {
            for n in t.as_array().ok_or("targets: not an array")? {
                let n = text(n, "capability.targets")?;
                let i = targets
                    .iter()
                    .position(|x| x.name == n)
                    .ok_or("capability.targets: undeclared target")?;
                if !target_ids.contains(&i) {
                    target_ids.push(i);
                }
            }
            if target_ids.is_empty() {
                return err("capability.targets: at least one target");
            }
            if h.stream.is_some() && extractor != Extractor::Whole {
                return err("a stream step takes the whole extractor only");
            }
        }
        (Step::Http(_), None) => return err("an http_request capability needs targets"),
        (_, Some(_)) => return err("targets belong to http_request capabilities only"),
        (_, None) => {}
    }

    Ok(Capability {
        name: name.to_string(),
        params,
        step,
        extractor,
        targets: target_ids,
    })
}

fn parse_step(v: &Value, param_index: &dyn Fn(&str) -> Option<usize>) -> R<Step> {
    let m = v.as_object().ok_or("step: not an object")?;
    if m.len() != 1 {
        return err("step: exactly one of run, read_file, http_request");
    }
    let (key, val) = &m[0];
    match key.as_str() {
        "run" => {
            let argv = val.as_array().ok_or("run: not an array")?;
            if argv.is_empty() || argv.len() > 64 {
                return err("run: 1 to 64 elements");
            }
            let mut out = Vec::new();
            for (i, a) in argv.iter().enumerate() {
                if a.as_str().is_some() {
                    let s = text(a, "run element")?;
                    if i == 0 && (s.is_empty() || s.starts_with('-')) {
                        return err("run: the command is empty or starts with -");
                    }
                    out.push(Arg::Lit(s.to_string()));
                } else {
                    members(a, &["param"], "run element")?;
                    let pn = text(required(a, "param", "run element")?, "run param")?;
                    if i == 0 {
                        return err("run: the command cannot be a parameter");
                    }
                    out.push(Arg::Param(
                        param_index(pn).ok_or("run: undeclared parameter")?,
                    ));
                }
            }
            Ok(Step::Run(out))
        }
        "read_file" => {
            let p = text(val, "read_file")?;
            if p.is_empty() {
                return err("read_file: empty path");
            }
            Ok(Step::ReadFile(p.to_string()))
        }
        "http_request" => parse_http_step(val, param_index).map(Step::Http),
        _ => err("step: unknown kind"),
    }
}

fn parse_http_step(v: &Value, param_index: &dyn Fn(&str) -> Option<usize>) -> R<HttpStep> {
    members(
        v,
        &[
            "method",
            "path",
            "query",
            "max_response_bytes",
            "connect_timeout_s",
            "timeout_s",
            "stream",
        ],
        "http_request",
    )?;
    let method = required(v, "method", "http_request")?
        .as_str()
        .and_then(|m| METHODS.iter().find(|x| **x == m))
        .ok_or("http_request.method: not in the closed list")?;
    let path = parse_path(
        text(required(v, "path", "http_request")?, "http_request.path")?,
        param_index,
    )?;

    let mut query = Vec::new();
    if let Some(q) = v.get("query") {
        for e in q.as_array().ok_or("query: not an array")? {
            members(e, &["name", "value", "param"], "query entry")?;
            let name = text(required(e, "name", "query entry")?, "query.name")?;
            if !name_ok(name, b"._~-", 64) {
                return err("query.name: bad characters");
            }
            let value = match (e.get("value"), e.get("param")) {
                (Some(c), None) => QueryValue::Const(text(c, "query.value")?.to_string()),
                (None, Some(p)) => QueryValue::Param(
                    param_index(text(p, "query.param")?).ok_or("query: undeclared parameter")?,
                ),
                _ => return err("query entry: exactly one of value and param"),
            };
            query.push(QueryEntry {
                name: name.to_string(),
                value,
            });
        }
    }

    let max_response_bytes = usize::try_from(opt_int(
        v,
        "max_response_bytes",
        1,
        MAX_RESPONSE_BYTES as u64,
        DEFAULT_RESPONSE_BYTES as u64,
        "http_request",
    )?)
    .unwrap_or(DEFAULT_RESPONSE_BYTES);
    let connect_timeout_s = opt_int(
        v,
        "connect_timeout_s",
        1,
        MAX_TIMEOUT_S,
        DEFAULT_CONNECT_S,
        "http_request",
    )?;
    let timeout_s = opt_int(v, "timeout_s", 1, MAX_TIMEOUT_S, DEFAULT_TOTAL_S, "http_request")?;

    let stream = match v.get("stream") {
        None => None,
        Some(s) => {
            members(s, &["events", "within_seconds", "discard"], "stream")?;
            Some(StreamCfg {
                events: usize::try_from(int_in(
                    required(s, "events", "stream")?,
                    1,
                    64,
                    "stream.events",
                )?)
                .unwrap_or(1),
                within_seconds: int_in(
                    required(s, "within_seconds", "stream")?,
                    1,
                    30,
                    "stream.within_seconds",
                )?,
                discard: usize::try_from(int_in(
                    required(s, "discard", "stream")?,
                    0,
                    8,
                    "stream.discard",
                )?)
                .unwrap_or(0),
            })
        }
    };

    Ok(HttpStep {
        method,
        path,
        query,
        max_response_bytes,
        connect_timeout_s,
        timeout_s,
        stream,
    })
}

/// A path template: literal text and `{name}` slots of declared parameters.
fn parse_path(src: &str, param_index: &dyn Fn(&str) -> Option<usize>) -> R<Vec<PathPart>> {
    if !src.starts_with('/') {
        return err("path: must start with /");
    }
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut chars = src.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut slot = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(x) => slot.push(x),
                        None => return err("path: unclosed slot"),
                    }
                }
                if !name_ok(&slot, b"_-", 64) {
                    return err("path: bad slot name");
                }
                if !lit.is_empty() {
                    parts.push(PathPart::Lit(std::mem::take(&mut lit)));
                }
                parts.push(PathPart::Slot(
                    param_index(&slot).ok_or("path: slot names an undeclared parameter")?,
                ));
            }
            c if c.is_ascii_alphanumeric() || "._~/:@!$&'()*+,;=-".contains(c) => lit.push(c),
            _ => return err("path: bad character"),
        }
    }
    if !lit.is_empty() {
        parts.push(PathPart::Lit(lit));
    }
    let has_dot_segment = parts.iter().any(|p| match p {
        PathPart::Lit(l) => l.split('/').any(|s| s == ".." || s == "."),
        PathPart::Slot(_) => false,
    });
    if has_dot_segment {
        return err("path: dot segment");
    }
    Ok(parts)
}

fn parse_extractor(v: &Value) -> R<Extractor> {
    let kind = required(v, "kind", "extract")?
        .as_str()
        .ok_or("extract.kind: not a string")?;
    let allowed: &[&str] = match kind {
        "whole" => &["kind"],
        "line" => &["kind", "n", "skip_lines"],
        "field" => &["kind", "separator", "n", "skip_lines"],
        "key_value" => &["kind", "separator", "key"],
        _ => return err("extract.kind: unknown"),
    };
    members(v, allowed, "extract")?;
    let n = |v: &Value| -> R<usize> {
        Ok(usize::try_from(int_in(required(v, "n", "extract")?, 1, 1_000_000, "extract.n")?)
            .unwrap_or(1))
    };
    let skip = |v: &Value| -> R<usize> {
        Ok(usize::try_from(opt_int(v, "skip_lines", 0, 1_000_000, 0, "extract")?).unwrap_or(0))
    };
    let sep = |v: &Value| -> R<Sep> {
        let s = text(required(v, "separator", "extract")?, "extract.separator")?;
        if s.is_empty() {
            return err("extract.separator: empty");
        }
        Ok(if s == "whitespace" {
            Sep::Whitespace
        } else {
            Sep::Literal(s.to_string())
        })
    };
    Ok(match kind {
        "whole" => Extractor::Whole,
        "line" => Extractor::Line {
            n: n(v)?,
            skip: skip(v)?,
        },
        "field" => Extractor::Field {
            sep: sep(v)?,
            n: n(v)?,
            skip: skip(v)?,
        },
        _ => Extractor::KeyValue {
            sep: sep(v)?,
            key: text(required(v, "key", "extract")?, "extract.key")?.to_string(),
        },
    })
}

/// Percent-encodes everything but the unreserved characters of RFC 3986.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIN: &str = "sha256:0000000000000000000000000000000000000000000000000000000000000000";

    fn policy(extra_step: &str) -> String {
        format!(
            r#"{{"policy_version":"0.1",
            "targets":[{{"name":"a","base_url":"https://192.0.2.10:8443/api/","tls":{{"trust":"pin","pin":"{PIN}"}},
              "credential_header":{{"name":"X-Api-Key","form":"value"}}}}],
            "capabilities":[{{"name":"m/x","kind":"collect","targets":["a"],
              "params":[{{"name":"node","type":"string","pattern":"[a-z0-9-]{{1,16}}"}}],
              "steps":[{{"http_request":{{"method":"GET","path":"/n/{{node}}/s"{extra_step}}}}}]}}]}}"#
        )
    }

    #[test]
    fn accepts_a_valid_policy() {
        let p = parse(policy("").as_bytes()).expect("valid");
        assert_eq!(p.targets[0].base_path, "/api");
        assert_eq!(p.targets[0].host_header(), "192.0.2.10:8443");
        assert_eq!(p.capabilities.len(), 1);
    }

    #[test]
    fn rejects_bad_policies() {
        for extra in [
            r#","body":"x""#,
            r#","query":[{"name":"a","value":"1","param":"node"}]"#,
            r#","query":[{"name":"a","param":"nope"}]"#,
            r#","stream":{"events":0,"within_seconds":1,"discard":0}"#,
            r#","max_response_bytes":0"#,
        ] {
            assert!(parse(policy(extra).as_bytes()).is_err(), "{extra}");
        }
        let bad_method = policy("").replace("GET", "get");
        assert!(parse(bad_method.as_bytes()).is_err());
        let http = policy("").replace("https://", "http://");
        assert!(parse(http.as_bytes()).is_err());
    }

    #[test]
    fn percent_encoding() {
        assert_eq!(percent_encode("a b&c=d#e"), "a%20b%26c%3Dd%23e");
    }
}
