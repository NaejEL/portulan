//! The session: the base wire profile (ADR 0036, `docs/protocol/executor-base.md`) with
//! the `http` capability (`docs/protocol/executor-http.md`).

use std::io::{self, BufRead, Write};
use std::time::{Duration, Instant};

use crate::audit::{Entry, Log};
use crate::client::{self, Outcome};
use crate::json::{self, Value};
use crate::policy::{self, Capability, Form, HttpStep, ParamKind, PathPart, Policy, QueryValue, Step, Target};
use crate::steps;
use crate::text;
use crate::util;

/// The version of the contract this executor speaks (EB-6).
pub const CONTRACT_VERSION: &str = "0.1";
/// The executor never accepts less than this request size (EB-20).
pub const MIN_REQUEST_BYTES: usize = 65_536;
const MAX_PARAM_BYTES: usize = 256;
const MAX_CREDENTIAL_BYTES: usize = 4096;

/// What the command line fixes (EB-62).
pub struct Options {
    pub policy: String,
    pub log: Option<String>,
    pub max_request: usize,
}

struct Reply {
    ty: &'static str,
    re: Option<String>,
    body: Value,
    hello: bool,
}

fn message(code: &str) -> &'static str {
    match code {
        "protocol.malformed" => "malformed request",
        "protocol.too_large" => "request too large",
        "protocol.unsupported_version" => "unsupported version",
        "protocol.unsupported_capability" => "unsupported capability",
        "policy.action_not_permitted" => "collection not permitted",
        "policy.param_invalid" => "parameter refused",
        "executor.policy_unavailable" => "policy unavailable",
        "executor.policy_invalid" => "policy invalid",
        "http.pin_mismatch" => "certificate does not match the pin",
        "http.tls_failed" => "certificate check failed",
        "http.connect_failed" => "connection failed",
        _ => "bad response",
    }
}

fn failure(ty: &'static str, code: &'static str, re: Option<&str>, e: &mut Entry) -> Reply {
    e.outcome = if ty == "refused" { "refused" } else { "error" };
    e.code = Some(code);
    Reply {
        ty,
        re: re.map(str::to_string),
        body: Value::object(vec![
            ("code", Value::string(code)),
            ("message", Value::string(message(code))),
        ]),
        hello: false,
    }
}

fn refused(code: &'static str, re: Option<&str>, e: &mut Entry) -> Reply {
    failure("refused", code, re, e)
}

fn errored(code: &'static str, re: Option<&str>, e: &mut Entry) -> Reply {
    failure("error", code, re, e)
}

fn id_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._:/-".contains(&c))
}

fn name_ok(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._:/-".contains(&c))
}

pub struct Session {
    loaded: policy::Loaded,
    log: Option<Log>,
    seq: u64,
}

impl Session {
    pub fn new(opts: &Options) -> Session {
        let loaded = policy::load(&opts.policy);
        if loaded.policy.is_none() {
            eprintln!(
                "portulan-executor-http: policy {}: {}",
                loaded.state.as_str(),
                loaded.reason
            );
        }
        let cfg = loaded.policy.as_ref().and_then(|p| p.log.as_ref());
        let log = Log::new(opts.log.as_deref(), cfg);
        Session {
            loaded,
            log,
            seq: 0,
        }
    }

    fn hello_body(&self) -> Value {
        let strs = |v: &[&str]| Value::Arr(v.iter().map(|s| Value::string(*s)).collect());
        let posture = self
            .loaded
            .policy
            .as_ref()
            .and_then(|p| p.posture.clone())
            .map_or(Value::Null, Value::Str);
        let digest = self.loaded.digest.clone().map_or(Value::Null, Value::Str);
        Value::object(vec![
            (
                "executor",
                Value::object(vec![
                    ("name", Value::string("portulan-executor-http")),
                    ("version", Value::string(env!("CARGO_PKG_VERSION"))),
                    ("implementation", Value::string("rust")),
                ]),
            ),
            ("contract_versions", strs(&[CONTRACT_VERSION])),
            ("capabilities", strs(&["base", "http", "streams"])),
            ("posture", posture),
            (
                "policy",
                Value::object(vec![
                    ("state", Value::string(self.loaded.state.as_str())),
                    ("digest", digest),
                ]),
            ),
            (
                "platform",
                Value::object(vec![
                    ("os", Value::string(std::env::consts::OS)),
                    ("arch", Value::string(std::env::consts::ARCH)),
                ]),
            ),
        ])
    }

    fn render(&mut self, ty: &str, re: Option<&str>, body: Value) -> String {
        self.seq += 1;
        Value::object(vec![
            ("v", Value::string(CONTRACT_VERSION)),
            ("id", Value::string(format!("e-{:04}", self.seq))),
            ("type", Value::string(ty)),
            ("re", re.map_or(Value::Null, Value::string)),
            ("body", body),
        ])
        .encode()
    }

    /// The `hello` that opens a session (EB-2).
    pub fn opening_hello(&mut self) -> String {
        let body = self.hello_body();
        self.render("hello", None, body)
    }

    /// Answers one input line. `oversized` is set when the line passed the request limit.
    pub fn handle_line(&mut self, line: &[u8], oversized: bool) -> String {
        let t0 = Instant::now();
        let at = util::rfc3339_now();
        let mut entry = Entry::default();
        let reply = self.dispatch(line, oversized, &mut entry);
        entry.duration_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
        if !reply.hello
            && let Some(log) = &self.log
        {
            log.write(&at, &entry);
        }
        self.render(reply.ty, reply.re.as_deref(), reply.body)
    }

    fn dispatch(&mut self, line: &[u8], oversized: bool, e: &mut Entry) -> Reply {
        if oversized {
            return refused("protocol.too_large", None, e);
        }
        let Ok(v) = json::parse(line) else {
            return refused("protocol.malformed", None, e);
        };
        let id = match v.get("id").and_then(Value::as_str) {
            Some(s) if id_ok(s) => s.to_string(),
            _ => return refused("protocol.malformed", None, e),
        };
        e.id = Some(id.clone());
        let re = Some(id.as_str());
        match v.get("v") {
            Some(Value::Str(s)) if s == CONTRACT_VERSION => {}
            Some(Value::Str(_)) => return refused("protocol.unsupported_version", re, e),
            _ => return refused("protocol.malformed", re, e),
        }
        match v.get("type").and_then(Value::as_str) {
            Some("hello") => {
                e.outcome = "ok";
                return Reply {
                    ty: "hello",
                    re: Some(id),
                    body: self.hello_body(),
                    hello: true,
                };
            }
            Some("collect") => {}
            Some("act" | "script" | "http" | "stream") => {
                return refused("protocol.unsupported_capability", re, e);
            }
            _ => return refused("protocol.malformed", re, e),
        }
        let Some(body) = v.get("body").filter(|b| b.as_object().is_some()) else {
            return refused("protocol.malformed", re, e);
        };
        let Some(policy) = &self.loaded.policy else {
            return errored("executor.policy_unavailable", re, e);
        };
        collect(policy, body, &id, e)
    }
}

/// A line read from the input.
pub enum Line {
    Eof,
    Complete,
    TooLong,
}

/// Reads one line of at most `limit` bytes (LF excluded). A longer line is read to its
/// end and dropped, so the memory stays bounded.
pub fn read_line<R: BufRead>(r: &mut R, limit: usize, buf: &mut Vec<u8>) -> io::Result<Line> {
    buf.clear();
    let mut too_long = false;
    let mut any = false;
    loop {
        let chunk = r.fill_buf()?;
        if chunk.is_empty() {
            return Ok(match (any, too_long) {
                (false, _) => Line::Eof,
                (true, true) => Line::TooLong,
                (true, false) => Line::Complete,
            });
        }
        any = true;
        let (take, found) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (i, true),
            None => (chunk.len(), false),
        };
        if !too_long {
            if buf.len() + take > limit {
                too_long = true;
                buf.clear();
            } else {
                buf.extend_from_slice(&chunk[..take]);
            }
        }
        r.consume(take + usize::from(found));
        if found {
            return Ok(if too_long { Line::TooLong } else { Line::Complete });
        }
    }
}

/// Runs a session on `input` and `output` until the end of the input.
pub fn serve<R: BufRead, W: Write>(opts: &Options, mut input: R, mut output: W) -> io::Result<()> {
    let mut session = Session::new(opts);
    let limit = opts.max_request.max(MIN_REQUEST_BYTES);
    let emit = |out: &mut W, line: String| -> io::Result<()> {
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
        out.flush()
    };
    emit(&mut output, session.opening_hello())?;
    let mut buf = Vec::new();
    loop {
        let answer = match read_line(&mut input, limit, &mut buf)? {
            Line::Eof => return Ok(()),
            Line::Complete => session.handle_line(&buf, false),
            Line::TooLong => session.handle_line(&[], true),
        };
        emit(&mut output, answer)?;
    }
}

// ---------------------------------------------------------------- collections

/// Checks the parameters against the declaration. Returns the values by index.
fn check_params(cap: &Capability, given: Option<&Value>) -> Result<Vec<String>, ()> {
    let members: &[(String, Value)] = match given {
        None => &[],
        Some(v) => v.as_object().ok_or(())?,
    };
    for (k, _) in members {
        if !cap.params.iter().any(|d| &d.name == k) {
            return Err(());
        }
    }
    let mut values = Vec::with_capacity(cap.params.len());
    for def in &cap.params {
        let v = members
            .iter()
            .find(|(k, _)| k == &def.name)
            .and_then(|(_, v)| v.as_str())
            .ok_or(())?;
        let ok = match &def.kind {
            ParamKind::Integer => (1..=9).contains(&v.len()) && v.bytes().all(|c| c.is_ascii_digit()),
            ParamKind::Text(Some(p)) => {
                v.len() <= MAX_PARAM_BYTES
                    && !v.starts_with('-')
                    && !v.chars().any(char::is_control)
                    && p.is_match(v)
            }
            ParamKind::Text(None) => false,
        };
        if !ok {
            return Err(());
        }
        values.push(v.to_string());
    }
    Ok(values)
}

/// The header to send, from the request's credential and the target's description
/// (ADR 0023, ADR 0034).
fn credential_header(target: &Target, given: Option<&Value>) -> Result<Option<(String, String)>, ()> {
    let given = given.filter(|v| **v != Value::Null);
    let (Some(h), Some(c)) = (&target.credential, given) else {
        // A credential for a target that takes none, or none for a target that
        // needs one, is refused.
        return if target.credential.is_none() && given.is_none() {
            Ok(None)
        } else {
            Err(())
        };
    };
    let members = c.as_object().ok_or(())?;
    let field = |name: &str| -> Result<&str, ()> {
        let s = c.get(name).and_then(Value::as_str).ok_or(())?;
        if s.len() > MAX_CREDENTIAL_BYTES || s.chars().any(char::is_control) {
            return Err(());
        }
        Ok(s)
    };
    let value = match h.form {
        Form::Value => {
            if members.len() != 1 {
                return Err(());
            }
            let v = field("value")?;
            if v.is_empty() {
                return Err(());
            }
            v.to_string()
        }
        Form::Basic => {
            if members.len() != 2 {
                return Err(());
            }
            let user = field("user_id")?;
            let pass = field("password")?;
            if user.is_empty() || user.contains(':') {
                return Err(());
            }
            util::base64(format!("{user}:{pass}").as_bytes())
        }
    };
    Ok(Some((h.name.clone(), format!("{}{}", h.prefix, value))))
}

/// A value for a path slot: one segment, nothing that could change the route.
fn slot_value_ok(v: &str) -> bool {
    v != "." && v != ".." && !v.contains(['/', '\\', '?', '#', '%'])
}

fn request_target(target: &Target, step: &HttpStep, values: &[String]) -> Option<String> {
    let mut t = target.base_path.clone();
    for part in &step.path {
        match part {
            PathPart::Lit(l) => t.push_str(l),
            PathPart::Slot(i) => {
                let v = values.get(*i)?;
                if !slot_value_ok(v) {
                    return None;
                }
                t.push_str(&policy::percent_encode(v));
            }
        }
    }
    for (n, q) in step.query.iter().enumerate() {
        t.push(if n == 0 { '?' } else { '&' });
        t.push_str(&policy::percent_encode(&q.name));
        t.push('=');
        match &q.value {
            QueryValue::Const(c) => t.push_str(&policy::percent_encode(c)),
            QueryValue::Param(i) => t.push_str(&policy::percent_encode(values.get(*i)?)),
        }
    }
    Some(t)
}

fn items_value(values: Vec<String>, path: Option<&str>) -> Value {
    Value::Arr(
        values
            .into_iter()
            .map(|v| {
                let mut m = vec![("value", Value::Str(v))];
                if let Some(p) = path {
                    m.push(("path", Value::string(p)));
                }
                Value::object(m)
            })
            .collect(),
    )
}

struct Collected {
    items: Value,
    exit_code: Option<i64>,
    truncated: bool,
    timed_out: bool,
    extra: Vec<(&'static str, Value)>,
}

fn collected_body(c: Collected, started_at: &str, t0: Instant) -> Value {
    let ms = i64::try_from(t0.elapsed().as_millis()).unwrap_or(i64::MAX);
    let mut m = vec![
        ("items", c.items),
        ("exit_code", c.exit_code.map_or(Value::Null, Value::int)),
        ("truncated", Value::Bool(c.truncated)),
        ("timed_out", Value::Bool(c.timed_out)),
        ("started_at", Value::string(started_at)),
        ("duration_ms", Value::int(ms)),
    ];
    m.extend(c.extra);
    Value::object(m)
}

fn collect(policy: &Policy, body: &Value, id: &str, e: &mut Entry) -> Reply {
    let re = Some(id);
    let Some(name) = body
        .get("collection")
        .and_then(Value::as_str)
        .filter(|n| name_ok(n, 128))
    else {
        return refused("protocol.malformed", re, e);
    };
    e.capability = Some(name.to_string());
    let Some(cap) = policy.capabilities.iter().find(|c| c.name == name) else {
        return refused("policy.action_not_permitted", re, e);
    };

    let target = if let Step::Http(_) = cap.step {
        let Some(tn) = body
            .get("target")
            .and_then(Value::as_str)
            .filter(|t| {
                (1..=64).contains(&t.len())
                    && t.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            })
        else {
            return refused("protocol.malformed", re, e);
        };
        e.target = Some(tn.to_string());
        let found = cap
            .targets
            .iter()
            .map(|&i| &policy.targets[i])
            .find(|t| t.name == tn);
        match found {
            Some(t) => Some(t),
            None => return refused("policy.action_not_permitted", re, e),
        }
    } else {
        None
    };

    // Every answer for an in_clear target says so (EH-7).
    let clear = target.is_some_and(|t| t.trust == policy::Trust::Clear);
    let Ok(values) = check_params(cap, body.get("params")) else {
        return mark_clear(refused("policy.param_invalid", re, e), clear);
    };
    e.params = cap
        .params
        .iter()
        .zip(&values)
        .map(|(d, v)| (d.name.clone(), v.clone()))
        .collect();

    let started_at = util::rfc3339_now();
    let t0 = Instant::now();
    let reply = match (&cap.step, target) {
        (Step::Http(step), Some(target)) => {
            collect_http(policy, cap, step, target, &values, body, (id, &started_at, t0), e)
        }
        (Step::Run(args), _) => {
            let argv: Vec<String> = args
                .iter()
                .map(|a| match a {
                    policy::Arg::Lit(s) => s.clone(),
                    policy::Arg::Param(i) => values.get(*i).cloned().unwrap_or_default(),
                })
                .collect();
            let out = steps::run(
                &argv,
                policy.max_output_bytes,
                Duration::from_secs(policy.timeout_s),
            );
            let items = if out.timed_out {
                Vec::new()
            } else {
                cap.extractor.apply(&text::sanitize(&out.bytes))
            };
            e.outcome = "ok";
            Reply {
                ty: "collected",
                re: Some(id.to_string()),
                body: collected_body(
                    Collected {
                        items: items_value(items, None),
                        exit_code: out.exit_code,
                        truncated: out.truncated,
                        timed_out: out.timed_out,
                        extra: Vec::new(),
                    },
                    &started_at,
                    t0,
                ),
                hello: false,
            }
        }
        (Step::ReadFile(path), _) => {
            let out = steps::read_file(path, policy.max_output_bytes);
            let (items, truncated) = match &out {
                Some(o) => (cap.extractor.apply(&text::sanitize(&o.bytes)), o.truncated),
                None => (Vec::new(), false),
            };
            e.outcome = "ok";
            Reply {
                ty: "collected",
                re: Some(id.to_string()),
                body: collected_body(
                    Collected {
                        items: items_value(items, Some(path)),
                        exit_code: None,
                        truncated,
                        timed_out: false,
                        extra: Vec::new(),
                    },
                    &started_at,
                    t0,
                ),
                hello: false,
            }
        }
        // An http_request capability always has its target (checked above).
        (Step::Http(_), None) => refused("policy.action_not_permitted", re, e),
    };
    mark_clear(reply, clear)
}

/// Adds `"in_clear": true` to the body of an answer for an in_clear target.
fn mark_clear(mut reply: Reply, clear: bool) -> Reply {
    if clear && let Value::Obj(m) = &mut reply.body {
        m.push(("in_clear".to_string(), Value::Bool(true)));
    }
    reply
}

#[allow(clippy::too_many_arguments)]
fn collect_http(
    policy: &Policy,
    cap: &Capability,
    step: &HttpStep,
    target: &Target,
    values: &[String],
    body: &Value,
    (id, started_at, t0): (&str, &str, Instant),
    e: &mut Entry,
) -> Reply {
    let re = Some(id);
    let Ok(header) = credential_header(target, body.get("credential")) else {
        return refused("policy.param_invalid", re, e);
    };
    let Some(rt) = request_target(target, step, values) else {
        return refused("policy.param_invalid", re, e);
    };
    let req = client::Request {
        target,
        method: step.method,
        request_target: &rt,
        header: header.as_ref().map(|(n, v)| (n.as_str(), v.as_str())),
        max_bytes: step.max_response_bytes,
        connect_timeout: Duration::from_secs(step.connect_timeout_s),
        timeout: Duration::from_secs(step.timeout_s),
        stream: step.stream,
        roots: policy.roots.as_ref(),
    };
    let outcome = match client::perform(&req) {
        Ok((o, sent)) => {
            if sent {
                e.method = Some(step.method);
            }
            o
        }
        Err((f, sent)) => {
            if sent {
                e.method = Some(step.method);
            }
            return errored(f.code(), re, e);
        }
    };
    e.outcome = "ok";
    let mut c = Collected {
        items: Value::Arr(Vec::new()),
        exit_code: None,
        truncated: false,
        timed_out: false,
        extra: Vec::new(),
    };
    let status_value = |s: Option<u16>| s.map_or(Value::Null, |n| Value::int(i64::from(n)));
    let status = match outcome {
        Outcome::Complete { status, body } => {
            let items = cap.extractor.apply(&text::sanitize(&body));
            c.items = items_value(items, None);
            Some(status)
        }
        Outcome::Truncated { status } => {
            c.truncated = true;
            Some(status)
        }
        Outcome::TimedOut { status } => {
            c.timed_out = true;
            status
        }
        Outcome::Sample {
            status,
            items,
            discarded,
            ended_by,
        } => {
            let kept = items.len();
            let values: Vec<String> = items.iter().map(|b| text::sanitize(b)).collect();
            c.items = items_value(values, None);
            c.extra.push((
                "sample",
                Value::object(vec![
                    ("events", Value::int(i64::try_from(kept).unwrap_or(0))),
                    ("discarded", Value::int(i64::try_from(discarded).unwrap_or(0))),
                    ("ended_by", Value::string(ended_by)),
                ]),
            ));
            Some(status)
        }
    };
    e.http_status = status;
    c.extra.insert(0, ("http_status", status_value(status)));
    Reply {
        ty: "collected",
        re: Some(id.to_string()),
        body: collected_body(c, started_at, t0),
        hello: false,
    }
}
