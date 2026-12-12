//! Launchers and sessions: how the core reaches an executor (ADR 0011, ADR 0036). A
//! launcher opens a byte-stream session to one executor. The only kind built here is a
//! local child process that speaks on its standard input and output.

use super::source::LauncherSpec;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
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

impl Launcher for CommandLauncher {
    fn open(&self) -> Result<Box<dyn Session>, LaunchError> {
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
        Ok(Box::new(ChildSession { child: Some(child), stdin: Some(stdin), lines: rx }))
    }
}

struct ChildSession {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Session for ChildSession {
    fn send_line(&mut self, line: &str) -> Result<(), SendError> {
        let stdin = self.stdin.as_mut().ok_or(SendError)?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush())
            .map_err(|_| SendError)
    }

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

    fn close(&mut self) {
        self.stdin = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildSession {
    fn drop(&mut self) {
        self.close();
    }
}
