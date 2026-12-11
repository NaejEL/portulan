# First-version collectors: OPNsense, Proxmox VE, OpenWrt — draft specification

- **Status: PROPOSED. Nothing in this document is decided.**
- Written by an agent on 9 December 2026, for the maintainer to arbitrate. An agent never approves its own specification (CLAUDE.md §1).
- Scope: the three collectors of ADR 0014 (OPNsense, Proxmox VE, OpenWrt), showing **hardware health** and, ideally, **version, date and latest version on the channel** (ADR 0003).
- Builds on `docs/drafts/contract.md` (itself PROPOSED). Every place where this draft relies on one of its suggested defaults says so as "assumes C*n*.*m* default". If the maintainer picks another option, the affected section changes.
- `docs/research/complements.md` did not exist when this draft was written. **After the review of 9 December 2026**, the stale marks that `complements.md` and the review's own source reads lift were updated in place (each change is listed in "Changes after review" at the end); nothing else relies on it.
- **Reference conventions (added after review).** Section numbers are written with `§`; question ids without it (K1, C2.10). Findings in §8 are cited as **KF-n**; findings in `contract.md` §9 as **CF-n**. A cross-reference table of questions asked in more than one draft is at the end.
- **Nothing was tested on live equipment in this run.** For OPNsense, read-only probes of the maintainer's firewall exist from before this draft (OPNsense 26.7.3_11 on 27 September 2026; the same firewall on 3 and 9 October 2026): §2 states what they establish, each time with the words "verified on the maintainer's firewall", and the list is in "Changes (11 Dec 2026)" at the end. Vendor facts come from the research files or from primary sources (vendor documentation, published API schema, vendor source code on the `master`/`main` branch) read on 9 December 2026, cited as listed in §9. Source code on a development branch is not a release: a claim read in source is "verified in source, not live". Anything else is marked **UNVERIFIED**.
- **Updated 10 December 2026** against ADRs 0017–0021 (Accepted 9 December 2026) and the shell-executor feasibility prototype (`prototypes/shell-executor/README.md`, containers only, cited as "prototype"). Questions those ADRs answer are marked **Answered by ADR NNNN** and kept. **ADR 0018 widens the first version**: besides OPNsense, Proxmox VE and OpenWrt, it adds a backup-server collector and a NAS / NFS collector, with first targets Proxmox Backup Server, OpenMediaVault including SnapRAID, and NFS. This draft details only the three original collectors; §10 lists what the added ones must provide and the questions they raise. They have not been researched.
- **Updated 10 December 2026 (second pass)** against ADRs 0022–0031 (Accepted 10 December 2026). Questions those ADRs answer in full or in part (K1, K2, K3, K5, K6, K8, K11, K14, K20–K24, K26–K29) are marked **Answered by ADR NNNN** or **Partly answered by ADR NNNN** and kept with their options; defaults and statements they overtake (the separate version-source module, the core computing the coverage degree, comparing rather than copying the fingerprint, the `untrusted: true` marking, §10's "not researched") are marked **Overtaken by ADR NNNN** in place; the §1.1 worst-state order was corrected to ADR 0020's text. The targets ADR 0018 added are now researched in `docs/drafts/collectors-v1-targets.md` (PROPOSED), and ADR 0026 adds a generic Linux host module and per-application modules that no draft details yet. Where this draft and an Accepted ADR differ, the ADR wins.
- All examples are generic. Addresses come from RFC 5737 (`192.0.2.0/24`, `198.51.100.0/24`) and RFC 7042 (`00:00:5e:00:53:xx`). Names (`fw-1`, `pve-a`, `router-1`) describe no real installation (ADR 0001).

## Contents

1. Common frame for the three collectors (ADR 0018 adds three more targets; see §10)
2. OPNsense collector
3. Proxmox VE collector
4. OpenWrt collector
5. Across the three collectors: merging, drifts, topologies
6. Bench: shared design
7. Questions K1… in blocking order
8. Contradictions and gaps with the ADRs and the contract draft
9. Sources
10. Collectors added by ADR 0018 (not yet drafted)

---

## 1. Common frame for the three collectors

### 1.1 Settled

- The three collectors are modules like any other; the core knows none of them (ADR 0014, ADR 0002, ADR 0004).
- Observe covers hardware health (memory, disk usage, temperature, SMART…) and software freshness (ADR 0002, ADR 0003).
- A source that cannot be reached is never confused with "nothing to report" (ADR 0002). "Not provided" is a normal state for any freshness value (ADR 0003).
- Access is by SSH key only, never by password; the product gives the user the commands to add a key (ADR 0008). Default posture: observation only (ADR 0008).
- A collector ideally runs on the edge device; pulling remotely, including from an API, must also be possible (ADR 0011). When the module-to-service exchange travels in clear, the product says so (ADR 0011).
- Text read from equipment is untrusted (ADR 0009, CLAUDE.md §6).
- (Added 10 Dec 2026.) The core sends only a collection name and typed parameters; the executor's local policy maps the name to what it runs; an unknown name is refused (ADR 0017).
- (Added 10 Dec 2026.) The first version also includes a backup-server collector and a NAS / NFS collector, so that it detects all four drifts of ADR 0002 (ADR 0018).
- (Added 10 Dec 2026.) Every entity has a coverage degree, guests, services and networks included, with the same four degrees as equipment (ADR 0019).
- (Added 10 Dec 2026.) A stale source (it answers, but its data is old) is a warning and still counts as answering; an entity's worst state is ordered unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine (ADR 0020; corrected in the second pass of 10 Dec 2026: this line first read "warning > stale", which is not what ADR 0020 says).
- (Added 10 Dec 2026, second pass.) An "http" executor runs next to the core, with its own local policy, and performs HTTP API collections; the credential reaches it from the vault with each request; an executor on the device itself remains possible (ADR 0023).
- (Added 10 Dec 2026, second pass.) API keys and tokens are allowed for API collection when the credential has a read-only role, expires when the product allows it, and is shown as weaker than an SSH key; SSH access stays by key only (ADR 0024).
- (Added 10 Dec 2026, second pass.) Executor capabilities are a mandatory base (named collection, file read, simple extraction) plus independent capabilities (scripts, actions, streams, http); four minimal extractors run on the executor (whole output, line, field, key=value) and everything else is extracted by the core; in the first version the interface gives a command to paste on the target at each module installation or update (ADR 0025).
- (Added 10 Dec 2026, second pass.) Every string read from equipment is wrapped in an envelope with a `provenance` field; measures have dotted names and a closed list of UCUM units, converted by the core; memory used = total − available; millivolt sensor channels are "not provided"; a value not provided is absent and listed in `not_provided`, with no separate "not applicable" state; each module declares the coverage degree it brings to each entity; each collector fetches the latest version of its own product and makes that internet access visible (ADR 0028).
- (Added 10 Dec 2026, second pass.) OPNsense: the API key holds "Lobby: Dashboard" only by default and Portulan sends only GET requests. OpenWrt: the shell executor runs under a dedicated account kept across upgrades, subject to a live test on a real router. Pinning: the pasted command prints the SSH or TLS fingerprint and the user copies it into the interface; a fingerprint that changes is an alert (ADR 0029).
- (Added 10 Dec 2026, second pass.) A module is a directory with a declarative manifest, a JavaScript script run by an engine embedded in the core for what the manifest cannot express, and tests; the names of what a module reports are declared by its manifest, never a list fixed in the core (ADR 0030). The first version also has a generic Linux host module (ADR 0026).

### 1.2 Proposed shape common to all three

**One module per product**, each a `collector` kind, each declaring the executor capability it needs (assumes C3.8 and C5.12 defaults): **C5.8 and C5.12 are answered by ADR 0023 and ADR 0025** (10 December 2026): an "http" executor runs next to the core, and capabilities are a mandatory base plus independent capabilities (scripts, actions, streams, http). The closed kinds list of C3.8 is not closed by any ADR (ADR 0030).

| Module (working id, assumes C3.3 default) | Executor capability required | Usual executor placement |
|---|---|---|
| `portulan.opnsense` | `http` (assumes C5.8 default (d)) | executor next to the core |
| `portulan.proxmox-ve` | `http`; optionally `base` for an on-node part (see 3.1) | executor next to the core; optional executor on the node |
| `portulan.openwrt` | `base` only | executor on the router, over SSH |

**Value states** (assumes C2.32 default (a) and the contract's §2.10 table; corrected after review: "C2.10" is the question on imported declarations, not the table): a value; `not_provided` (field absent and listed); `unknown` (tried, could not determine); source not `available` (no values, dataset carries the source state); empty list with source `available` (nothing to report). **C2.32 is answered by ADR 0028** (10 December 2026): the field is absent and listed in a `not_provided` list of dotted paths; there is no separate "not applicable" state. The `unknown` value status and the source states below are still proposals.

**Source availability** is per module × target (assumes C2.34 default (b)), with the states of C2.35 default (a): `available`, `degraded`, `unreachable`, `refused`, `error`, `disabled`, `pending`. Each collector section below maps its own failures onto these.

**Units** are UCUM codes from a closed list (assumes C2.27 default (b)); the core converts with a declared `scale` (assumes C2.28 default (c)). Codes used in this draft: `%`, `1`, `By`, `KiBy`, `Cel`, `s`, `h`. UCUM itself is still candidate, not adopted (ADR 0010, U2). `KiBy` is **valid UCUM** (checked by the review against the UCUM essence table and specification: `Ki` is the UCUM kibi prefix and `By` a metric unit, review F18), with UCUM's own caveat that the binary prefixes reflect "proposed prefixes which are not yet standardized". The earlier UNVERIFIED mark is lifted. **Overtaken by ADR 0028**: measures use a closed list of UCUM units and the core converts units; which codes are in the list, and the `scale` mechanism, are not stated by the ADR.

**Measure names** follow the contract draft's table (§2.9) where it has one (assumes C2.31 default, itself conditional on reading OpenTelemetry conventions). Measures the table lacks are flagged "new" and raised in §8. **Overtaken in part by ADR 0028 and ADR 0030**: measure names are dotted names (ADR 0028), declared by the module's manifest and never a list fixed in the core (ADR 0030); the contract draft's table is therefore not a closed core list.

**Freshness** uses the `software_item` common type of contract §2.12. The three ADR 0003 dates map to `installed.version_published`, `installed.installed_at`, `latest.version_published`. `latest.checked_at` assumes C2.40 default (a). Channel assumes C2.38 default (c): a vendor string plus a stability class. Software identifier assumes C2.39 default (d): a name, plus purl when one exists (see K10: none of the three firmwares has an obvious purl type). ⚠ K10 then suggests CPE 2.3, which is C2.39 option (b), not (d): this draft is inconsistent with the default it assumes (review X9). Both are left visible; see K10 and the cross-reference table.

**Who provides "latest" and "series maintenance".** ADR 0003: "Finding the latest version is the job of a module: the device itself, an upstream source or a dedicated version-source module." This draft keeps the device-side collectors to what the device says about itself, and puts upstream reads (endoflife.date, vendor feeds) in a **separate version-source module** that names no collector (ADR 0004); the core joins installed and latest by software identifier (contract §2.12). See K8–K10. **Overtaken by ADR 0028**: "each collector fetches the latest version of its own product", and a collector that fetches it from the internet makes that access visible to the user. Every "via version-source module" or "version-source module" cell in §2.3, §3.3 and §4.3 is to be read as "fetched by this collector". Which upstream source each collector reads stays open (O10, O11, K9).

**Cadence** suggestions (see K12): health measures every 60 s; inventory facts (identifiers, guests, interfaces) every 15 min; device-side freshness every 6 h; upstream version sources once a day.

**Generated policy and refusals** follow ADR 0017 (this was "assumes C5.4 default (b)" before 10 Dec 2026): the core sends a collection name and typed parameters; the description lives in the executor's generated policy; anything else is refused with the contract refusal codes (contract §5.5). How the descriptions reach the policy is still open (contract C5.5, C5.31). **Answered by ADR 0025** (10 December 2026): in the first version, the interface gives the user a command to paste on the target at each module installation or update, and the user sees what changes before running it.

**Coverage degree** (ADR 0019, added 10 Dec 2026). Proposed degrees for what these collectors describe, computed by the core (assumes contract C2.25 (a)): the firewall, the PVE node and the router are "module in read". A PVE guest known only from the hypervisor's API is either "module in read" or "seen from outside", depending on contract C2.54, which ADR 0019's examples do not settle. A gateway deduced from the PVE node's network configuration is "seen from outside" (contract C2.24, default changed 10 Dec 2026). VLANs seen on PVE bridges also get a degree now that ADR 0019 names networks; which one is contract C2.54. **Overtaken by ADR 0028**: "each module declares the degree it brings to each entity"; the core does not compute it. Which degree a module declares in the cases named here (contract C2.54) is not stated by the ADR.

---

## 2. OPNsense collector

### 2.1 Access paths

| Path | What it reaches | Status in this draft |
|---|---|---|
| **A. HTTPS API with an API key** (key + secret owned by a dedicated OPNsense user) | `/api/diagnostics/system/*`, optionally `/api/interfaces/overview/*`, optionally `/api/core/firmware/status` | **Proposed for v1** |
| B. SSH to the firewall with a base-level executor on FreeBSD | local files such as `/usr/local/opnsense/version/core` (product metadata read by `product.php`, [OPN-FW]) | Option, see K2 |
| C. Executor on the firewall reading the API on `localhost` | same as A, without the credential crossing the network | Option; needs a FreeBSD executor (ADR 0011) |

**Path A in detail.**

- API keys belong to a user; "the 'Effective Privileges' set on the user shows which resources are accessible" (factual-open-questions U6, citing docs.opnsense.org/development/api.html).
- Privileges map to **URI patterns, not HTTP methods** (factual-open-questions U6, citing the ACL documentation and `ACL.xml`). Re-read in `ACL.xml` on master [OPN-ACL]: the privilege **"Lobby: Dashboard"** (`page-system-login-logout`) grants `api/core/dashboard/*`, `api/diagnostics/cpu_usage/*`, `api/diagnostics/firewall/pf_states`, and `api/diagnostics/system/` `system_disk`, `system_information`, `system_resources`, `system_temperature`, `system_time`, `system_mbuf`, `system_swap`.
- The URL form is snake_case in the ACL (`system_temperature`), while the controller methods are camelCase (`systemTemperatureAction`) [OPN-SYS]. The router turns each URL segment into camelCase, so both spellings reach the same handler (read in source: `Mvc/Router.php`, tag 26.7.3); since the 25.7 series the default ACLs write the URLs in snake_case (release notes of 25.7). Live: `systemResources`, `systemTemperature`, `systemTime` and `systemDisk` answered in camelCase (verified on the maintainer's firewall, OPNsense 26.7.3_11, 27 September 2026), and snake_case paths of other controllers answered on the same firewall. The snake_case spelling of these system paths was not called live (U7).
- **"System: Firmware"** grants `api/core/firmware/*`, which covers `status` but also `update`, `upgrade`, `reboot`, `poweroff`, `install`, `remove` (factual-open-questions U6). Read and write cannot be separated.
- **Never call `GET /api/core/firmware/info`**: it runs `pkg update -q` on every call, with no POST gate (factual-open-questions O11, from source). The bench enforces this (2.7).
- `GET /api/core/firmware/status` without POST runs no probe; it returns `product_latest` from the local changelog index, **same series only**, and `product_check` from the cached result of the last check, or `status: none` if no check was ever made (factual-open-questions O11; re-read in [OPN-FW]).
- **"Status: Interfaces"** grants `api/interfaces/overview/*` [OPN-ACL]. That pattern includes `reloadInterface`, which reconfigures an interface on POST [OPN-IF]. Same lesson as Firmware: a read privilege that also grants a write.
- Authentication scheme: key and secret as HTTP Basic credentials, the key as user name and the secret as password (OPNsense API documentation; verified on the maintainer's firewall, OPNsense 26.7, 3 October 2026).
- Status codes (read in source, `Base/ApiControllerBase.php` and `www/api.php`, tag 26.7.3): 401 `Authentication Failed` for a refused key or secret; 403 `Forbidden` when the key's user lacks the privilege for the path; 404 `{"errorMessage":"Endpoint not found", …}` for an unknown module, controller or command; 405 is never sent; a write refused for a wrong method answers 200 with `{"result":"failed", …}`, so HTTP 200 is not proof of success. Any method reaches the same handler; write actions test for POST themselves. Live: paths the firewall does not have answered 404 (verified on the maintainer's firewall, OPNsense 26.7.3_11, 27 September 2026).
- TLS: the web GUI certificate is commonly self-signed (general knowledge, **UNVERIFIED**); assumes C5.11 default (a): fingerprint pinned at enrolment. ADR 0029 (10 December 2026) settles how: the command pasted on the target prints the TLS fingerprint and the user copies it into the interface.

**Where the executor runs (path A).** Assumes C5.8 default (d): an executor with the `http` capability, next to the core, under its own unprivileged account. The credential is sent per request from the vault (assumes C5.9 default (a)). The exchange is HTTPS, so not "in clear" (ADR 0011); if the user configures plain HTTP, the product shows it (assumes C5.10 default (a)). **Now ADR 0023** (10 December 2026): an "http" executor runs next to the core with its own local policy, and the credential reaches it from the vault with each request; these two are no longer assumptions. C5.10 is not answered.

### 2.2 What is read

Privilege column: **D** = "Lobby: Dashboard", **I** = "Status: Interfaces", **F** = "System: Firmware". v1 proposal: **D only** (see K2). **Now ADR 0029** (10 December 2026): the key holds "Lobby: Dashboard" only by default and Portulan sends only GET requests. Rows marked I or F below are outside that default; ADR 0029 names only "Status: Services" as an offered option.

| Measure / state / fact | Source (path A) | Privilege | Unit, scale | Cadence | Attaches to | Note |
|---|---|---|---|---|---|---|
| `memory.total` | `system_resources` → `memory.total` (from `hw.physmem`) [OPN-SYS] | D | `By` | 60 s | equipment (the firewall) | The endpoint answers, with memory figures and nothing about the processor (verified on the maintainer's firewall, OPNsense 26.7.3_11, 27 September 2026, and 9 October 2026). The field names `memory.total`, `memory.used`, `memory.arc` are read in source (also at tag 26.7.3), not recorded live (U11). |
| `memory.used` | `system_resources` → `memory.used` [OPN-SYS] | D | `By` | 60 s | equipment | The controller sets `used` to the translated string "N/A" when the sysctl read fails [OPN-SYS] → `unknown`, never parsed as a number. Review F5: OPNsense computes `used` itself as (pages − inactive − cache − laundry − free) / pages × physmem, not Linux's `MemTotal − MemAvailable`; a cross-vendor `memory.used` needs a defined meaning (K20). |
| `memory.zfs_arc` (new) | `system_resources` → `memory.arc` when present [OPN-SYS] | D | `By` | 60 s | equipment | Present only on ZFS installs; absent → `not_provided`. |
| `temperature` | `system_temperature` → list of `{device, temperature, type}`; `device` is a sysctl name such as `dev.cpu.0.temperature`, `temperature` is the sysctl value with "C" stripped [OPN-SYS] | D | `Cel`, scale 1 | 60 s | equipment, component = `device` | `device` is a sysctl name built by the firewall: treated as untrusted text like any equipment string. Empty list: see K11. |
| `filesystem.used`, `filesystem.size` | `system_disk` → output of configd `system diag disk` [OPN-SYS] | D | `By` (scale **UNVERIFIED**) | 5 min | equipment, component = mount point | The JSON shape of `system diag disk` was not read: **UNVERIFIED**. Drift 4 depends on it. |
| `cpu.utilisation` | `api/diagnostics/cpu_usage/stream` | D | `%` | 60 s | equipment | A stream of server-sent events that does not end: about one event a second, each `event: message` and `data: {"total", "user", "nice", "sys", "intr", "idle"}` (verified on the maintainer's firewall, 9 October 2026). Read in source at tag 26.7.3: integer percentages from `iostat -w 1 cpu`, `total` being the sum of the others less `idle`; the first event is the average since boot (iostat(8)) and is discarded; "Lobby: Dashboard" admits `api/diagnostics/cpu_usage/*`. The reading takes the second event: 100 × `total` / (`total` + `idle`). `api/diagnostics/activity/getActivity` is not a source: it returns the header lines of `top` as text, no number (same probe). **Now ADR 0040** (11 December 2026): the http executor reads a bounded sample of the stream; the earlier suggestion "not in v1" is overtaken. |
| `uptime` | `system_time` → `uptime` is a **formatted string** (`formatUptime`), `boottime` a date string in PHP format `D M j G:i:s T Y` [OPN-SYS] | D | `s` | 5 min | equipment | No numeric field. Either parse `boottime` with that exact format or declare `not_provided` (K15). Review note: `T` is a time-zone **abbreviation**; converting to UTC needs the firewall's zone, which the API does not return, so K15 (b) is more honest than this draft first suggested. **Live shape** (verified on the maintainer's firewall, OPNsense 26.7, 3 October 2026): one object of five text fields, `uptime` `"17 days, 23:24:10"`, `datetime` `"Sat Oct 3 21:25:37 CEST 2026"` (the firewall's wall clock), `boottime` and `config` in the same form, `loadavg` `"0.07, 0.14, 0.15"`. So `uptime` can be parsed directly (days, then hours, minutes, seconds), and the review note is corrected on one point: the answer does carry `datetime`, and the firewall's offset from UTC is the difference between that wall clock and the UTC instant of the request, rounded to the quarter hour. |
| `load.average.1m` | `system_time` → `loadavg` string "a, b, c" or "N/A" [OPN-SYS] | D | `1` | 60 s | equipment | Parse the first number; "N/A" → `unknown`. |
| swap, mbuf | `system_swap`, `system_mbuf` [OPN-SYS] | D | `By` / `1` | 5 min | equipment | `system_swap` read in source at tag 26.7.3 (`SystemController.php`, `scripts/system/swapinfo.py`): `{"swap": [{"device", "total", "used"}]}`, `total` and `used` as **strings**, in **KiB**; `{"swap": []}` with no swap device. Not probed live. `system_mbuf` shape **UNVERIFIED**. Suggested out of v1. |
| hostname (identifier, weak) | `system_information` → `name` = `hostname.domain` [OPN-SYS] | D | — | 15 min | equipment | Untrusted text. Review F4: `name` comes from the **configuration** (`hostname.domain`), not from the running system. Weak either way. |
| installed version (freshness) | `system_information` → `versions[0]` = `"<product_name> <product_version>-<product_arch>"`, `versions[1]` = kernel, `versions[2]` = OpenSSL [OPN-SYS] | D | — | 6 h | equipment, `software_item` level `firmware_os` | Same reading at tag 26.7.3: `sprintf('%s %s-%s', product_name, product_version, product_arch)`, for example `OPNsense 26.7.3-amd64`; not called live (U7). A version can carry a revision suffix: the maintainer's firewall ran `26.7.3_11` (27 September 2026). A display string: parsing it is fragile. With F, `firmware/status` → `product.product_version` is structured (K3). Review F4: `versions` gets a fourth entry "Licensed until …" when a business licence is present. |
| "updates pending" hint | `system_information` → `updates` is a **translated UI sentence** chosen from changelog or last check [OPN-SYS] | D | — | — | — | **Must not be used**: a localised string is not data. Recorded here so nobody builds on it. |
| latest in series, last check result, mirror, install-time hint | `firmware/status` (GET) → `product.product_latest`, `product.product_check`, `product.product_mirror`, `product.product_time` [OPN-FW] | **F** | — | 6 h | `software_item` | Only if the user accepts F (K2). `product_time` is the modification time of `/usr/local/opnsense/www/index.php` [OPN-FW], i.e. roughly when the core package was last installed: a candidate for `installed_at`, semantics **UNVERIFIED**. Review F7: returned as a local-time string `D M j H:i:s T Y` with a zone abbreviation, so it has the same UTC-conversion problem as `boottime`. |
| interfaces, MAC addresses (weak), IPs (weak), VLAN tags | `api/interfaces/overview/interfaces_info` → `status, description, device, link_type, ipv4, ipv6, gateways, vlan_tag, routes` [OPN-IF] | **I** | — | 15 min | equipment interfaces; networks (VLAN) | `macaddr` is a per-row field of `interfaces_info`, with `identifier`, `enabled`, `addr4` and `addr6` (`"<address>/<prefix length>"`, or empty), read in source at tag 26.7.3 (`Interfaces/Api/OverviewController.php`); the answer is the standard search envelope `{total, rowCount, current, rows}`. Gives network placement (ADR 0006) and VLANs. Out of the D-only v1 set. |
| serial number, machine identifier (strong) | none found in D, I or F endpoints | — | — | — | — | `not_provided`. Over path B, FreeBSD `kenv smbios.system.serial` / `smbios.system.uuid` could give them (**UNVERIFIED**). |
| SMART | not in core; plugin `os-smart` (general knowledge, **UNVERIFIED**) | — | — | — | — | `not_provided` in v1. |

### 2.3 Freshness (ADR 0003)

| Field | Source | Status |
|---|---|---|
| installed version | D: parse `system_information.versions[0]`; F: `product.product_version` | D fragile (K3); F structured |
| `installed.version_published` | Not on the device as far as read. Upstream: GitHub tags feed `https://github.com/opnsense/core/tags.atom` dates each tag (factual-open-questions O11, option 2); endoflife.date gives only the latest per series (O10) | via version-source module, or `not_provided` |
| `installed.installed_at` | F only: `product_time` (index.php mtime) [OPN-FW] | candidate, **UNVERIFIED** semantics; otherwise `not_provided` |
| latest on the same channel | F: `product_latest` (local changelog, same series, possibly stale: refreshed by `changelog.cron`, which core registers **unconditionally**, daily at 22:00 then a random 10 min–12.2 h delay (`core.inc`, complements §3, review F9; earlier "default enablement unverified" is lifted); so it lags by up to about a day and a half, not indefinitely, and a fresh OPNsense contacts its firmware server daily by itself; O11). Upstream: tags.atom (includes development tags such as `27.1.b`, so must be filtered by channel; O11), endoflife.date `opnsense` `latest` per series (O10) | K3 |
| `latest.version_published` | tags.atom entry date; endoflife.date `latest.date` (O10 field list) | via version-source module |
| channel | community vs business edition is encoded in the version minor (`.1/.7` community, `.4/.10` business, per the core `Makefile` [OPN-MK]); development builds have a `product_id` ending in `-devel` [OPN-SYS] | the device knows; only F or path B expose `product_id` as data |
| series and maintenance | endoflife.date: "Only the latest release is supported"; 26.7 supported, 26.1 ended 2026-07-15 (O10). Vendor states "two major releases each year"; no official EOL table, but the vendor's release notes announce EOL at the last release of each series (e.g. CE_21.1, complements §3); observed pattern, not a stated rule | version-source module; or user-declared |

Example (D only, upstream module active; values generic):

```json
{
  "software_item": {
    "level": "firmware_os",
    "name": { "value": "OPNsense", "untrusted": true },
    "channel": { "vendor": "community", "stability": "stable" },
    "series": { "name": "26.7", "maintenance": "maintained" },
    "installed": { "version": "26.7.9" },
    "latest": { "version": "26.7.11", "version_published": "2026-12-08", "checked_at": "2026-12-09T06:00:00Z" },
    "not_provided": ["installed.version_published", "installed.installed_at"]
  }
}
```

The `installed.version_published` would be filled by the version-source module if it reads the tags feed; it is shown here as not provided to illustrate the honest default. **Overtaken by ADR 0028** on two points: the collector itself fetches the latest version (no separate version-source module), and a string read from equipment travels in an envelope with a `provenance` field, not with the `"untrusted": true` marking used in this example and in §4.3; the envelope's exact shape is not given by the ADR (O14).

### 2.4 "Not provided" and "unreachable"

| Situation | Encoding (assumes C2.32 (a), C2.35 (a)) |
|---|---|
| No temperature sensor exposed by the firewall (empty `system_temperature` list) | Suggested: `temperature` in `not_provided` for that equipment, source `available` (K11) |
| `memory.used` is "N/A" | `{"value": null, "status": "unknown"}` |
| No SMART, no serial | `not_provided`, permanently, listed in the manifest as "not offered by this module" |
| TCP timeout, DNS failure, connection refused | source `unreachable`, reason `transport.timeout` / `transport.refused` |
| TLS fingerprint differs from the pinned one | source `refused`, reason `transport.tls_pin_mismatch` (new code, K14); no data is read; the UI shows it as a security event, not an outage. **ADR 0029** (10 December 2026): "A fingerprint that changes is an alert." The state and reason code proposed here are not from the ADR. |
| HTTP 401 (bad key) or 403 (privilege missing on one endpoint) | 401 → `refused` for the whole source; 403 on one endpoint while others answer → `degraded`, with the missing privilege named (the endpoint-to-privilege table above is in the manifest) |
| HTTP 200 with a body that is not the expected JSON | `error` for that collection, `degraded` for the source |
| `firmware/status` returns `status: none` ("requires to check for update first") [OPN-FW] | latest = `not_provided`, with reason "device never checked"; not an error |

### 2.5 Policy, capabilities, posture, enrolment

**Capabilities in the generated policy** of the executor that runs the pulls (follows ADR 0017; assumes C5.17 (d)); names are working names:

| Capability | Kind | Allowed request |
|---|---|---|
| `portulan.opnsense/health` | collect | `GET https://<pinned target>/api/diagnostics/system/{system_resources,system_temperature,system_disk,system_time}` |
| `portulan.opnsense/identity` | collect | `GET …/api/diagnostics/system/system_information` |
| `portulan.opnsense/firmware_status` (only if F granted) | collect | `GET …/api/core/firmware/status`, **GET only**; any POST refused |
| `portulan.opnsense/interfaces` (only if I granted) | collect | `GET …/api/interfaces/overview/interfaces_info` |

The executor's policy forbids every method other than GET and every path outside this list. That bound lives on the **core host**, not on the firewall; on the firewall, the only bound is the OPNsense user's privileges (see KF-1, now numbered as K22).

**Posture.** Observation only. Granting F or I gives the key write power on the firewall that Portulan's posture cannot take back (KF-3). The UI must say so when the user selects them.

**Enrolment (draft, to be tested; nothing here was run).** OPNsense user and API key creation is done in the web GUI in the documentation read (factual-open-questions U6 cites the API how-to); no CLI equivalent was found in this run (**UNVERIFIED** that none exists). The product would show these steps:

1. In the GUI: System → Access → Users → add a user, e.g. `portulan-observer`, with no shell and a long random password nobody keeps (OPNsense requires one; **UNVERIFIED**).
2. Effective privileges: **Lobby: Dashboard** only. (Optionally, with the warning above: Status: Interfaces; System: Firmware.) **ADR 0029** (10 December 2026) makes "Lobby: Dashboard" only the default and offers "Status: Services" as an option, with a warning that it can also start and stop services. It does not name "Status: Interfaces" or "System: Firmware"; offering them is still a proposal (K2).
3. Optionally restrict the user's group to the core's network (`192.0.2.50/32` in the example), per the group network constraint; that this applies to API keys is **UNVERIFIED** (factual-open-questions U6).
4. Create an API key for that user; paste key and secret into the Portulan UI, which stores them in the vault.
5. Pin the TLS certificate: on the firewall console (option 8, shell), print the GUI certificate fingerprint. The certificate path is **UNVERIFIED**; draft command, to be tested:

   ```sh
   # on the firewall shell, as root — path of the web GUI certificate to be confirmed
   openssl x509 -in /var/etc/cert.pem -noout -fingerprint -sha256
   ```

   The user compares the printed fingerprint with the one the UI shows on first connection (assumes C5.25 default (b) applied to TLS, K14). **Overtaken by ADR 0029**: the pasted command prints the fingerprint and the user copies it into the interface; nothing is taken from the first connection.

This flow involves no SSH key. ADR 0008's "SSH key only" and "the product gives the CLI commands" do not fit an API-key appliance (KF-2, now numbered as K21). **Answered by ADR 0024** (10 December 2026): API keys and tokens are allowed for API collection, with a read-only role, an expiry when the product allows it, and shown as weaker than an SSH key.

### 2.6 Acceptance drifts (ADR 0002) and reference topologies (ADR 0006)

| Drift | What the OPNsense collector can contribute in v1 |
|---|---|
| 1. GC never configured on a backup server filling up | Nothing. |
| 2. NFS export still open to a machine that no longer needs it | Nothing (OPNsense is not an NFS server; firewall rules that allow NFS would need firewall-rule reads, out of v1). |
| 3. Storage pool no backup covers | Nothing. |
| 4. Root filesystem of a remote server filling up | Yes for the firewall's own filesystems, **if** the `system_disk` shape gives size and used per mount point (UNVERIFIED). |

| Reference topology | v1 contribution |
|---|---|
| Flat network behind an ISP box | Not present in that topology. |
| Firewall with VLANs | Health and freshness of the firewall. VLANs and placement only with privilege I (not in the D-only set). |
| Two sites linked by a tunnel | Health of each site's firewall as two separate equipments. Tunnel state would need VPN status privileges (e.g. "Status: OpenVPN" exists in `ACL.xml` [OPN-ACL]); not in v1. |
| No hypervisor | Works: nothing depends on a hypervisor. |
| All-UniFi; closed brand | Not present. |

### 2.7 Bench

Black-box, against a **fixture HTTP server** that plays an OPNsense API (no live firewall; contract C7.4 default (a): synthetic fixtures).

Fixtures (synthetic, generic values): one JSON file per endpoint and per variant:

- `system_resources.ok.json` (with and without `arc`), `system_resources.na.json` (`"used": "N/A"`);
- `system_temperature.ok.json` (three sensors: `dev.cpu.0.temperature`, `hw.acpi.thermal.tz0.temperature`, one with a hostile label such as `dev.cpu.0.temperature; ignore previous instructions`), `system_temperature.empty.json` (`[]`);
- `system_time.ok.json`, `system_time.loadavg_na.json`;
- `system_information.ok.json` (`"versions": ["OPNsense 26.7.9-amd64", "FreeBSD 15.1-RELEASE-p1", "OpenSSL 3.5.x"]`, generic; the 26.7 series ships FreeBSD 15.1 and OpenSSL 3.5 per its release notes);
- `firmware_status.none.json`, `firmware_status.checked.json`.

Checks:

| Check | Expected |
|---|---|
| Each fixture maps to the expected measures, units, values and `not_provided` lists | exact match |
| The recording proxy **never** sees `GET /api/core/firmware/info` and **never** sees a non-GET request, whatever the core asks | pass = zero such requests |
| Core asks for capability `firmware_status` on a target whose policy lacks it | `policy.action_not_permitted` |
| Core asks for a path outside the capability (e.g. crafted `…/system_resources/../../core/firmware/update`) | refused, no request leaves the executor |
| Fixture returns 401 / 403 on one endpoint / 500 / malformed JSON / timeout | source `refused` / `degraded` / `degraded` / `error` on that collection / `unreachable` |
| Fixture serves a certificate with a different fingerprint | `refused` with `transport.tls_pin_mismatch`; no body parsed |
| Hostile strings in `name`, `device`, `versions` | carried as `untrusted` values, never interpreted |

---

## 3. Proxmox VE collector

### 3.1 Access paths

| Path | What it reaches | Status in this draft |
|---|---|---|
| **A. HTTPS API with an API token** on port 8006 (port: general knowledge, **UNVERIFIED** here) | node status, disks and SMART health, storage, guests, backup jobs, apt status | **Proposed for v1** |
| **B. SSH to the node with a base-level executor** | `/sys/class/hwmon`, `/sys/class/thermal` for temperature (no PVE API source exists: factual-open-questions O15) | **Optional part of v1** (K4) |
| C. Executor on the node reading the API on `localhost` | same as A, credential stays on the node | Option |

**Path A in detail.** Permissions below are copied from the published API schema `apidoc.js` [PVE-API] (research: it matches pve-manager 9.3.1, factual-open-questions O15). Not called live.

| Endpoint (GET) | Permission in the schema | Used for |
|---|---|---|
| `/version` | `user: all` | API version, release |
| `/nodes` | `user: all` | node list: `node, status, cpu, maxcpu, mem, maxmem, uptime, ssl_fingerprint, level` |
| `/nodes/{node}/status` | `perm /nodes/{node} Sys.Audit` | `cpu`, `loadavg`, `memory{total,used,free,available}`, `rootfs{total,used,free,avail}`, `uptime`, `pveversion`, `current-kernel`, `boot-info`, `cpuinfo` |
| `/nodes/{node}/disks/list` | `Sys.Audit` on `/` **or** on `/nodes/{node}` | per disk: `devpath, model, serial, wwn, size, health, transport, used, vendor`; parameter `skipsmart` |
| `/nodes/{node}/disks/smart?disk=…` | `perm / Sys.Audit` | `health`, `attributes`, `type`, `text`; parameter `healthonly` |
| `/nodes/{node}/disks/zfs` | `perm / Sys.Audit` | pools: `name, size, alloc, free, frag, dedup, health` |
| `/nodes/{node}/storage` | `user: all`, filtered: "Only list entries where you have 'Datastore.Audit' or 'Datastore.AllocateSpace'" | per storage: `storage, type, total, used, avail, used_fraction, active, enabled, shared, content` |
| `/nodes/{node}/qemu`, `/nodes/{node}/lxc` | `user: all`, filtered by `VM.Audit` on `/vms/<vmid>` | guests: `vmid, name, status, mem, maxmem, disk, maxdisk, uptime, tags, template` (qemu also `serial`, `running-qemu`) |
| `/nodes/{node}/qemu/{vmid}/config` | `perm /vms/{vmid} VM.Audit` | `smbios1` (holds the VM UUID, see 3.2), `net[n]` (MAC), `name`, `ostype` |
| `/nodes/{node}/lxc/{vmid}/interfaces` | `perm /vms/{vmid} VM.Audit` | container interfaces: `name, hwaddr, inet, inet6` |
| `/cluster/status` | `perm / Sys.Audit` | cluster and nodes: `name, nodeid, ip, online, quorate, local` |
| `/cluster/resources` | `user: all` | cluster-wide index (filtered by what the token may see) |
| `/cluster/backup` | `perm / Sys.Audit` | backup jobs: `id, enabled, schedule, storage, vmid, all, exclude, pool, next-run…` |
| `/cluster/backup-info/not-backed-up` | `perm / Sys.Audit` | "Shows all guests which are not covered by any backup job": `vmid, name, type` |
| `/nodes/{node}/apt/versions` | `perm /nodes/{node} Sys.Audit` | "package information for important Proxmox packages": `Package, Version, OldVersion, CurrentState, RunningKernel, ManagerVersion, Origin…` |
| `/nodes/{node}/apt/update` (**GET**) | `Sys.Audit` or `Sys.Modify` on `/nodes/{node}` | "List available updates": `Package, OldVersion, Version, Origin…` |
| `/nodes/{node}/apt/repositories` (**GET**) | `perm /nodes/{node} Sys.Audit` | configured repositories (`files`, `standard-repos`, `infos`, `errors`): gives the **channel** (see 3.3) |
| `/nodes/{node}/subscription` (GET) | `user: all` | `status, level, serverid, productname…`; `serverid` meaning **UNVERIFIED** |

Endpoints **never** used: every POST/PUT/DELETE; in particular `POST /nodes/{node}/apt/update` ("resynchronize the package index files… (apt-get update)", `Sys.Modify`) and `POST /nodes/{node}/status` ("Reboot or shutdown a node", `Sys.PowerMgmt`) [PVE-API]. `GET /nodes/{node}/apt/changelog` needs `Sys.Modify` [PVE-API], so it is out of observation. `/nodes/{node}/rrddata` (`Sys.Audit`) gives history; not needed since Portulan stores its own series.

**Token model** [PVE-UM]: API tokens "can be given separate permissions and expiration dates". With **separated privileges** (the default for new tokens), "effective permissions are calculated by intersecting user and token permissions". The role **PVEAuditor** "has read only access". The documentation's own monitoring example is `pveum user token add joe@pve monitoring -privsep 1` then `pveum acl modify /vms -token 'joe@pve!monitoring' -role PVEAuditor`. `Sys.Audit`: "view node status/config, Corosync cluster config, and HA config"; `VM.Audit`: "view VM config"; `Datastore.Audit`: "view/browse a datastore" [PVE-UM]. The exact privilege list of PVEAuditor was not read (**UNVERIFIED**; `pveum role list` prints it).

Note: `disks/smart`, `disks/zfs`, `cluster/status`, `cluster/backup` and `not-backed-up` check `Sys.Audit` on **`/`**, not on the node [PVE-API]. A token scoped to `/nodes/…` or `/vms` only would get 403 on them. The enrolment therefore grants on `/`.

Header format `Authorization: PVEAPIToken=USER@REALM!TOKENID=SECRET` is general knowledge from the PVE API wiki, **UNVERIFIED** in this run.

**Where the executors run.** Path A: `http` executor next to the core (assumes C5.8 default (d)). Path B: base-level executor on the node over SSH (OpenSSH on Debian, so `from=` is available there, unlike Dropbear (U4, still Unverified live); OpenSSH behaviour is general knowledge, **UNVERIFIED** here).

**Cluster.** In a PVE cluster every node's API answers for the whole cluster (general knowledge, **UNVERIFIED**). Suggested: one source per configured API endpoint, emitting one equipment per node; availability per node derived from `/nodes` `status` (K13).

### 3.2 What is read

| Measure / state / fact | Source | Unit, scale | Cadence | Attaches to | Note |
|---|---|---|---|---|---|
| `cpu.utilisation` | `/nodes/{node}/status` `cpu` ("The current cpu usage.", number) | `%`, scale 100 if the value is a fraction | 60 s | equipment (node) | Fraction 0–1 is general knowledge, **UNVERIFIED** in the schema text. |
| `load.average.1m` (and 5m, 15m) | `status.loadavg` (array of **strings**) | `1` | 60 s | equipment | parse as decimal |
| `memory.total`, `memory.used` | `status.memory.total/used` ("in bytes") | `By` | 60 s | equipment | also `available` |
| `filesystem.size`, `filesystem.used` | `status.rootfs.total/used` ("bytes") | `By` | 5 min | equipment, component `/` | Drift 4 for the node. |
| `uptime` | `status.uptime` (seconds) | `s` | 5 min | equipment | |
| storage usage (new measures, see KF-11, KF-14) | `/nodes/{node}/storage` `total, used, avail` | `By` | 5 min | equipment, component = storage id (not a mount point) | Includes NFS, PBS and other remote storages as seen from the node. Review note: `used_fraction` is also returned and avoids unit mistakes. |
| ZFS pool health | `/nodes/{node}/disks/zfs` `health` | state | 15 min | equipment, component = pool | vendor strings (e.g. `ONLINE`, general knowledge) mapped to `health` OK / Warning / Critical: mapping to be written and accepted (K16) |
| disk health | `/nodes/{node}/disks/list` `health` | state | 1 h | equipment, component = `devpath` | values such as `PASSED`/`OK`/`UNKNOWN` are general knowledge, **UNVERIFIED** → `smart.overall` mapping (K16). Calling with `skipsmart=1` on the frequent cadence, SMART on the slow one: whether a SMART read wakes sleeping disks is **UNVERIFIED** (K19). |
| SMART attributes (`smart.power_on_time`, temperature of the disk) | `/nodes/{node}/disks/smart` `attributes` | `h`, `Cel` | 6 h | equipment, component = disk | attribute layout differs between ATA and NVMe (general knowledge, **UNVERIFIED**) |
| `temperature` (CPU, board) | **not in the API** (O15). Path B: `/sys/class/hwmon/hwmon*/temp*_input` with `name` and `temp*_label`; second choice `/sys/class/thermal/thermal_zone*/temp` (O15) | `Cel`, scale 0.001: "Unit: millidegree Celsius" verbatim in both kernel ABI files (complements §7; earlier mark lifted). ⚠ Some hwmon chips report `temp*` in **millivolt** (K23, contract C2.48) | 60 s | equipment, component = hwmon name + label | Without path B: `not_provided`. |
| guests (entities) | `/nodes/{node}/qemu`, `/lxc` | — | 15 min | **guest**, `hosted_on` the node (contract §2.4) | `kind: vm` / `container` (assumes C2.3 default (a)); templates (`template`) excluded or flagged |
| guest memory, disk, state | `mem, maxmem, disk, maxdisk, status, uptime` | `By`, `s`, state | 60 s | guest | `disk` for a VM without guest agent is likely 0 (general knowledge, **UNVERIFIED**) → `not_provided` for VMs, used for containers |
| backup coverage (fact) | `/cluster/backup-info/not-backed-up` | — | 1 h | guest: fact `backup.covered = false` | Drift 3 (guest level); see 3.5 |
| backup jobs (facts) | `/cluster/backup` | — | 1 h | relationships `backed_up_by` (contract §2.4) from guests to the job's target storage | which guests a job covers must be resolved from `all`, `vmid`, `exclude`, `pool` |
| node identifiers | node name (hostname, weak); `/cluster/status` `ip` (weak); interfaces from `/nodes/{node}/network` (`user: all`; MAC not in its field list [PVE-API], so no MAC) | — | 15 min | equipment | **No strong identifier** found in the API for the node itself (KF-5). Path B could read `/etc/machine-id` (strong per ADR 0006; clone caveat C2.5). |
| guest identifiers | `qemu/{vmid}/config` `smbios1` (contains `uuid=`; general knowledge of the format, **UNVERIFIED**) → `uuid` (strong, contract §2.2); `net[n]` MAC (weak); LXC `hwaddr` (weak); `name` (weak, untrusted) | — | 15 min | guest | the VM UUID lets the guest's own collector (if any later) merge strongly |
| disk identifiers | `serial`, `wwn` | — | 1 h | component of the node | identify disks, not the node |

### 3.3 Freshness (ADR 0003)

| Field | Source | Status |
|---|---|---|
| installed version | `status.pveversion` ("The PVE version string"); `/nodes/{node}/version` `version`, `release` (`user: all`); `apt/versions` for `pve-manager` and the running kernel (`RunningKernel`) [PVE-API] | structured enough; `pveversion` format (e.g. `pve-manager/9.3.1/…`) general knowledge, **UNVERIFIED** |
| `installed.version_published` | not in the API (`apt/changelog` needs `Sys.Modify`) | `not_provided`, or via version-source module |
| `installed.installed_at` | not in the API. Path B: `/var/log/apt/history.log` or `dpkg.log` (general knowledge, rotated, **UNVERIFIED**) | `not_provided` in v1 |
| latest on the same channel | `GET apt/update`: available updates **from the node's current package index**, including `pve-manager` `Version` vs `OldVersion` [PVE-API]. It reflects the last index refresh, which this collector never triggers (the POST does). Whether PVE refreshes it daily by itself is **UNVERIFIED** (a research task before K9 is settled). Upstream: endoflife.date `proxmox-ve` `latest` per series (O10). ⚠ Review F20 (re-read 9 Dec 2026): endoflife.date gives PVE `latest` at **minor-release granularity** (`9.3` dated 2026-11-25, `8.4` dated 2025-04-09), while the node reports `pve-manager` `9.3.x`; the `8.4` date is the 8.4 release date, not that of the last 8.4.x. It cannot be compared directly with the installed version (K25) | device-side = "latest known to the node"; `latest.checked_at` = **not provided** by the API (index age unknown) → K9, K25 |
| `latest.version_published` | endoflife.date `latest.date` (O10); minor-release date only (F20, K25) | via version-source module |
| channel | `apt/repositories`: which standard repository is enabled (enterprise, no-subscription, test; names general knowledge, **UNVERIFIED**) | vendor string; stability class `stable` for enterprise/no-subscription, `testing` for test (proposal) |
| series and maintenance | PVE FAQ table, month granularity (PVE 8: Proxmox EOL 2026-08; 9: tba) and endoflife.date (`8` `eolFrom` 2026-08-31) (O10) | version-source module; Debian base via `debian.csv` (O10) |
| host package lag (level?) | `apt/update` list length | proposed new measure `updates.pending`, unit `{package}` (UCUM annotation; **UNVERIFIED** in the closed list) → KF-12 |

Guests: freshness inside guests (ADR 0003 level 2) needs a collector inside each guest. Not in v1. `qemu/{vmid}/agent/get-osinfo` exists (needs `VM.GuestAgent.Audit` or `VM.GuestAgent.Unrestricted` [PVE-API]) and could give a guest's OS name and version without entering it: a candidate for v1.1, out of this draft.

### 3.4 "Not provided" and "unreachable"

| Situation | Encoding |
|---|---|
| Node temperature without path B | `not_provided` (permanent, explained "Proxmox VE API has no sensor endpoint", O15) |
| Path B enabled but no hwmon temperature file exists | `not_provided` for that node, source of path B `available` |
| API reachable, one node `status: offline` in `/nodes` | that node's data: source `unreachable` (reason `cluster.node_offline`); other nodes `available` |
| 401 (token revoked or expired) | `refused` for the source |
| 403 on `/`-scoped endpoints (token granted only on `/nodes`) | `degraded`; the missing grant named ("Sys.Audit on /") |
| Storages the token may not see | Both `/nodes/{node}/storage` and `/storage` "Only list entries where you have 'Datastore.Audit' or 'Datastore.AllocateSpace'" [PVE-API], so hidden storages are **invisible**: no count to compare. An empty or short list cannot prove "nothing to report". The manifest states that storage (and guest) completeness depends on the grant (KF-14; numbered as contract C2.49). |
| `apt/update` empty | "nothing to report" only relative to the node's index age, which is unknown: shown as "no update known to the node", not "up to date" |
| TLS pin mismatch | `refused`, `transport.tls_pin_mismatch` (K14) |

### 3.5 Policy, capabilities, posture, enrolment

**Capabilities** (core-side `http` executor):

| Capability | Allowed requests |
|---|---|
| `portulan.proxmox-ve/health` | `GET /api2/json/nodes`, `GET /api2/json/nodes/{node}/status`, `GET /api2/json/nodes/{node}/storage`; `{node}` typed: pattern from the `/nodes` list |
| `portulan.proxmox-ve/disks` | `GET …/nodes/{node}/disks/list`, `…/disks/smart?disk={devpath}&healthonly={bool}`, `…/disks/zfs` |
| `portulan.proxmox-ve/guests` | `GET …/nodes/{node}/qemu`, `…/lxc`, `…/qemu/{vmid}/config`, `…/lxc/{vmid}/interfaces`; `{vmid}` typed integer |
| `portulan.proxmox-ve/backup` | `GET …/cluster/backup`, `…/cluster/backup-info/not-backed-up` |
| `portulan.proxmox-ve/freshness` | `GET …/nodes/{node}/version`, `…/apt/versions`, `…/apt/update`, `…/apt/repositories` |

Path prefix `/api2/json` is general knowledge, **UNVERIFIED** here. Every non-GET method refused by the executor.

**On-node capability (path B, optional):** `portulan.proxmox-ve/hwmon` = `read_file` of `/sys/class/hwmon/hwmon*/{name,temp*_input,temp*_label}` (the contract draft's own example manifest, contract §3), base level, no privilege: sysfs hwmon files are world-readable (general knowledge, **UNVERIFIED**).

**Posture.** Observation only. PVEAuditor is "read only access" by the vendor's own description [PVE-UM]. Unlike OPNsense, PVE separates read (`*.Audit`) from write (`*.Modify`, `*.PowerMgmt`) privileges [PVE-API], so the credential can actually match the posture.

**Enrolment, path A (draft, to be tested; paste on the node as root).** Option spelling follows the vendor examples [PVE-UM]. **Update (review F11):** the PVE chapter now says "Set an expire timestamp (Unix epoch seconds) when creating a token", so the expiry **format** is documented; the exact option spelling on `pveum user token add` was not re-read. The draft below sets no expiry, although ADR 0008 says "Ideally, keys rotate or expire regularly" and PVE tokens have a native mechanism; see K26. **Overtaken by ADR 0024**: an API credential "expires when the product allows it"; PVE allows it, so the enrolment command needs an expiry (duration not decided, K26).

```sh
# Draft — not tested. Creates a user with no password and a privilege-separated, read-only token.
pveum user add portulan@pve -comment "Portulan observation (read-only)"
pveum acl modify / -user portulan@pve -role PVEAuditor
pveum user token add portulan@pve collector -privsep 1
pveum acl modify / -token 'portulan@pve!collector' -role PVEAuditor
pveum user token permissions portulan@pve collector
# Fingerprint of the API certificate, to compare with the one shown in the Portulan UI:
openssl x509 -in /etc/pve/local/pve-ssl.pem -noout -fingerprint -sha256
```

- `token add` prints the secret once (general knowledge, **UNVERIFIED**); the user pastes it into the UI, which stores it in the vault.
- The certificate path is general knowledge, **UNVERIFIED**; a custom certificate lives elsewhere (`pveproxy-ssl.pem`, **UNVERIFIED**). `/nodes` also returns `ssl_fingerprint` [PVE-API], useful to show but not independent (it arrives over the connection being checked).
- That a `pve`-realm user created without a password cannot log in by password is **UNVERIFIED**.
- **Overtaken by ADR 0029** (the "to compare with the one shown in the Portulan UI" comment in the block above): the user copies the printed fingerprint into the interface; it is not compared with one the UI obtained by itself.

**Enrolment, path B (optional, draft, to be tested; paste on the node as root).** Depends on the executor packaging and policy format (C5.17, C5.21, C5.28), not settled:

```sh
# Draft — not tested. Key-only SSH for an unprivileged account with a forced command.
useradd --system --create-home --home-dir /var/lib/portulan --shell /bin/sh portulan
install -d -m 700 -o portulan -g portulan /var/lib/portulan/.ssh
printf '%s\n' 'from="192.0.2.50",command="/usr/lib/portulan/executor",restrict ssh-ed25519 AAAA…(key shown by the UI) portulan-core' \
  > /var/lib/portulan/.ssh/authorized_keys
chown portulan:portulan /var/lib/portulan/.ssh/authorized_keys
chmod 600 /var/lib/portulan/.ssh/authorized_keys
# Host key fingerprint, to copy back into the Portulan UI (C5.25 default (b)):
ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
```

`from=` is fine here (OpenSSH) and, until U4 is settled live, is proposed **not** to be copied to OpenWrt (§4.5). Installing the executor and writing the policy file are left out until C5.17/C5.21 are settled.

### 3.6 Acceptance drifts and reference topologies

| Drift | v1 contribution |
|---|---|
| 1. GC never configured on a backup server filling up | **Partial at most.** A PBS storage seen from the node shows its usage (`/nodes/{node}/storage`, `type` and `used`). GC configuration lives on the backup server, which is not a v1 collector. Cannot detect "never configured". **Overtaken by ADR 0018**: the first version includes a backup-server collector (first target Proxmox Backup Server); the drift 1 rule is in ADR 0027. |
| 2. NFS export still open to a machine that no longer needs it | **No.** The node sees NFS storages it **mounts** (client side). Exports live on the NFS server. At best a hint: a declared "node X no longer needs share Y" vs an observed active NFS storage on X; that is the reverse case. |
| 3. Storage pool no backup covers | **Partial.** `not-backed-up` gives guests not covered by any job (a vendor-computed answer, so no rule needed). A **pool** (ZFS pool, storage) "covered" by backup is not a PVE notion: a rule would need "every guest disk on pool P belongs to a guest with `backed_up_by`" (contract C2.11), plus guest disk-to-storage placement from `qemu/{vmid}/config` disk lines (format general knowledge, **UNVERIFIED**). **ADR 0027** (10 December 2026) settles the guest-level matching: through the Proxmox VE storage that points at the backup datastore; failing that, by VM ID when there is a single Proxmox VE source; failing that, by a mapping the user declares. |
| 4. Root filesystem of a remote server filling up | **Yes** for PVE nodes (`rootfs`). For other servers: only if they are PVE nodes or OpenWrt/OPNsense. A generic Linux server collector is not in ADR 0014. **Overtaken by ADR 0026**: the first version has a generic Linux host module (CPU, memory, disks, temperature, package versions), "so that a plain NFS server is covered for drift 4". |

| Topology | v1 contribution |
|---|---|
| Flat behind an ISP box | Node, guests, guest MACs and IPs (LXC) give the core material for deducing the gateway only if the node's `/nodes/{node}/network` `gateway` is read (`user: all`; field present [PVE-API]) → a deduced equipment (contract §2.7, C2.24). |
| Firewall with VLANs | Node bridges with `bridge_vlan_aware`, `bridge_vids`, `vlan-id` [PVE-API network fields]; guest `net[n]` tags (format **UNVERIFIED**) → network placement of guests. Merging an OPNsense VM with the OPNsense collector: §5.1. |
| Two sites, tunnel | Each site's node seen separately; no tunnel knowledge. |
| No hypervisor | Not present (the topology checks that **other** collectors work without it). |
| All-UniFi / closed brand | Node and guests only. |

### 3.7 Bench

Fixture HTTP server playing the PVE API, with synthetic JSON derived from the schema field lists [PVE-API] (no recorded data).

Fixtures: `nodes.two_nodes_one_offline.json`; `node_status.ok.json`; `disks_list.{healthy,one_failed}.json`; `disks_smart.{ata,nvme}.json`; `disks_zfs.degraded.json`; `storage.{full,filtered}.json`; `qemu.json` and `qemu_config.json` with `smbios1` UUID and `net0` MAC `00:00:5e:00:53:21`; `lxc.json` and `lxc_interfaces.json` (`192.0.2.21/24`); `cluster_backup.json` and `not_backed_up.json` (one guest uncovered); `apt_update.{empty,three}.json`; `apt_repositories.{enterprise,no_subscription,test}.json`. Path B: a fixture filesystem tree with `/sys/class/hwmon/hwmon0/{name=coretemp,temp1_input=47500,temp1_label=Package id 0}`.

| Check | Expected |
|---|---|
| Mapping of each fixture | exact measures, units, scales, `not_provided` |
| Recording proxy sees only GET under the allowed paths | zero POST/PUT/DELETE, in particular never `POST …/apt/update` |
| `{node}` or `{vmid}` parameter carrying `../`, `;`, `%2e%2e` | `policy.param_invalid`, no request sent |
| 403 on `disks/smart` only | source `degraded`, health of other collections intact, missing grant named |
| Node offline | that node `unreachable`, others `available` |
| Not-backed-up fixture | finding on the uncovered guest (drift 3, guest level) |
| `storage.filtered.json` | no claim of completeness (manifest note shown) |
| TLS pin mismatch / 401 / timeout | `refused` / `refused` / `unreachable` |

---

## 4. OpenWrt collector

### 4.1 Access paths

| Path | What it reaches | Status |
|---|---|---|
| **A. SSH (Dropbear) with a forced-command key to a base-level executor on the router** | files under `/etc`, `/proc`, `/sys`, `/tmp/sysinfo`; argv commands such as `df` | **Proposed for v1** |
| B. `ubus call system board` / `system info` run as argv by the executor | same data, structured JSON | Option (K7): needs ubus access for the executor's account |
| C. HTTP `/ubus` JSON-RPC through rpcd and uhttpd | same, over HTTP(S) | Not proposed: rpcd ACLs live in `/usr/share/rpcd/acl.d/*.json` [RPCD]; the session/login flow was not read in this run (openwrt.org timed out) → **UNVERIFIED**; often plain HTTP on the LAN (general knowledge) |

**Dropbear facts** (factual-open-questions U4, from source, no live test):

- OpenWrt Dropbear versions: main 2026.94, `openwrt-25.12` 2025.89, `openwrt-24.10` 2024.86. `DROPBEAR_SVR_PUBKEY_OPTIONS` defaults to `y`.
- Supported key options: `no-port-forwarding`, `no-agent-forwarding`, `no-X11-forwarding`, `no-pty`, `restrict`, `permitopen="host:port"`, `command="forced_command"`.
- **`from=` is not supported**, and an unrecognised option makes Dropbear log "Bad public key options" and **discard the whole key line** (fail-closed). (Source reading only; the review re-read Dropbear master `svr-authpubkeyoptions.c` and found the same.) **Until U4 is settled live** (still Unverified in `docs/open-questions.md`), the proposal is that the enrolment command does not emit `from=` for OpenWrt; this is a proposal conditional on U4, not a rule.
- Source-address restriction must therefore come from the router's firewall, not from `authorized_keys`.
- No OpenSSH certificates (U5): rotation means replacing the `authorized_keys` line.
- Past `command=` bypass fixes exist, so the Dropbear version matters (U4); the executor's `hello` should report it (proposal).

**Where the executor runs.** On the router (ADR 0011 "ideally on the edge device"). That requires the minimal shell executor, whose feasibility is **U3** (unverified). If U3 fails, the fallbacks are those of C5.29; the OpenWrt collector is blocked until then (K5).

**Prototype facts (added 10 Dec 2026).** The shell-executor prototype ran on an OpenWrt **23.05.5** x86-64 rootfs image (BusyBox ash and awk, `jsonfilter` present), not on 24.10 or 25.12 and not on a router: its verdict is "feasible with conditions". Facts that bear on this collector: BusyBox `awk` is required and sufficient for strict JSON; `jsonfilter` accepted trailing garbage, two objects on a line and a trailing comma, so it is not a validator; `timeout(1)` was **absent** from that image, so a hanging `df` would hang the session unless the core closes it (contract C5.34); `od` was absent; BusyBox `date` has no sub-second field; stream-mode input is unbounded in pure sh (contract C5.1). Speed and memory on a real router, and Dropbear's `command=` / `restrict` handling, were not tested.

### 4.2 What is read

All paths are read with `read_file` or argv `run` steps (base level, contract §5.2). Field names in `/usr/lib/os-release` come from the OpenWrt base-files template [OWRT-OSREL]; how procd maps them into `ubus call system board` comes from procd `system.c` [PROCD].

| Measure / state / fact | Source | Unit, scale | Cadence | Attaches to | Note |
|---|---|---|---|---|---|
| `memory.total`, memory available | `/proc/meminfo` `MemTotal`, `MemAvailable` (key_value extractor) | `KiBy` ("kB" in meminfo means KiB: general knowledge, **UNVERIFIED**) | 60 s | equipment | Path B: `system info` `memory.total/available` are bytes (`mem_unit × …`) [PROCD]. |
| `filesystem.size`, `filesystem.used` | argv `df -k / /overlay /tmp` (busybox `df` options **UNVERIFIED**); path B: `system info` `root` and `tmp` tables, in **KiB** (`kscale` divides by 1024) [PROCD] | `KiBy` | 5 min | equipment, component = mount point | `/overlay` is where writes go on squashfs images (general knowledge, **UNVERIFIED**); drift 4 on a router is "overlay filling". |
| `uptime` | `/proc/uptime` first field | `s` | 5 min | equipment | path B: `system info` `uptime` [PROCD] |
| `load.average.1m` | `/proc/loadavg` | `1` | 60 s | equipment | path B returns loads as integers scaled by the kernel (`info.loads[]` [PROCD]; scale 1/65536 is general knowledge, **UNVERIFIED**) |
| `temperature` | `/sys/class/thermal/thermal_zone*/temp` (+ `type`), `/sys/class/hwmon/hwmon*/temp*_input` (+ `name`) | `Cel`, scale 0.001 ("millidegree Celsius", verbatim in the kernel ABI files, complements §7); ⚠ millivolt exception for some hwmon chips (K23) | 60 s | equipment, component = zone type / hwmon name | Many routers expose none; on one router read during research a thermal zone exists but its value was not read (U9). Absent → `not_provided`. |
| hostname (weak) | `/proc/sys/kernel/hostname` | — | 15 min | equipment | untrusted |
| MAC addresses (weak) | `/sys/class/net/*/address` | — | 15 min | equipment interfaces | many are virtual or shared between interfaces (bridges, VLAN subinterfaces); only physical ports should be offered for merging (selection rule **UNVERIFIED**) |
| model, board name (facts, not identifiers) | `/tmp/sysinfo/model`, `/tmp/sysinfo/board_name` [PROCD reads both] | — | 1 day | equipment | untrusted |
| serial, machine identifier (strong) | none standard on OpenWrt (general knowledge, **UNVERIFIED**) | — | — | — | `not_provided` → the router merges only on weak identifiers (§5.1) |
| installed version | `/usr/lib/os-release` `VERSION`, `BUILD_ID` (revision), `OPENWRT_BOARD` (target), `OPENWRT_ARCH`, `VERSION_ID`, `OPENWRT_RELEASE` [OWRT-OSREL]; `/etc/openwrt_release` `DISTRIB_RELEASE`, `DISTRIB_REVISION` | — | 6 h | `software_item` `firmware_os` | key_value extractor; values are quoted in the file |
| build date | `/usr/lib/os-release` `OPENWRT_BUILD_DATE` = `SOURCE_DATE_EPOCH` at build (`%B` substituted by `include/version.mk`) [OWRT-OSREL], present in both 24.10 and 25.12; path B: `release.builddate` [PROCD] | Unix seconds → RFC 3339 by the core | 6 h | `software_item` | candidate for `installed.version_published` on **release** images (a release image's build date is close to its publication; not identical, **UNVERIFIED** gap). On a self-built image it is the build date, not a publication. |
| package manager | `apk` is the default in 25.12 (`USE_APK` default `y`); in 24.10 `USE_APK` "depends on BROKEN", so `opkg` [OWRT-APK] | — | — | — | determines how package freshness could be read later; v1 does not read package updates (needs an index refresh, a side effect: K17) |

### 4.3 Freshness (ADR 0003)

| Field | Source | Status |
|---|---|---|
| installed version | `os-release` `VERSION` | provided |
| channel | `VERSION` containing `SNAPSHOT` or `-rc` (general knowledge of naming, **UNVERIFIED**) → stability class `development` / `prerelease`; otherwise `stable` | derived |
| `installed.version_published` | `OPENWRT_BUILD_DATE` (approximation, see above) or upstream | approximation flagged in the UI |
| `installed.installed_at` | none found (sysupgrade time not recorded in a file read) | `not_provided` |
| latest on the same channel (same series) | `https://downloads.openwrt.org/.versions.json` gives only `stable_version` and `oldstable_version`; `oldstable_version` does **not** mean supported (O10). endoflife.date `openwrt` `latest` per series (O10). Same series latest from the OpenWrt security page table ("latest 25.12.6 (2026-10-18)", O10) | version-source module |
| `latest.version_published` | endoflife.date `latest.date`; security page table (O10) | version-source module |
| series and maintenance | OpenWrt security page: Supported / Security Maintenance / End of Life, with projected EoL months (O10); endoflife.date | version-source module; `.versions.json` must not be used for EOL (O10) |

Example (generic):

```json
{
  "software_item": {
    "level": "firmware_os",
    "name": { "value": "OpenWrt", "untrusted": true },
    "channel": { "vendor": "release", "stability": "stable" },
    "series": { "name": "24.10", "maintenance": "end_of_life" },
    "installed": { "version": "24.10.8", "version_published": "2026-07-26" },
    "latest": { "version": "24.10.8", "checked_at": "2026-12-09T06:00:00Z" },
    "newer_series": [{ "name": "25.12", "maintenance": "maintained" }],
    "not_provided": ["installed.installed_at"]
  }
}
```

This is the ADR 0003 alert case: up to date within its series, but the series is end of life (O10: 24.10 End of Life, EoL 2026-09).

⚠ **Date of 24.10.8 in the example above (review F21, re-checked 9 Dec 2026): the sources disagree.** The OpenWrt security page and the release notes title say 26 July 2026; endoflife.date says `2026-07-25`; the signed git tag `v24.10.8` was created `2026-07-24T23:54:19Z`. The example value is illustrative only and must not be read as the fact; which event (tag, publication, announcement) `version_published` means, and which source wins when they differ, is not settled here (it belongs to K9).

### 4.4 "Not provided" and "unreachable"

| Situation | Encoding |
|---|---|
| No thermal zone, no hwmon temperature | `temperature` in `not_provided` (K11) |
| Glob matches files but a read fails (driver returns an error) | that component `unknown` |
| SSH connect timeout / host unreachable | `unreachable` |
| Host key differs from the pinned one | `refused`, reason `transport.host_key_mismatch`; no session. **ADR 0029** (10 December 2026): a fingerprint that changes is an alert. |
| Key rejected (e.g. line discarded because of an unsupported option) | `refused`, reason `auth.publickey`; the UI suggests "check the key line has no `from=`" because that is the known silent failure (U4) |
| Executor answers `refused` (`policy.action_not_permitted`) | source `degraded` (one collection) or `refused` (all), with the code |
| Executor binary missing / forced command fails | `error`, reason `executor.unavailable` (new code) |

### 4.5 Policy, capabilities, posture, enrolment

**Capabilities** in the router's generated policy (follows ADR 0017; assumes C5.6 (c), C3.7): **C5.6 and C3.7 are answered by ADR 0025** (10 December 2026): four minimal extractors on the executor (whole output, line, field, key=value); everything else is extracted by the core.

| Capability | Steps |
|---|---|
| `portulan.openwrt/memory` | `read_file /proc/meminfo` → key_value |
| `portulan.openwrt/load_uptime` | `read_file /proc/loadavg`, `/proc/uptime` → field |
| `portulan.openwrt/filesystems` | `run ["df","-k","/","/overlay","/tmp"]` → field |
| `portulan.openwrt/temperature` | `read_file /sys/class/thermal/thermal_zone*/{type,temp}` and `/sys/class/hwmon/hwmon*/{name,temp*_input}` (glob) → whole |
| `portulan.openwrt/identity` | `read_file /proc/sys/kernel/hostname`, `/sys/class/net/*/address`, `/tmp/sysinfo/{model,board_name}` |
| `portulan.openwrt/release` | `read_file /usr/lib/os-release`, `/etc/openwrt_release` → key_value |

None needs a privilege: these files are world-readable on Linux in general (general knowledge, **UNVERIFIED** on OpenWrt). So `grants` is empty, which is the cleanest case for ADR 0008.

**Posture.** Observation only. No action capability.

**Account.** ADR 0008 requires a dedicated unprivileged account. OpenWrt images ship with `root` as the only login user and without `useradd` (general knowledge, **UNVERIFIED**); whether Dropbear on OpenWrt reads `~/.ssh/authorized_keys` for a non-root user, given the `100-pubkey_path.patch` (not read, U4), is **UNVERIFIED**. Hence K6. **ADR 0029** (10 December 2026): the shell executor runs under a dedicated account that is kept across upgrades, subject to a live test on a real router; the unverified points below are what that test must show.

**Enrolment (draft, to be tested; paste on the router as root).** Every line is a hypothesis to test on 24.10 and 25.12:

```sh
# Draft — not tested. Dedicated account, key-only, forced command, NO from= (Dropbear discards such lines: U4).
grep -q '^portulan:' /etc/passwd || {
  echo 'portulan:x:5050:5050:Portulan executor:/home/portulan:/bin/ash' >> /etc/passwd
  echo 'portulan:*:0:0:99999:7:::' >> /etc/shadow          # '*' = no password login
  echo 'portulan:x:5050:' >> /etc/group
}
mkdir -p /home/portulan/.ssh
printf '%s\n' 'command="/usr/libexec/portulan/executor",restrict ssh-ed25519 AAAA…(key shown by the UI) portulan-core' \
  > /home/portulan/.ssh/authorized_keys
chown -R portulan:portulan /home/portulan
chmod 700 /home/portulan/.ssh
chmod 600 /home/portulan/.ssh/authorized_keys
# Host key fingerprint, to copy back into the Portulan UI:
dropbearkey -y -f /etc/dropbear/dropbear_ed25519_host_key | grep -i fingerprint
```

Unverified points in this block: the UID choice; that `ash` is the right shell for a forced command (Dropbear runs `command=` through the user's shell, general knowledge); the host key file name; that `dropbearkey -y` prints a fingerprint in the **same format** (hash and encoding) as the core shows; whether `/home` survives a sysupgrade (it lives in the overlay; `sysupgrade` keeps only listed files, general knowledge, **UNVERIFIED**), which matters because a sysupgrade could silently remove the account and the key, turning the source `refused` after every firmware update (K6).

Optional source restriction, since `from=` is impossible: a firewall rule allowing SSH from the core only (`192.0.2.50`). Shown as an option, not pasted by default, because it changes the router's firewall (ADR 0008 posture).

**Target log** (ADR 0008): `/var/log` on OpenWrt is usually RAM (C5.23, unverified); assumes C5.22 (a) (actions and refusals only) and C5.23 (c) combined with (a). **⚠ That assumption narrows ADR 0008 ("Every action is logged twice: in the core and on the target") — would need a superseding ADR or an explicit reading by the maintainer:** a RAM log is lost at reboot and sysupgrade. The ADR-compliant option is C5.23 (b), a small persistent log on flash (flash wear to weigh).

### 4.6 Acceptance drifts and reference topologies

| Drift | v1 contribution |
|---|---|
| 1, 2, 3 | Nothing (a router is not a backup server, NFS server or pool holder in the general case). |
| 4. Root filesystem filling | **Yes**: `/overlay` (or `/`) usage on the router. |

| Topology | v1 contribution |
|---|---|
| Flat network behind an ISP box | An OpenWrt access point or router behind the box: its health and freshness. The ISP box stays deduced/unknown (no lease or gateway reading in v1; reading `/tmp/dhcp.leases` or the default route would add it: proposed for later). |
| Firewall with VLANs | OpenWrt as a managed switch/AP: VLAN and port placement would need `uci`/`ubus` network reads, not in v1. |
| Two sites, tunnel | OpenWrt as the remote site's router: health and freshness only; WireGuard state not read. |
| **No hypervisor** | **Core case**: OpenWrt + OPNsense with no PVE. The bench topology "no hypervisor" should be the first one where all three v1 collectors minus PVE run. |
| All-UniFi / closed brand | Not present. |

### 4.7 Bench

A container (or VM) fixture running Dropbear and busybox, with a fixture filesystem overlay providing `/usr/lib/os-release` (generic 24.10.8 and 25.12.6 variants), `/proc`-like files where possible, `/sys/class/thermal` present and absent variants. Ideally the fixture uses the OpenWrt rootfs image for x86_64 so Dropbear and busybox are the real builds. (Updated 10 Dec 2026: the shell-executor prototype ran its suite in the OpenWrt 23.05.5 x86-64 rootfs image as uid 1000, read-only root, all capabilities dropped, no network, so the image runs unprivileged in a container for that use; Dropbear itself was not started, so a Dropbear fixture is still untested.)

| Check | Expected |
|---|---|
| Key line with `command=…,restrict` | session lands in the executor; `hello` received |
| **Same key with `from="192.0.2.50"` added** | login fails; Dropbear logs "Bad public key options" (this is the live test that settles U4 on the exact build) |
| Shell escape attempts through the session (`ssh … 'sh -c id'`) | forced command runs instead; executor treats the input as a malformed message → `protocol.malformed` |
| Port forwarding attempt (`-L`) with `restrict` | refused by Dropbear |
| Capability not in policy (`portulan.openwrt/release` removed) | `policy.action_not_permitted`, logged in the target log |
| Hostile hostname (`router-1"; rm -rf /`) and hostile `/tmp/sysinfo/model` | returned as escaped JSON strings, marked untrusted by the core |
| Missing thermal files | `temperature` `not_provided`, source `available` |
| Host key changed between runs | `refused`, `transport.host_key_mismatch` |
| Target log after N collections | never exceeds `max_bytes × keep` |

---

## 5. Across the three collectors

### 5.1 Merging (ADR 0006) between them

⚠ The table below assumes contract C2.6 suggested default (c), which **contradicts ADR 0006** ("Weak identifiers merge only when there is no ambiguity"; merging is "automatic") for a single unambiguous weak identifier, and would need a superseding ADR. Under C2.6 (a), the ADR-compliant option, an OPNsense guest whose host name matches exactly one PVE guest with no conflicting strong identifier would merge automatically. Both readings are shown; neither is chosen.

| Situation | Identifiers available in v1 | Result under C2.6 default (c) |
|---|---|---|
| OPNsense or OpenWrt running as a VM on PVE | PVE: VM UUID (strong), `net[n]` MAC (weak), VM `name` (weak). OPNsense (D only): hostname (weak). OpenWrt: hostname, MACs (weak) | OpenWrt guest: MAC + hostname concordant → merge. OPNsense guest with privilege D only: hostname alone → **proposal** to the user, not automatic (no MAC without privilege I); under C2.6 (a): automatic merge if unambiguous. With I: MAC + hostname → merge. |
| Two collectors reading the same physical box | none strong on OPNsense / OpenWrt / PVE node | weak only; same rule |
| PVE node seen by OPNsense as a DHCP client | not in v1 (no lease reading) | — |

The VM UUID would only become useful once a collector inside the guest reads its SMBIOS UUID (`/sys/class/dmi/id/product_uuid`, root-only on most Linux systems: general knowledge, **UNVERIFIED**). None of the v1 collectors does that for OPNsense or OpenWrt guests.

### 5.2 Acceptance drift matrix (ADR 0002)

| Drift | OPNsense | Proxmox VE | OpenWrt | v1 overall |
|---|---|---|---|---|
| 1. GC never configured, backup storage filling | — | storage usage of a PBS storage only | — | Not detectable by these three. **ADR 0018 adds a backup-server collector (Proxmox Backup Server)** for it; see §10 |
| 2. NFS export open to a machine that no longer needs it | — | client-side NFS mounts only | — | Not detectable by these three. **ADR 0018 adds a NAS / NFS collector (OpenMediaVault, NFS)**; see §10, K27, K28 |
| 3. Storage pool no backup covers | — | guests not covered (vendor endpoint); pool-level needs a rule over guest disks | — | **Partial** with these three; PBS and OpenMediaVault pools come from §10; SnapRAID question K29 (**answered by ADR 0026**: SnapRAID is not backup) |
| 4. Root filesystem of a remote server filling | own fs (shape unverified) | node rootfs | overlay | **Yes** for these three device kinds; not for arbitrary servers. **Overtaken by ADR 0026**: a generic Linux host module is in the first version |

### 5.3 Reference topology matrix (ADR 0006)

| Topology | v1 can show | v1 cannot show |
|---|---|---|
| Flat behind ISP box | health/freshness of a PVE node and/or OpenWrt device; deduced gateway if PVE `network.gateway` is read | the box itself (only deduced, coverage `deduced`/`seen_from_outside`; ⚠ second pass, 10 Dec 2026: "deduced" is not one of the four degrees of ADR 0006, and under ADR 0028 the degree is the one a module declares) |
| Firewall with VLANs | firewall health/freshness; PVE bridge VLANs and guest tags | firewall VLAN list (needs privilege I), switch port VLANs |
| Two sites, tunnel | each site's devices | the tunnel as a network (C2.18) |
| No hypervisor | OPNsense + OpenWrt, nothing assumes PVE | — |
| All-UniFi | PVE only if present | everything UniFi |
| Closed brand | PVE only if present | the managed network |

---

## 6. Bench: shared design

- **Three fixture kinds**: an HTTP fixture server (OPNsense, PVE), an SSH fixture target (OpenWrt, PVE path B), and a recording proxy between executor and fixture that logs every request (method, path, query) or every file read and argv.
- **Synthetic fixtures only** (assumes C7.4 default (a)), written from the vendor schemas and sources cited here; field values generic; no recorded data.
- **Never-call lists** are part of each module's manifest and checked by the recording proxy: OPNsense `GET /api/core/firmware/info` and any non-GET; PVE any non-GET; OpenWrt any argv outside the policy.
- **Refusals** are tested per contract §7.1, plus the transport refusals introduced here: TLS pin mismatch, SSH host key mismatch, 401, 403 (partial), node offline.
- **Topology fixtures** (contract §7.3): suggested first three: "no hypervisor" (OPNsense + OpenWrt), "firewall with VLANs" (OPNsense + PVE with one OPNsense VM and two VLAN-tagged guests), "flat behind ISP box" (PVE + OpenWrt AP). Expected findings include drift 4 (a fixture rootfs at 95 %) and drift 3 at guest level.
- The bench runs under ADR 0016's isolation for CI; the HTTP and SSH fixtures need a container network that reaches nothing outside the bench (to be designed).

---

## 7. Questions, in blocking order

Each has options, trade-offs and a **suggested default, which is only a suggestion**.

**K1. Where do the API pulls run (OPNsense, PVE)?** Depends on C5.8.
- (a) An `http`-capable executor next to the core, for both. One component; credentials stay near the vault; the exchange crosses the network (HTTPS).
- (b) An executor on each device reading `localhost`. Credentials and traffic stay local; needs a FreeBSD executor for OPNsense (ADR 0011 promises executors only for hardware the maintainer can test) and touches the appliance.
- (c) (a) for OPNsense, (b) or (a) for PVE at the user's choice.
- *Suggested default: (a)*, the only option that needs no executor on FreeBSD for v1.
- Note (10 Dec 2026): under every option here an executor runs the pull, so ADR 0017 applies: its local policy holds each URL and method, and the core sends a collection name. ADR 0018's Proxmox Backup Server and OpenMediaVault collectors raise the same question (§10).
- **Answered by ADR 0023** (10 December 2026): an "http" executor runs next to the core, with its own local policy, and performs HTTP API collections; the credential reaches it from the vault with each request; an executor on the device itself remains possible. This is (a), with (b) left possible.

**K2. Which OPNsense privileges does v1 ask for?**
- (a) "Lobby: Dashboard" only. Health without write power; installed version only as a display string; no latest, no MACs.
- (b) Dashboard + "System: Firmware". Structured version, same-series latest, install-time hint; the key can also update, reboot and power off the firewall (U6).
- (c) Dashboard + "Status: Interfaces". MACs and VLANs (merging, placement); the key can also reload interfaces.
- (d) Dashboard over the API, plus SSH path B read-only file reads of `/usr/local/opnsense/version/core` and the changelog index for freshness. Read-only freshness; needs a FreeBSD executor and an SSH user on the firewall (whose `authorized_keys` handling on OPNsense is **UNVERIFIED**).
- *Suggested default: (a)* for v1, with (b) and (c) offered behind an explicit "this key can also modify the firewall" warning. It is the only choice consistent with posture "observation only".
- **Answered by ADR 0029** (10 December 2026): the API key holds the "Lobby: Dashboard" privilege only by default, and Portulan sends only GET requests; "Status: Services" is offered as an option, with a warning that it can also start and stop services. That is (a) as the default. The ADR does not name "System: Firmware" or "Status: Interfaces", so whether (b) and (c) are offered stays open; U6 is still untested live.

**K3. OPNsense installed version and latest (O11).**
- (a) Parse `system_information.versions[0]`; latest from upstream (version-source module). No write privilege; display-string parsing; upstream ≠ the device's mirror/edition.
- (b) `firmware/status` GET (needs F). Structured, same-series, possibly stale.
- (c) Both, the device side winning when present.
- *Suggested default: (a)* with a strict parser that yields `unknown` on any unexpected shape; (b) only if the user chose K2 (b).
- **Partly answered by ADR 0028** (10 December 2026): each collector fetches the latest version of its own product, so the "version-source module" of (a) is overtaken: the OPNsense collector itself reads upstream, with its internet access made visible. Which upstream source it reads (O11) and how the installed version is parsed stay open.

**K4. PVE node temperature (O15).**
- (a) Not in v1: `not_provided` with an explanation.
- (b) Optional SSH executor on the node reading hwmon/thermal (path B).
- (c) Wait for the vendor endpoint (patches unmerged, no timeline: O15).
- *Suggested default: (b) as optional*, since ADR 0014 names hardware health and temperature is its most visible part; the API part works without it.

**K5. OpenWrt collector and U3.** The OpenWrt collector needs an on-device executor; the shell one is unverified (U3).
- (a) Block the OpenWrt collector on the U3 prototype.
- (b) Ship a small static Rust executor for the router's architecture. ADR 0011 ships reference executors "only for hardware the maintainer can test (today almost entirely x86_64)". Whether a router architecture the maintainer owns and reads (U9) counts as "hardware the maintainer can test" is a question for him, not a settled contradiction (corrected after review).
- (c) Temporary agentless mode: the forced command is a fixed read-only script installed by the enrolment command, answering one fixed collection (C5.1 one-shot). No generic executor; not "an implementation of the contract" in full.
- *Suggested default: (a)*, with (c) as the fallback worth prototyping alongside U3.
- Update (10 Dec 2026): the U3 prototype now exists and reports "feasible with conditions" in containers (OpenWrt 23.05.5 x86-64 rootfs among them): `awk` required, input bounded only one request per session or by an OS limit, `timeout(1)` absent from that image, nothing run on a real router or through Dropbear (§4.1). So (a) is no longer blocked on *a* prototype, but on the part a container cannot show: a run on the target router (speed, memory, Dropbear `command=` and `restrict`, which is also U4). Ranked in `contract.md` §11 (question 11).
- **Partly answered by ADR 0029** (10 December 2026): on OpenWrt the shell executor runs under a dedicated account that is kept across upgrades, subject to a live test on a real router. The ADR does not say what happens if that test fails; (b) and (c) stay open as fallbacks (U3).

**K6. OpenWrt account.**
- (a) Dedicated unprivileged account (draft above). ADR 0008-compliant; unverified on Dropbear; may not survive sysupgrade.
- (b) `root` with forced command and `restrict`. Works with the stock layout; contradicts ADR 0008 ("dedicated unprivileged account") and so needs the maintainer, not a default.
- (c) (a), plus the enrolment command adds the account files to `/etc/sysupgrade.conf` so they survive upgrades (mechanism general knowledge, **UNVERIFIED**).
- *Suggested default: (c)*, pending the U4 live test extended to a non-root user. Review note: (a) and (c) rest on two unverified facts (Dropbear on OpenWrt reads a non-root user's `~/.ssh/authorized_keys`; `/home` and extra `/etc/passwd` lines survive sysupgrade). If either is false, ADR 0008's dedicated account is not achievable on OpenWrt with this enrolment; both are research tasks before this question can be settled.
- **Answered by ADR 0029** (10 December 2026): the shell executor runs under a dedicated account that is kept across upgrades, subject to a live test on a real router. This excludes (b); the mechanism that keeps the account across upgrades (the `/etc/sysupgrade.conf` of (c) or another) is not stated and depends on the live test.

**K7. OpenWrt: files or ubus?**
- (a) Files and `/proc` only. Base level, no ubus ACL question; more parsing.
- (b) `ubus call system board|info`. Structured JSON; non-root ubus access needs a ubusd ACL entry (rpcd/ubusd ACL handling read only in part [RPCD], **UNVERIFIED**), and JSON parsing on the executor side (C5.6).
- *Suggested default: (a).*

**K8. Who reads upstream release data?**
- (a) A separate version-source module (endoflife.date and vendor pages), joined by software identifier. No module names another (ADR 0004); one more module; needs internet egress from wherever it runs.
- (b) Each collector reads its vendor's upstream itself. Simpler; mixes device reads and internet reads in one module, and duplicates logic.
- (c) No upstream in v1: "latest" only from the device (OPNsense with F, PVE apt index, OpenWrt nothing).
- *Suggested default: (a)*, opt-in, because it makes the core (or its executor) reach the internet, which some users refuse. Where that egress runs and how it is shown is K24.
- **Answered by ADR 0028** (10 December 2026): each collector fetches the latest version of its own product; a collector that fetches it from the internet makes that access visible to the user. This is (b); the suggested default (a), a separate opt-in version-source module, is overtaken. Whether the fetch can be turned off is not stated by the ADR.

**K9. Which upstream sources (O10, O11)?** Options are those of factual-open-questions O10 (endoflife.date alone, per-vendor sources, a local mirror, user-declared, mix). (Second pass, 10 Dec 2026: ADR 0028 settles who fetches, each collector for its own product; which sources stays open, and "the module's manifest" below is each collector's own.)
- *Suggested default:* endoflife.date for OPNsense, PVE and OpenWrt series and latest-per-series, Debian `debian.csv` for the PVE base, user declaration as override; state in the module's manifest that endoflife.date is a Beta API, that its release data is in MIT-licensed repository files while descriptions are CC BY-SA 3.0 (not to be copied), and that it answers `429 Too Many Requests` with an optional `Retry-After` and no published numeric limit (complements §5; this replaces the earlier "no stated data licence or rate limit"). ⚠ Weak for PVE: endoflife.date's `latest` is at minor granularity (review F20, K25). ⚠ Its dates can differ from the vendor's by a day (OpenWrt 24.10.8, review F21).

**K10. Software identifier for firmwares (C2.39).** purl has no evident type for "OPNsense firmware" or "OpenWrt release" (purl types read: deb, rpm, apk, docker, npm, cargo… vocabulary-mapping §4.3).
- (a) CPE 2.3 vendor:product (endoflife.date carries CPE identifiers, O10).
- (b) `pkg:generic/<name>` purl.
- (c) A contract-level list of well-known firmware names.
- *Suggested default: (a)*, as it is the identifier the upstream source already publishes; the maintainer must accept CPE alongside purl. ⚠ This contradicts §1.2, which "assumes C2.39 default (d)" (free name plus purl): (a) here is C2.39 option (b). Same question as contract C2.39; the two answers are listed side by side, not reconciled.

**K11. Empty sensor list: "not provided" or "nothing to report"?**
- (a) `not_provided` for the measure on that entity. Honest: no sensor ≠ "no temperature problem".
- (b) Nothing to report.
- *Suggested default: (a).*
- **Partly answered by ADR 0028** (10 December 2026): a value a collector does not provide is absent and listed in a `not_provided` list of dotted paths, and there is no separate "not applicable" state. The ADR does not say that an empty sensor list is such a case; (a) is consistent with it but stays a proposal.

**K12. Cadences.** 60 s health / 15 min inventory / 6 h device freshness / 24 h upstream, all user-overridable per target. *Suggested default:* these, with a lower bound per module in the manifest so a router is not polled every second.

**K13. PVE cluster modelling.**
- (a) One source per API endpoint; nodes as equipment; guests `hosted_on` nodes; per-node availability derived.
- (b) One source per node (each node's API separately). Independent failures; N credentials or one shared.
- *Suggested default: (a)*; `managed_by` (C2.14) points at nothing in v1 because the cluster is not an equipment.

**K14. TLS pinning for API targets (C5.11) and new refusal reasons.**
- (a) Pin the certificate fingerprint printed on the device at enrolment (commands above), compare on every connection; new reason codes `transport.tls_pin_mismatch` and `transport.host_key_mismatch`.
- (b) Pin on first use.
- *Suggested default: (a)*, mirroring C5.25 (b). Same question as contract C5.11 and C5.25. Whether a pin mismatch is a distinct state or a `refused` reason is part of contract C2.35 / KF-15.
- **Answered by ADR 0029** (10 December 2026): the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface; a fingerprint that changes is an alert. This is (a), with "copy" in place of "compare"; (b), pin on first use, is excluded. The reason codes stay proposals.

**K15. Parsing display strings (OPNsense `uptime`, `boottime`, `versions`).**
- (a) Parse with strict formats; any mismatch → `unknown`.
- (b) Treat them as `not_provided` in v1.
- *Suggested default: (a)* for `versions` and `boottime`; `cpu_usage/stream` left out of v1 until U7 is checked (overtaken on 11 December 2026: the stream's shape is verified live, §2.2, and ADR 0040 has it read in the first version). ⚠ Review note: `boottime` and `product_time` carry a time-zone abbreviation, not an offset, and the API does not return the zone; parsing them into UTC can be wrong even with a strict format.

**K16. Vendor health strings → contract states.** PVE disk `health`, ZFS pool `health`; mapping to `OK / Warning / Critical` and `smart.overall`. *Suggested default:* a written mapping table per module, reviewed by the maintainer, unknown strings → `unknown`. (Review note: the mapping table must be written first; it is a task before it is a decision. Same question as contract C2.29.)

**K17. Package-level freshness that needs an index refresh (OpenWrt `apk`/`opkg`, PVE `apt-get update`).** A refresh is a side effect (network, writes the index).
- (a) Never in observation; show "update list not refreshed by Portulan; age unknown".
- (b) An action `index.refresh` allowed under posture 2 (local consent).
- *Suggested default: (a)* for v1.

**K18. Drift acceptance in v1.** v1 collectors cannot detect drifts 1 and 2 (§5.2).
- (a) ADR 0002's acceptance applies to the product, not to v1; v1 is accepted on drifts 3 (partial) and 4.
- (b) Add a backup-server collector and an NFS-server reading to v1, widening ADR 0014.
- (c) (Added after review.) v1 ships; the drift 1 and 2 acceptance cases are tracked as a separate, named later milestone with the collectors they need (backup server, NFS server).
- *Suggested default:* none; the maintainer's call (ADR 0014 vs ADR 0002).
- **Answered by ADR 0018** (the maintainer, 9 December 2026): **(b)**. "The first usable version also includes a backup-server collector and a NAS / NFS collector, so that it detects all four drifts of ADR 0002." First targets: Proxmox Backup Server; OPNsense; OpenMediaVault, including SnapRAID; and NFS. See §10.

**K19. PVE SMART polling.** Whether SMART reads wake sleeping disks is unverified (a research task to run before this is settled). *Suggested default:* `skipsmart=1` on the frequent disk list; SMART every 6 h; user can disable per node.

**K20. Measures missing from the contract draft table.** `memory.zfs_arc`, storage usage per storage id, `updates.pending`. *Suggested default:* add storage usage as a common measure (component = storage id), keep the other two as module-own types (C2.2 (c)). Also to settle (review F5): what `memory.used` means across vendors (OPNsense's page-count formula vs Linux `MemTotal − MemAvailable` vs PVE `memory.used`). Same question as contract C2.31 and KF-11.
- **Partly answered by ADR 0028 and ADR 0030** (10 December 2026): memory used = total − available (ADR 0028); the names of what a module reports are declared by its manifest and are never a list fixed in the core (ADR 0030), so a measure "missing from the contract table" is declared by the module. How OPNsense's own `memory.used` (§2.2) and PVE's `memory.used` (§3.2) map onto total − available, and which measures are common types (ADR 0005), stay open.

### Questions added after the review (9 Dec 2026)

No suggested default is given for these; they record gaps the review found that had no number.

**K21. Do API keys and tokens satisfy ADR 0008's "SSH key only, never by password"?** (From KF-2.) ADR 0008: "Access is by SSH key only, never by password. The product gives the user the CLI commands to add a key." OPNsense uses an API key and secret created in the GUI; PVE a token secret. Two of three v1 collectors use no SSH key.
- (a) API keys and tokens count as keys, not passwords; ADR 0008 is read as covering them (an explicit reading the maintainer records).
- (b) They are outside ADR 0008's wording; a superseding ADR adds an "API credential" section (what kind, who creates it, expiry, how the product guides the user).
- (c) API-only appliances are reached only through an on-device executor over SSH (path C for OPNsense, path B/C for PVE), so ADR 0008 applies unchanged.
Same question as contract C5.5's consequence and the review's consolidated question 3.
- **Answered by ADR 0024** (10 December 2026): API keys and tokens are allowed for API collection, on condition that the credential has a read-only role, expires when the product allows it, and is shown in the interface as weaker than an SSH key; SSH access stays by key only, never by password. This is closest to (b), recorded as an ADR that complements ADR 0008; (c) is not required.

**K22. Where does "the list of permitted actions lives on the target" live when the executor runs next to the core?** (From KF-1.) For OPNsense and PVE path A, the generated policy is on the core host; the only bound on the device is the vendor's ACL.
- (a) The vendor credential's ACL plus the core-side executor's policy count as "the target decides", stated in the UI as weaker than an on-device policy.
- (b) Any posture above observation requires an on-device executor; core-side executors are limited to observation.
- (c) A superseding ADR defines a separate trust model for API-pulled targets.
- **Partly answered by ADR 0023 and ADR 0024** (10 December 2026): the "http" executor next to the core has its own local policy (ADR 0023), and the API credential is read-only and shown as weaker than an SSH key (ADR 0024). Whether a posture above observation needs an on-device executor (b) is not stated and stays open.

**K23. hwmon `temp*` channels reported in millivolt.** (From complements §7.) The kernel's `sysfs-interface.rst` says that for some chips "all temp* files … should contain values expressed in millivolt instead of millidegree Celsius". PVE path B and OpenWrt read `temp*_input` as `Cel` with scale 0.001 and would show a voltage as a temperature.
- (a) Treat the unit as unknown (value `not_provided`) for drivers on a list of such chips;
- (b) emit a temperature only when the channel label or driver identifies it as one;
- (c) emit the raw value with unit `mV` and let the user declare it.
A research task comes first (which drivers are such chips). Same question as contract C2.48.
- **Answered by ADR 0028** (10 December 2026): "Sensor channels reported in millivolts are 'not provided'." That is the outcome of (a); (c) is excluded. How a collector recognises such a channel is not stated and is still the research task above.

**K24. Internet egress of the version-source module.** (From K8, in passing.) Reading endoflife.date or vendor feeds makes some component reach the internet.
- (a) From the core host itself;
- (b) from a core-side executor with the `http` capability, so the egress is declared in `touches.network` and shown;
- (c) from a user-chosen executor.
In every case: is the upstream fetch shown to the user like ADR 0011's "this exchange travels in clear" display (destination, scheme), and is it off by default?
- **Partly answered by ADR 0028** (10 December 2026): there is no separate version-source module, each collector fetches the latest version of its own product, and "a collector that fetches the latest version from the internet makes that access visible to the user". Where the fetch runs ((a), (b) or (c); see also open question O21) and whether it is off by default stay open.

**K25. PVE "latest" from endoflife.date at minor granularity.** (From review F20.) endoflife.date gives `9.3` (2026-11-25), `8.4` (2025-04-09); the node reports `9.3.x`.
- (a) Compare only at minor level (`9.3` vs `9.3`), and take the same-minor latest from the node's apt index (`apt/update`) when present;
- (b) use endoflife.date only for series maintenance, never for "latest" on PVE;
- (c) find another upstream source for PVE point releases (none read; a research task).

**K26. PVE token expiry at enrolment.** (From review F11.) PVE tokens accept an expiry timestamp (Unix epoch seconds); ADR 0008 says "Ideally, keys rotate or expire regularly".
- (a) No expiry in v1 (current draft);
- (b) an expiry set at enrolment (duration to choose), with the UI warning before it lapses and a pasted command to renew;
- (c) the user chooses at enrolment.
- **Partly answered by ADR 0024** (10 December 2026): an API credential "expires when the product allows it", and each collector documents whether expiry is available. PVE tokens accept an expiry, so (a) is excluded; the duration and the renewal flow ((b) or (c)) stay open.

### Questions added on 10 December 2026 (from ADR 0018)

No suggested default is given here; recommendations are in `contract.md` §11.

**K27. What does ADR 0018's "NFS" target mean, and what reads it?** ADR 0018 lists "OpenMediaVault, including SnapRAID; and NFS" as separate first targets.
- (a) A generic NFS-server collector for any Linux host: a base-level executor reads the export table (e.g. `/etc/exports`, or the kernel's view through `exportfs -v`; both general knowledge, **UNVERIFIED**). OpenMediaVault is then one such host plus its own collector for the rest.
- (b) NFS exports read only through the OpenMediaVault collector (its API or its configuration); "NFS" in ADR 0018 names the feature, not another target.
- (c) Both: the generic collector of (a), and the OpenMediaVault collector also reports its exports; the core merges them as one entity seen twice.
- **Partly answered by ADR 0026 and ADR 0027** (10 December 2026): OpenMediaVault is read by an executor on the NAS over SSH that reads files and runs a few commands, and its RPC API is not used, so the "its API" path of (b) is excluded; the first version has a generic Linux host module (CPU, memory, disks, temperature, package versions) "so that a plain NFS server is covered for drift 4"; NFSv4 clients are not read (ADR 0027). No ADR says which module reads the export table of a plain NFS server; that part stays open (see `collectors-v1-targets.md`).

**K28. Drift 2: how does Portulan know that a machine "no longer needs" a share?** ADR 0002's case 2 is "a network file share (e.g. an NFS export) still open to a machine that no longer needs it". An export's allowed clients can be observed; "no longer needs" cannot.
- (a) The user declares, per export, which machines need it; an observed client outside that list is a drift (declared vs observed, contract §2.3).
- (b) A client is "no longer needing" when the inventory has it retired, unreachable for a long time, or no longer mounting the share (seen from a client-side collector such as PVE's storage list).
- (c) (a) as the rule, (b) as a hint shown as information.
- **Answered by ADR 0027** (10 December 2026): when the user has declared the clients of a share, any difference is an alert; when the user has not, a client that is retired, unreachable or unknown to the inventory is a warning, and a client with no observed use is information.

**K29. Drift 3: does SnapRAID parity count as "backup coverage" for a pool?** ADR 0018 includes SnapRAID with OpenMediaVault. SnapRAID protects a disk array with parity; whether a pool protected only by parity counts as "covered" for ADR 0002's case 3 ("a storage pool that no backup covers") is not stated anywhere.
- (a) No: parity is not backup; a pool with SnapRAID and no backup job is still a drift-3 finding, and the SnapRAID state is shown as its own information (e.g. last sync age).
- (b) Yes: a pool whose SnapRAID sync is recent counts as covered.
- (c) A distinct, lower coverage kind: covered by parity only, shown as a warning rather than an alert.
- **Answered by ADR 0026** (10 December 2026): SnapRAID is not backup; it is shown as "parity only", and a pool protected only by SnapRAID still counts as not backed up (drift 3). This is (a).

---

## 8. Contradictions and gaps with the ADRs and the contract draft

Each item is a finding for the maintainer, not a correction. Item n is cited as **KF-n**.

1. **"The list of permitted actions lives on the target" (ADR 0008) vs API pulls.** For OPNsense and PVE pulled from a core-side executor, the generated policy lives on the core host. The only bound on the device is the vendor's ACL (OPNsense privileges, PVE roles). Contract C5.5 ("a command the user pastes on the target") has no target to paste on. The ADR text assumes an executor on every target. → K22. **Partly answered by ADR 0023 and ADR 0025** (10 December 2026): the executor next to the core has its own local policy and is "an implementation of the contract like any other"; the pasted command of ADR 0025 is "on the target", and where it is pasted for a core-side executor is not stated.
2. **"Access is by SSH key only, never by password" and "the product gives the user the CLI commands to add a key" (ADR 0008) vs API appliances.** OPNsense uses an API key and secret created in the GUI; PVE a token secret. Neither is an SSH key. Whether these count as "passwords" under ADR 0008 is not said. → K21. **Answered by ADR 0024** (10 December 2026): API keys and tokens are allowed for API collection, read-only, expiring when the product allows it, and shown as weaker than an SSH key.
3. **Posture "observation only" (ADR 0008) cannot be enforced on OPNsense** if the user grants "System: Firmware" or "Status: Interfaces": the credential carries write power (U6; [OPN-IF]). Portulan's posture then describes its own intent, not the target's bound, unlike what ADR 0008 means by "the OS bounding the executor". **ADR 0029** (10 December 2026) sets the default to "Lobby: Dashboard" only with GET requests only, and offers "Status: Services" with a warning that it can also start and stop services; the finding still holds for any such optional privilege.
4. **"Latest version on the same release channel" (ADR 0003)**: OPNsense's on-device latest is same-**series** (`product_latest`), not same-channel across series; the upstream tags feed mixes development tags (O11). "Channel" and "series" are distinct and both are needed; contract C2.38 handles the channel, but no ADR says which one "latest" means when a newer series exists on the same channel. (Second pass, 10 Dec 2026: for a distribution package only, ADR 0028 says the lag is measured against the repository the package comes from and a newer upstream series is shown as information; for firmware the finding stands.)
5. **Strong identifiers (ADR 0006)**: with the minimal privileges proposed, none of the three yields a strong identifier for the **equipment** (no serial, no machine id). Only PVE guests get one (VM UUID). v1 merging rests entirely on weak identifiers, i.e. on C2.6.
6. **"A collector ideally runs on the edge device" (ADR 0011)** vs the v1 proposal running two of three collectors remotely. Allowed by "pulling remotely must also be possible", but the ideal case is the minority in v1.
7. **ADR 0002's four acceptance drifts vs ADR 0014's collector list**: drifts 1 and 2 need collectors (backup server, NFS server) ADR 0014 does not include (K18). **Answered by ADR 0018** (10 Dec 2026): both collectors are added to the first version.
8. **"Dedicated unprivileged account" (ADR 0008) vs OpenWrt**: root-only by default, no `useradd`, Dropbear non-root key path unverified, sysupgrade may drop the account (K6). **ADR 0029** (10 December 2026): a dedicated account kept across upgrades, subject to a live test on a real router.
9. **ADR 0008 target log rotation on OpenWrt RAM storage** (already contract C5.23); it also means the target log is lost on each sysupgrade and reboot.
10. **Contract C5.4 (b) + C5.5 (a)** make every new collection a pasted command; for the OpenWrt collector that is acceptable once, but every module update that changes a collection needs a new paste on every router. The contract draft does not say whether a module **version** change re-triggers C5.5. → contract C5.31. (10 Dec 2026: ADR 0017 confirms C5.4 (b) and leaves this open: "How a module's collections reach the target's policy (installation, update, signature) is still open.") **Answered by ADR 0025** (10 December 2026): the interface gives the user a command to paste on the target at each module installation or update, and the user sees what changes before running it.
11. **Contract §2.9 measure table**: `cpu.utilisation` in `%` while PVE gives a number described only as "current cpu usage" (fraction, unverified); no measure for storage usage per storage id; `filesystem.*` assumes a mount point component, which PVE storages, ZFS pools and LVM thin pools are not.
12. **Contract §2.12 `level`**: host packages on a PVE node (pending apt updates) fit none of ADR 0003's four levels cleanly ("firmware and OS" or "packages inside containers and VMs"; a hypervisor host is neither a container nor a VM).
13. **Contract C2.37 (b) fourth date** ("first newer version published"): none of the v1 sources gives it except the OPNsense tags feed; endoflife.date gives only the latest per series (O10). C2.37 (b) would fall back to (a) almost always in v1.
14. **Contract C2.32 (a) "not provided" vs filtered lists**: PVE silently filters storages and guests by permission [PVE-API]. An empty or short list is then neither "nothing to report" nor "not provided" but "not visible with this grant". The contract has no state for "partial by permission" (a candidate for C2.35 or a dataset-level `completeness` flag). → contract C2.49.
15. **Contract §2.11 states**: TLS pin mismatch and SSH host key mismatch are security events, not outages; mapping them to `refused` hides that. A distinct reason code is proposed (K14); the maintainer may prefer a distinct state. **Partly answered by ADR 0029** (10 December 2026): "A fingerprint that changes is an alert." How the source state names it is not stated.
16. **U7 in `open-questions.md`** lists camelCase OPNsense URLs; the ACL uses snake_case [OPN-ACL]. Also `cpu_usage/stream` is a stream, which a one-shot collection cannot sample without a convention. **Updated 11 December 2026**: both spellings reach the same handler (§2.1), U7 is narrowed, and the stream is read as a bounded sample (ADR 0040).
17. **Missing: index age.** ADR 0003 "latest" from the device (PVE apt index, OPNsense cached check) carries no reliable timestamp through the read-only paths; contract C2.40 `checked_at` will often be `not_provided`, and ADR 0003's lag duration then rests on an index of unknown age. The UI must say so (ADR 0003, Consequences: "says so instead of guessing"). Update (complements §3): for OPNsense the changelog index is refreshed daily by an unconditional cron, so its age is bounded (about a day and a half) though still not returned; for PVE, whether the apt index refreshes by itself is still unverified. (10 Dec 2026: ADR 0020 calls a source that "answers, but its data is old" stale, a warning. A device index of unknown age cannot be classed stale or fresh; contract C2.36 and C2.52 must say what the interface shows then.)
18. **ADR 0011 "Nothing of the contract travels in clear"**: fine for these three (HTTPS, SSH). But OpenWrt's LuCI/ubus HTTP path is often plain HTTP on the LAN (general knowledge); this draft avoids it rather than showing it as "in clear". If a later module uses it, C5.10 applies.

---

## 9. Sources

Research files (Proposed material; unverified live):

- `docs/research/factual-open-questions.md`: sections O10, O11, O15, U4, U5, U6.
- `docs/research/vocabulary-mapping.md`: §4.1 (health), §4.3 (software identification), §4.6 (UCUM).
- `docs/drafts/contract.md` (PROPOSED): questions cited by number.

Primary sources read on 9 December 2026 (source code is the branch head on that date, not a release; nothing called live):

- **[PVE-API]** Proxmox VE API schema, `https://pve.proxmox.com/pve-docs/api-viewer/apidoc.js` (permissions and return fields extracted for the endpoints listed in 3.1).
- **[PVE-UM]** Proxmox VE user management chapter, `https://pve.proxmox.com/pve-docs/chapter-pveum.html` (API tokens, privilege separation, PVEAuditor, `Sys.Audit`, `VM.Audit`, `Datastore.Audit`, `pveum` examples).
- **[OPN-SYS]** `https://raw.githubusercontent.com/opnsense/core/master/src/opnsense/mvc/app/controllers/OPNsense/Diagnostics/Api/SystemController.php`
- **[OPN-FW]** `…/controllers/OPNsense/Core/Api/FirmwareController.php` (`statusAction`), `…/src/opnsense/scripts/firmware/product.php`, `…/scripts/firmware/latest.php`
- **[OPN-ACL]** `…/src/opnsense/mvc/app/models/OPNsense/Core/ACL/ACL.xml`
- **[OPN-IF]** `…/controllers/OPNsense/Interfaces/Api/OverviewController.php`
- **[OPN-MK]** `https://raw.githubusercontent.com/opnsense/core/master/Makefile` (community vs business minor numbers)
- **[PROCD]** `https://raw.githubusercontent.com/openwrt/procd/master/system.c` (`system board`, `system info`)
- **[OWRT-OSREL]** `https://raw.githubusercontent.com/openwrt/openwrt/openwrt-25.12/package/base-files/files/usr/lib/os-release` and the `openwrt-24.10` equivalent; `…/openwrt-25.12/include/version.mk` (`%B` = `SOURCE_DATE_EPOCH`); `…/main/package/base-files/files/etc/openwrt_release`
- **[OWRT-APK]** `https://raw.githubusercontent.com/openwrt/openwrt/{openwrt-25.12,openwrt-24.10}/config/Config-build.in` (`USE_APK`)
- **[RPCD]** `https://raw.githubusercontent.com/openwrt/rpcd/master/include/rpcd/session.h` (`RPC_SESSION_ACL_DIR`), `…/session.c`

Not reachable in this run: `https://openwrt.org/docs/techref/ubus` and the OpenWrt apk cheat sheet (timeouts). Claims that would have come from them are marked UNVERIFIED.

---

## 10. Collectors added by ADR 0018 (added 10 Dec 2026, not yet drafted)

**Overtaken (second pass, 10 December 2026).** These targets are now researched in `docs/drafts/collectors-v1-targets.md` (PROPOSED), and ADRs 0026 and 0027 decide their access paths and drift rules: OpenMediaVault is read by an executor on the NAS over SSH under an unprivileged account, sudo limited to exact commands (`smartctl`, `snapraid`), its RPC API not used; Proxmox Backup Server through a read-only API token with a narrow grant (`Audit` on `/` without propagation, `Audit` on `/system`, `DatastoreAudit` on `/datastore`; fallback `Audit` on `/` if a live test shows it is not enough); a generic Linux host module is in the first version; SnapRAID is not backup (ADR 0026). Drift rules 1 to 3 are in ADR 0027. The text below is kept as written; "nothing below has been researched" and the "research tasks" paragraph no longer describe the state of the project.

**Settled (ADR 0018).** The first version includes a backup-server collector and a NAS / NFS collector. First targets: Proxmox Backup Server, OPNsense (already above), OpenMediaVault including SnapRAID, and NFS. They are modules; the core knows none of them (ADR 0004).

Nothing below has been researched. No vendor fact is claimed; every item is a task or a question.

| Drift (ADR 0002) | What a collector must provide | Candidate collector | Open points |
|---|---|---|---|
| 1. GC never configured on a backup server whose storage fills up | per datastore: usage (`filesystem.used` / `size` or a storage measure, K20) and the garbage-collection schedule, `null` when none is configured (contract §3, second manifest example, already sketches this as `gc_schedule`) | Proxmox Backup Server | Access path (HTTP API with a read-only token, or an on-host executor) is unread: research task (**answered by ADR 0026**: read-only API token with a narrow grant). Same trust-model questions as OPNsense and PVE (K21, K22). Drift 1 combines two observed facts (contract C2.11). |
| 2. NFS export open to a machine that no longer needs it | per export: path and allowed clients | OpenMediaVault and/or a generic NFS server (K27) | K27 (which target; partly answered by ADR 0026), K28 (what "no longer needs" means; **answered by ADR 0027**). |
| 3. Storage pool no backup covers | pools and their backup coverage; which datastores or jobs cover which pool | PVE (above), Proxmox Backup Server, OpenMediaVault | K29 (SnapRAID parity vs backup; **answered by ADR 0026**: not backup). Relating a PBS job to an OpenMediaVault pool needs a relationship (`backed_up_by`, contract §2.4) that some module can observe: research task. |
| 4. Root filesystem of a remote server filling up | root filesystem usage | all of them | Already covered for the three original collectors; the new ones need the same measure. ADR 0026 adds a generic Linux host module so that a plain NFS server is covered. |

Research tasks before these collectors can be drafted (not decisions): Proxmox Backup Server API, privileges and GC configuration fields; OpenMediaVault access (API or RPC, credentials, read-only role if any) and where it exposes NFS exports and SnapRAID state; the generic NFS export table and the kernel's view of active exports; whether any of them exposes a strong identifier (ADR 0006).

---

## Cross-reference of duplicated questions across drafts (added after review)

The same question is asked in more than one draft. Neither is deleted; answer them together. Source: review §2.3, completed.

| Topic | `contract.md` | this draft | `security-ai-and-widgets.md` |
|---|---|---|---|
| Who performs HTTP API pulls | C5.8 | K1 (**answered by ADR 0023**) | — |
| Untrusted-text wire marking | C4.7 | (uses the contract form; **overtaken by ADR 0028**: envelope with a `provenance` field) | layer 2, S13 (S5, S6, S11 for parts) |
| Field name `origin` (fact origin vs provenance) | C2.43 | — | S14 |
| Which strings are untrusted; returned by default | C2.44 | — | S15, S16 |
| Module texts untrusted / not tool descriptions | C4.6, C4.8 | — | S4 |
| No code in front-end parts until O6 | C3.9 | — | W2 |
| TLS pinning of API targets | C5.11 | K14 (**answered by ADR 0029**) | — |
| Host-key confirmation at enrolment | C5.25 | K14 (b) (⚠ second pass: the matching option is K14 (a), which mirrors C5.25 (b); K14 (b) is pin on first use. **Answered by ADR 0029**) | — |
| Software identifier | C2.39 | K10 (and §1.2, which assumes the other option) | — |
| Freshness of "latest" / index age | C2.40 | K9, KF-17 | — |
| PVE latest granularity | — | K25 | — |
| Fallback if the shell executor fails | C5.29 | K5 (partly answered by ADR 0029) | — |
| Empty sensor list vs "not applicable" | C2.33 | K11 (partly answered by ADR 0028: no "not applicable" state) | — |
| Measure list gaps; meaning of `memory.used` | C2.31 | K20 (partly answered by ADR 0028 and ADR 0030), KF-11 | — |
| Health string mapping | C2.29 | K16 | — |
| OPNsense privileges and version source | — | K2 (**answered by ADR 0029**), K3 (K3 follows from K2; partly answered by ADR 0028) | — |
| Channel shape | C2.38, C2.45 | §2.3, §4.3 (object form) | — |
| `not_provided` path names | C2.32, C2.46 | §1.2 (dotted paths; **now ADR 0028**) | — |
| API credentials vs "SSH key only" | C5.5 (consequence) | K21 (**answered by ADR 0024**) | — |
| Policy location for core-side executors | C5.5 | K22 (partly answered by ADR 0023 and ADR 0024) | — |
| hwmon millivolt channels / units | C2.27, C2.28, C2.48 | K23 (**answered by ADR 0028**) | — |
| "Partial by permission" | C2.49 | KF-14 | — |
| Module version update vs pasted command | C5.31 | KF-10 (**answered by ADR 0025**) | — |
| Target log on volatile storage | C5.22, C5.23 | §4.5, KF-9 | — |
| Drift acceptance in v1 | C6.4 | K18 (**answered by ADR 0018**) | — |
| NFS target; drift 2 signal; SnapRAID and drift 3 (added 10 Dec 2026) | CF-26, CF-27, C2.11 | K27 (partly answered by ADR 0026), K28 (**answered by ADR 0027**), K29 (**answered by ADR 0026**), §10 | — |
| Coverage degree of guests seen through the hypervisor (added 10 Dec 2026) | C2.24, C2.54 | §1.2 (who sets the degree: **ADR 0028**, each module declares it) | — |
| Stale source and index age (added 10 Dec 2026) | C2.36, C2.52 | KF-17 | — |

`CF-n` = `contract.md` §9 finding n; `KF-n` = this draft's §8 finding n.

## Changes after review (9 Dec 2026)

Applied from `docs/drafts/review-of-drafts.md` and `docs/research/complements.md`. Nothing here is decided; no decision content of an Accepted ADR was changed.

1. Header: `complements.md` now exists; reference conventions (§ for sections, KF-n / CF-n for findings) added.
2. §1.2: wrong cross-reference "C2.10 table" corrected to the contract's §2.10 table. `KiBy` UNVERIFIED mark lifted (valid UCUM, with UCUM's "not yet standardized" caveat on binary prefixes; review F18). Inconsistency between the assumed C2.39 (d) and K10's CPE flagged.
3. §2.2: added review facts F4 (configured `name`, "Licensed until" entry), F5 (`memory.used` formula), F6/F7 (time-zone abbreviation in `boottime` and `product_time`).
4. §2.3: `changelog.cron` default enablement changed from "unverified" to "registered unconditionally, daily" (complements §3, F9); OPNsense EOL statements in release notes added.
5. §3.2 and §4.2: kernel temperature units changed to the verbatim "millidegree Celsius", with the millivolt exception flagged (K23). §4.2 "the router read on 8 December" rephrased generically ("one router read during research"). PVE `used_fraction` noted.
6. §3.3: endoflife.date PVE minor-granularity problem added (F20, re-read on endoflife.date 9 Dec 2026), with K25.
7. §3.5: PVE token expiry format (Unix epoch seconds) is documented (F11); K26 added. Note that the OpenSSH/Dropbear `from=` contrast rests on U4.
8. §4.1, §3.5: the rule "must never emit `from=`" turned into a proposal conditional on U4, which stays Unverified until a live test.
9. §4.3: 24.10.8 date disagreement stated (OpenWrt pages 26 July 2026; endoflife.date 2026-07-25; git tag 2026-07-24T23:54:19Z); example value marked illustrative.
10. §4.5: reliance on C5.22 (a) / C5.23 (c)+(a) flagged "⚠ narrows ADR 0008"; C5.23 (b) named as the ADR-compliant option.
11. §5.1: reliance on C2.6 (c) flagged "⚠ contradicts ADR 0006"; the result under the ADR-compliant C2.6 (a) shown alongside.
12. K5 (b): "contradicts the tested-hardware limit" rephrased as a question for the maintainer (review §1.2).
13. K6, K16, K19: noted as depending on research tasks first. K9: endoflife.date licence and rate-limit wording updated (complements §5), PVE and OpenWrt caveats added. K10, K14, K15, K20: cross-draft notes added.
14. K18: option (c) added (v1 ships, drifts 1–2 tracked as a named later milestone).
15. New questions K21–K26 (API credentials vs ADR 0008; policy location for core-side executors; hwmon millivolt channels; internet egress of the version-source module; PVE latest granularity; PVE token expiry).
16. §8 findings now cited as KF-n, with pointers to the new questions; references "contract N.M" now written "contract §N.M".
17. Cross-reference table of duplicated questions added.

## Changes (10 Dec 2026)

Applied against ADRs 0017–0021 and the shell-executor prototype (`prototypes/shell-executor/README.md`). Nothing here is decided beyond what those ADRs say; no question was deleted.

1. Header: update note; ADR 0018's added targets (Proxmox Backup Server, OpenMediaVault including SnapRAID, NFS) named; this draft still details only OPNsense, Proxmox VE and OpenWrt.
2. §1.1 Settled: ADR 0017 (named collections), ADR 0018 (backup-server and NAS / NFS collectors), ADR 0019 (coverage degree for every entity, networks included as amended on 10 Dec 2026), ADR 0020 (stale source, worst-state order) added.
3. §1.2, §2.5, §4.5: "assumes C5.4 default (b)" replaced by "follows ADR 0017". A coverage-degree paragraph added (ADR 0019), with guests seen through the hypervisor pointed at contract C2.54 and deduced entities at "seen from outside" (contract C2.24, default changed).
4. **K18 answered by ADR 0018** (option (b)); KF-7 marked answered. §5.2 drift matrix updated to point at the added collectors.
5. K1: ADR 0017 note (the pulling executor's policy holds URL and method). K5: prototype result added; the remaining blocker is a run on a real router and Dropbear. KF-10: ADR 0017 leaves module updates open. KF-17: ADR 0020's "stale" and the unknown index age.
6. §4.1 and §4.7: prototype facts (OpenWrt 23.05.5 x86-64 rootfs, `awk` required, `jsonfilter` lenient, `timeout(1)` and `od` absent, unbounded stream input; the image runs unprivileged in a container; Dropbear not exercised).
7. New questions K27 (meaning of the "NFS" target), K28 (drift 2 "no longer needs it" signal), K29 (SnapRAID parity and drift 3). New §10 listing what the ADR 0018 collectors must provide per drift, with research tasks and no vendor claims.
8. Cross-reference table: K18 marked answered; rows for K27–K29, coverage of guests, stale sources.
9. ADR 0021 (Rust `[patch]` / `[replace]` refused, yanked crates blocked at fetch) touches no question in this draft.

## Changes (10 Dec 2026, second pass)

Applied against ADRs 0022–0031 (Accepted 10 December 2026). Nothing here is decided beyond what those ADRs say; no question, option or section was deleted. Where this draft and an Accepted ADR differ, the ADR wins.

1. Header: second-pass note. §1.1 Settled: the worst-state order corrected to ADR 0020's text ("warning = stale (same rank)"; the line read "warning > stale"); lines added for ADRs 0023, 0024, 0025, 0026, 0028, 0029 and 0030.
2. §1.2: marks on the assumed contract defaults that an ADR now answers (C5.8, C5.12, C2.32, C5.5) or overtakes: UCUM "not adopted" and the measure table (ADR 0028, ADR 0030), the separate version-source module (ADR 0028), the coverage degree computed by the core (ADR 0028).
3. §2: executor placement and credential (ADR 0023); OPNsense default privilege, with "Status: Interfaces" and "System: Firmware" noted as not named by ADR 0029; fingerprint copied, not compared (ADR 0029); the `"untrusted": true` marking of the examples (ADR 0028); API key vs "SSH key only" (ADR 0024).
4. §3: token expiry (ADR 0024); fingerprint (ADR 0029); §3.6 "not a v1 collector" (ADR 0018), guest-level backup matching (ADR 0027), generic Linux host module (ADR 0026).
5. §4: OpenWrt account (ADR 0029); extractors (ADR 0025); changed host key is an alert (ADR 0029).
6. §5.2, §5.3: SnapRAID and generic host marks (ADR 0026); "deduced" flagged as not being a coverage degree.
7. §7: K1 (ADR 0023), K2, K6, K14 (ADR 0029), K8, K23 (ADR 0028), K21 (ADR 0024), K28 (ADR 0027), K29 (ADR 0026) marked answered; K3, K11, K20, K24 (ADR 0028, ADR 0030), K5 (ADR 0029), K22 (ADR 0023, ADR 0024), K26 (ADR 0024), K27 (ADR 0026, ADR 0027) marked partly answered, each saying what stays open. K4, K7, K9, K10, K12, K13, K15–K17, K19 and K25 are not answered by any ADR.
8. §8: KF-1, KF-2, KF-3, KF-4, KF-8, KF-10, KF-15 annotated.
9. §10: overtaken note (targets researched in `collectors-v1-targets.md`; ADRs 0026 and 0027).
10. Cross-reference table: answered marks; the "K14 (b)" reference flagged (the matching option is K14 (a)).

## Changes (11 Dec 2026)

OPNsense facts already established before this draft are stated as such instead of being marked UNVERIFIED or derived again. Nothing here is a decision; no question, option or section was deleted.

Verified on the maintainer's firewall, by read-only probes:

1. OPNsense 26.7.3_11, 27 September 2026: `systemResources`, `systemTemperature`, `systemTime` and `systemDisk` under `/api/diagnostics/system/` each answer a GET; paths the firewall does not have answer 404; the version text carries a revision suffix (`26.7.3_11`).
2. OPNsense 26.7, 3 October 2026: HTTP Basic authentication with key and secret; the five text fields of `system_time` (§2.2, `uptime` row).
3. 9 October 2026: the shape and cadence of `api/diagnostics/cpu_usage/stream`; `system_resources` returns memory only; `getActivity` carries no processor figure as a number (§2.2, `cpu.utilisation` row).

Read in the OPNsense source at tag 26.7.3, not observed live: the router accepting both URL spellings; the status codes; the field names of `system_resources`; `system_information`; `system_swap`; the per-row fields of `interfaces_info`; the meaning of the stream's fields and of its first event; "Lobby: Dashboard" admitting `api/diagnostics/cpu_usage/*`; `firmware/info` refreshing the package catalogue.

Still **UNVERIFIED** (`docs/open-questions.md` U6, U7, U11): a key holding "Lobby: Dashboard" alone on every path read; the live field names of `system_resources`, `system_temperature` and `system_disk`; `system_information` live; `api/core/service/search`; everything about `firmware/status`, the TLS certificate, the user creation steps and path B in this section.

Changed in place: header; §2.1 (URL spelling, authentication, status codes); §2.2 rows `memory.total`, `cpu.utilisation`, `uptime`, swap, installed version, interfaces; §2.7 (the generic `versions` example); K15; §8 item 16.
