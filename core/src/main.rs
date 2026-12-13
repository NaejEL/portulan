//! `portulan`: the command line of the core. It has two commands:
//!
//! - `portulan module test <module dir>` runs the JavaScript tests of a module offline and
//!   exits 0 only if at least one test ran and every test passed;
//! - `portulan serve --database <connection> [--listen <address>] [--insecure-http]` runs
//!   the HTTP server with the login (`docs/api/auth.md`).

use portulan_core::auth::{AccountStore, Argon2idHasher, BoundedHasher, PgAccountStore};
use portulan_core::clock::SystemClock;
use portulan_core::enrolment::{FixedCatalog, MemoryStore, MemoryVault, Service, SshKeygen};
use portulan_core::http::{Api, Config, server};
use portulan_core::module::test_module;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "usage: portulan module test <module dir>\n       \
    portulan serve --database <connection> [--listen <address>] [--insecure-http]\n                   \
    [--modules <dir>] [--third-party-modules <dir>] [--executor-script <file>]\n\
    --executor-script defaults to executors/shell/executor.sh in the working directory;\n\
    the path is resolved once at start, and the file is read when a command is made.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["module", "test", dir] => {
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            if test_module(Path::new(dir), &mut out) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        ["serve", options @ ..] => serve(options),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn serve(options: &[&str]) -> ExitCode {
    let mut listen = "127.0.0.1:8080";
    let mut database: Option<&str> = None;
    let mut config = Config::default();
    let mut enrolment = portulan_core::enrolment::Config::default();
    let mut shipped: Option<PathBuf> = None;
    let mut third_party: Option<PathBuf> = None;
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        match *option {
            "--listen" => match rest.next() {
                Some(value) => listen = value,
                None => return usage(),
            },
            "--modules" => match rest.next() {
                Some(value) => shipped = Some(PathBuf::from(value)),
                None => return usage(),
            },
            "--third-party-modules" => match rest.next() {
                Some(value) => third_party = Some(PathBuf::from(value)),
                None => return usage(),
            },
            "--executor-script" => match rest.next() {
                Some(value) => enrolment.executor_script = PathBuf::from(value),
                None => return usage(),
            },
            "--database" => match rest.next() {
                Some(value) => database = Some(value),
                None => return usage(),
            },
            "--insecure-http" => config.insecure_http = true,
            _ => return usage(),
        }
    }

    let Some(connection) = database else {
        eprintln!("error: --database <connection> is required: accounts and sessions are kept in PostgreSQL");
        return ExitCode::from(2);
    };
    let store: Arc<dyn AccountStore> = match PgAccountStore::open(connection) {
        Ok(store) => Arc::new(store),
        Err(e) => {
            eprintln!("error: cannot open the account store: {e}");
            return ExitCode::FAILURE;
        }
    };
    if config.insecure_http {
        eprintln!("warning: insecure-HTTP mode: passwords and session cookies travel in clear on the network");
    }
    let listener = match TcpListener::bind(listen) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("error: cannot listen on {listen}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut api = match Api::start(store, Arc::new(SystemClock), Arc::new(BoundedHasher::new(Argon2idHasher::new(), BoundedHasher::<Argon2idHasher>::default_limit())), config, &mut std::io::stderr()) {
        Ok(api) => api,
        Err(e) => {
            eprintln!("error: cannot start: {e}");
            return ExitCode::FAILURE;
        }
    };
    // The script is resolved against the working directory once, here, so that a later
    // change of directory cannot move it. A file that is missing is reported now; the
    // pasted-command routes then answer `internal_error` until it is there.
    if let Ok(path) = std::path::absolute(&enrolment.executor_script) {
        enrolment.executor_script = path;
    }
    if !enrolment.executor_script.is_file() {
        eprintln!("warning: the executor script {} is not a file; give --executor-script", enrolment.executor_script.display());
    }
    // The enrolment routes sit behind the session. Targets, pins and credentials are kept
    // in memory until a later specification binds them to PostgreSQL.
    let catalog = Arc::new(FixedCatalog::from_roots(shipped.as_deref(), third_party.as_deref()));
    let enrolment = Arc::new(Service::new(
        enrolment,
        catalog,
        Box::new(MemoryStore::new()),
        Arc::new(MemoryVault::new()),
        Arc::new(SshKeygen),
    ));
    if let Err(e) = enrolment.mount(&mut api) {
        eprintln!("error: cannot mount the enrolment routes: {e}");
        return ExitCode::FAILURE;
    }
    let api = Arc::new(api);
    match listener.local_addr() {
        Ok(address) => eprintln!("listening on {address}"),
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    }
    match server::serve(listener, api) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: the server stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
