//! `portulan`: the command line of the core. Today it holds one command,
//! `portulan module test <module dir>`, which runs the JavaScript tests of a module
//! offline and exits 0 only if at least one test ran and every test passed.

use portulan_core::module::test_module;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["module", "test", dir] => {
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            if test_module(Path::new(dir), &mut out) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        _ => {
            eprintln!("usage: portulan module test <module dir>");
            ExitCode::from(2)
        }
    }
}
