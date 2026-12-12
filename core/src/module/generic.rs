//! The rule that example data is generic (SPEC-core-model-and-collector-output AC19): only
//! documentation addresses and reserved names appear in a recorded answer or an example.
//! IPv4 addresses are in the ranges of RFC 5737, IPv6 addresses in the range of RFC 3849,
//! MAC addresses under `00:00:5e:00:53:` and host names under `.example`, `.test` or
//! `.invalid`, or `example.com`, `example.net`, `example.org` (RFC 2606).

use serde_json::Value;
use std::net::{Ipv4Addr, Ipv6Addr};

/// A literal that breaks the rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// `ipv4`, `ipv6`, `mac` or `hostname`.
    pub rule: &'static str,
    pub text: String,
}

fn allowed_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    matches!((o[0], o[1], o[2]), (192, 0, 2) | (198, 51, 100) | (203, 0, 113))
}

fn allowed_hostname(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    !host.contains('.')
        || [".example", ".test", ".invalid"].iter().any(|suffix| host.ends_with(suffix))
        || ["example.com", "example.net", "example.org"]
            .iter()
            .any(|name| host == *name || host.strip_suffix(name).is_some_and(|rest| rest.ends_with('.')))
}

fn is_mac(run: &str) -> bool {
    let groups: Vec<&str> = run.split(':').collect();
    groups.len() == 6 && groups.iter().all(|g| g.len() == 2 && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn hostnames(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if map.get("scheme").and_then(Value::as_str) == Some("hostname")
                && let Some(text) = map.get("value").and_then(host_text)
            {
                out.push(text);
            }
            for key in ["hostname", "host_name"] {
                if let Some(text) = map.get(key).and_then(host_text) {
                    out.push(text);
                }
            }
            map.values().for_each(|v| hostnames(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| hostnames(v, out)),
        _ => {}
    }
}

fn host_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => m.get("untrusted_text").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

/// Every literal of a text that is not generic.
pub fn violations(text: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    for run in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        if run.matches('.').count() == 3
            && let Ok(ip) = run.parse::<Ipv4Addr>()
            && !allowed_ipv4(ip)
        {
            found.push(Violation { rule: "ipv4", text: run.to_owned() });
        }
    }
    for run in text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')) {
        let colons = run.matches(':').count();
        if run.contains("::") || colons == 7 {
            if let Ok(ip) = run.parse::<Ipv6Addr>()
                && !(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8)
            {
                found.push(Violation { rule: "ipv6", text: run.to_owned() });
            }
        } else if colons == 5 && is_mac(run) && !run.to_ascii_lowercase().starts_with("00:00:5e:00:53:") {
            found.push(Violation { rule: "mac", text: run.to_owned() });
        }
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        let mut hosts = Vec::new();
        hostnames(&value, &mut hosts);
        for host in hosts {
            if !allowed_hostname(&host) {
                found.push(Violation { rule: "hostname", text: host });
            }
        }
    }
    found
}
