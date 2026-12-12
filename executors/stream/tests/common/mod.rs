//! Shared helpers of the integration tests: a driver for the executor process, policy
//! builders, free ports on loopback addresses and polling.
//!
//! Every socket is on 127.0.0.1, 127.0.0.2 or ::1; senders are told apart by the
//! loopback address they send from.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use portulan_executor_stream::json::{self, Value};

// ---------------------------------------------------------------- scratch space

/// A scratch directory, removed at the end of the test.
pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn new(tag: &str) -> Tmp {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("portulan-stream-{tag}-{}-{nanos}", std::process::id()));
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

// ---------------------------------------------------------------- ports

/// A TCP port that is free now on `ip`.
pub fn free_tcp_port(ip: &str) -> u16 {
    let l = TcpListener::bind((ip, 0)).expect("bind a free port");
    l.local_addr().expect("address").port()
}

/// A UDP port that is free now on `ip`.
pub fn free_udp_port(ip: &str) -> u16 {
    let s = UdpSocket::bind((ip, 0)).expect("bind a free port");
    s.local_addr().expect("address").port()
}

/// Sends one datagram from `from` (a loopback address) to `to:port`.
pub fn send_udp(from: &str, to: &str, port: u16, data: &[u8]) {
    let s = UdpSocket::bind((from, 0)).expect("bind the sender");
    s.send_to(data, (to, port)).expect("send a datagram");
}

/// Connects to `ip:port`, writes `data` and closes.
pub fn tcp_send(ip: &str, port: u16, data: &[u8]) {
    let mut s = TcpStream::connect((ip, port)).expect("connect");
    s.write_all(data).expect("write");
}

// ---------------------------------------------------------------- policy builders

pub fn listener(name: &str, transport: &str, bind: &str, port: u16, framing: &str) -> String {
    format!(
        r#"{{"name":"{name}","transport":"{transport}","bind":"{bind}","port":{port},"framing":"{framing}"}}"#
    )
}

pub fn sender(name: &str, addresses: &[&str]) -> String {
    let a: Vec<String> = addresses.iter().map(|x| format!("\"{x}\"")).collect();
    format!(r#"{{"name":"{name}","addresses":[{}]}}"#, a.join(","))
}

pub fn listen_cap(name: &str, listeners: &[&str], senders: &[&str], as_: &str) -> String {
    let q = |v: &[&str]| v.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(",");
    format!(
        r#"{{"name":"{name}","kind":"collect","steps":[{{"listen":{{"listeners":[{}],"senders":[{}],"as":"{as_}"}}}}]}}"#,
        q(listeners),
        q(senders)
    )
}

/// `limits` is the inside of the limits object, or empty.
pub fn policy_doc(limits: &str, listeners: &[String], senders: &[String], caps: &[String]) -> String {
    let lim = if limits.is_empty() {
        String::new()
    } else {
        format!(r#""limits":{{{limits}}},"#)
    };
    format!(
        r#"{{"policy_version":"0.1",{lim}"listeners":[{}],"senders":[{}],"capabilities":[{}]}}"#,
        listeners.join(","),
        senders.join(","),
        caps.join(",")
    )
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
    pub fn start(policy_file: &str, extra: &[&str]) -> Exec {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_portulan-executor-stream"));
        cmd.arg("--policy").arg(policy_file).args(extra);
        cmd.env_clear();
        if let Ok(p) = std::env::var("PATH") {
            cmd.env("PATH", p);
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

    /// Writes `policy` to a file in `tmp` and starts the executor on it.
    pub fn with_policy(tmp: &Tmp, policy: &str) -> Exec {
        let p = tmp.write("policy.json", policy);
        Exec::start(&p, &[])
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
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

    /// A `collect` on a `listen` capability.
    pub fn listen(&mut self, cap: &str, target: &str, epoch: &str, after: u64) -> Value {
        self.collect(
            "c-1",
            &format!(
                r#""collection":"{cap}","target":"{target}","params":{{"epoch":"{epoch}","after":"{after}"}}"#
            ),
        )
    }

    /// Polls `listen` (epoch `""`, after 0: nothing is freed) until `done` holds.
    pub fn wait_for(&mut self, cap: &str, target: &str, done: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let a = self.listen(cap, target, "", 0);
            if done(&a) {
                return a;
            }
            assert!(Instant::now() < end, "timed out waiting; last answer: {}", a.encode());
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// The text of the next lines read from stderr so far is not needed; this closes the
    /// input, waits, and returns the standard error.
    pub fn finish(mut self) -> String {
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

/// The items of a `collected` answer, each `value` parsed as a JSON object.
pub fn messages(v: &Value) -> Vec<Value> {
    assert_collected(v);
    body(v)
        .get("items")
        .and_then(Value::as_array)
        .expect("items")
        .iter()
        .map(|i| {
            let s = i.get("value").and_then(Value::as_str).expect("value");
            json::parse(s.as_bytes()).expect("an item value is strict JSON")
        })
        .collect()
}

/// The member `key` of every message, as text.
pub fn field(v: &Value, key: &str) -> Vec<String> {
    messages(v)
        .iter()
        .map(|m| m.get(key).and_then(Value::as_str).expect("member").to_string())
        .collect()
}

pub fn stream(v: &Value) -> &Value {
    body(v).get("stream").expect("stream object")
}

pub fn stream_num(v: &Value, key: &str) -> u64 {
    stream(v).get(key).and_then(Value::as_u64).expect("stream number")
}

pub fn counter(v: &Value, key: &str) -> u64 {
    stream(v)
        .get("counters")
        .and_then(|c| c.get(key))
        .and_then(Value::as_u64)
        .expect("counter")
}

pub fn item_count(v: &Value) -> usize {
    body(v).get("items").and_then(Value::as_array).map_or(0, <[Value]>::len)
}

pub fn parse_ip(s: &str) -> IpAddr {
    s.parse().expect("ip")
}
