# 0020. Front end: first interface choices

- Status: Accepted
- Decided by: the maintainer, 9 December 2026
- Complements: ADR 0012 (front end)

## Context

A front-end prototype was built as a single-page application: a top bar, a left navigation menu, pages, and details in a centred modal. The maintainer settled the choices it had made by guess.

## Decision

- **Navigation**: a left menu with Home, Inventory, Topology, and Versions & drift; Sources and Settings at the bottom. Collapsed on a desktop, the menu becomes a rail of icons. On a phone, it becomes a drawer.
- **Node details**: clicking a node (in the topology or elsewhere) opens a centred modal with that entity's information.
- **Services**: every service opens its own modal with its information and, when known, a link to its own administration page.
- **Home**: the "needs attention" block is fixed at the top and cannot be moved or removed. Its count is alerts plus warnings; information items are listed apart and not counted.
- **Worst state of an entity**, in this order: unreachable > alert > warning > stale > unknown > information > nothing to report > fine.
- **Palettes**: several palettes, each in light and dark, chosen by the user. **Nord** is the default on first launch. Light or dark follows the operating system until the user chooses.
- **Topology on a phone**: opens as a list; the map is one tap away.
- **Every widget is configurable**: each user chooses what each widget shows (for example which measures a hardware tile displays), not only where it sits and how large it is.

## Consequences

- The prototype is the reference for the next front-end work; it is not product code.
