//! Launchers and sessions: how the core reaches an executor (ADR 0011, ADR 0036). A
//! launcher opens a byte-stream session to one executor. The only kind built here is a
//! local child process that speaks on its standard input and output.

use super::source::LauncherSpec;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The longest answer line the core reads, in bytes. A longer line ends the session.
pub const MAX_LINE: u64 = 32 << 20;

/// A session could not be opened. No text of the cause is kept: it could quote equipment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchError;

/// Why no line came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecvError {
    /// The executor closed the session, or it broke.
    Closed,
    /// No line came within the time given.
    TimedOut,
    /// The scheduler is stopping.
    Cancelled,
}

/// The session was closed when a line was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendError;

/// One open session: lines in, lines out.
pub trait Session: Send {
    /// Sends one line (the line feed is added).
    fn send_line(&mut self, line: &str) -> Result<(), SendError>;

    /// Waits for one line for at most `within`, or until `cancel` is set. The time is
    /// that of the session: the clock of a fake session, real time for a child process.
    fn recv_line(&mut self, within: Duration, cancel: &AtomicBool) -> Result<String, RecvError>;

    /// Closes the session and ends the executor's process, if there is one.
    fn close(&mut self);

    /// Ends a session that timed out or broke: it is never used again. A session of a
    /// process that outlives its sessions ends the process too when a request is in
    /// flight, so that the next session starts a fresh one. For every other kind of
    /// session it is `close`.
    fn abandon(&mut self) {
        self.close();
    }

    /// Takes the right to run one request, waiting for at most `within` for the session's
    /// other users. A session that nobody else uses has it already. The right is given
    /// back when the answer has been read, or by `close` and `abandon`.
    fn acquire(&mut self, _within: Duration, _cancel: &AtomicBool) -> Result<(), RecvError> {
        Ok(())
    }
}

/// Opens sessions to one executor.
pub trait Launcher: Send + Sync {
    /// Opens a session.
    fn open(&self) -> Result<Box<dyn Session>, LaunchError>;
}

/// A local executor started as a child process. The command, its arguments, its
/// environment and its working directory come from the source's configuration, never from
/// module content.
#[derive(Clone, Debug)]
pub struct CommandLauncher {
    program: PathBuf,
    args: Vec<String>,
    env: std::collections::BTreeMap<String, String>,
    cwd: Option<PathBuf>,
}

impl CommandLauncher {
    /// A launcher from a stored specification. The environment is empty unless the
    /// specification lists variables.
    pub fn from_spec(spec: &LauncherSpec) -> CommandLauncher {
        CommandLauncher {
            program: PathBuf::from(&spec.program),
            args: spec.args.clone(),
            env: spec.env.clone(),
            cwd: spec.cwd.as_ref().map(PathBuf::from),
        }
    }
}

/// A started child process with the pipes of its session.
struct Process {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Process {
    fn recv_line(&mut self, within: Duration, cancel: &AtomicBool) -> Result<String, RecvError> {
        let end = Instant::now() + within;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(RecvError::Cancelled);
            }
            let now = Instant::now();
            if now >= end {
                return Err(RecvError::TimedOut);
            }
            match self.lines.recv_timeout((end - now).min(Duration::from_millis(50))) {
                Ok(line) => return Ok(line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(RecvError::Closed),
            }
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), SendError> {
        let stdin = self.stdin.as_mut().ok_or(SendError)?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush())
            .map_err(|_| SendError)
    }

    /// Whether the process is still running.
    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn kill(mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl CommandLauncher {
    fn spawn(&self) -> Result<Process, LaunchError> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .env_clear()
            .envs(&self.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        let mut child = command.spawn().map_err(|_| LaunchError)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(LaunchError);
        };
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("portulan-session-reader".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    match (&mut reader).take(MAX_LINE + 1).read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    if line.last() != Some(&b'\n') {
                        // End of input in the middle of a line, or a line over the cap.
                        break;
                    }
                    line.pop();
                    if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| {
                let _ = child.kill();
                let _ = child.wait();
                LaunchError
            })?;
        Ok(Process { child, stdin: Some(stdin), lines: rx })
    }
}

impl Launcher for CommandLauncher {
    fn open(&self) -> Result<Box<dyn Session>, LaunchError> {
        Ok(Box::new(ChildSession { process: Some(self.spawn()?) }))
    }
}

struct ChildSession {
    process: Option<Process>,
}

impl Session for ChildSession {
    fn send_line(&mut self, line: &str) -> Result<(), SendError> {
        self.process.as_mut().ok_or(SendError)?.send_line(line)
    }

    fn recv_line(&mut self, within: Duration, cancel: &AtomicBool) -> Result<String, RecvError> {
        self.process.as_mut().ok_or(RecvError::Closed)?.recv_line(within, cancel)
    }

    fn close(&mut self) {
        if let Some(process) = self.process.take() {
            process.kill();
        }
    }
}

impl Drop for ChildSession {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a [`PersistentLauncher`] keeps between two sessions.
struct Slot {
    /// The process, when it is started and not lent for an exchange. When it is `Some`,
    /// `hello` is `Some` once the process's own `hello` has been read.
    process: Option<Process>,
    /// The `hello` that the process wrote when it started.
    hello: Option<String>,
    /// An exchange holds the process.
    busy: bool,
    /// The process must end as soon as the exchange that holds it is over.
    restart_pending: bool,
}

struct Shared {
    spec: CommandLauncher,
    slot: Mutex<Slot>,
    freed: Condvar,
}

impl Shared {
    /// Lends the process for one exchange (one request and its answer), starting it when
    /// there is none, and waits for another exchange for at most `within`. A started
    /// process's `hello` is read here, before any request.
    fn take(&self, within: Duration, cancel: &AtomicBool) -> Result<Process, RecvError> {
        let end = Instant::now() + within;
        let mut slot = lock(&self.slot);
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(RecvError::Cancelled);
            }
            if !slot.busy {
                break;
            }
            let now = Instant::now();
            if now >= end {
                return Err(RecvError::TimedOut);
            }
            slot = self
                .freed
                .wait_timeout(slot, (end - now).min(Duration::from_millis(50)))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        if slot.process.as_mut().is_some_and(|p| !p.alive()) {
            slot.process = None;
            slot.hello = None;
        }
        if slot.process.is_none() {
            slot.hello = None;
            slot.process = Some(self.spec.spawn().map_err(|_| RecvError::Closed)?);
        }
        slot.busy = true;
        let mut process = slot.process.take().ok_or(RecvError::Closed)?;
        let unread = slot.hello.is_none();
        drop(slot);
        if unread {
            let left = end.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            match process.recv_line(left, cancel) {
                Ok(line) => lock(&self.slot).hello = Some(line),
                Err(e) => {
                    self.give(Some(process), false);
                    return Err(e);
                }
            }
        }
        Ok(process)
    }

    /// Gives the process back after an exchange, or ends it, and lets the next exchange in.
    fn give(&self, process: Option<Process>, keep: bool) {
        let mut slot = lock(&self.slot);
        match process {
            Some(process) if keep && !slot.restart_pending => slot.process = Some(process),
            Some(process) => {
                slot.hello = None;
                process.kill();
            }
            None => slot.hello = None,
        }
        slot.restart_pending = false;
        slot.busy = false;
        self.freed.notify_all();
    }
}

/// A local executor that stays up between sessions (SPEC-stream-ingestion-and-event-storage
/// scope 4): one child process, started when the first session needs it and kept. Its
/// sessions share it one request at a time: a session holds the process only from the
/// request it sends to the answer it reads, never while it waits or while a script runs, so
/// a slow run delays another one only through the scheduler's concurrency cap. A process
/// that does not answer in time, or has exited, ends, and the next request starts a new
/// one; a session that gives up with no request in flight leaves the process alone. The
/// `hello` that the process writes when it starts is kept and given to every session as its
/// first line, so that each run checks it as for any other executor.
#[derive(Clone)]
pub struct PersistentLauncher {
    shared: Arc<Shared>,
}

impl PersistentLauncher {
    /// A launcher from a stored specification. The environment is empty unless it lists
    /// variables.
    pub fn from_spec(spec: &LauncherSpec) -> PersistentLauncher {
        PersistentLauncher {
            shared: Arc::new(Shared {
                spec: CommandLauncher::from_spec(spec),
                slot: Mutex::new(Slot { process: None, hello: None, busy: false, restart_pending: false }),
                freed: Condvar::new(),
            }),
        }
    }

    /// Ends the process; the next request starts a new one, which is how a changed policy
    /// takes effect. It never waits: when an exchange holds the process, the process ends
    /// when that exchange is over.
    pub fn restart(&self) {
        let mut slot = lock(&self.shared.slot);
        if slot.busy {
            slot.restart_pending = true;
            return;
        }
        slot.hello = None;
        if let Some(process) = slot.process.take() {
            process.kill();
        }
    }

    /// Whether a process is started now.
    pub fn running(&self) -> bool {
        let mut slot = lock(&self.shared.slot);
        slot.busy || slot.process.as_mut().is_some_and(Process::alive)
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(process) = lock(&self.slot).process.take() {
            process.kill();
        }
    }
}

impl Launcher for PersistentLauncher {
    fn open(&self) -> Result<Box<dyn Session>, LaunchError> {
        {
            // Start the process now, so that a receiver that cannot start is a launch
            // failure. While an exchange holds it, it is running.
            let mut slot = lock(&self.shared.slot);
            if !slot.busy {
                if slot.process.as_mut().is_some_and(|p| !p.alive()) {
                    slot.process = None;
                    slot.hello = None;
                }
                if slot.process.is_none() {
                    slot.hello = None;
                    slot.process = Some(self.shared.spec.spawn()?);
                }
            }
        }
        Ok(Box::new(SharedSession { shared: self.shared.clone(), process: None, phase: Phase::Idle, hello_given: false }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No exchange.
    Idle,
    /// The session holds the process and has sent nothing.
    Held,
    /// A request is sent and its answer is not read.
    Pending,
}

/// One session of a [`PersistentLauncher`].
struct SharedSession {
    shared: Arc<Shared>,
    process: Option<Process>,
    phase: Phase,
    /// The `hello` was given.
    hello_given: bool,
}

impl SharedSession {
    /// Ends the exchange, if there is one. A request without its answer leaves the process
    /// in an unknown state, so the process ends; a process that was only held is kept.
    fn end_exchange(&mut self) {
        match self.phase {
            Phase::Idle => {}
            Phase::Held => self.shared.give(self.process.take(), true),
            Phase::Pending => self.shared.give(self.process.take(), false),
        }
        self.phase = Phase::Idle;
    }
}

impl Session for SharedSession {
    fn acquire(&mut self, within: Duration, cancel: &AtomicBool) -> Result<(), RecvError> {
        if self.phase == Phase::Idle {
            self.process = Some(self.shared.take(within, cancel)?);
            self.phase = Phase::Held;
        }
        Ok(())
    }

    fn send_line(&mut self, line: &str) -> Result<(), SendError> {
        if self.phase == Phase::Idle {
            // A caller that did not take the right first waits for it here, for a bounded time.
            self.acquire(Duration::from_secs(60), &AtomicBool::new(false)).map_err(|_| SendError)?;
        }
        if self.phase != Phase::Held {
            return Err(SendError);
        }
        if self.process.as_mut().ok_or(SendError)?.send_line(line).is_err() {
            // The process cannot be written to: it ends.
            self.phase = Phase::Pending;
            self.end_exchange();
            return Err(SendError);
        }
        self.phase = Phase::Pending;
        Ok(())
    }

    fn recv_line(&mut self, within: Duration, cancel: &AtomicBool) -> Result<String, RecvError> {
        if !self.hello_given {
            self.hello_given = true;
            if let Some(hello) = lock(&self.shared.slot).hello.clone() {
                return Ok(hello);
            }
            // The process is new: taking it reads its `hello`.
            let process = self.shared.take(within, cancel)?;
            self.shared.give(Some(process), true);
            return lock(&self.shared.slot).hello.clone().ok_or(RecvError::Closed);
        }
        if self.phase != Phase::Pending {
            return Err(RecvError::Closed);
        }
        let read = self.process.as_mut().ok_or(RecvError::Closed)?.recv_line(within, cancel);
        if read.is_ok() {
            // The answer is read: the process is free for the next exchange.
            self.phase = Phase::Held;
        }
        // Otherwise no answer came in time, or the process broke: it is not used again.
        self.end_exchange();
        read
    }

    fn close(&mut self) {
        self.end_exchange();
    }

    fn abandon(&mut self) {
        self.end_exchange();
    }
}

impl Drop for SharedSession {
    fn drop(&mut self) {
        self.end_exchange();
    }
}
