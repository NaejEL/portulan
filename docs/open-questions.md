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
| O11 | Where does OPNsense's latest available version come from? No read-only source is known: `/api/core/firmware/info` triggers a package catalogue update on the firewall, which is an action. | ADR 0003, readings | Find a read-only endpoint or upstream source, or accept the action under the target's policy. |
| O14 | How is untrusted text read from equipment handed to an AI so that it cannot steer it? | ADR 0009 | A design reviewed by the maintainer. |
| O15 | Where does temperature come from on a hypervisor node without `lm-sensors`? `lm-sensors` was absent on the Proxmox node read on 8 December 2026. | Readings | Check other sources on the node (e.g. `/sys/class/thermal`, `/sys/class/hwmon`, IPMI/Redfish). |
| O16 | The ADR 0013 supply-chain safeguards for npm and the front end are still to be done: versions pinned by hash through the lockfile, automatic dependency audit, offline build in a container with no access to the maintainer's machines or secrets, and "npm install scripts are disabled". Only the Rust side exists (`docs/supply-chain.md`). | ADR 0013 | A design for the npm side that applies the same safeguards, accepted by the maintainer. |
| O17 | What is the policy for yanked crates? `deny.toml` sets `yanked = "allow"` only as a provisional setting, because the offline audit has no registry index and cannot detect a yanked crate. Either accept this, or fetch the index in the fetch step to check yanked crates. | ADR 0013, ADR 0016, `docs/supply-chain.md` | A decision by the maintainer, recorded as an ADR. |

## Unverified

| # | Claim | Source | What would settle it |
|---|---|---|---|
| U1 | Whether the operations of ADR 0007 (expose, move, migrate, replace) are feasible on real equipment. | ADR 0007 | One operation carried out end to end on a test bench. |
| U2 | Whether the candidate standards express what Portulan needs: Redfish / ISO/IEC 30115 (hardware health, firmware and software inventory), IETF RFC 8345 (network topology), OASIS TOSCA (entities, relationships, capabilities and requirements), UCUM (units). E.g. "this service is exposed through a tunnel". Software identification standards and models for firewall rules have not been looked at. | ADR 0010 | Read each standard and map the terms of `glossary.md` onto it. |
| U3 | A shell-only executor can implement the base level (ADR 0011). | ADR 0011 | A prototype run against the test bench. |
| U4 | SSH key restrictions on OpenWrt's Dropbear (`command=`, `from=`, …). A forum thread reports them filtered. | ADR 0008 | Test on a current OpenWrt release. |
| U5 | Short-lived SSH certificates on Dropbear (needed for key rotation or expiry). | ADR 0008 | Dropbear documentation and a test. |
| U6 | OPNsense's API privilege model: can a key be restricted to read-only endpoints? | ADR 0008 | OPNsense documentation and a test. |
| U7 | These OPNsense endpoints come from an earlier survey and were not re-read live: `/api/diagnostics/system/systemResources`, `systemTemperature`, `systemDisk`, `systemTime`, `systemInformation`, `/api/diagnostics/cpu_usage/stream`. | Readings | Call each endpoint on a current OPNsense release. |
| U8 | Availability of domain names and trademarks for "Portulan". The name is free on crates.io, npm and PyPI, as checked on 8 December 2026. | Founding brief | A domain and trademark search. |
| U9 | The value of `/sys/class/thermal/thermal_zone0` on the OpenWrt router (the zone exists; its value was not read). | Readings | Read it. |
| U10 | Which PostgreSQL time-series extension, and is its licence compatible with AGPL-3.0 (ADR 0001)? TimescaleDB ships some features under a non-open-source licence. | ADR 0013 | Read the licences of the candidate extensions against AGPL-3.0. |
