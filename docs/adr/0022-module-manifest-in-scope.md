# 0022. The module manifest is in scope

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Supersedes: the line "The manifest format is out of scope for the first cycle" of ADR 0005

## Context

ADR 0017 makes the core send only collection names, which the target's policy maps to commands. Those names, and what each collection returns, have to come from somewhere: the module's manifest. ADR 0005 had left the manifest format out of scope.

## Decision

- **The module manifest is in scope.** It declares at least the module's named collections and what each returns, alongside what ADR 0005 already lists.

## Consequences

- The manifest format is to be specified in the contract.
