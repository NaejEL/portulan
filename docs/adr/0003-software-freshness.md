# 0003. Software freshness

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Complemented by: ADR 0028 (each collector fetches the latest version of its own product), ADR 0038 (a dedicated version-source module stays possible; none in the first version)

## Context

Users must see at a glance how far behind their software is. Readings taken on 8 December 2026 showed that the latest available version comes from a different place for each device: the device itself, an upstream file, or no known read-only source. They also showed three distinct dates, and that no device gave all three.

## Decision

- Freshness covers four levels:
  1. firmware and operating system;
  2. packages inside containers and virtual machines;
  3. applications (the installed version against the upstream release);
  4. container images.
- For each item, Portulan shows the installed version, its date, and the latest version available **on the same release channel**. A device on a stable channel is never offered a beta or development version.
- Lag is expressed as a **duration**: the user must see at once that an application or OS is "8 months behind".
- **Release series.** Moving to a new series is not always possible. While the installed series is still maintained on the same channel, the existence of a newer series is **information, not an error**. It becomes an **alert** once the installed series is no longer maintained.
- On a lag, Portulan must display it, notify, inform (release notes, security fixes, breaking changes) and update.
- The contract carries **three dates under distinct names, each optional**:
  - publication date of the installed version;
  - installation date on the device;
  - publication date of the latest version.
- **"Not provided" is a normal state of the contract**, for any of these values.

## Consequences

- Finding the latest version is the job of a module: the device itself, an upstream source or a dedicated version-source module. The core assumes none of them.
- Lag can only be computed when the dates it needs are provided. Otherwise the interface says so instead of guessing.
- Each release series needs a known end-of-maintenance status. Where that comes from is an open question.
