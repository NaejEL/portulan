//! The configuration of the enrolment code: paths and names on the target and on the core
//! host. They are configuration of the core, not module data (Q8).

use std::path::PathBuf;

/// `limits.max_output_bytes` of a generated shell policy (Q8).
pub const MAX_OUTPUT_BYTES: u64 = 1_048_576;
/// `limits.timeout_s` of a generated shell policy (Q8).
pub const TIMEOUT_S: u64 = 60;

#[derive(Clone, Debug)]
pub struct Config {
    /// The account name a new executor target gets (Q8).
    pub account: String,
    /// The directory that holds the home directory of each account.
    pub account_home_base: String,
    /// Where the shell executor script is written on a target (Q8).
    pub executor_path: String,
    /// Where the policy is written on a target (Q8).
    pub policy_path: String,
    /// The log directory on a target, and on the core host for the http executor (Q8).
    pub log_dir: String,
    /// The http executor's policy file on the core host (Q8).
    pub http_policy_path: String,
    /// The stream receiver's policy file on the core host. The core writes it itself.
    pub receiver_policy_path: String,
    /// The address proposed as `bind` of a listening setting: an IP literal of the core's
    /// host, set by the installer. With none, no address is proposed.
    pub listen_bind: Option<String>,
    /// The certificate bundle of the core's host, for the internet destinations (ADR 0038).
    pub public_roots_file: String,
    /// The shipped shell executor, read by the core and embedded in the command (Q10).
    pub executor_script: PathBuf,
    /// A prefix put before every file the command writes, and before the policy files of the
    /// http executor and of the stream receiver. Empty in production; a test sets a temporary directory. No route
    /// exposes it.
    pub root_prefix: String,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            account: "portulan".to_owned(),
            account_home_base: "/home".to_owned(),
            executor_path: "/usr/lib/portulan/executor.sh".to_owned(),
            policy_path: "/etc/portulan/policy.json".to_owned(),
            log_dir: "/var/log/portulan".to_owned(),
            http_policy_path: "/etc/portulan/http-executor.policy.json".to_owned(),
            receiver_policy_path: "/etc/portulan/stream-receiver.policy.json".to_owned(),
            listen_bind: None,
            public_roots_file: "/etc/ssl/certs/ca-certificates.crt".to_owned(),
            executor_script: PathBuf::from("executors/shell/executor.sh"),
            root_prefix: String::new(),
        }
    }
}

impl Config {
    /// The home directory of an account.
    pub fn account_home(&self, account: &str) -> String {
        format!("{}/{account}", self.account_home_base.trim_end_matches('/'))
    }
}
