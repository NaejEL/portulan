//! The session: the base wire profile (ADR 0036, `docs/protocol/executor-base.md`) with
//! the `streams` capability (`docs/protocol/executor-streams.md`).

use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audit::{Entry, Log};
use crate::json::{self, Value};
use crate::policy::{self, Capability, ParamKind, Policy, Step};
use crate::receiver::Receiver;
use crate::steps;
use crate::text;
use crate::util;

/// The version of the contract this executor speaks (EB-6).
pub const CONTRACT_VERSION: &str = "0.1";
/// The executor never accepts less than this request size (EB-20).
pub const MIN_REQUEST_BYTES: usize = 65_536;
const MAX_PARAM_BYTES: usize = 256;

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
        _ => "listener not open",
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

/// An epoch as a request may carry it: empty, or `[0-9]{1,20}-[0-9]{1,10}`.
fn epoch_ok(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let Some((a, b)) = s.split_once('-') else {
        return false;
    };
    let digits = |x: &str, max: usize| (1..=max).contains(&x.len()) && x.bytes().all(|c| c.is_ascii_digit());
    digits(a, 20) && digits(b, 10)
}

pub struct Session {
    loaded: policy::Loaded,
    log: Option<Arc<Log>>,
    receiver: Option<Arc<Receiver>>,
    seq: u64,
}

impl Session {
    /// Reads the policy and, when it is usable, opens its listeners.
    pub fn new(opts: &Options) -> Session {
        let loaded = policy::load(&opts.policy);
        if loaded.policy.is_none() {
            eprintln!(
                "portulan-executor-stream: policy {}: {}",
                loaded.state.as_str(),
                loaded.reason
            );
        }
        let cfg = loaded.policy.as_ref().and_then(|p| p.log.as_ref());
        let log = Log::new(opts.log.as_deref(), cfg).map(Arc::new);
        let receiver = loaded.policy.as_ref().map(|p| {
            let rx = Arc::new(Receiver::new(p, log.clone()));
            rx.open();
            rx
        });
        Session {
            loaded,
            log,
            receiver,
            seq: 0,
        }
    }

    /// The receiver, when the policy is usable.
    pub fn receiver(&self) -> Option<&Arc<Receiver>> {
        self.receiver.as_ref()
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
                    ("name", Value::string("portulan-executor-stream")),
                    ("version", Value::string(env!("CARGO_PKG_VERSION"))),
                    ("implementation", Value::string("rust")),
                ]),
            ),
            ("contract_versions", strs(&[CONTRACT_VERSION])),
            ("capabilities", strs(&["base", "streams"])),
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
        let at = util::rfc3339_now();
        let mut entry = Entry::default();
        let reply = self.dispatch(line, oversized, &mut entry);
        // Every request answered is logged, an explicit `hello` included (EB-64).
        if let Some(log) = &self.log {
            log.collect(&at, &entry);
        }
        self.render(reply.ty, reply.re.as_deref(), reply.body)
    }

    fn dispatch(&self, line: &[u8], oversized: bool, e: &mut Entry) -> Reply {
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
        let (Some(policy), Some(receiver)) = (&self.loaded.policy, &self.receiver) else {
            return errored("executor.policy_unavailable", re, e);
        };
        collect(policy, receiver, body, &id, e)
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

/// Runs a session on `input` and `output` until the end of the input; the listeners are
/// logged as closed then.
pub fn serve<R: BufRead, W: Write>(opts: &Options, mut input: R, mut output: W) -> io::Result<()> {
    let mut session = Session::new(opts);
    let limit = opts.max_request.max(MIN_REQUEST_BYTES);
    let emit = |out: &mut W, line: String| -> io::Result<()> {
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
        out.flush()
    };
    let result = (|| {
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
    })();
    if let Some(rx) = session.receiver() {
        rx.close();
    }
    result
}

// ---------------------------------------------------------------- collections

/// Checks the parameters of a base capability against the declaration.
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

/// The two parameters of a `listen` capability: `epoch` and `after`.
fn listen_params(given: Option<&Value>) -> Result<(String, u64), ()> {
    let members = given.and_then(Value::as_object).ok_or(())?;
    if members.len() != 2 {
        return Err(());
    }
    let epoch = given
        .and_then(|g| g.get("epoch"))
        .and_then(Value::as_str)
        .filter(|s| epoch_ok(s))
        .ok_or(())?;
    // `after` is an integer parameter of the base vocabulary: a JSON string of 1 to 9
    // ASCII digits; a JSON number is refused (EB-30, EB-32).
    let after = match given.and_then(|g| g.get("after")).ok_or(())? {
        Value::Str(s) if (1..=9).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()) => {
            s.parse().map_err(|_| ())?
        }
        _ => return Err(()),
    };
    Ok((epoch.to_string(), after))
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

fn collect(policy: &Policy, rx: &Receiver, body: &Value, id: &str, e: &mut Entry) -> Reply {
    let re = Some(id);
    let Some(name) = body
        .get("collection")
        .and_then(Value::as_str)
        .filter(|n| name_ok(n, 128))
    else {
        return refused("protocol.malformed", re, e);
    };
    e.capability = Some(name.to_string());
    let Some((cap_idx, cap)) = policy
        .capabilities
        .iter()
        .enumerate()
        .find(|(_, c)| c.name == name)
    else {
        return refused("policy.action_not_permitted", re, e);
    };

    let started_at = util::rfc3339_now();
    let t0 = Instant::now();
    let ok = |body: Value| Reply {
        ty: "collected",
        re: Some(id.to_string()),
        body,
    };

    match &cap.step {
        Step::Listen(step) => {
            // The target is one of the capability's sender names; it is a request
            // parameter, so any other value is refused as one.
            let target = body.get("target").and_then(Value::as_str).filter(|t| {
                (1..=64).contains(&t.len())
                    && t.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            });
            let Some(target) = target else {
                return refused("policy.param_invalid", re, e);
            };
            e.target = Some(target.to_string());
            let Some(pos) = step
                .senders
                .iter()
                .position(|s| policy.senders[*s].name == target)
            else {
                return refused("policy.param_invalid", re, e);
            };
            let Ok((epoch, after)) = listen_params(body.get("params")) else {
                return refused("policy.param_invalid", re, e);
            };
            if !rx.listening(cap_idx) {
                return errored("streams.not_listening", re, e);
            }
            let batch = rx.collect(cap_idx, pos, epoch == rx.epoch, after);
            e.outcome = "ok";
            e.items = batch.items.len();
            ok(collected_body(
                Collected {
                    items: items_value(batch.items, None),
                    exit_code: None,
                    truncated: false,
                    timed_out: false,
                    extra: vec![("stream", batch.stream)],
                },
                &started_at,
                t0,
            ))
        }
        Step::Run(args) => {
            let Ok(values) = check_params(cap, body.get("params")) else {
                return refused("policy.param_invalid", re, e);
            };
            let argv: Vec<String> = args
                .iter()
                .map(|a| match a {
                    policy::Arg::Lit(s) => s.clone(),
                    policy::Arg::Param(i) => values.get(*i).cloned().unwrap_or_default(),
                })
                .collect();
            let out = steps::run(
                &argv,
                policy.limits.max_output_bytes,
                Duration::from_secs(policy.limits.timeout_s),
            );
            let items = if out.timed_out {
                Vec::new()
            } else {
                cap.extractor.apply(&text::sanitize(&out.bytes))
            };
            e.outcome = "ok";
            e.items = items.len();
            ok(collected_body(
                Collected {
                    items: items_value(items, None),
                    exit_code: out.exit_code,
                    truncated: out.truncated,
                    timed_out: out.timed_out,
                    extra: Vec::new(),
                },
                &started_at,
                t0,
            ))
        }
        Step::ReadFile(path) => {
            if check_params(cap, body.get("params")).is_err() {
                return refused("policy.param_invalid", re, e);
            }
            let out = steps::read_file(path, policy.limits.max_output_bytes);
            let (items, truncated) = match &out {
                Some(o) => (cap.extractor.apply(&text::sanitize(&o.bytes)), o.truncated),
                None => (Vec::new(), false),
            };
            e.outcome = "ok";
            e.items = items.len();
            ok(collected_body(
                Collected {
                    items: items_value(items, Some(path)),
                    exit_code: None,
                    truncated,
                    timed_out: false,
                    extra: Vec::new(),
                },
                &started_at,
                t0,
            ))
        }
    }
}
