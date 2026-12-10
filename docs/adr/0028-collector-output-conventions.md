# 0028. What every collector emits

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0003, ADR 0006, ADR 0010, ADR 0019

## Decision

- **Untrusted text**: every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field. An AI always sees it as data.
- **Measures**: dotted names (for example `memory.used`) and a closed list of UCUM units. The core converts units. Memory used = total − available. Sensor channels reported in millivolts are "not provided".
- **A value a collector does not provide**: the field is absent and listed in a `not_provided` list of dotted paths. There is no separate "not applicable" state.
- **Coverage degree**: each module declares the degree it brings to each entity (ADR 0019).
- **Latest version** (ADR 0003): each collector fetches the latest version of its own product.
- **Same channel for a distribution package**: the lag is measured against the repository the package comes from. A newer upstream series is shown as information.
- **Proxmox Backup Server version dates**: the install date (package history) and the changelog date, labelled as such.

## Consequences

- A collector that fetches the latest version from the internet makes that access visible to the user (ADR 0008).
