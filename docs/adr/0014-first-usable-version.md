# 0014. First usable version

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Amended by: ADR 0018 (backup-server and NAS / NFS collectors added)

## Context

The maintainer's stated difficulty is "chasing several hares" and staying on one project. The first version must stay small and be usable.

## Decision

- The first usable version contains:
  - collectors for OPNsense, Proxmox VE and OpenWrt;
  - authentication;
  - a time-series database;
  - a front end that displays this information properly.
- It shows **hardware health** and, ideally, each item's **version, date and latest version on the channel** (ADR 0003).
- Deploying is not in the first version (ADR 0007).

## Consequences

- Anything outside this list waits, however attractive.
- The first collectors are modules like any other (ADR 0004). The core knows none of them.
