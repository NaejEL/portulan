# Portulan

> A portolan is an old nautical chart of ports and routes. The name also contains "LAN".

Portulan is an open-source tool to **observe**, **know** and, later, **act on** a self-hosted infrastructure: a homelab, a small office network, a few servers.

**Status: design stage.** This repository holds the project's decisions and open questions, and a Rust workspace whose `core/` crate holds the data model and the collector output types and whose `executors/http/` crate is the reference `http` executor and whose `executors/stream/` crate is the stream receiver (it listens for pushed messages and hands them over undecoded, with no registry dependency), with the supply-chain safeguards of ADR 0013 (see [`docs/supply-chain.md`](docs/supply-chain.md)). `core/` also holds the module runtime: the manifest loader, the bounded JavaScript engine and the `portulan module test` subcommand (see [`docs/modules.md`](docs/modules.md)). `core/` also schedules collections and stores their results in PostgreSQL (see [`docs/collection-and-storage.md`](docs/collection-and-storage.md)). `core/` also has a login with local accounts, served over HTTP by `portulan serve` (see [`docs/api/auth.md`](docs/api/auth.md)).

## What it is

- **A contract plus a core that knows no service.** Everything specific (a firewall, a hypervisor, a router, a media server) is a module. Modules are activated and deactivated, and an installation without a hypervisor works.
- **An API aggregator.** Portulan does not redo what the tools it aggregates already do. It shows their data in its own interface, never through iframes.
- **Pull and push.** The core reads what a device answers, and it can also listen for what a device pushes, such as log lines or flow samples, through a receiver that opens a port only after the user has confirmed the setting. Events are kept with their time and deleted after their keeping period, and a gap in what was received is recorded rather than hidden.
- **A reference inventory.** Portulan holds the reference itself, including what the user declares, and flags drift between what is declared and what is observed. A source that cannot be reached is never confused with "nothing to report".

## The three uses

| Use | What it covers |
|---|---|
| Observe | Hardware health (memory, disk usage, temperature, SMART…) and software freshness: how far behind each firmware, OS, package, application and container image is, expressed as a duration. |
| Know | Inventory of machines, guests, services and networks, with their links, topology and dependencies. |
| Act | Notify, inform, update. Later: deploy, move, expose, migrate, replace. |

## For whom

Everyone from the enthusiast to the sysadmin. Users don't need to be expert sysadmins: the floor is opening a terminal and pasting a command.

## Where to read next

- [`docs/adr/`](docs/adr/): the decisions, one record per decision or group of decisions.
- [`docs/open-questions.md`](docs/open-questions.md): what is still open or unverified, and what would settle it.
- [`docs/glossary.md`](docs/glossary.md): the terms of the model, and the standards each one should come from.
- [`CLAUDE.md`](CLAUDE.md): the rules for AI agents working in this repository.

## Licence

[AGPL-3.0-or-later](LICENSE) (ADR 0001, ADR 0016).
