# 0030. Modules: a declarative manifest, plus JavaScript run by an engine embedded in the core

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0002, ADR 0004, ADR 0005, ADR 0022
- Relation to ADR 0011 ("No language is imposed on executors or modules"): not settled. See `docs/open-questions.md`, O20.

## Context

ADR 0004 requires that a third party can add a module without recompiling Portulan, and that shipped and third-party modules have the same format. Something must turn the raw data an executor collects into what the contract carries (ADR 0028). If that code were Rust compiled into the core, every new module would need a new build of the core.

Dependency counts were measured in the pinned build image on 10 December 2026: QuickJS (crate `rquickjs` with `default-features = false`) adds 10 packages; Boa adds 135.

## Decision

- **A module is a directory.** It holds:
  - a declarative manifest, which is enough for the simple cases;
  - a JavaScript script for what the manifest cannot express, run by an engine embedded in the core;
  - tests written in JavaScript.
- **Shipped modules are written exactly like third-party modules**, with no Rust per module.
- **The engine is QuickJS.** It is bounded: a memory limit, a maximum time per script, and no access to the system. Boa was not chosen: it multiplies the number of dependencies by about thirteen (ADR 0013).
- **The core stays agnostic** (ADR 0002). In the maintainer's words (10 December 2026): if someone writes a module that brings a new fact tomorrow, the core must not have to be recompiled. The names of what a module reports are declared by the module's manifest (ADR 0005, ADR 0022). They are never a list fixed in the core.

## Consequences

- QuickJS is written in C and compiled during the build, so the build image must provide a C compiler. The pinned image has `cc`, `gcc` and `ar` (checked on 10 December 2026).
- C code inside the core leaves a residual memory-safety risk that Rust code does not have. The bounds above confine scripts; they do not remove that risk.
- A closed list in the core is acceptable only where an ADR closes it (entity types, coverage degrees, UCUM units, drift-rule operators). Everything else a module reports is named by its manifest.
- Whether a script only transforms data that executors collected, or may also ask for declared requests itself, was not put to the maintainer (`docs/open-questions.md`, O21).
