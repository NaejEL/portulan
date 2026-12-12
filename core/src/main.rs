//! `portulan`: the command line of the core. It has two commands:
//!
//! - `portulan module test <module dir>` runs the JavaScript tests of a module offline and
//!   exits 0 only if at least one test ran and every test passed;
//! - `portulan serve --database <connection> [--listen <address>] [--insecure-http]` runs
//!   the HTTP server with the login (`docs/api/auth.md`).

use portulan_core::auth::{AccountStore, Argon2idHasher, BoundedHasher, PgAccountStore};
use portulan_core::clock::SystemClock;
use portulan_core::http::{Api, Config, server};
use portulan_core::module::test_module;
use std::net::TcpListener;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "usage: portulan module test <module dir>\n       \
    portulan serve --database <connection> [--listen <address>] [--insecure-http]";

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
    let mut rest = options.iter();
    while let Some(option) = rest.next() {
        match *option {
            "--listen" => match rest.next() {
                Some(value) => listen = value,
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
    let api = match Api::start(store, Arc::new(SystemClock), Arc::new(BoundedHasher::new(Argon2idHasher::new(), BoundedHasher::<Argon2idHasher>::default_limit())), config, &mut std::io::stderr()) {
        Ok(api) => Arc::new(api),
        Err(e) => {
            eprintln!("error: cannot start: {e}");
            return ExitCode::FAILURE;
        }
    };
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
