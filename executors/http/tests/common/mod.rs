//! Shared helpers of the integration tests: an in-process mock server (HTTPS or plain)
//! on 127.0.0.1, a driver for the executor process and policy builders.
//!
//! The mock records every accepted connection and every request it received (method,
//! target, headers, and how many body bytes followed the head).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use portulan_executor_http::json::{self, Value};
use portulan_executor_http::{tls, util};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

pub const CERTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/certs");

pub fn cert_path(name: &str) -> String {
    format!("{CERTS}/{name}")
}

/// The `sha256:` pin of the certificate in `tests/certs/<file>`.
pub fn pin_of(file: &str) -> String {
    let der = CertificateDer::from_pem_file(cert_path(file)).expect("certificate");
    util::sha256_tag(der.as_ref())
}

// ---------------------------------------------------------------- scratch space

/// A scratch directory, removed at the end of the test.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(tag: &str) -> Tmp {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("portulan-http-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create scratch directory");
        Tmp(dir)
    }

    pub fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    pub fn write(&self, name: &str, content: &str) -> String {
        std::fs::write(self.0.join(name), content).expect("write scratch file");
        self.path(name)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every byte of every file under `dir`.
pub fn all_files_text(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(b) = std::fs::read(&p) {
                out.push((p, b));
            }
        }
    }
    out
}

// ---------------------------------------------------------------- mock server

/// A request as the mock received it.
#[derive(Clone, Debug)]
pub struct Req {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    /// Bytes received after the head.
    pub body_len: usize,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub type Handler = Arc<dyn Fn(&Req, &mut dyn Write, &AtomicBool) + Send + Sync>;

pub fn handler(f: impl Fn(&Req, &mut dyn Write, &AtomicBool) + Send + Sync + 'static) -> Handler {
    Arc::new(f)
}

/// A handler that answers `200` with a short body.
pub fn ok_handler() -> Handler {
    handler(|_, w, _| respond(w, 200, &[], b"ok"))
}

/// Writes a complete answer with a `Content-Length`.
pub fn respond(w: &mut dyn Write, status: u16, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {status} Status\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
    let _ = w.write_all(head.as_bytes());
    let _ = w.write_all(body);
    let _ = w.flush();
}

/// Sleeps up to `d`; true when the mock was stopped meanwhile.
pub fn wait(stop: &AtomicBool, d: Duration) -> bool {
    let end = std::time::Instant::now() + d;
    while std::time::Instant::now() < end {
        if stop.load(Ordering::SeqCst) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    stop.load(Ordering::SeqCst)
}

pub struct Mock {
    pub port: u16,
    conns: Arc<AtomicUsize>,
    http_bytes: Arc<AtomicUsize>,
    reqs: Arc<Mutex<Vec<Req>>>,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

/// A server that presents a certificate with a private key that is not its own, so that
/// its handshake signature cannot verify.
#[derive(Debug)]
struct ForeignKey(Arc<rustls::sign::CertifiedKey>);

impl rustls::server::ResolvesServerCert for ForeignKey {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }
}

fn server_config(cert: &str, key_file: &str, foreign_key: bool) -> Arc<ServerConfig> {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert_path(cert))
        .expect("certificate file")
        .map(|c| c.expect("certificate"))
        .collect();
    let key = PrivateKeyDer::from_pem_file(cert_path(key_file)).expect("private key");
    let builder = ServerConfig::builder_with_provider(tls::provider())
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth();
    let cfg = if foreign_key {
        let signing = rustls::crypto::ring::sign::any_supported_type(&key).expect("signing key");
        let certified = rustls::sign::CertifiedKey::new(certs, signing);
        builder.with_cert_resolver(Arc::new(ForeignKey(Arc::new(certified))))
    } else {
        builder.with_single_cert(certs, key).expect("server certificate")
    };
    Arc::new(cfg)
}

impl Mock {
    /// An HTTPS server presenting `tests/certs/<cert>`.
    pub fn tls(cert: &str, h: Handler) -> Mock {
        let key_file = cert.replace(".pem", ".key");
        Mock::start(Some(server_config(cert, &key_file, false)), h)
    }

    /// An HTTPS server presenting `cert` but signing its handshake with `key_file`.
    pub fn tls_with_foreign_key(cert: &str, key_file: &str, h: Handler) -> Mock {
        Mock::start(Some(server_config(cert, key_file, true)), h)
    }

    /// A plain HTTP server.
    pub fn plain(h: Handler) -> Mock {
        Mock::start(None, h)
    }

    fn start(cfg: Option<Arc<ServerConfig>>, h: Handler) -> Mock {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("address").port();
        let conns = Arc::new(AtomicUsize::new(0));
        let http_bytes = Arc::new(AtomicUsize::new(0));
        let reqs = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (c, b, r, s) = (conns.clone(), http_bytes.clone(), reqs.clone(), stop.clone());
        let join = std::thread::spawn(move || {
            while !s.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((tcp, _)) => {
                        c.fetch_add(1, Ordering::SeqCst);
                        let (cfg, h, b, r, s) = (cfg.clone(), h.clone(), b.clone(), r.clone(), s.clone());
                        std::thread::spawn(move || serve_connection(tcp, cfg, &h, &b, &r, &s));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Mock {
            port,
            conns,
            http_bytes,
            reqs,
            stop,
            join: Some(join),
        }
    }

    /// Accepted TCP connections.
    pub fn connections(&self) -> usize {
        self.conns.load(Ordering::SeqCst)
    }

    /// Bytes received after a successful TLS handshake (zero when nothing was sent).
    pub fn http_bytes(&self) -> usize {
        self.http_bytes.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> Vec<Req> {
        self.reqs.lock().expect("lock").clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn serve_connection(
    tcp: TcpStream,
    cfg: Option<Arc<ServerConfig>>,
    h: &Handler,
    http_bytes: &AtomicUsize,
    reqs: &Mutex<Vec<Req>>,
    stop: &AtomicBool,
) {
    let _ = tcp.set_nonblocking(false);
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(ctl) = tcp.try_clone() else {
        return;
    };
    match cfg {
        Some(cfg) => {
            let Ok(conn) = ServerConnection::new(cfg) else {
                return;
            };
            let mut s = StreamOwned::new(conn, tcp);
            handle(&mut s, &ctl, h, http_bytes, reqs, stop);
            s.conn.send_close_notify();
            let _ = s.flush();
        }
        None => {
            let mut s = tcp;
            handle(&mut s, &ctl, h, http_bytes, reqs, stop);
        }
    }
    let _ = ctl.shutdown(std::net::Shutdown::Write);
}

fn handle<S: Read + Write>(
    s: &mut S,
    ctl: &TcpStream,
    h: &Handler,
    http_bytes: &AtomicUsize,
    reqs: &Mutex<Vec<Req>>,
    stop: &AtomicBool,
) {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        match s.read(&mut tmp) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                http_bytes.fetch_add(n, Ordering::SeqCst);
                buf.extend_from_slice(&tmp[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i;
                }
                if buf.len() > 65_536 {
                    return;
                }
            }
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut body_len = buf.len() - head_end - 4;
    let _ = ctl.set_read_timeout(Some(Duration::from_millis(40)));
    if let Ok(n @ 1..) = s.read(&mut tmp) {
        body_len += n;
    }
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("").to_string();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let req = Req {
        method,
        target,
        headers,
        body_len,
    };
    reqs.lock().expect("lock").push(req.clone());
    h(&req, s, stop);
    let _ = s.flush();
}

// ---------------------------------------------------------------- executor driver

pub struct Exec {
    child: Child,
    stdin: Option<ChildStdin>,
    out: BufReader<ChildStdout>,
    pub hello: Value,
    /// Everything the executor wrote to stdout.
    pub transcript: String,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl Exec {
    pub fn start(policy: &str, extra: &[&str]) -> Exec {
        Exec::start_with(policy, extra, &[], None)
    }

    pub fn start_with(policy: &str, extra: &[&str], env: &[(&str, &str)], cwd: Option<&Path>) -> Exec {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_portulan-executor-http"));
        cmd.arg("--policy").arg(policy).args(extra);
        cmd.env_clear();
        if let Ok(p) = std::env::var("PATH") {
            cmd.env("PATH", p);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        if let Some(d) = cwd {
            cmd.current_dir(d);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn the executor");
        let stdin = child.stdin.take();
        let out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut err = child.stderr.take().expect("stderr");
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let sink = stderr.clone();
        let stderr_thread = std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = err.read_to_end(&mut b);
            sink.lock().expect("lock").extend(b);
        });
        let mut e = Exec {
            child,
            stdin,
            out,
            hello: Value::Null,
            transcript: String::new(),
            stderr,
            stderr_thread: Some(stderr_thread),
        };
        e.hello = e.read_answer();
        e
    }

    fn read_answer(&mut self) -> Value {
        let mut line = String::new();
        let n = self.out.read_line(&mut line).expect("read an answer");
        assert!(n > 0, "the executor closed its output");
        self.transcript.push_str(&line);
        json::parse(line.trim_end().as_bytes()).expect("the answer is strict JSON")
    }

    /// Sends raw bytes as one line and returns the answer.
    pub fn raw(&mut self, line: &[u8]) -> Value {
        let stdin = self.stdin.as_mut().expect("stdin");
        stdin.write_all(line).expect("write");
        stdin.write_all(b"\n").expect("write");
        stdin.flush().expect("flush");
        self.read_answer()
    }

    pub fn send(&mut self, line: &str) -> Value {
        self.raw(line.as_bytes())
    }

    /// A `collect` request; `body` is the inside of the body object.
    pub fn collect(&mut self, id: &str, body: &str) -> Value {
        self.send(&format!(
            r#"{{"v":"0.1","id":"{id}","type":"collect","body":{{{body}}}}}"#
        ))
    }

    /// Closes the input, waits; returns what was written to stdout and to stderr.
    pub fn finish_with_transcript(mut self) -> (String, String) {
        let out = std::mem::take(&mut self.transcript);
        (out, self.finish())
    }

    fn finish(mut self) -> String {
        drop(self.stdin.take());
        let _ = self.child.wait();
        if let Some(t) = self.stderr_thread.take() {
            let _ = t.join();
        }
        let bytes = self.stderr.lock().expect("lock").clone();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl Drop for Exec {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------- answers

pub fn body(v: &Value) -> &Value {
    v.get("body").expect("answer body")
}

pub fn ty(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).expect("answer type")
}

pub fn code(v: &Value) -> &str {
    body(v).get("code").and_then(Value::as_str).unwrap_or("")
}

/// The `value` strings of the items of a `collected` answer.
pub fn values(v: &Value) -> Vec<String> {
    body(v)
        .get("items")
        .and_then(Value::as_array)
        .expect("items")
        .iter()
        .map(|i| i.get("value").and_then(Value::as_str).expect("value").to_string())
        .collect()
}

pub fn flag(v: &Value, key: &str) -> bool {
    body(v).get(key).and_then(Value::as_bool).expect("flag")
}

pub fn status(v: &Value) -> Option<u64> {
    body(v).get("http_status").and_then(Value::as_u64)
}

pub fn assert_collected(v: &Value) {
    assert_eq!(ty(v), "collected", "answer: {}", v.encode());
}

pub fn assert_refused(v: &Value, c: &str) {
    assert_eq!(ty(v), "refused", "answer: {}", v.encode());
    assert_eq!(code(v), c, "answer: {}", v.encode());
}

pub fn assert_error(v: &Value, c: &str) {
    assert_eq!(ty(v), "error", "answer: {}", v.encode());
    assert_eq!(code(v), c, "answer: {}", v.encode());
}

// ---------------------------------------------------------------- policy builders

/// A credential header that takes a plain secret value.
pub const X_KEY: &str = r#","credential_header":{"name":"X-Api-Key","form":"value"}"#;

/// A string parameter that accepts any value of 1 to 255 bytes (the executor itself
/// refuses more than 256 bytes).
pub const NODE: &str = r#"{"name":"node","type":"string","pattern":".{1,255}"}"#;

/// A pinned target on 127.0.0.1; `cred` is `X_KEY`-like text or empty.
pub fn pin_target(name: &str, port: u16, pin: &str, cred: &str) -> String {
    format!(
        r#"{{"name":"{name}","base_url":"https://127.0.0.1:{port}/base","tls":{{"trust":"pin","pin":"{pin}"}}{cred}}}"#
    )
}

/// A target validated against the public roots.
pub fn roots_target(name: &str, port: u16, cred: &str) -> String {
    format!(
        r#"{{"name":"{name}","base_url":"https://127.0.0.1:{port}/base","tls":{{"trust":"public_roots"}}{cred}}}"#
    )
}

/// A capability with one `http_request` step; `step` holds the members of the step.
pub fn http_cap(name: &str, targets: &[&str], params: &str, step: &str) -> String {
    let t: Vec<String> = targets.iter().map(|x| format!("\"{x}\"")).collect();
    format!(
        r#"{{"name":"{name}","kind":"collect","targets":[{}],"params":[{params}],"steps":[{{"http_request":{{{step}}}}}]}}"#,
        t.join(",")
    )
}

/// `top` is extra top-level members, each followed by a comma.
pub fn policy_doc(top: &str, targets: &[String], caps: &[String]) -> String {
    format!(
        r#"{{"policy_version":"0.1",{top}"targets":[{}],"capabilities":[{}]}}"#,
        targets.join(","),
        caps.join(",")
    )
}

/// A request body for `collect`: collection, target, optional extra members.
pub fn req(collection: &str, target: &str, extra: &str) -> String {
    let sep = if extra.is_empty() { "" } else { "," };
    format!(r#""collection":"{collection}","target":"{target}"{sep}{extra}"#)
}
