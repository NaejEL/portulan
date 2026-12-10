# 0024. API credentials on appliances

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0008 ("SSH key only")
- Amended by: ADR 0034 (accepted request methods are a per-module setting)

## Context

ADR 0008 allows access by SSH key only. Appliances such as OPNsense, Proxmox Backup Server and OpenMediaVault are read through API keys or tokens.

## Decision

- **API keys and tokens are allowed for API collection**, under these conditions:
  - the credential has a read-only role;
  - it expires when the product allows it;
  - the interface shows it as weaker than an SSH key.
- SSH access stays by key only, never by password (ADR 0008).

## Consequences

- Each collector documents the read-only role it needs and whether expiry is available.
