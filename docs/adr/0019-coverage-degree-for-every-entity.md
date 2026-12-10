# 0019. Every entity has a coverage degree

- Status: Accepted
- Decided by: the maintainer, 9 December 2026 (guests and services) and 10 December 2026 (networks)
- Amends: ADR 0006 (coverage degree)

## Context

ADR 0006 gives a coverage degree to equipment only. While reviewing the front-end prototype, guests and services showed "via <host>" instead, because they had no degree.

## Decision

- **Every entity has a coverage degree**: equipment, guests, services and networks, not only equipment.

## Consequences

- Guests, services and networks use the same four degrees as equipment, applied to the entity itself. For example, a service seen only through its open port is "seen from outside", and a service whose API a module reads is "module in read" (the maintainer, 9 December 2026).
