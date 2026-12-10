# 0004. Modules

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Complemented by: ADR 0028 (each collector fetches the latest version of its own product), ADR 0030 (what a module is made of), ADR 0032 (module names)

## Context

The core knows no service (ADR 0002), so everything specific lives in modules. Many of them will be written by third parties, for hardware the maintainer does not own.

## Decision

- The repository ships modules. A third party can add one from outside the repository, **without recompiling**.
- A module may be anything: a collector, a front-end part, an API poller, a listener for events or hooks, etc. Other kinds include, without limiting the list:
  - receivers of pushed streams (syslog, NetFlow, SNMP traps, MQTT);
  - upstream version sources;
  - network discovery;
  - outside probes;
  - enrichment (known vulnerabilities, end-of-life dates);
  - notification targets;
  - identity providers and secrets providers;
  - inventory import and synchronisation;
  - export.
- Content with no code is a module too: drift rules, operations, dashboards, widgets, themes, languages, reference topologies for the test bench. **A module with no code is the simplest and safest case.**
- A module arrives by a link to a repository (GitLab, GitHub), a URL, or a pushed archive (zip or tarball).
- **No module ever names another module.**
- A module must be writable by a third party, including for hardware the maintainer does not own (e.g. Cisco, UniFi, pfSense, an ISP box).
- Shipped modules and third-party modules have **the same format**.
- Third-party module safeguards:
  - the manifest declares everything the module touches, and the user sees it before activating the module;
  - a module version is pinned by its hash;
  - automatic update is **opt-in**, off by default;
  - the user is always told when a new version of a module is available.

## Consequences

- Modules depending on each other must go through the contract (common types, roles), never through a module name.
- The manifest format must express everything a module touches, in a form the user can read before activation.
- Shipped modules get no privilege that third-party modules lack.
