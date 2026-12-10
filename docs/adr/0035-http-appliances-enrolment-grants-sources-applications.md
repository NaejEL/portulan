# 0035. Appliances read over HTTP: enrolment, Proxmox VE grant, OPNsense latest version, first application modules

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0025, ADR 0026, ADR 0028, ADR 0029
- Complemented by: ADR 0038 (certificate of an internet destination; application modules verified first)

## Context

ADR 0025 and ADR 0029 describe enrolment as a command pasted on the target. An appliance read through its HTTP API by the executor next to the core (ADR 0023) receives nothing: the user only creates an API key on it. Three other points of the first collectors had no decision: the read grant on Proxmox VE, where the OPNsense collector finds the latest available version (O11), and which applications installed outside packages the first version reads (O23).

## Decision

- **Enrolment of an appliance read over HTTP**: the user creates the key on the appliance and pastes it into Portulan together with the TLS fingerprint. The pasted command of ADR 0025 and ADR 0029 concerns only targets that run an executor.
- **Proxmox VE**: the role `PVEAuditor` on `/`, for a privilege-separated token with an expiry.
- **OPNsense latest version**: read from endoflife.date, and shown to the user as an internet access (ADR 0028).
- **Applications outside packages in the first version** (ADR 0026): Lidarr, Navidrome and slskd.

## Consequences

- Open questions O11 and O23 are closed.
- endoflife.date is a third-party site: what it publishes is untrusted text like any other (ADR 0009).
