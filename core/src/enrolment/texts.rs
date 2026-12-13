//! Checks and normalisation of the texts the user supplies: addresses, names, public
//! keys, fingerprints, and the host-key lines the pasted command prints. Also the shell
//! quoting used by the command generator.

use super::model::{HostKey, TargetRecord};
use std::net::IpAddr;

/// A text as one single-quoted shell word.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A label shown to the user: 1 to 128 characters, no control character.
pub fn valid_label(label: &str) -> bool {
    !label.is_empty() && label.chars().count() <= 128 && !label.chars().any(char::is_control)
}

/// An IP address or a host name.
pub fn valid_address(address: &str) -> bool {
    if address.parse::<IpAddr>().is_ok() {
        return true;
    }
    !address.is_empty()
        && address.len() <= 253
        && address.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// The name of an account on a target: `[a-z_][a-z0-9_-]{0,31}`.
pub fn valid_account(account: &str) -> bool {
    let mut bytes = account.bytes();
    account.len() <= 32
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
}

/// The type and the base64 of an SSH public key, with its comment dropped. Only the
/// types ssh-keygen makes by default are accepted: the key goes into an `authorized_keys`
/// line.
pub fn normalise_public_key(text: &str) -> Option<String> {
    let mut fields = text.split_whitespace();
    let kind = fields.next()?;
    let data = fields.next()?;
    let known = ["ssh-ed25519", "ssh-rsa", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521"];
    let base64 = data.len() >= 16 && data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    (known.contains(&kind) && base64).then(|| format!("{kind} {data}"))
}

fn is_hex_lower(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A TLS fingerprint in either accepted form, as `sha256:<64 lower-case hex>`:
/// that form itself, or the output of `openssl x509 -noout -fingerprint -sha256`
/// (`sha256 Fingerprint=AB:CD:...`, any letter case) (ADR 0029, Q14).
pub fn normalise_pin(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("sha256:") {
        return (hex.len() == 64 && is_hex_lower(hex)).then(|| format!("sha256:{hex}"));
    }
    let lower = text.to_ascii_lowercase();
    let rest = lower.strip_prefix("sha256 fingerprint=")?;
    let groups: Vec<&str> = rest.split(':').collect();
    if groups.len() != 32 || !groups.iter().all(|g| g.len() == 2 && is_hex_lower(g)) {
        return None;
    }
    Some(format!("sha256:{}", groups.concat()))
}

const HOST_KEY_MARK: &str = "portulan-host-key:";

fn valid_host_key_type(text: &str) -> bool {
    (1..=32).contains(&text.len()) && text.bytes().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

fn valid_host_key_fingerprint(text: &str) -> bool {
    text.strip_prefix("SHA256:")
        .is_some_and(|b| b.len() == 43 && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/')))
}

/// The host keys of a pasted block. A line that does not start with the mark is ignored.
/// A line that starts with it and is malformed, or a block with no such line, gives `None`.
pub fn parse_host_keys(block: &str) -> Option<Vec<HostKey>> {
    let mut keys = Vec::new();
    for line in block.lines() {
        let Some(rest) = line.trim().strip_prefix(HOST_KEY_MARK) else { continue };
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let [key_type, fingerprint] = fields.as_slice() else { return None };
        if !valid_host_key_type(key_type) || !valid_host_key_fingerprint(fingerprint) {
            return None;
        }
        keys.push(HostKey { key_type: (*key_type).to_owned(), fingerprint: (*fingerprint).to_owned() });
    }
    keys.sort();
    keys.dedup();
    if keys.is_empty() { None } else { Some(keys) }
}

/// The result of comparing a host key a transport saw with the pinned ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKeyCheck {
    Match,
    Mismatch,
    NotPinned,
}

impl HostKeyCheck {
    pub fn as_str(self) -> &'static str {
        match self {
            HostKeyCheck::Match => "match",
            HostKeyCheck::Mismatch => "mismatch",
            HostKeyCheck::NotPinned => "not_pinned",
        }
    }
}

/// Checks a host key against the pins of a target (ADR 0011). Raising the alert for a
/// mismatch belongs to the transport.
pub fn verify_host_key(target: &TargetRecord, key_type: &str, fingerprint: &str) -> HostKeyCheck {
    if target.host_keys.is_empty() {
        return HostKeyCheck::NotPinned;
    }
    if target.host_keys.iter().any(|k| k.key_type == key_type && k.fingerprint == fingerprint) {
        HostKeyCheck::Match
    } else {
        HostKeyCheck::Mismatch
    }
}
