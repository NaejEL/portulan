# 0042. Licence files, staging exclusions, and how pushed flows are received

- Status: Accepted
- Decided by: the maintainer, 11 December 2026
- Amends: ADR 0016 ("A package with no declared licence is refused"), ADR 0039 (content of the staged copy)
- Complements: ADR 0041, ADR 0002, ADR 0004, ADR 0008, ADR 0029

## Context

The first build of the supply-chain corrections showed that cargo-deny accepts a package with no `license` field when it ships a licence file it recognises. ADR 0016 says such a package is refused. The build also applied a default on the staged copy that is narrower than ADR 0039. The specifications written for ADR 0041 left three choices to the maintainer. Each question was put to him with options.

## Decision

- **Licence files.** A package with no `license` field passes when cargo-deny recognises an allowed licence in its licence file. ADR 0016's sentence "A package with no declared licence is refused" now means: no licence declared and none recognised. No extra script. ("Accepter le fichier LICENSE")
- **No vendoring in the repository** stands as ADR 0013 decided; the maintainer restated it ("J'avais DÉJÀ décidé qu'on ne vendorisait rien. C'est trop de maintenance"). The uncommitted cache of ADR 0016 is not vendoring in the repository.
- **Staged copy.** The four existing exclusions (`factory-logs`, `.harness`, `.claude`, `specs`) stay, narrower than the letter of ADR 0039. ("Garder les exclusions")
- **Receiving pushed flows is a module matter.** Asked whether the listener could run inside the core, he answered: "C'est évidemment un module Y A RIEN de spécifique dans le cœur". The listener runs outside the core, in a separate process with its own policy and no access to the vault or the database; what is specific to a protocol or a product (syslog, NetFlow, OPNsense) lives in modules, not in the core.
- **Listening port.** Portulan proposes a bind address and port; nothing listens until the user confirms them. ("Valeurs proposées, tu confirmes")
- **OPNsense privileges for flows.** Three modules: syslog needs no privilege; traffic needs "Reporting: Traffic"; NetFlow works with none, and reads interface names and capture settings when the key also holds "Status: Interfaces" and "Diagnostics: Netflow configuration", each shown with a warning. The modules send GET only. ("3 modules, privilèges en option")

## Consequences

- SC-AC11 of the corrections specification asserts the acceptance instead of stopping; `docs/supply-chain.md` is corrected.
- The pushed-flows specifications move protocol decoding out of any generic component into modules, and use proposed-then-confirmed ports.
- Two of the OPNsense privileges also admit writes; the warning and the GET-only policy are what bound them (ADR 0037).
