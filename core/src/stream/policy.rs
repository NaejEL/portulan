//! The receiver's policy, generated from the stored listening settings and the manifests of
//! the modules active on each target (SPEC-stream-ingestion-and-event-storage scope 3). The
//! format is the receiver's, in `docs/protocol/executor-streams.md`. The output is
//! deterministic: compact JSON on one line ending with LF, every list sorted by name.

use super::settings::{TransportSettings, framing_for, listen_collections, name_part, transports_of, unmap};
use crate::module::manifest::{Manifest, Request};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

/// A module active on a target, with the settings the user confirmed for it.
pub struct ActiveListening<'a> {
    pub target: &'a str,
    pub manifest: &'a Manifest,
    pub settings: &'a TransportSettings,
}

/// A listener: one per distinct transport, bind address and port.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ListenerKey {
    transport: String,
    bind: IpAddr,
    port: u16,
}

impl ListenerKey {
    /// The name of the listener, deterministic: `[A-Za-z0-9._-]{1,64}` as the receiver
    /// reads it.
    fn name(&self) -> String {
        format!("{}-{}-{}", self.transport, name_part(self.bind), self.port)
    }
}

/// The policy text, with what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverPolicy {
    pub text: String,
    pub listeners: Vec<String>,
    pub senders: Vec<String>,
    pub capabilities: Vec<String>,
}

/// The policy of the receiver for the modules active on the targets, with the settings
/// their users confirmed. A module with no setting gives nothing: nothing listens for it.
pub fn receiver_policy(active: &[ActiveListening<'_>]) -> ReceiverPolicy {
    let mut listeners: BTreeMap<ListenerKey, String> = BTreeMap::new();
    let mut senders: BTreeMap<String, BTreeSet<IpAddr>> = BTreeMap::new();
    // Capability name -> (as, listener keys, sender names).
    let mut capabilities: BTreeMap<String, (&'static str, BTreeSet<ListenerKey>, BTreeSet<String>)> = BTreeMap::new();
    for entry in active {
        let manifest = entry.manifest;
        for (transport, setting) in entry.settings {
            let key = ListenerKey { transport: transport.clone(), bind: unmap(setting.bind), port: setting.port };
            listeners.entry(key).or_insert_with(|| framing_for(manifest, transport));
            senders.entry(entry.target.to_owned()).or_default().extend(setting.senders.iter().copied().map(unmap));
        }
        for collection in listen_collections(manifest) {
            let Request::Listen { r#as, .. } = &collection.request else { continue };
            let wanted: BTreeSet<ListenerKey> = transports_of(collection)
                .iter()
                .filter_map(|t| entry.settings.get(t).map(|s| ListenerKey { transport: t.clone(), bind: unmap(s.bind), port: s.port }))
                .collect();
            if wanted.is_empty() {
                continue;
            }
            let slot = capabilities
                .entry(format!("{}/{}", manifest.name, collection.name))
                .or_insert_with(|| (r#as.as_str(), BTreeSet::new(), BTreeSet::new()));
            slot.1.extend(wanted);
            slot.2.insert(entry.target.to_owned());
        }
    }
    let listener_values: Vec<Value> = {
        let mut named: Vec<(String, Value)> = listeners
            .iter()
            .map(|(key, framing)| {
                let name = key.name();
                let value = json!({
                    "bind": key.bind.to_string(),
                    "framing": framing,
                    "name": name,
                    "port": key.port,
                    "transport": key.transport,
                });
                (name, value)
            })
            .collect();
        named.sort_by(|a, b| a.0.cmp(&b.0));
        named.into_iter().map(|(_, v)| v).collect()
    };
    let listener_names: Vec<String> = {
        let mut names: Vec<String> = listeners.keys().map(ListenerKey::name).collect();
        names.sort();
        names
    };
    let sender_values: Vec<Value> =
        senders.iter().map(|(name, addresses)| json!({ "addresses": addresses.iter().map(IpAddr::to_string).collect::<Vec<_>>(), "name": name })).collect();
    let capability_values: Vec<Value> = capabilities
        .iter()
        .map(|(name, (r#as, keys, targets))| {
            let mut names: Vec<String> = keys.iter().map(ListenerKey::name).collect();
            names.sort();
            json!({
                "kind": "collect",
                "name": name,
                "steps": [{ "listen": { "as": r#as, "listeners": names, "senders": targets } }],
            })
        })
        .collect();
    let policy = json!({
        "capabilities": capability_values,
        "listeners": listener_values,
        "policy_version": "0.1",
        "posture": "observation_only",
        "senders": sender_values,
    });
    let mut text = policy.to_string();
    text.push('\n');
    ReceiverPolicy {
        text,
        listeners: listener_names,
        senders: senders.keys().cloned().collect(),
        capabilities: capabilities.keys().cloned().collect(),
    }
}
