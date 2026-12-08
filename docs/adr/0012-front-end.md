# 0012. Front end

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

The front end and the dashboard are "the most important part for the user". Customisation must be possible without a machine-only page description: if a page is described only in JSON/YAML, only a machine can customise it.

## Decision

- **An empty page is not acceptable**, and a clean infrastructure must not give an empty page either.
- It is a dashboard: uncluttered, with details one click away.
- The user may shape a dashboard as a **topology**, as **simple tiles**, or as **time-series graphs** (in the style of Grafana).
- These shapes can be **mixed freely on one page**.
- A human must be able to **compose a dashboard in the interface**.
- Requirements: pretty and modern, responsive, live.
- **React**, because "that is what the most beautiful interfaces are made with". The maintainer is not a front-end developer and does not want another vanilla front end.
- **Rejected**: Web Awesome.

## Consequences

- A healthy infrastructure still needs a meaningful default view. What it shows is not decided yet.
- Still open: the component library, charts, topology rendering, tile placement (gridstack.js is in doubt), and sandboxing of third-party widgets (see `docs/open-questions.md`).
