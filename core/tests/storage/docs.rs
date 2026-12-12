//! The documentation of this feature, and the genericity of the data of these tests
//! (AC36, AC37).

use portulan_core::availability::{CoreCode, RunOutcome, SourceStatus, Status};
use portulan_core::module::generic::violations;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

/// The words in backquotes that start the bullets under a heading, up to the next heading.
fn bullets(document: &str, heading: &str) -> BTreeSet<String> {
    let mut inside = false;
    let mut found = BTreeSet::new();
    for line in document.lines() {
        if line.starts_with('#') {
            inside = line.trim_end() == heading;
        } else if inside && let Some(rest) = line.strip_prefix("- `") {
            found.insert(rest.split('`').next().unwrap_or_default().to_owned());
        }
    }
    found
}

fn set<'a>(words: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    words.map(str::to_owned).collect()
}

#[test]
fn docs_list_every_status() {
    let document = read("docs/collection-and-storage.md");
    for section in [
        "## Sources",
        "## Intervals",
        "## Runs and outcomes",
        "## Availability",
        "## Stale data",
        "## Storage",
        "## History",
        "## Merging",
        "## Running the storage tests",
    ] {
        assert!(document.lines().any(|l| l.trim_end() == section), "the section {section} is missing");
    }
    assert_eq!(bullets(&document, "### Statuses"), set(Status::ALL.iter().map(|s| s.as_str())));
    assert_eq!(bullets(&document, "### Source statuses"), set(SourceStatus::ALL.iter().map(|s| s.as_str())));
    assert_eq!(bullets(&document, "### Run outcomes"), set(RunOutcome::ALL.iter().map(|s| s.as_str())));
    assert_eq!(bullets(&document, "### Core codes"), set(CoreCode::ALL.iter().map(|s| s.as_str())));
    assert!(document.contains("`target`") && document.contains("`target_admin`"));

    let modules = read("docs/modules.md");
    assert!(modules.contains("data_time") && modules.contains("stale_after"));
    let supply = read("docs/supply-chain.md");
    assert!(supply.contains("postgres") && supply.contains("libnss-wrapper"));
    let readme = read("README.md");
    assert!(readme.contains("PostgreSQL"));
}

#[test]
fn storage_test_data_is_generic() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/storage");
    let mut checked = 0;
    for entry in fs::read_dir(&folder).expect("read the folder").flatten() {
        let text = fs::read_to_string(entry.path()).expect("read a file");
        // The data of a test is in its string literals: Rust paths such as `a::b` would
        // read as IPv6 literals.
        let literals: Vec<&str> = text.lines().flat_map(|l| l.split('"').skip(1).step_by(2)).collect();
        for literal in literals {
            assert_eq!(violations(literal), [], "{}: {literal}", entry.path().display());
        }
        checked += 1;
    }
    assert!(checked >= 8);
}
