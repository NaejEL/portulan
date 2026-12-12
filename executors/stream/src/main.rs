//! The `portulan-executor-stream` binary.
//!
//! ```text
//! portulan-executor-stream [--policy PATH] [--log PATH] [--max-request BYTES]
//! ```
//!
//! The configuration comes only from these options (EB-62). The environment is not
//! read. The process opens the listeners of its policy when it starts and keeps them
//! until its input closes.

use std::io::{self, BufReader};
use std::process::ExitCode;

use portulan_executor_stream::session::{self, Options};

const USAGE: &str = "usage: portulan-executor-stream [--policy PATH] [--log PATH] [--max-request BYTES]";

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
    let result = session::serve(&opts, BufReader::new(stdin.lock()), stdout.lock());
    // The listener threads end with the process.
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // A closed output ends the session; nothing else to say.
        Err(_) => ExitCode::from(1),
    }
}
