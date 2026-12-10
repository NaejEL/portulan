# 0032. Module scripts may request collections; scope of "no language imposed"; module names

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0004, ADR 0030
- Amends: ADR 0011 (the sentence "No language is imposed on executors or modules")

## Context

ADR 0030 makes a module a manifest plus a JavaScript script run by an engine embedded in the core. Three points were left open (O20, O21 and a question of the module runtime specification): whether a script may ask for further collections, for example the nodes of a cluster and then the status of each node; what ADR 0011's "no language is imposed" still means for modules; and what happens when a shipped module and a third-party module carry the same name.

## Decision

- **A script may request collections, through the host** ("Oui, via l'hôte"). A host function lets the script request the collections that its own manifest declares. Each request still goes through the executor and its local policy (ADR 0017, ADR 0023).
- **"No language is imposed" holds for executors and for the part of a module that runs on a target** ("Exécuteurs + partie cible"). On the core side, a module is a manifest plus JavaScript (ADR 0030).
- **On a name collision, the shipped module wins** ("Le livré gagne"). The third-party module is refused because the name is already taken. This reserves a name; it is not an access privilege in the sense of ADR 0004.

## Consequences

- A script can still name only what its manifest declares, and the target's policy still decides.
- Open questions O20 and O21 are closed.
