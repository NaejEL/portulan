//! The local policy: one JSON file, read once at start (`docs/protocol/executor-base.md`
//! section 13 and `docs/protocol/executor-streams.md`).
//!
//! The policy is read under the strict JSON profile. Any unknown key, any value of the
//! wrong type, any value outside its bounds makes the whole policy invalid, and an
//! invalid policy fails closed: nothing is collected and no socket is opened.

use std::net::IpAddr;

use crate::json::{self, Value};
use crate::pattern::Pattern;
use crate::text::{Extractor, Sep};
use crate::util;

const MAX_POLICY_BYTES: usize = 4 * 1024 * 1024;
const MAX_STRING: usize = 4096;

/// Executor ceilings (SPEC-stream-receiver Q5); the defaults are the ceilings.
pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
pub const MAX_CONNECTIONS: usize = 16;
pub const MAX_IDLE_S: u64 = 600;
pub const MAX_BUFFER_MESSAGES: usize = 50_000;
pub const MAX_BUFFER_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ITEMS: usize = 500;
pub const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Udp,
    Tcp,
}

impl Transport {
    pub fn as_str(self) -> &'static str {
        match self {
            Transport::Udp => "udp",
            Transport::Tcp => "tcp",
        }
    }
}

/// How a byte stream is cut into messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Datagram,
    Lines,
    OctetCounted,
    LinesOrOctetCounted,
}

#[derive(Debug, Clone)]
pub struct ListenerCfg {
    pub name: String,
    pub transport: Transport,
    pub bind: IpAddr,
    pub port: u16,
    pub framing: Framing,
}

#[derive(Debug, Clone)]
pub struct SenderCfg {
    pub name: String,
    /// IPv4-mapped IPv6 literals are stored in their IPv4 form.
    pub addresses: Vec<IpAddr>,
}

#[derive(Debug, Clone)]
pub struct ListenStep {
    /// Indexes into `Policy::listeners`.
    pub listeners: Vec<usize>,
    /// Indexes into `Policy::senders`.
    pub senders: Vec<usize>,
    pub base64: bool,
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
pub enum Step {
    Run(Vec<Arg>),
    ReadFile(String),
    Listen(ListenStep),
}

#[derive(Debug, Clone)]
pub struct Capability {
    pub name: String,
    pub params: Vec<ParamDef>,
    pub step: Step,
    pub extractor: Extractor,
}

#[derive(Debug, Clone)]
pub struct LogCfg {
    pub path: Option<String>,
    pub max_bytes: u64,
    pub keep: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_output_bytes: usize,
    pub timeout_s: u64,
    pub max_message_bytes: usize,
    pub max_connections: usize,
    pub idle_timeout_s: u64,
    pub max_buffer_messages: usize,
    pub max_buffer_bytes: usize,
    pub max_items: usize,
    pub max_answer_bytes: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            max_output_bytes: 65_536,
            timeout_s: 10,
            max_message_bytes: MAX_MESSAGE_BYTES,
            max_connections: MAX_CONNECTIONS,
            idle_timeout_s: MAX_IDLE_S,
            max_buffer_messages: MAX_BUFFER_MESSAGES,
            max_buffer_bytes: MAX_BUFFER_BYTES,
            max_items: MAX_ITEMS,
            max_answer_bytes: MAX_ANSWER_BYTES,
        }
    }
}

pub struct Policy {
    pub posture: Option<String>,
    pub limits: Limits,
    pub log: Option<LogCfg>,
    pub listeners: Vec<ListenerCfg>,
    pub senders: Vec<SenderCfg>,
    pub capabilities: Vec<Capability>,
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

/// An IPv4-mapped IPv6 address in its IPv4 form; any other address unchanged.
pub fn unmap(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 @ IpAddr::V4(_) => v4,
    }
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

fn opt_size(v: &Value, key: &str, hi: usize, default: usize) -> R<usize> {
    let n = opt_int(v, key, 1, hi as u64, default as u64, "limits")?;
    Ok(usize::try_from(n).unwrap_or(default))
}

/// A literal of an address: no brackets, no scope, no port.
fn ip_literal(s: &str, what: &str) -> R<IpAddr> {
    if !s.bytes().all(|c| c.is_ascii_hexdigit() || c == b':' || c == b'.') {
        return Err(format!("{what}: not an IP literal"));
    }
    s.parse::<IpAddr>()
        .map_err(|_| format!("{what}: not an IP literal"))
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
            "limits",
            "log",
            "listeners",
            "senders",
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

    let mut limits = Limits::default();
    if let Some(l) = root.get("limits") {
        members(
            l,
            &[
                "max_output_bytes",
                "timeout_s",
                "max_message_bytes",
                "max_connections",
                "idle_timeout_s",
                "max_buffer_messages",
                "max_buffer_bytes",
                "max_items",
                "max_answer_bytes",
            ],
            "limits",
        )?;
        limits.max_output_bytes = opt_size(l, "max_output_bytes", 1_048_576, 65_536)?;
        limits.timeout_s = opt_int(l, "timeout_s", 1, 3600, 10, "limits")?;
        limits.max_message_bytes = opt_size(l, "max_message_bytes", MAX_MESSAGE_BYTES, MAX_MESSAGE_BYTES)?;
        limits.max_connections = opt_size(l, "max_connections", MAX_CONNECTIONS, MAX_CONNECTIONS)?;
        limits.idle_timeout_s = opt_int(l, "idle_timeout_s", 1, MAX_IDLE_S, MAX_IDLE_S, "limits")?;
        limits.max_buffer_messages =
            opt_size(l, "max_buffer_messages", MAX_BUFFER_MESSAGES, MAX_BUFFER_MESSAGES)?;
        limits.max_buffer_bytes = opt_size(l, "max_buffer_bytes", MAX_BUFFER_BYTES, MAX_BUFFER_BYTES)?;
        limits.max_items = opt_size(l, "max_items", MAX_ITEMS, MAX_ITEMS)?;
        limits.max_answer_bytes = opt_size(l, "max_answer_bytes", MAX_ANSWER_BYTES, MAX_ANSWER_BYTES)?;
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

    let mut listeners: Vec<ListenerCfg> = Vec::new();
    if let Some(l) = root.get("listeners") {
        let arr = l.as_array().ok_or("listeners: not an array")?;
        if arr.len() > 64 {
            return err("too many listeners");
        }
        for item in arr {
            let cfg = parse_listener(item)?;
            if listeners.iter().any(|x| x.name == cfg.name) {
                return err("listeners: duplicate name");
            }
            if listeners
                .iter()
                .any(|x| x.transport == cfg.transport && x.bind == cfg.bind && x.port == cfg.port)
            {
                return err("listeners: two listeners on one transport, address and port");
            }
            listeners.push(cfg);
        }
    }

    let mut senders: Vec<SenderCfg> = Vec::new();
    if let Some(s) = root.get("senders") {
        let arr = s.as_array().ok_or("senders: not an array")?;
        if arr.len() > 256 {
            return err("too many senders");
        }
        for item in arr {
            let cfg = parse_sender(item)?;
            if senders.iter().any(|x| x.name == cfg.name) {
                return err("senders: duplicate name");
            }
            if senders
                .iter()
                .any(|x| x.addresses.iter().any(|a| cfg.addresses.contains(a)))
            {
                return err("senders: one address in two entries");
            }
            senders.push(cfg);
        }
    }

    let caps_v = required(&root, "capabilities", "policy")?
        .as_array()
        .ok_or("capabilities: not an array")?;
    if caps_v.len() > 4096 {
        return err("too many capabilities");
    }
    let mut capabilities: Vec<Capability> = Vec::new();
    for item in caps_v {
        let cap = parse_capability(item, &listeners, &senders)?;
        if capabilities.iter().any(|c| c.name == cap.name) {
            return err("capabilities: duplicate name");
        }
        capabilities.push(cap);
    }

    Ok(Policy {
        posture,
        limits,
        log,
        listeners,
        senders,
        capabilities,
    })
}

fn parse_listener(v: &Value) -> R<ListenerCfg> {
    members(v, &["name", "transport", "bind", "port", "framing"], "listener")?;
    let name = text(required(v, "name", "listener")?, "listener.name")?;
    if !name_ok(name, b"._-", 64) {
        return err("listener.name must match [A-Za-z0-9._-]{1,64}");
    }
    let transport = match required(v, "transport", "listener")?.as_str() {
        Some("udp") => Transport::Udp,
        Some("tcp") => Transport::Tcp,
        _ => return err("listener.transport must be \"udp\" or \"tcp\""),
    };
    let bind = ip_literal(
        text(required(v, "bind", "listener")?, "listener.bind")?,
        "listener.bind",
    )?;
    let port = u16::try_from(int_in(required(v, "port", "listener")?, 1, 65_535, "listener.port")?)
        .map_err(|_| "listener.port".to_string())?;
    let framing = match required(v, "framing", "listener")?.as_str() {
        Some("datagram") => Framing::Datagram,
        Some("lines") => Framing::Lines,
        Some("octet_counted") => Framing::OctetCounted,
        Some("lines_or_octet_counted") => Framing::LinesOrOctetCounted,
        _ => return err("listener.framing: not in the list"),
    };
    if (transport == Transport::Udp) != (framing == Framing::Datagram) {
        return err("listener.framing: datagram goes with udp only");
    }
    Ok(ListenerCfg {
        name: name.to_string(),
        transport,
        bind,
        port,
        framing,
    })
}

fn parse_sender(v: &Value) -> R<SenderCfg> {
    members(v, &["name", "addresses"], "sender")?;
    let name = text(required(v, "name", "sender")?, "sender.name")?;
    if !name_ok(name, b"._-", 64) {
        return err("sender.name must match [A-Za-z0-9._-]{1,64}");
    }
    let arr = required(v, "addresses", "sender")?
        .as_array()
        .ok_or("sender.addresses: not an array")?;
    if arr.is_empty() || arr.len() > 64 {
        return err("sender.addresses: 1 to 64 addresses");
    }
    let mut addresses: Vec<IpAddr> = Vec::new();
    for a in arr {
        let ip = unmap(ip_literal(text(a, "sender.addresses")?, "sender.addresses")?);
        if addresses.contains(&ip) {
            return err("sender.addresses: duplicate address");
        }
        addresses.push(ip);
    }
    Ok(SenderCfg {
        name: name.to_string(),
        addresses,
    })
}

fn parse_capability(v: &Value, listeners: &[ListenerCfg], senders: &[SenderCfg]) -> R<Capability> {
    members(v, &["name", "kind", "params", "steps"], "capability")?;
    let name = text(required(v, "name", "capability")?, "capability.name")?;
    if !name_ok(name, b"._:/-", 128) {
        return err("capability.name must match [A-Za-z0-9._:/-]{1,128}");
    }
    if required(v, "kind", "capability")?.as_str() != Some("collect") {
        return err("capability.kind must be \"collect\"");
    }
    let steps = required(v, "steps", "capability")?
        .as_array()
        .ok_or("steps: not an array")?;
    if steps.is_empty() || steps.len() > 2 {
        return err("steps: one reading step and an optional extract step");
    }

    // A `listen` capability has exactly one step and no parameters of its own.
    if steps[0].get("listen").is_some() {
        if steps.len() != 1 || v.get("params").is_some() {
            return err("a listen capability has one step and no params");
        }
        let step = parse_listen(&steps[0], listeners, senders)?;
        return Ok(Capability {
            name: name.to_string(),
            params: Vec::new(),
            step: Step::Listen(step),
            extractor: Extractor::Whole,
        });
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

    let step = parse_step(&steps[0], &param_index)?;
    let extractor = match steps.get(1) {
        None => Extractor::Whole,
        Some(s) => {
            members(s, &["extract"], "step")?;
            parse_extractor(required(s, "extract", "step")?)?
        }
    };

    Ok(Capability {
        name: name.to_string(),
        params,
        step,
        extractor,
    })
}

fn parse_listen(v: &Value, listeners: &[ListenerCfg], senders: &[SenderCfg]) -> R<ListenStep> {
    members(v, &["listen"], "step")?;
    let l = required(v, "listen", "step")?;
    members(l, &["listeners", "senders", "as"], "listen")?;
    let names = |key: &str| -> R<Vec<String>> {
        let arr = required(l, key, "listen")?
            .as_array()
            .ok_or(format!("listen.{key}: not an array"))?;
        if arr.is_empty() || arr.len() > 256 {
            return Err(format!("listen.{key}: at least one name"));
        }
        let mut out: Vec<String> = Vec::new();
        for n in arr {
            let n = text(n, "listen name")?.to_string();
            if out.contains(&n) {
                return Err(format!("listen.{key}: duplicate name"));
            }
            out.push(n);
        }
        Ok(out)
    };
    let mut l_idx = Vec::new();
    for n in names("listeners")? {
        l_idx.push(
            listeners
                .iter()
                .position(|x| x.name == n)
                .ok_or("listen.listeners: unknown listener")?,
        );
    }
    let mut s_idx = Vec::new();
    for n in names("senders")? {
        s_idx.push(
            senders
                .iter()
                .position(|x| x.name == n)
                .ok_or("listen.senders: unknown sender")?,
        );
    }
    let base64 = match required(l, "as", "listen")?.as_str() {
        Some("text") => false,
        Some("base64") => true,
        _ => return err("listen.as must be \"text\" or \"base64\""),
    };
    Ok(ListenStep {
        listeners: l_idx,
        senders: s_idx,
        base64,
    })
}

fn parse_step(v: &Value, param_index: &dyn Fn(&str) -> Option<usize>) -> R<Step> {
    let m = v.as_object().ok_or("step: not an object")?;
    if m.len() != 1 {
        return err("step: exactly one of run, read_file");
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
        _ => err("step: unknown kind"),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(listeners: &str, caps: &str) -> String {
        format!(
            r#"{{"policy_version":"0.1","listeners":[{listeners}],
            "senders":[{{"name":"fw","addresses":["192.0.2.1","2001:db8::1"]}}],
            "capabilities":[{caps}]}}"#
        )
    }

    const L: &str = r#"{"name":"l1","transport":"udp","bind":"192.0.2.2","port":5514,"framing":"datagram"}"#;
    const C: &str = r#"{"name":"m/c","kind":"collect","steps":[{"listen":{"listeners":["l1"],"senders":["fw"],"as":"text"}}]}"#;

    #[test]
    fn accepts_a_valid_policy() {
        let p = parse(doc(L, C).as_bytes()).expect("valid");
        assert_eq!(p.listeners.len(), 1);
        assert_eq!(p.capabilities.len(), 1);
    }

    #[test]
    fn unmaps_v4_mapped_addresses() {
        let ip: IpAddr = "::ffff:192.0.2.9".parse().expect("ip");
        assert_eq!(unmap(ip), "192.0.2.9".parse::<IpAddr>().expect("ip"));
    }

    #[test]
    fn rejects_bad_policies() {
        assert!(parse(doc(&L.replace("udp", "sctp"), C).as_bytes()).is_err());
        assert!(parse(doc(&L.replace("5514", "0"), C).as_bytes()).is_err());
        assert!(parse(doc(&L.replace("192.0.2.2", "host"), C).as_bytes()).is_err());
        let twin = L.replace("\"l1\"", "\"l2\"");
        assert!(parse(doc(&format!("{L},{twin}"), C).as_bytes()).is_err());
        assert!(parse(doc(L, &C.replace("\"as\":\"text\"", "\"as\":\"hex\"")).as_bytes()).is_err());
    }
}
