//! The base steps `read_file` and `run` (ADR 0011, ADR 0025). `run` executes an
//! argument list directly: no shell, no expansion, the standard input is empty and the
//! standard error is discarded (EB-35, EB-36).

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What a reading step produced.
pub struct Output {
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub timed_out: bool,
    /// The exit status of a `run` step; `None` for a file or after a timeout.
    pub exit_code: Option<i64>,
}

/// Reads at most `cap` bytes of a file; more than that is `truncated`.
pub fn read_file(path: &str, cap: usize) -> Option<Output> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(cap as u64 + 1).read_to_end(&mut bytes).ok()?;
    let truncated = bytes.len() > cap;
    bytes.truncate(cap);
    Some(Output {
        bytes,
        truncated,
        timed_out: false,
        exit_code: None,
    })
}

/// Runs `argv` with a deadline and an output cap.
pub fn run(argv: &[String], cap: usize, timeout: Duration) -> Output {
    let not_found = Output {
        bytes: Vec::new(),
        truncated: false,
        timed_out: false,
        exit_code: Some(127),
    };
    let Some((cmd, args)) = argv.split_first() else {
        return not_found;
    };
    let spawned = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = spawned else {
        return not_found;
    };
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return not_found;
    };
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + timeout;
    let mut bytes: Vec<u8> = Vec::new();
    let mut truncated = false;
    let mut timed_out = false;
    loop {
        let now = Instant::now();
        if now >= deadline {
            timed_out = true;
            break;
        }
        match rx.recv_timeout(deadline - now) {
            Ok(chunk) => {
                if bytes.len() + chunk.len() > cap {
                    bytes.extend_from_slice(&chunk[..cap - bytes.len()]);
                    truncated = true;
                    break;
                }
                bytes.extend_from_slice(&chunk);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                timed_out = true;
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if timed_out || truncated {
        let _ = child.kill();
    }
    let status = child.wait().ok();
    let exit_code = if timed_out {
        None
    } else {
        status.and_then(|s| s.code().map(i64::from).or_else(|| signal_code(&s)))
    };
    Output {
        bytes,
        truncated,
        timed_out,
        exit_code,
    }
}

#[cfg(unix)]
fn signal_code(s: &std::process::ExitStatus) -> Option<i64> {
    use std::os::unix::process::ExitStatusExt;
    s.signal().map(|n| 128 + i64::from(n))
}

#[cfg(not(unix))]
fn signal_code(_s: &std::process::ExitStatus) -> Option<i64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_has_no_shell() {
        let argv = vec!["echo".to_string(), "a;$(b)`c`".to_string()];
        let out = run(&argv, 1024, Duration::from_secs(5));
        assert_eq!(out.bytes, b"a;$(b)`c`\n");
        assert_eq!(out.exit_code, Some(0));
        let missing = run(&["no-such-command-xyz".to_string()], 16, Duration::from_secs(5));
        assert_eq!(missing.exit_code, Some(127));
    }

    #[test]
    fn run_is_bounded() {
        let argv = vec!["yes".to_string()];
        let out = run(&argv, 100, Duration::from_secs(5));
        assert!(out.truncated);
        assert_eq!(out.bytes.len(), 100);
        let slow = run(&["sleep".to_string(), "5".to_string()], 100, Duration::from_millis(300));
        assert!(slow.timed_out);
        assert_eq!(slow.exit_code, None);
    }
}
