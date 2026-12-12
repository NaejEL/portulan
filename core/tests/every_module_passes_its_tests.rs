//! The JavaScript tests of every module run in the offline build (SPEC-module-runtime
//! AC39): the built binary's `module test` on each immediate subdirectory of `modules/`
//! (when it exists) and on the example module. The child's lines go to this test's own
//! standard error, so they reach the build log even when the test passes. The test names
//! no module.

use portulan_core::module::static_check::methods_line;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

fn module_dirs() -> Vec<PathBuf> {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut dirs = vec![
        crate_dir.join("tests/modules/example_appliance"),
        crate_dir.join("tests/modules/example_receiver"),
    ];
    if let Ok(read) = std::fs::read_dir(crate_dir.join("../modules")) {
        let mut found: Vec<PathBuf> = read.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        found.sort();
        dirs.extend(found);
    }
    dirs
}

/// Writes to the process's standard error directly: the test harness captures what
/// `eprintln!` prints for a passing test, and these lines must reach the build log.
fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

fn run(dir: &Path) -> bool {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    say(&methods_line(dir));
    let output = Command::new(env!("CARGO_BIN_EXE_portulan"))
        .args(["module", "test"])
        .arg(dir)
        .output()
        .expect("run the portulan binary");
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(test) = line.strip_prefix("PASS ") {
            say(&format!("PASS {name} {test}"));
        } else if let Some(rest) = line.strip_prefix("module test: PASS ") {
            say(&format!("module test: PASS {name} {rest}"));
        } else {
            say(&format!("{name}: {line}"));
        }
    }
    output.status.success()
}

#[test]
fn every_module_passes_its_tests() {
    for dir in module_dirs() {
        assert!(run(&dir), "the tests of {} failed", dir.display());
    }
}
