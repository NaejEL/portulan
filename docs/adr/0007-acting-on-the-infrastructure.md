# 0007. Acting on the infrastructure

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

Acting is "the big piece". Installing, moving or exposing a service involves several things at once: VLANs, firewall rules, IP assignment, placement on a node, possibly a tunnel (e.g. WireGuard, Tailscale). Today, users work all of this out by hand.

## Decision

- Horizon: install a new service, move one, choose to expose it to the outside or hide it, and make every step **limpid**. Also: migrate a VM, add a node, replace a dead node.
- **"Deploy" is set aside for the first version.** Its meaning is kept for later: create a VM or container for an application, move it, replace a machine, update it.
- An **intention** (e.g. "expose this service") becomes a **readable plan, shown before execution**.
- Several **strategies** may serve one intention (e.g. port forwarding, reverse proxy, tunnel).
- **Exposure is first something the product shows**: what is exposed, and how.
- Operations are written against roles (ADR 0006) and are bounded by the target's policy (ADR 0008).

## Consequences

- Showing exposure comes before changing it.
- Whether any of these operations is feasible on real equipment has not been checked (see `docs/open-questions.md`).
