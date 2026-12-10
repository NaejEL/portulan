# 0020. Front end: first interface choices

- Status: Accepted
- Decided by: the maintainer, 9 and 10 December 2026
- Complements: ADR 0012 (front end)
- Complemented by: ADR 0033 (phone menu, light or dark)

## Context

A front-end prototype was built as a single-page application: a top bar, a left navigation menu, pages, and details in a centred modal. The maintainer settled the choices it had made by guess.

## Decision

- **Navigation**: a left menu with Home, Inventory, Topology, and Versions & drift; Sources and Settings at the bottom. Collapsed on a desktop, the menu becomes a rail of icons.
- **Node details**: clicking a node (in the topology or elsewhere) opens a centred modal with that entity's information.
- **Services**: every service opens its own modal with its information and, when known, a link to its own administration page. The address of that page is discovered by a module when it can, and can be declared or corrected by the user; the declared address wins.
- **A stopped service**: an alert if the user declared that it must run, otherwise information only. The user declares it both in the service's modal and in a list in Settings.
- **A service on an unreachable host** shows its last known state, frozen, with its age.
- **A stale source** (it answers, but its data is old) is a warning, and still counts as answering.
- **Default Home content** for a new user: an "Observe" section (WAN throughput, software versions, hardware tiles, CPU) and a "Know" section (topology, sources, services, drift, inventory summary).
- **Home**: the "needs attention" block is fixed at the top and cannot be moved or removed. Its count is alerts plus warnings; information items are listed apart and not counted.
- **Worst state of an entity**, in this order: unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine. Unreachable and stale both count in "needs attention".
- **Palettes**: several palettes, each in light and dark, chosen by the user. **Nord** is the default on first launch.
- **Topology on a phone**: opens as a list; the map is one tap away.
- **Every widget is configurable**: each user chooses what each widget shows (for example which measures a hardware tile displays), not only where it sits and how large it is.

## Consequences

- The prototype is the reference for the next front-end work; it is not product code.
- Two choices of the prototype were recorded here as decisions although they were never put to the maintainer. They were removed on 10 December 2026, put to him, and are now decided in ADR 0033: the menu becoming a drawer on a phone, and light or dark following the operating system until the user chooses.
