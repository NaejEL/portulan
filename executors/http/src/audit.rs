//! The audit log: one JSON line per request, rotated (ADR 0008, EB-64 to EB-67). A
//! failure to write never changes an answer. The credential never reaches it.

use std::fs::{self, OpenOptions};
use std::io::Write;

use crate::json::Value;
use crate::policy::LogCfg;

/// What one request leaves in the log.
#[derive(Default)]
pub struct Entry {
    pub id: Option<String>,
    pub capability: Option<String>,
    pub target: Option<String>,
    pub outcome: &'static str,
    pub code: Option<&'static str>,
    pub duration_ms: u64,
    pub method: Option<&'static str>,
    pub http_status: Option<u16>,
    /// The parameters, only after they passed validation.
    pub params: Vec<(String, String)>,
}

pub struct Log {
    path: String,
    max_bytes: u64,
    keep: u32,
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
        })
    }

    pub fn write(&self, at: &str, e: &Entry) {
        let opt = |s: &Option<String>| s.clone().map_or(Value::Null, Value::Str);
        let mut m: Vec<(&str, Value)> = vec![
            ("at", Value::string(at)),
            ("id", opt(&e.id)),
            ("capability", opt(&e.capability)),
            ("target", opt(&e.target)),
            ("outcome", Value::string(e.outcome)),
            (
                "duration_ms",
                Value::int(i64::try_from(e.duration_ms).unwrap_or(i64::MAX)),
            ),
        ];
        if let Some(c) = e.code {
            m.push(("code", Value::string(c)));
        }
        if let Some(x) = e.method {
            m.push(("method", Value::string(x)));
        }
        if let Some(s) = e.http_status {
            m.push(("http_status", Value::int(i64::from(s))));
        }
        if !e.params.is_empty() {
            m.push((
                "params",
                Value::Obj(
                    e.params
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::string(v.as_str())))
                        .collect(),
                ),
            ));
        }
        let line = format!("{}\n", Value::object(m).encode());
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
