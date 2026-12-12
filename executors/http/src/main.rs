//! The `portulan-executor-http` binary.
//!
//! ```text
//! portulan-executor-http [--policy PATH] [--log PATH] [--max-request BYTES]
//! ```
//!
//! The configuration comes only from these options (EB-62). The environment is not
//! read: proxy variables in particular are ignored.

use std::io::{self, BufReader};
use std::process::ExitCode;

use portulan_executor_http::session::{self, Options};

const USAGE: &str = "usage: portulan-executor-http [--policy PATH] [--log PATH] [--max-request BYTES]";

fn parse_args() -> Option<Options> {
    let mut opts = Options {
        policy: "/etc/portulan/policy.json".to_string(),
        log: None,
        max_request: session::MIN_REQUEST_BYTES,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--policy" => opts.policy = args.next()?,
            "--log" => opts.log = Some(args.next()?),
            "--max-request" => opts.max_request = args.next()?.parse().ok()?,
            _ => return None,
        }
    }
    Some(opts)
}

fn main() -> ExitCode {
    let Some(opts) = parse_args() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let stdin = io::stdin();
    let stdout = io::stdout();
    match session::serve(&opts, BufReader::new(stdin.lock()), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        // A closed output ends the session; nothing else to say.
        Err(_) => ExitCode::from(1),
    }
}
