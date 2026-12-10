# Open questions

This file lists everything that is not decided (**Open**) or not checked (**Unverified**). Each entry says what would settle it. Settled entries move to an ADR and are removed from here.

Rule: nothing here may be built on as if it were decided or true (see `CLAUDE.md`).

## Open

| # | Question | Source | What would settle it |
|---|---|---|---|
| O3 | What does Portulan do that FleetPilot, Rackward, Fleetdeck, PatchMon, Proxmox Datacenter Manager, Argus (release-argus) and Pulse do not? None of them has been evaluated in depth. | Founding brief | A short evaluation of each against ADRs 0002–0008. |
| O4 | Front end: component library, chart library, topology rendering. | ADR 0012 | Compare a few candidates against "pretty and modern, responsive, live"; the maintainer chooses. |
| O5 | Tile placement: gridstack.js is in doubt (no examples, its site is not responsive), although Homarr, the maintainer's reference for tile placement, is built on it. | ADR 0012 | A small prototype or a comparison with alternatives, shown to the maintainer. |
| O6 | Sandboxing of third-party widgets in the browser. | ADR 0012, ADR 0004 | A security design reviewed by the maintainer. |
| O10 | Where does the end-of-maintenance status of a release series come from (needed to turn "a newer series exists" from information into an alert)? | ADR 0003 | A survey of sources per kind of software (vendor feeds, upstream files, end-of-life databases). |
| O11 | Which upstream source gives OPNsense's latest available version? ADR 0028 settles who fetches it: the OPNsense collector itself, with its internet access made visible. No read-only source on the firewall is known: `/api/core/firmware/info` triggers a package catalogue update, which is an action. | ADR 0003, ADR 0028, readings | Name the upstream source the collector reads and check its format. |
| O14 | How is untrusted text read from equipment handed to an AI so that it cannot steer it? ADR 0028 settles the marking: every such string travels in an envelope with a `provenance` field, and an AI always sees it as data. Still open: size limits, escaping, and how the MCP presents the envelope. | ADR 0009, ADR 0028 | A design reviewed by the maintainer. |
| O15 | Where does temperature come from on a hypervisor node without `lm-sensors`? `lm-sensors` was absent on the Proxmox node read on 8 December 2026. | Readings | Check other sources on the node (e.g. `/sys/class/thermal`, `/sys/class/hwmon`, IPMI/Redfish). |
| O18 | Front end: on a phone, does the left menu become a drawer? The prototype does this. It was recorded in ADR 0020 without being put to the maintainer, and removed from it. | ADR 0020, prototype | The maintainer's answer. |
| O19 | Front end: does light or dark follow the operating system until the user chooses? The prototype does this. It was recorded in ADR 0020 without being put to the maintainer, and removed from it. | ADR 0020, prototype | The maintainer's answer. |
| O20 | ADR 0011 says "No language is imposed on executors or modules". ADR 0030 makes JavaScript the language of the script a module carries for the core. Does ADR 0011's sentence still hold for modules, and for which parts (the part that runs on a target, the part that runs in the core)? | ADR 0011, ADR 0030 | The maintainer's answer; a new ADR if ADR 0011 changes. |
| O21 | Does a module script only transform data that executors collected (it never asks for anything), or may it also ask the core for further declared requests, for example the next page of a list or a request that depends on an earlier answer? Either way the requests go through an executor and its local policy (ADR 0017, ADR 0023). | ADR 0030 | The maintainer's answer. |
| O22 | Which specification evaluates the drift rules of ADR 0027 and produces findings? ADR 0018 requires the first version to detect the four drifts, and no specification drafted so far covers evaluation. | ADR 0018, ADR 0027 | A specification for drift evaluation, approved by the maintainer. |
| O23 | Which applications installed outside packages get a module in the first version (ADR 0026)? No specification drafted so far covers any of them. | ADR 0026 | The maintainer names them; one specification per module or group of modules. |
| O16 | The ADR 0013 supply-chain safeguards for npm and the front end are still to be done: versions pinned by hash through the lockfile, automatic dependency audit, offline build in a container with no access to the maintainer's machines or secrets, and "npm install scripts are disabled". Only the Rust side exists (`docs/supply-chain.md`). | ADR 0013 | A design for the npm side that applies the same safeguards, accepted by the maintainer. |
| O17 | What is the policy for yanked crates? `deny.toml` sets `yanked = "allow"` only as a provisional setting, because the offline audit has no registry index and cannot detect a yanked crate. Either accept this, or fetch the index in the fetch step to check yanked crates. | ADR 0013, ADR 0016, `docs/supply-chain.md` | A decision by the maintainer, recorded as an ADR. |

## Unverified

| # | Claim | Source | What would settle it |
|---|---|---|---|
| U1 | Whether the operations of ADR 0007 (expose, move, migrate, replace) are feasible on real equipment. | ADR 0007 | One operation carried out end to end on a test bench. |
| U2 | Whether the candidate standards express what Portulan needs: Redfish / ISO/IEC 30115 (hardware health, firmware and software inventory), IETF RFC 8345 (network topology), OASIS TOSCA (entities, relationships, capabilities and requirements), UCUM (units). E.g. "this service is exposed through a tunnel". Software identification standards and models for firewall rules have not been looked at. | ADR 0010 | Read each standard and map the terms of `glossary.md` onto it. |
| U3 | A shell-only executor can implement the base level (ADR 0011). A feasibility prototype passed its own tests in containers on 9 December 2026 (busybox, an OpenWrt root filesystem, dash). It has not run on real hardware. | ADR 0011, ADR 0029 | The live test on a real router that ADR 0029 requires. |
| U4 | SSH key restrictions on OpenWrt's Dropbear (`command=`, `from=`, …). A forum thread reports them filtered. | ADR 0008 | Test on a current OpenWrt release. |
| U5 | Short-lived SSH certificates on Dropbear (needed for key rotation or expiry). | ADR 0008 | Dropbear documentation and a test. |
| U6 | OPNsense's API privilege model: can a key be restricted to read-only endpoints? ADR 0029 chose the "Lobby: Dashboard" privilege with GET requests only, from documentation and source reading (`docs/research/`). Not tested on a live firewall. | ADR 0008, ADR 0029 | A test on a current OPNsense release. |
| U7 | These OPNsense endpoints come from an earlier survey and were not re-read live: `/api/diagnostics/system/systemResources`, `systemTemperature`, `systemDisk`, `systemTime`, `systemInformation`, `/api/diagnostics/cpu_usage/stream`. | Readings | Call each endpoint on a current OPNsense release. |
| U8 | Availability of domain names and trademarks for "Portulan". The name is free on crates.io, npm and PyPI, as checked on 8 December 2026. | Founding brief | A domain and trademark search. |
| U9 | The value of `/sys/class/thermal/thermal_zone0` on the OpenWrt router (the zone exists; its value was not read). | Readings | Read it. |
| U10 | Which PostgreSQL time-series extension, and is its licence compatible with AGPL-3.0 (ADR 0001)? TimescaleDB ships some features under a non-open-source licence. | ADR 0013 | Read the licences of the candidate extensions against AGPL-3.0. |
