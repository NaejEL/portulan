//! The static checks, once for every module (SPEC-module-runtime AC33): each immediate
//! subdirectory of `modules/` (when it exists) and the example module. The test names no
//! module.

use portulan_core::module::static_check::methods_line;
use portulan_core::module::static_check;
use std::io::Write;
use std::path::PathBuf;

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

#[test]
fn every_module_passes_static_checks() {
    for dir in module_dirs() {
        // Directly to standard error: the harness captures `eprintln!` for a passing test.
        let _ = writeln!(std::io::stderr(), "{}", methods_line(&dir));
        let findings = static_check(&dir);
        assert!(findings.is_empty(), "{}: {findings:?}", dir.display());
    }
}
