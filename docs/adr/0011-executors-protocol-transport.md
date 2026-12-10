# 0011. Executors, protocol and transport

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Clarified by: ADR 0017 (the base level runs the command the local policy maps to a named collection)
- Clarified by: ADR 0025 (a mandatory base plus independent capabilities)
- Amended by: ADR 0032 ("No language is imposed" holds for executors and for the part of a module that runs on a target)

## Context

Targets range from x86_64 servers to small MIPS or ARM routers with unusual toolchains (musl, newlib…). Nobody can predict the toolchain available on each machine.

## Decision

### Where collection runs

- A collector ideally runs on the edge device. Pulling remotely (from an API or otherwise) must also be possible.

### Executors

- The executor is itself modular: it is **an implementation of the contract**.
- The project ships a reference executor only for hardware the maintainer can test (today almost entirely x86_64). Anyone may write and publish an executor for another architecture. There is no promise to cover every platform.
- Two reference executors: a **complete executor in Rust**, and a **minimal executor in shell** for the base level, provided a shell-only executor proves feasible (open question U3).
- **No language is imposed** on executors or modules (Rust, Bash, Python…).
- Executors declare **capability levels**, and a module declares what it requires.
- A **minimal base level is mandatory** for every executor: run a described collection (run a command, read a file, extract a field) and apply the local policy (ADR 0008). Higher levels (scripts, actions, stream listening) are optional.

### Protocol

- The protocol must be implementable with almost nothing: structured text, no mandatory SDK.
- **The written specification is authoritative.**
- A test bench examines an executor from the outside. It certifies executors as well as modules, and it also tests **refusals**: an action outside the policy must be refused.
- The core shows which executor runs on each target.

### Transport

- **Nothing of the contract travels in clear**, whatever the encoding.
- **SSH is the reference transport.** Messages are independent of the transport.
- The SSH host key fingerprint is **pinned at enrolment** and shown to the user.
- Traffic between a module and the service it queries is a separate matter:
  - when possible, the executor runs on the same machine as the service;
  - otherwise, the product shows "this exchange travels in clear on the network", instead of hiding it or forbidding it.

## Consequences

- The specification must be complete enough to write an executor without reading any Portulan code.
- If the shell executor turns out not to be feasible (U3), the maintainer decides again.
