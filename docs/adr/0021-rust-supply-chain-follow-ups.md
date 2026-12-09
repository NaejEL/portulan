# 0021. Rust supply chain: patch sections and yanked crates

- Status: Accepted
- Decided by: the maintainer, 9 December 2026
- Complements: ADR 0016

## Context

The supply-chain cycle found two gaps. A `[patch]` or `[replace]` section in a `Cargo.toml` can swap a crates.io crate for local code, and the audit does not see it. The offline audit cannot see the registry index, so it cannot tell whether a crate was yanked; `deny.toml` holds `yanked = "allow"` provisionally.

## Decision

- **The audit fails as soon as a `Cargo.toml` contains a `[patch]` or `[replace]` section.** Any exception is decided by the maintainer.
- **The fetch step, which has the network, checks for yanked crates and blocks** when one is found. The offline audit stays as it is.

## Consequences

- `yanked = "allow"` in `deny.toml` stays valid for the offline audit, because the check moves to the fetch step.
