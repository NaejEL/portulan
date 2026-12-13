//! A fake executor: it speaks the ADR 0036 profile in process, answers from a script that
//! the test arranges, and records every line it receives. Its answers take time on the
//! clock the test gives it, so a virtual clock decides when they arrive.

use portulan_core::clock::Clock;
use portulan_core::collect::{LaunchError, Launcher, LauncherFactory, RecvError, SendError, Session, SourceRecord};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// What the fake does with one request.
pub enum Reply {
    /// Answers with this line, after the fake's delay.
    Line(String),
    /// Never answers: the core's deadline decides.
    Never,
    /// Closes the session without an answer.
    Close,
}

type Responder = Box<dyn FnMut(&Value) -> Reply + Send>;

struct Inner {
    clock: Arc<dyn Clock>,
    hello: Mutex<Option<Value>>,
    responder: Mutex<Responder>,
    delay: Mutex<Duration>,
    fail_open: AtomicBool,
    opens: AtomicUsize,
    now_open: AtomicUsize,
    max_open: AtomicUsize,
    lines: Mutex<Vec<Vec<String>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The body of a `hello` answer.
pub fn hello_body(capabilities: &[&str], policy_state: &str) -> Value {
    json!({
        "executor": { "name": "fake-executor", "version": "1.2.3", "implementation": "in-process" },
        "contract_versions": ["0.1"],
        "capabilities": capabilities,
        "posture": null,
        "policy": { "state": policy_state, "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000" },
        "platform": { "os": "linux", "arch": "x86_64" }
    })
}

/// An answer line to a request.
pub fn frame(request: &Value, kind: &str, body: Value) -> String {
    json!({ "v": "0.1", "id": "e-0002", "type": kind, "re": request["id"], "body": body }).to_string()
}

/// The body of a `collected` answer holding these items.
pub fn collected_body(items: &[&str]) -> Value {
    json!({
        "items": items.iter().map(|v| json!({ "value": v })).collect::<Vec<_>>(),
        "exit_code": null,
        "truncated": false,
        "timed_out": false,
        "started_at": "2026-12-12T08:00:00Z",
        "duration_ms": null
    })
}

/// A `collected` answer with one item.
pub fn collected(request: &Value, text: &str) -> Reply {
    Reply::Line(frame(request, "collected", collected_body(&[text])))
}

/// A `refused` answer.
pub fn refused(request: &Value, code: &str) -> Reply {
    Reply::Line(frame(request, "refused", json!({ "code": code, "message": "refused" })))
}

/// An `error` answer.
pub fn failed(request: &Value, code: &str) -> Reply {
    Reply::Line(frame(request, "error", json!({ "code": code, "message": "error" })))
}

/// The fake executor. Clones share one state, so a test keeps a handle after giving a
/// launcher to the scheduler.
#[derive(Clone)]
pub struct Fake {
    inner: Arc<Inner>,
}

impl Fake {
    /// A fake whose `hello` declares the `base` capability and a good policy, and whose
    /// answers are `{}` until the test arranges others.
    pub fn new(clock: Arc<dyn Clock>) -> Fake {
        Fake {
            inner: Arc::new(Inner {
                clock,
                hello: Mutex::new(Some(hello_body(&["base"], "ok"))),
                responder: Mutex::new(Box::new(|request| collected(request, "{}"))),
                delay: Mutex::new(Duration::ZERO),
                fail_open: AtomicBool::new(false),
                opens: AtomicUsize::new(0),
                now_open: AtomicUsize::new(0),
                max_open: AtomicUsize::new(0),
                lines: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Sets how it answers a request.
    pub fn answer_with(&self, responder: impl FnMut(&Value) -> Reply + Send + 'static) {
        *lock(&self.inner.responder) = Box::new(responder);
    }

    /// Answers every request with this text as the one item of a `collected`.
    pub fn answer_text(&self, text: &str) {
        let text = text.to_owned();
        self.answer_with(move |request| collected(request, &text));
    }

    /// Sets the body of the opening `hello`.
    pub fn set_hello(&self, body: Value) {
        *lock(&self.inner.hello) = Some(body);
    }

    /// Sets the time every answer takes, on the fake's clock.
    pub fn set_delay(&self, delay: Duration) {
        *lock(&self.inner.delay) = delay;
    }

    /// Makes opening a session fail.
    pub fn fail_open(&self, fail: bool) {
        self.inner.fail_open.store(fail, Ordering::SeqCst);
    }

    /// How many sessions were opened.
    pub fn opens(&self) -> usize {
        self.inner.opens.load(Ordering::SeqCst)
    }

    /// The most sessions that were open at once.
    pub fn max_open(&self) -> usize {
        self.inner.max_open.load(Ordering::SeqCst)
    }

    /// How many sessions are open now.
    pub fn open_now(&self) -> usize {
        self.inner.now_open.load(Ordering::SeqCst)
    }

    /// Every line received, by session.
    pub fn sessions(&self) -> Vec<Vec<String>> {
        lock(&self.inner.lines).clone()
    }

    /// Every request received, by session, parsed.
    pub fn requests(&self) -> Vec<Vec<Value>> {
        self.sessions()
            .iter()
            .map(|s| s.iter().map(|l| serde_json::from_str(l).expect("a request line is JSON")).collect())
            .collect()
    }

    /// The body of every `collect` request received, in order.
    pub fn collect_bodies(&self) -> Vec<Value> {
        self.requests().into_iter().flatten().filter(|r| r["type"] == "collect").map(|r| r["body"].clone()).collect()
    }
}

impl Launcher for Fake {
    fn open(&self) -> Result<Box<dyn Session>, LaunchError> {
        if self.inner.fail_open.load(Ordering::SeqCst) {
            return Err(LaunchError);
        }
        self.inner.opens.fetch_add(1, Ordering::SeqCst);
        let now_open = self.inner.now_open.fetch_add(1, Ordering::SeqCst) + 1;
        self.inner.max_open.fetch_max(now_open, Ordering::SeqCst);
        let index = {
            let mut lines = lock(&self.inner.lines);
            lines.push(Vec::new());
            lines.len() - 1
        };
        let mut queue = VecDeque::new();
        if let Some(body) = lock(&self.inner.hello).clone() {
            queue.push_back((
                Duration::ZERO,
                json!({ "v": "0.1", "id": "e-0001", "type": "hello", "re": null, "body": body }).to_string(),
            ));
        }
        Ok(Box::new(FakeSession { inner: self.inner.clone(), index, queue, closing: false, closed: false }))
    }
}

struct FakeSession {
    inner: Arc<Inner>,
    index: usize,
    queue: VecDeque<(Duration, String)>,
    closing: bool,
    closed: bool,
}

impl Session for FakeSession {
    fn send_line(&mut self, line: &str) -> Result<(), SendError> {
        if self.closed {
            return Err(SendError);
        }
        lock(&self.inner.lines)[self.index].push(line.to_owned());
        let request: Value = serde_json::from_str(line).expect("the core sends JSON");
        let delay = *lock(&self.inner.delay);
        let reply = {
            let mut responder = lock(&self.inner.responder);
            (*responder)(&request)
        };
        match reply {
            Reply::Line(answer) => self.queue.push_back((delay, answer)),
            Reply::Never => {}
            Reply::Close => self.closing = true,
        }
        Ok(())
    }

    fn recv_line(&mut self, within: Duration, _cancel: &AtomicBool) -> Result<String, RecvError> {
        if let Some((delay, _)) = self.queue.front() {
            if *delay > within {
                self.inner.clock.sleep(within);
                return Err(RecvError::TimedOut);
            }
            let (delay, line) = self.queue.pop_front().expect("a queued line");
            self.inner.clock.sleep(delay);
            return Ok(line);
        }
        if self.closing {
            return Err(RecvError::Closed);
        }
        self.inner.clock.sleep(within);
        Err(RecvError::TimedOut)
    }

    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.inner.now_open.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Gives each source the launcher registered for its target name.
#[derive(Default)]
pub struct Factory {
    launchers: Mutex<HashMap<String, Arc<dyn Launcher>>>,
    receiver: Mutex<Option<Arc<dyn Launcher>>>,
}

impl Factory {
    pub fn add(&self, target: &str, launcher: Arc<dyn Launcher>) {
        lock(&self.launchers).insert(target.to_owned(), launcher);
    }

    /// Sets the launcher that every collection that listens goes to.
    pub fn set_receiver(&self, launcher: Arc<dyn Launcher>) {
        *lock(&self.receiver) = Some(launcher);
    }
}

impl LauncherFactory for Factory {
    fn launcher(&self, source: &SourceRecord) -> Result<Arc<dyn Launcher>, String> {
        lock(&self.launchers).get(&source.target).cloned().ok_or_else(|| "no launcher".to_owned())
    }

    fn receiver(&self) -> Result<Arc<dyn Launcher>, String> {
        lock(&self.receiver).clone().ok_or_else(|| "no receiver".to_owned())
    }
}
