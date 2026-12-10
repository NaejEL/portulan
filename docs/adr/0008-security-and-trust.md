# 0008. Security and trust

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Complemented by: ADR 0024 (API credentials on appliances)

## Context

Portulan reaches into the user's machines. The real questions are:

- how the user trusts the executor;
- how the user restricts it, if they decide to;
- how its scope is widened.

Users are not required to be expert sysadmins.

## Decision

### Access

- Access is by **SSH key only, never by password**. The product gives the user the CLI commands to add a key.
- Ideally, keys rotate or expire regularly.

### Who decides

- **The core asks; the target decides.** The core never sends shell. It sends only an **action name and typed parameters**.
- The list of permitted actions lives **on the target**.
- Trust comes from the **operating system bounding the executor**, not from the executor's word: the executor runs under a dedicated unprivileged account, and each privilege is an explicit grant.
- A local, **generated** policy file on the target lists named capabilities. The user never edits it by hand.

### Postures

Each machine is in one of three postures:

1. **observation only**: the default at installation;
2. **actions with local consent**: each widening of the scope is a command the user pastes on the target;
3. **delegated management**: the core manages rights. It is more comfortable and less safe, and labelled as such.

### Logging

- Every action is logged twice: in the core and on the target.
- The target-side log **rotates** so that it never exhausts the storage of small devices (e.g. MIPS or ARM routers).

### User experience

- The UX must be limpid, never a "gas factory".
- The floor of required skill is opening a terminal and pasting a command.

## Consequences

- An executor that runs arbitrary commands sent by the core is out of the contract.
- Widening a scope is always a visible, deliberate act on the target, except in delegated management, which the interface labels as less safe.
- SSH key restrictions and key rotation on constrained SSH servers (e.g. Dropbear) are unverified (see `docs/open-questions.md`).
