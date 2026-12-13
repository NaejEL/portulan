//! Listening settings (SPEC-stream-ingestion-and-event-storage scope 1): for one module
//! active on one target, one setting per transport the module declares, that the user has
//! confirmed. Portulan proposes values; nothing listens until the user sends them back
//! (ADR 0042).

use crate::module::manifest::{Collection, Manifest, Request};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

/// The lowest port a setting may name: the receiver needs no privilege.
pub const MIN_PORT: u16 = 1024;

/// The most sender addresses of one setting.
pub const MAX_SENDERS: usize = 8;

/// A confirmed setting: where the receiver listens for one transport, and the addresses
/// that may send (ADR 0041). The sender check is not authentication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenSetting {
    pub bind: IpAddr,
    pub port: u16,
    pub senders: Vec<IpAddr>,
}

/// The settings of one module on one target, by transport.
pub type TransportSettings = BTreeMap<String, ListenSetting>;

/// Gives the scheduler the settings the user confirmed.
pub trait ListeningSettings: Send + Sync {
    /// The settings of a module on a target, by transport. Empty when the user confirmed
    /// none: nothing listens then.
    fn settings(&self, target: &str, module: &str) -> TransportSettings;
}

/// No setting: nothing listens.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoListening;

impl ListeningSettings for NoListening {
    fn settings(&self, _: &str, _: &str) -> TransportSettings {
        BTreeMap::new()
    }
}

/// An IPv4 or IPv6 literal: no host name, no scope, no brackets, no port. Nothing is
/// resolved through DNS (Q2).
pub fn ip_literal(text: &str) -> Option<IpAddr> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.') {
        return None;
    }
    text.parse::<IpAddr>().ok().map(unmap)
}

/// An IPv4-mapped IPv6 address in its IPv4 form, as the receiver reads it.
pub fn unmap(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 @ IpAddr::V4(_) => v4,
    }
}

/// The transports of the `listen` collections of a module, sorted.
pub fn declared_transports(manifest: &Manifest) -> BTreeSet<String> {
    manifest.collections.iter().flat_map(|c| transports_of(c).iter().cloned()).collect()
}

/// The transports a collection listens on; none for any other kind of collection.
pub fn transports_of(collection: &Collection) -> &[String] {
    match &collection.request {
        Request::Listen { transports, .. } => transports,
        _ => &[],
    }
}

/// The `listen` collections of a module, in the order of the manifest.
pub fn listen_collections(manifest: &Manifest) -> impl Iterator<Item = &Collection> {
    manifest.collections.iter().filter(|c| c.is_listen())
}

/// The framing of the listener a module needs for a transport. A datagram transport reads
/// each datagram as one message. For any other transport, the framing the module's
/// request names, or `lines` when it names none. The first collection by name settles it
/// when two differ.
pub fn framing_for(manifest: &Manifest, transport: &str) -> String {
    if transport == "udp" {
        return "datagram".to_owned();
    }
    let mut named: Vec<(&str, &str)> = listen_collections(manifest)
        .filter(|c| transports_of(c).iter().any(|t| t == transport))
        .filter_map(|c| match &c.request {
            Request::Listen { framing: Some(f), .. } => Some((c.name.as_str(), f.as_str())),
            _ => None,
        })
        .collect();
    named.sort_unstable();
    named.first().map_or("lines", |(_, f)| f).to_owned()
}

/// The `proposed_port` of a module's `listen` request for a transport: the first by
/// collection name that gives one.
pub fn proposed_port_of(manifest: &Manifest, transport: &str) -> Option<u16> {
    let mut given: Vec<(&str, u16)> = listen_collections(manifest)
        .filter(|c| transports_of(c).iter().any(|t| t == transport))
        .filter_map(|c| match &c.request {
            Request::Listen { proposed_port: Some(p), .. } => Some((c.name.as_str(), *p)),
            _ => None,
        })
        .collect();
    given.sort_unstable();
    given.first().map(|(_, p)| *p)
}

/// What Portulan proposes for a transport that has no stored setting. Nothing is stored
/// and nothing is in force.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub bind: Option<IpAddr>,
    pub port: Option<u16>,
    pub senders: Vec<IpAddr>,
}

/// A setting of another module, which a proposal avoids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub transport: String,
    pub bind: IpAddr,
    pub port: u16,
}

/// The proposal for one transport (scope 1): the bind address is the core's configured one,
/// the port is the module's `proposed_port` or the next higher one that no other module's
/// stored setting uses on that transport and address, and the sender is the target's own
/// address when it is an IP literal.
pub fn propose(
    manifest: &Manifest,
    transport: &str,
    configured_bind: Option<IpAddr>,
    target_address: &str,
    taken: &[Taken],
) -> Proposal {
    let uses = |port: u16| {
        taken.iter().any(|t| t.transport == transport && configured_bind.is_none_or(|b| t.bind == b) && t.port == port)
    };
    let port = proposed_port_of(manifest, transport).and_then(|first| (first..=u16::MAX).find(|p| !uses(*p)));
    Proposal { bind: configured_bind, port, senders: ip_literal(target_address).into_iter().collect() }
}

/// The text of an address for a listener name: the characters a name allows.
pub fn name_part(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => v6.to_string().replace(':', "_"),
    }
}
