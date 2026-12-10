# 0038. Collection details: public roots for internet destinations, latest version from the package manager, absent record fields, application modules

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0003, ADR 0004, ADR 0024, ADR 0028, ADR 0029, ADR 0035

## Context

Five points raised while the first collector specifications were written had no decision.

## Decision

- **Certificate of an internet destination** ("Racines publiques"). A destination that a module declares as internet access (for example endoflife.date, ADR 0035) is checked by ordinary validation against public root certificates. An appliance stays pinned by fingerprint (ADR 0029).
- **Latest version for modules that run through an executor on the target** ("Ce que sait le gestionnaire"). The collector reads what the target's package manager already knows. It does not refresh the package indexes.
- **A dedicated version-source module** (ADR 0003, ADR 0004): "Possible, rien en v1". It remains a possible kind of module. None is built in the first version.
- **A declared field absent from a record row** ("Absent = non fourni"). Absence means not provided.
- **Application modules (Lidarr, Navidrome, slskd)**: "Vérifier d'abord". The API facts are verified against the documentation and by a real read on an instance before anything is built.
  - An application that has no read-only key is still delivered, with a visible warning.
  - Navidrome is postponed if its authentication does not fit the generic header of ADR 0034.

## Consequences

- Public-root validation needs a set of root certificates. The amendment below settles where it comes from: the bundle of the core's host. No dependency is added, and the root set depends on that machine.
- A latest version read from the package manager is as old as the target's last index refresh. The collector says so; it does not hide it.
- Shipping an application module whose key is not read-only departs from ADR 0024's read-only rule for that module only, and the user sees it before activating.
- Open question O26 is closed.

## Amendment (10 December 2026)

Asked where the public root certificates come from, the maintainer chose "Celles du système" ("the system's"). The root set is the certificate bundle installed on the core's host, read from a file. No root set is compiled into Portulan.
