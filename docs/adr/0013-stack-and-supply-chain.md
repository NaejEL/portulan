# 0013. Stack and supply chain

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

The code will be written with AI assistance. The maintainer fears supply-chain attacks: a trusted package pulls in a dependency that turns out to be malware. This applies to npm and crates alike.

## Decision

### Core

- The core is written in **Rust**, because a strict, verbose compiler suits AI-assisted coding.
- `unsafe` is limited, not forbidden.
- This choice holds **on condition of protection against supply-chain attacks**.

### Supply-chain policy

- Few dependencies, each one chosen deliberately.
- Versions pinned by hash through the lockfiles.
- **Dependencies are not vendored in the repository.** This was explicitly rejected.
- Automatic dependency audit.
- Builds run with no network, in a container that reaches neither the maintainer's machines nor his secrets. Dependencies are fetched beforehand into a cache that is not committed.
- npm install scripts are disabled.
- `unsafe` is denied by default. It is allowed case by case, with a written justification.

This policy reduces and confines the risk. It does not remove it.

### Formats and layout

- Messages are in **JSON**.
- The core API is **HTTP + JSON**, with a published schema.
- Live data goes over **server-sent events**.
- Storage: **PostgreSQL**. Time series are stored in the same PostgreSQL, through a time-series extension (e.g. TimescaleDB), not in a separate database.
- **One repository**, with a folder per component.

## Consequences

- Every new dependency needs a reason.
- Fetching dependencies is a separate step from building.
- The extension is not chosen yet, and its licence must be compatible with Portulan's (see `docs/open-questions.md`).
