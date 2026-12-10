# 0023. HTTP API collection runs in an executor next to the core

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0011, ADR 0017

## Context

Several first-version targets are read through an HTTP API (OPNsense, Proxmox Backup Server, OpenMediaVault). ADR 0017 requires a local policy that maps collection names to what runs. If the core made these requests itself, no such policy would apply.

## Decision

- **An "http" executor runs next to the core**, with its own local policy, and performs HTTP API collections.
- **The credential reaches it from the vault with each request.**
- An executor on the device itself remains possible.

## Consequences

- The executor next to the core is an implementation of the contract like any other (ADR 0011).
