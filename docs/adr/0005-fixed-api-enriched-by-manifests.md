# 0005. A fixed API whose content modules enrich

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Amended by: ADR 0022 (the manifest is in scope)

## Context

Nobody can predict the data and actions of every use case. In the maintainer's words: "I cannot predict the table entries of every use case." The API and the MCP must still serve whatever the active modules bring.

## Decision

- **The API is fixed. A module enriches its content, not its routes.**
- A module's manifest declares:
  - entities;
  - measures and states;
  - links;
  - actions: name, typed parameters, description.
- A generic API serves what the manifests declare, and every declared dataset can be queried through it.
- Clients (front end, MCP, third parties) send **structured queries only** (filters, sorting, aggregates), which the API validates. **Clients never send a query language such as SQL.**
- A **catalogue route** describes everything the active modules declared.
- **Common types**, defined by the contract, feed cross-module views. A module's **own types** feed its own widgets.

Compared with a read-only dashboard, three things are new: actions, entities shared between modules, and remote executors that write the data.

## Consequences

- Adding a module never adds a route. Clients and AIs discover what is available through the catalogue.
- The contract must define the common types precisely enough to drive cross-module views.
- The manifest format is out of scope for the first cycle.
