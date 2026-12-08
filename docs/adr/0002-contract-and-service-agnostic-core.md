# 0002. A contract and a core that knows no service

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

Self-hosted infrastructures differ widely. A tool built around one firewall, one hypervisor or one NAS only fits the people who run that exact stack.

## Decision

- Portulan is **a contract, plus a core that knows no service**. The project provides the contract and its ADRs.
- Firewalls, hypervisors and storage systems (e.g. OPNsense, Proxmox VE, OpenMediaVault) are modules, exactly like a media server or a download manager. Modules are activated and deactivated, and an installation without a hypervisor must work.
- Portulan is an **API aggregator**. It does not redo what the aggregated tools do. It shows their data in its own interface, **never through iframes**.
- Three uses:
  - **Observe**: hardware health (memory, disk usage, temperature, SMART, etc.) and software freshness (ADR 0003).
  - **Know**: the reference inventory (machines, services, networks, links), topology and dependencies.
  - **Act**: notify, inform, update, deploy, move, migrate, replace (ADR 0007).
- The core holds: identity; a vault for credentials (SSH keys and API tokens); the module registry, with each module's availability state; and the reference inventory with its links.
- The core holds the reference itself, including what the user declares. An external source of truth such as NetBox is an optional, synchronised module, not a requirement.
- **Drift detection** (declared vs observed) is part of the product's value.
- **A source that cannot be reached is never confused with "nothing to report".**
- Acceptance cases: Portulan must flag at least these four kinds of drift, which were found by hand on a real installation:
  1. garbage collection never configured on a backup server whose storage fills up;
  2. a network file share (e.g. an NFS export) still open to a machine that no longer needs it;
  3. a storage pool that no backup covers;
  4. the root filesystem of a remote server filling up.

  These four cases are a floor, not the scope. The project is not limited to them.

## Consequences

- The core contains no code specific to any service.
- Each data source needs an explicit availability state, distinct from an empty result.
- The inventory model must hold both declared and observed facts and be able to compare them.
