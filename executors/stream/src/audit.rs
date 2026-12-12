//! The audit log: one JSON line per `collect` and one line when a listener opens, fails
//! or closes, rotated (ADR 0008, EB-64 to EB-67). A failure to write never changes an
//! answer. No message content ever reaches it.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

use crate::json::Value;
use crate::policy::LogCfg;
use crate::util;

/// What one `collect` leaves in the log.
#[derive(Default)]
pub struct Entry {
    pub id: Option<String>,
    pub capability: Option<String>,
    pub target: Option<String>,
    pub outcome: &'static str,
    pub code: Option<&'static str>,
    pub items: usize,
}

pub struct Log {
    path: String,
    max_bytes: u64,
    keep: u32,
    lock: Mutex<()>,
}

impl Log {
    /// The log named on the command line, or else by the policy.
    pub fn new(cli_path: Option<&str>, cfg: Option<&LogCfg>) -> Option<Log> {
        let path = cli_path
            .map(str::to_string)
            .or_else(|| cfg.and_then(|c| c.path.clone()))?;
        Some(Log {
            path,
            max_bytes: cfg.map_or(65_536, |c| c.max_bytes),
            keep: cfg.map_or(2, |c| c.keep),
            lock: Mutex::new(()),
        })
    }

    /// One line for a `collect`.
    pub fn collect(&self, at: &str, e: &Entry) {
        let opt = |s: &Option<String>| s.clone().map_or(Value::Null, Value::Str);
        let mut m: Vec<(&str, Value)> = vec![
            ("at", Value::string(at)),
            ("id", opt(&e.id)),
            ("capability", opt(&e.capability)),
            ("target", opt(&e.target)),
            ("outcome", Value::string(e.outcome)),
            ("items", Value::int(i64::try_from(e.items).unwrap_or(i64::MAX))),
        ];
        if let Some(c) = e.code {
            m.push(("code", Value::string(c)));
        }
        self.write_line(&Value::object(m));
    }

    /// One line when a listener opens, fails or closes.
    pub fn listener(&self, event: &str, listener: &str) {
        self.write_line(&Value::object(vec![
            ("at", Value::string(util::rfc3339_now_ms())),
            ("event", Value::string(event)),
            ("listener", Value::string(listener)),
        ]));
    }

    fn write_line(&self, v: &Value) {
        let line = format!("{}\n", v.encode());
        let _guard = self.lock.lock();
        // Errors are ignored on purpose (EB-67).
        let _ = self.append(line.as_bytes());
    }

    fn append(&self, line: &[u8]) -> std::io::Result<()> {
        let size = fs::metadata(&self.path).map_or(0, |m| m.len());
        if size > 0 && size + line.len() as u64 > self.max_bytes {
            self.rotate();
        }
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        f.write_all(line)
    }

    /// `path` becomes `path.1`, the older files shift up to `path.<keep>`, the oldest is
    /// removed. With `keep` 0 the file is removed.
    fn rotate(&self) {
        if self.keep == 0 {
            let _ = fs::remove_file(&self.path);
            return;
        }
        let _ = fs::remove_file(format!("{}.{}", self.path, self.keep));
        for i in (1..self.keep).rev() {
            let _ = fs::rename(
                format!("{}.{}", self.path, i),
                format!("{}.{}", self.path, i + 1),
            );
        }
        let _ = fs::rename(&self.path, format!("{}.1", self.path));
    }
}
