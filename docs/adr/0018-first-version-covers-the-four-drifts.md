# 0018. The first version covers the four acceptance drifts

- Status: Accepted
- Decided by: the maintainer, 9 December 2026
- Amends: ADR 0014 (contents of the first usable version)

## Context

ADR 0002 sets four drifts as the floor the product must detect. With only the collectors listed in ADR 0014 (OPNsense, Proxmox VE, OpenWrt), the first version can detect two of them. It cannot see a storage pool covered by no backup job, nor a network share still open to a retired machine. The gap was found while drafting the first collectors.

## Decision

- The first usable version also includes **a backup-server collector** and **a NAS / NFS collector**, so that it detects all four drifts of ADR 0002.

## Consequences

- The first version is larger than ADR 0014 stated; everything else in ADR 0014 stands.
- First targets, as the maintainer named them (9 December 2026): Proxmox Backup Server; OPNsense (already in ADR 0014); OpenMediaVault, including SnapRAID; and NFS. The maintainer also listed "authentication of the page": the login of the Portulan interface itself, already in ADR 0014.
- Like the others, these collectors are modules; the core knows none of them (ADR 0004).
