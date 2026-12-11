# 0041. Pushed flows from the firewall in the first version

- Status: Accepted
- Decided by: the maintainer, 11 December 2026
- Complements: ADR 0004 (receivers of pushed streams), ADR 0018 (first version), ADR 0025 (the "streams" capability)

## Context

ADR 0004 lists "receivers of pushed streams (syslog, NetFlow, SNMP traps, MQTT)" among the kinds of module. No specification built one, and the OPNsense collector read only the firewall's API. The maintainer asked why NetFlow and syslog were missing from the OPNsense collector. The question was then put to him with three options: NetFlow and syslog in the first version; the same plus the per-pair volumes sampled from the API (`traffic/top`); or after the first version.

## Decision

The first version receives, from the firewall:

- **NetFlow** pushed by the firewall;
- **syslog** pushed by the firewall, including the filter log;
- **per-pair traffic volumes** sampled from the firewall's API (`traffic/top`).

His answer: "Oui, plus traffic/top".

As the question stated: the user switches the exports on himself, in OPNsense's own pages, and Portulan writes nothing to the firewall; only the firewall's own address is accepted as a sender. The receiver is generic: a module declares the flows it expects, and the core names no protocol of a service.

## Consequences

- A specification is needed for a generic receiver of pushed streams (a network listener, the "streams" capability of ADR 0025) and for the OPNsense module declarations that use it.
- Listening on a port is new exposure for the core's host. Syslog over UDP and NetFlow carry no sender authentication; accepting only the firewall's address limits but does not remove spoofing on the same segment.
- None of the four drifts of ADR 0018 depends on these flows; they widen the first version beyond the floor.
