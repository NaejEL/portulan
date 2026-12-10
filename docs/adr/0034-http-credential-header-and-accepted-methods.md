# 0034. HTTP collection: a generic credential header, and accepted request methods as a per-module setting

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0023
- Amends: ADR 0024 (read-only role), ADR 0029 ("Portulan sends only GET requests")
- Complemented by: ADR 0037 (the manifest declares the methods; beyond GET is an opt-in)

## Context

Proxmox Backup Server authenticates with a header of its own (`PBSAPIToken=…`), which is neither Basic nor Bearer. Separately, ADR 0024 requires read-only API credentials, while the OPNsense "Lobby: Dashboard" privilege that ADR 0029 retains can also write the dashboard's widget configuration. The maintainer was offered two ways to reconcile the two ADRs and rejected both.

## Decision

- **Credential header: generic** ("En-tête générique"). The executor's policy describes the name of the authentication header and its prefix. The http executor knows no product.
- **Accepted request methods are a setting of each module.** In the maintainer's words: « Ben on va ouvrir un settings par module avec le type de requete acceptée GET/POST/UPDATE etc. on veut quelque chose de generique si on commence à mettre des exception partout ça va pas aller ». The mechanism is generic: there are no product-specific exceptions.

## Consequences

- A rule written for one product (ADR 0029: only GET requests to OPNsense) is to be expressed through this setting, not as a special case in the executor or the core.
- What the maintainer's answer does not say was open question O24, settled afterwards by ADR 0037: who changes the setting, its value when a module is installed, and how it relates to the target's policy (ADR 0017) and to "observation only" by default (ADR 0008).
