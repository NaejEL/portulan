# 0017. The core names a collection; the target holds the command

- Status: Accepted
- Decided by: the maintainer, 9 December 2026
- Clarifies: ADR 0011 (base level of an executor), consistent with ADR 0008

## Context

ADR 0008 says the core never sends shell: it sends only an action name and typed parameters. ADR 0011 says the mandatory base level of every executor can "run a command". Read together, the two could mean that the core sends a command to run, which ADR 0008 forbids. The contradiction was found while drafting the contract.

## Decision

- **The core sends only the name of a collection and its typed parameters.** It never sends a command, an argument list or a script.
- **The executor's local policy maps each collection name to what it runs**: a command given as an argument list, a file to read, a field to extract. The command lives on the target, not in the core's request.
- "Run a command" in ADR 0011 means: run the command that the local policy associates with a named collection.
- A request naming a collection the local policy does not know is refused.

## Consequences

- ADR 0008's rule ("the core asks; the target decides") applies to collection as well as to actions.
- The shell-executor feasibility prototype already works this way (collections resolved by name against a local JSON policy).
- How a module's collections reach the target's policy (installation, update, signature) is still open in the contract draft.
