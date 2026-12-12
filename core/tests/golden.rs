//! Golden JSON documents, valid and invalid, and the check that they are generic
//! (AC18, AC19).

use portulan_core::{CollectorOutput, EntityType, SoftwareLevel, TypedValue, ValueKind, from_str, to_string};
use serde_json::Value;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).unwrap_or_else(|e| panic!("{}: {e}", next.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Equality of two JSON values, numbers compared by their f64 value.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn golden_valid_documents_round_trip() {
    let files = files_in(&data_dir().join("valid/collector-output"));
    assert!(!files.is_empty());
    let mut documents = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let document: CollectorOutput =
            from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let original: Value = serde_json::from_str(&text).unwrap();
        let again: Value = serde_json::from_str(&to_string(&document).unwrap()).unwrap();
        assert!(same(&original, &again), "{} does not round trip", path.display());
        let twice: CollectorOutput = from_str(&to_string(&document).unwrap()).unwrap();
        assert_eq!(document, twice);
        documents.push(document);
    }

    // At least one document holds everything the contract carries.
    let covers = documents.iter().any(|d| {
        let entities = &d.entities;
        let types = EntityType::ALL.iter().all(|t| entities.iter().any(|e| e.kind == *t));
        let levels = SoftwareLevel::ALL
            .iter()
            .all(|l| entities.iter().flat_map(|e| &e.software).any(|s| s.level == *l));
        let not_provided = entities.iter().any(|e| !e.not_provided.is_empty())
            && entities.iter().flat_map(|e| &e.software).any(|s| !s.not_provided.is_empty());
        let kinds = ValueKind::STATE_KINDS.iter().all(|k| {
            entities.iter().flat_map(|e| &e.states).any(|s| s.value.kind() == *k)
        });
        let records = entities.iter().any(|e| !e.records.is_empty());
        let quantity = entities
            .iter()
            .flat_map(|e| &e.records)
            .flat_map(|r| r.fields.values())
            .any(|v| matches!(v, TypedValue::Quantity { .. }));
        types && levels && not_provided && kinds && records && quantity && !d.links.is_empty()
    });
    assert!(covers, "no valid document holds all four entity types, every software level, ...");
}

#[test]
fn golden_invalid_documents_rejected() {
    let dir = data_dir().join("invalid/collector-output");
    let files = files_in(&dir);
    assert!(!files.is_empty());
    let mut criteria = Vec::new();
    for path in &files {
        let name = path.file_name().unwrap().to_str().unwrap();
        let number = name
            .strip_prefix("ac")
            .and_then(|rest| rest.split_once('-'))
            .and_then(|(n, slug)| (slug.ends_with(".json")).then_some(n))
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or_else(|| panic!("{name} is not named ac<N>-<slug>.json"));
        criteria.push(number);
        let text = std::fs::read_to_string(path).unwrap();
        assert!(from_str::<CollectorOutput>(&text).is_err(), "{name} was accepted");
    }
    for required in [4, 5, 6, 7, 8, 9, 10, 11, 15, 16, 24, 25] {
        assert!(criteria.contains(&required), "no invalid document for AC{required}");
    }
}

fn allowed_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    matches!((o[0], o[1], o[2]), (192, 0, 2) | (198, 51, 100) | (203, 0, 113))
}

fn allowed_hostname(host: &str) -> bool {
    !host.contains('.')
        || [".example", ".test", ".invalid", "example.com", "example.net", "example.org"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

fn hostnames(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if map.get("scheme").and_then(Value::as_str) == Some("hostname")
                && let Some(text) = map
                    .get("value")
                    .and_then(|v| v.get("untrusted_text"))
                    .and_then(Value::as_str)
            {
                out.push(text.to_owned());
            }
            map.values().for_each(|v| hostnames(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| hostnames(v, out)),
        _ => {}
    }
}

#[test]
fn examples_are_generic() {
    let mut literals = 0;
    for path in files_in(&data_dir()) {
        let text = std::fs::read_to_string(&path).unwrap();
        let shown = path.display();
        // IPv4 literals: runs of digits and dots with three dots.
        for run in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            if run.matches('.').count() == 3
                && let Ok(ip) = run.parse::<Ipv4Addr>()
            {
                literals += 1;
                assert!(allowed_ipv4(ip), "{shown}: {ip} is outside RFC 5737");
            }
        }
        // IPv6 and MAC literals: runs of hexadecimal digits and colons.
        for run in text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')) {
            let colons = run.matches(':').count();
            if run.contains("::") || colons == 7 {
                literals += 1;
                let ip: Ipv6Addr = run.parse().unwrap_or_else(|_| panic!("{shown}: bad IPv6 {run}"));
                assert!(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8, "{shown}: {ip}");
            } else if colons == 5 {
                literals += 1;
                assert!(run.to_ascii_lowercase().starts_with("00:00:5e:00:53:"), "{shown}: {run}");
            }
        }
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            let mut hosts = Vec::new();
            hostnames(&value, &mut hosts);
            for host in hosts {
                assert!(allowed_hostname(&host), "{shown}: hostname {host}");
            }
        }
    }
    assert!(literals > 0, "no address literal was scanned");
}
