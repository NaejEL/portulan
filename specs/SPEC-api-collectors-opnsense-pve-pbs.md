# SPEC — First API collector modules: OPNsense, Proxmox VE, Proxmox Backup Server
Status: BLOCKED
Blocking questions: Q21
Files scope: modules/opnsense/**, modules/proxmox_ve/**, modules/proxmox_backup/**
Depends on: SPEC-module-runtime, SPEC-http-executor
Priority: 6

## Context

- **ADR 0030 and ADR 0031 (Accepted, 10 December 2026).**
  1. A module is a directory. It holds a declarative manifest, which is enough for the simple cases, and a JavaScript script for what the manifest cannot express. The script runs in QuickJS, embedded in the core. Tests are written in JavaScript. Shipped modules are written exactly like third-party modules: **no Rust per module**.
  2. The engine is bounded: a memory limit, a maximum time per script, and no access to the system.
  3. The core stays agnostic: the names of what a module reports are declared by the module's manifest, never fixed in the core.
  4. YAML manifests are read with `yaml-rust2` (ADR 0031).
- **ADR 0032, ADR 0034 and ADR 0035 (Accepted, 10 December 2026).**
  - ADR 0032: a script may request the collections its own manifest declares, through a host function. Each request still goes through the executor and its local policy. This spec uses the host request function of SPEC-module-runtime, `host.collect(name, parameters)`. An earlier version of this spec was blocked on that point.
  - ADR 0034: the credential header is generic: the executor's policy describes the header's name and its prefix, and the http executor knows no product. The accepted request methods are a setting of each module, with no product-specific exception.
  - ADR 0037: "The module's manifest declares the request methods it uses." "Anything beyond GET is an explicit opt-in by the user, in the front end." These three modules declare GET only, so they need no opt-in.
  - ADR 0038: a destination that a module declares as internet access "is checked by ordinary validation against public root certificates. An appliance stays pinned by fingerprint." A declared field absent from a record row means not provided.
  - ADR 0036: the executor protocol's base profile; a cut or timed-out result "is never presented as complete".
  - ADR 0035:
    - an appliance read over HTTP is enrolled by creating the key on the appliance and pasting it into Portulan together with the TLS fingerprint. No command is pasted on these three appliances;
    - the Proxmox VE grant is the role `PVEAuditor` on `/`, for a privilege-separated token with an expiry;
    - the OPNsense latest version is read from endoflife.date, and shown to the user as an internet access. What that site publishes is untrusted text;
    - the first application modules are Lidarr, Navidrome and slskd. They are specified in SPEC-application-modules, not here.
- **How this spec carries what is not a number** (SPEC-core-model-and-collector-output, scope 3a to 3c). An earlier version spoke of "facts" and "common attributes" that the core model could not carry. They are now:
  - **states**: one typed value on an entity (boolean, word, text, timestamp), for example whether a guest is covered by a backup job;
  - **records**: rows of a dataset the module declares, for example one row per datastore or per backup group;
  - **links**: for example a guest hosted on a node.

  Every such name is declared in the module's own manifest (`returns`). None is fixed in the core, and none is a glossary term.
- **The runtime is specified separately** as SPEC-module-runtime (Priority 5, depends on SPEC-core-model-and-collector-output), which is drafted. This spec refers to its parts by role only: the **loader**, the **declarative mapping forms**, the **host API** given to scripts and tests, the **recorded-answer form** and the **test subcommand**. Every assumption about them is listed under Risks.
- **Accepted ADRs this spec must not contradict:**
  - ADR 0002: the core knows no service. Firewalls, hypervisors and backup servers are modules. A source that cannot be reached is never confused with "nothing to report". The four acceptance drifts are the floor.
  - ADR 0003: freshness means the installed version and the latest version on the **same channel**, plus three optional dates under distinct names. "Not provided" is a normal state.
  - ADR 0004:
    - no module ever names another module;
    - shipped and third-party modules have the same format;
    - a third party can add a module "without recompiling";
    - the manifest declares everything the module touches;
    - content with no code, drift rules included, is a module too;
    - shipped modules get no privilege that third-party modules lack.
  - ADR 0006 / ADR 0019: four entity types, strong and weak identifiers, and a coverage degree on every entity.
  - ADR 0017: the core sends only a collection name and typed parameters. An unknown name is refused.
  - ADR 0018: the first version detects all four drifts.
  - ADR 0020: a service has an administration page link. The address a module discovers is used unless the user declares one, and the declared address wins.
  - ADR 0022: the manifest declares the named collections and what each returns.
  - ADR 0023: an "http" executor runs next to the core. The credential comes from the vault with each request.
  - ADR 0024, as amended by ADR 0034: an API token must have a read-only role, and must expire when the product allows it. Each collector documents its role and whether expiry is available.
  - ADR 0025: manifests are YAML or JSON, and what reaches a target is JSON. The executor has four minimal extractors (whole output, line, field, key=value). Everything else is extracted by the core.
  - ADR 0026: the PBS token gets `Audit` on `/` without propagation, `Audit` on `/system`, and `DatastoreAudit` on `/datastore`. If a live test shows that is not enough, fall back to `Audit` on `/`.
  - ADR 0027:
    - drift 1 is an alert when no garbage collection (GC) is scheduled and usage is ≥ 80 %;
    - drift 1 is an alert when GC has not run for 14 days and usage is ≥ 80 %;
    - drift 1 is a warning when the estimated full date is less than 30 days away;
    - the drift 1 thresholds can be changed;
    - drift 3 at guest level is matched through the PVE storage that points at the backup datastore, then by VMID when there is a single PVE source, then by a mapping the user declares;
    - rules use fixed operators combined with all / at least one, and there is no query language.
  - ADR 0028:
    - every string read from equipment goes in an untrusted-text envelope with a `provenance` field;
    - measure names are dotted, and units come from a closed list of UCUM units;
    - memory used = total − available;
    - `not_provided` is a list of dotted paths;
    - each module declares the coverage degree it brings;
    - each collector fetches the latest version of its own product, and internet access for that is made visible;
    - "same channel" means the package's repository;
    - PBS dates are the package-history install date and the changelog date, each labelled as such.
  - ADR 0029, as amended by ADR 0034: the OPNsense key holds "Lobby: Dashboard" only. "Status: Services" is an option, with a warning that it can also start and stop services. "Only GET requests to OPNsense" is expressed through the module's accepted-methods setting (ADR 0034), not as a special case in the executor or the core.
- **Proposed material, not decisions:** `docs/drafts/collectors-v1.md` (§2 OPNsense, §3 Proxmox VE, §9 sources) and `docs/drafts/collectors-v1-targets.md` (§2 PBS, §5 OPNsense refresh, §8 sources).
  - They supply the endpoint lists, permissions, field names and source tags ([OPN-SYS], [OPN-DISK], [OPN-ACL], [OPN-DASH], [OPN-SVC], [PVE-API], [PVE-UM], [PBS-API], [PBS-UM], [PBS-DSCFG], …) that the recorded answers must follow.
  - Facts they mark UNVERIFIED stay UNVERIFIED here, with the exceptions listed next.
- **OPNsense facts that are established and need no new research** (the maintainer, 8 December 2026: the OPNsense reading work is already done and is not to be redone):
  - **URL spelling.** The router camelises each URL segment, so `system_resources` and `systemResources` reach the same handler, and since the 25.7 series the default ACLs spell the URLs in snake_case (release notes of the 25.7 series, https://docs.opnsense.org/releases/CE_25.7.html). This spec uses snake_case. The drafts' "snake_case routing UNVERIFIED" is lifted.
  - **The four system readings answer on a live firewall.** `system_resources`, `system_temperature`, `system_time` and `system_disk` were read on a live OPNsense 26.7 by the maintainer in October 2026. `system_time` returns five text fields: `uptime` (for example `"17 days, 23:24:10"`), `datetime`, `boottime` and `config` (wall-clock text with a time-zone abbreviation), and `loadavg` (for example `"0.07, 0.14, 0.15"`). None is a number.
  - **`system_resources` gives memory only**: `memory.total`, `memory.used` and, with ZFS, `memory.arc`; no swap and no processor figure (`SystemController.php`, https://github.com/opnsense/core/blob/26.7.3/src/opnsense/mvc/app/controllers/OPNsense/Diagnostics/Api/SystemController.php).
  - **`system_information`** answers `{name, versions, updates}`; its first `versions` entry has the form `OPNsense 26.7.3-amd64` (same source file). Read in source, not yet on a live firewall.
  - **The processor figure** exists only as a never-ending event stream, `api/diagnostics/cpu_usage/stream`, admitted by "Lobby: Dashboard" (`ACL.xml`, https://github.com/opnsense/core/blob/26.7.3/src/opnsense/mvc/app/models/OPNsense/Core/ACL/ACL.xml). Its first event is the average since boot. SPEC-http-executor reads one bounded answer per request and cannot read a stream, so this version does not provide the OPNsense processor measure (Q5).
  - **`api/core/firmware/info` is an action**, not a read: it makes the firewall refresh its package catalogue (`query.sh`, https://github.com/opnsense/core/blob/26.7.3/src/opnsense/scripts/firmware/query.sh). It is on the never-call list.
- **Repository state at the time of writing:**
  - The Cargo workspace has one crate, `core/` (`Cargo.toml`, `src/lib.rs`).
  - There is no `modules/`, `executors/` or `schemas/` directory.
  - SPEC-module-runtime, SPEC-http-executor and SPEC-core-model-and-collector-output are in `specs/` and are built before this spec (Depends on).
  - In `tools/supply-chain/container/run.sh`, the `build` mode runs only `cargo build` and `cargo test`. Nothing in it runs module tests yet (see Q17).
  - `tools/supply-chain/check-all.sh` function `ac15` fails if the root build log contains the string `fixture`. Recorded answers therefore live under `testdata/`, as SPEC-module-runtime names it, and no test or path of this spec contains that word.
- No live device is available. Every recorded answer is written from the documented schemas and the cited facts, and is marked synthetic. "Recorded answer" here names the **form** that the runtime replays, not the origin of the data.

## Scope

1. **Three module directories**, written exactly as a third party would write them. Each contains:
   - a manifest;
   - at most one mapping script;
   - recorded answers (`testdata/`), each carrying its `about` key;
   - the expected outputs;
   - JavaScript tests;
   - a `README.md`.

   The directories are `modules/opnsense/`, `modules/proxmox_ve/` and `modules/proxmox_backup/`. Names: Q1. Manifest format, file names and test location are those of SPEC-module-runtime (Q2). There is no Rust code, no Cargo manifest and no build script in any of them.
2. **Manifests.** Each collection is one request, which the http executor runs (ADR 0023). Every collection of these three modules uses the GET method. That is each module's own declared value (ADR 0034, ADR 0037); it is not a rule of the executor. Each `http` request states `method: GET` and `touches.http` lists each `{method, path}` pair, as SPEC-module-runtime fixes, so the listing's `opt_in_methods` is empty. In the http executor's policy, each appliance is a target with `tls.trust: "pin"` and its `tls.pin`; endoflife.date is a target with `tls.trust: "public_roots"` and no `credential_header` (SPEC-http-executor). Path and query parameters are typed. Each manifest also declares:
   - its touches: network destinations, the credential and its scheme (below), and what it writes to the inventory;
   - the coverage degree it brings per entity type;
   - in `returns`, every measure, state (with its type and words), dataset (with its fields), link type, identifier scheme and software level it emits;
   - what it never provides.

   Mappings go into the manifest's declarative forms wherever those forms can express them. The script handles only the rest.

   **Credential scheme per module (ADR 0034).** The manifest states the scheme, and the executor's policy carries the header's name and prefix. The vendor formats below come from the drafts' sources and are not tested live.

   | Module | Scheme | Header name | Prefix | Value from the vault |
   |---|---|---|---|---|
   | opnsense | Basic (RFC 7617) | `Authorization` | `Basic ` | key and secret |
   | proxmox_ve | generic header | `Authorization` | `PVEAPIToken=` | `<user>@<realm>!<token id>=<secret>` [PVE-API] |
   | proxmox_backup | generic header | `Authorization` | `PBSAPIToken=` | `<token id>:<secret>` (`collectors-v1-targets.md` §2.1) |

   **The manifest keys for this (SPEC-module-runtime Q27, AC38).**
   - The credential's entry in `touches.credentials` carries `header`: for `opnsense`, `{name: Authorization, prefix: "Basic ", form: basic}` (the http executor sends the encoded value after the prefix); for `proxmox_ve`, `{name: Authorization, prefix: "PVEAPIToken=", form: value}`; for `proxmox_backup`, `{name: Authorization, prefix: "PBSAPIToken=", form: value}`.
   - `opnsense` declares endoflife.date in `touches.internet`, as `{name: endoflife_date, base_url: "https://endoflife.date"}`. The request of `latest_version`, and its entry in `touches.http`, carry `destination: endoflife_date`.
   - Each collection that is not `request_only` carries the `interval` of Q16.

   **Collections, and which ones the script requests (ADR 0032).** A reading starts with one collection that the core runs. Its script then requests the other collections of the same manifest through `host.collect(name, parameters)`, with values taken from the answers it already has. Several readings may start with the same request under different collection names: a collection is a name, and each reading has its own cadence (Q16). Paths have the prefix `/api2/json` for PVE and PBS (UNVERIFIED for PBS, see Q8). `{node}` of PBS is set at enrolment (Q8); every other parameter value comes from an earlier answer.

   *opnsense.* No collection needs an earlier answer, so the script requests nothing.

   | Collection the core runs | GET request |
   |---|---|
   | `system_resources` | `/api/diagnostics/system/system_resources` |
   | `system_temperature` | `/api/diagnostics/system/system_temperature` |
   | `system_disk` | `/api/diagnostics/system/system_disk` |
   | `system_time` | `/api/diagnostics/system/system_time` |
   | `system_information` | `/api/diagnostics/system/system_information` |
   | `service_search` (optional, needs "Status: Services") | `api/core/service/search` |
   | `latest_version` | the endoflife.date entry for OPNsense (Q6); another destination, declared as internet access, with no credential |

   *proxmox_ve.*

   | Collection the core runs | GET request | Collections the script requests |
   |---|---|---|
   | `health` | `/nodes` | per online node: `node_status {node}`, `node_storage {node}` |
   | `disks` | `/nodes` | per online node: `disks_list {node}`, `disks_zfs {node}` |
   | `guests` | `/nodes` | per online node: `qemu {node}`, `lxc {node}`; per guest: `qemu_config {node, vmid}` or `lxc_interfaces {node, vmid}` |
   | `backup` | `/cluster/backup` | `not_backed_up`, `storage_config` |
   | `freshness` | `/nodes` | `version`; per online node: `apt_versions {node}`, `apt_update {node}`, `apt_repositories {node}` |

   | Requested collection | GET request |
   |---|---|
   | `node_status {node}` | `/nodes/{node}/status` |
   | `node_storage {node}` | `/nodes/{node}/storage` |
   | `disks_list {node}`, `disks_zfs {node}` | `/nodes/{node}/disks/list`, `/nodes/{node}/disks/zfs` |
   | `qemu {node}`, `lxc {node}` | `/nodes/{node}/qemu`, `/nodes/{node}/lxc` |
   | `qemu_config {node, vmid}` | `/nodes/{node}/qemu/{vmid}/config` |
   | `lxc_interfaces {node, vmid}` | `/nodes/{node}/lxc/{vmid}/interfaces` |
   | `not_backed_up` | `/cluster/backup-info/not-backed-up` |
   | `storage_config` | `/storage` |
   | `version` | `/version` |
   | `apt_versions {node}`, `apt_update {node}`, `apt_repositories {node}` | `/nodes/{node}/apt/versions`, `…/apt/update`, `…/apt/repositories` |

   *proxmox_backup.*

   | Collection the core runs | GET request | Collections the script requests |
   |---|---|---|
   | `node_status {node}` | `/nodes/{node}/status` | none |
   | `disks {node}` | `/nodes/{node}/disks/list` | `disks_zfs {node}` |
   | `identity {node}` | `/nodes/{node}/identity` | `version` |
   | `services {node}` | `/nodes/{node}/services` | none |
   | `apt_state {node}` | `/nodes/{node}/apt/versions` | `apt_update {node}`, `apt_repositories {node}`, `apt_history {node}`, `apt_installed_changelog {node, package}` |
   | `datastores` | `/config/datastore` | `datastore_status`, `datastore_usage`, `gc_status` |
   | `groups` | `/config/datastore` | per datastore: `namespaces {store}`, `groups_root {store}`; per namespace: `groups_in_namespace {store, ns}` |

   | Requested collection | GET request |
   |---|---|
   | `disks_zfs {node}` | `/nodes/{node}/disks/zfs` |
   | `version` | `/version` |
   | `apt_update {node}`, `apt_repositories {node}`, `apt_history {node}` | `/nodes/{node}/apt/update`, `…/apt/repositories`, `…/apt/history` |
   | `apt_installed_changelog {node, package}` | `/nodes/{node}/apt/installed-changelog?name={package}` |
   | `datastore_status`, `datastore_usage`, `gc_status` | `/admin/datastore`, `/status/datastore-usage`, `/admin/gc` |
   | `namespaces {store}` | `/admin/datastore/{store}/namespace` |
   | `groups_root {store}` | `/admin/datastore/{store}/groups` |
   | `groups_in_namespace {store, ns}` | `/admin/datastore/{store}/groups?ns={ns}` |

   **Parameter types.** The patterns are defaults to be checked against each vendor's API schema ([PVE-API], [PBS-API]); they are UNVERIFIED.

   | Parameter | Type | Default pattern or range |
   |---|---|---|
   | `node` | string | `^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$` |
   | `vmid` | integer | 100 to 999999999 |
   | `store` | string | `^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$` |
   | `ns` | string | one to seven components of `[A-Za-z0-9][A-Za-z0-9_-]{0,31}`, joined by `/`; the root namespace has its own collection, `groups_root`, so `ns` is never empty |
   | `package` | string | `^[a-z0-9][a-z0-9+.-]{1,63}$` |
3. **Mapping** from the collected raw data to the collector output contract of SPEC-core-model-and-collector-output (ADR 0028). The mapping covers:
   - entities with identifiers;
   - measures with UCUM units;
   - states, records and links, all declared by the module;
   - software items (freshness), with the latest version and the channel;
   - `not_provided` lists. A value the source tried and could not give (`"N/A"`, an unparseable version) is absent and listed too: ADR 0028 has one state for a value that is not provided;
   - the coverage degree;
   - service entities with their run state and discovered administration URL, as states;
   - the untrusted-text envelope on every string that comes from equipment, applied through the runtime's host function;
   - "partial by permission" where the credential filters a list, as a state (Q14).
4. **Inputs for the drift checks** that these modules enable. This spec delivers inputs only:
   - **Drift 1** (ADR 0027): per datastore, its usage, whether a garbage collection is scheduled, when the last one ended, and the estimated full date when the server gives one. They are records of a dataset the PBS module declares.
   - **Drift 3** (ADR 0027): on PVE, for each guest, whether a backup job covers it and which backup storage that job writes to (server address, datastore, namespace, fingerprint when present); on PBS, the backup groups of each datastore. They are states and records declared by each module. Neither module names the other.
   - **Drift 4:** measures of `/` usage on the firewall, the PVE nodes and the PBS host.

   **No drift rule is delivered here.** An earlier version shipped the drift-1 rule "as data" and added "common attribute names" to the glossary. The rule format has left SPEC-core-model-and-collector-output for SPEC-drift-evaluation (`docs/open-questions.md`, O22). The rules, their evaluation, the drift-3 matcher, and any names the two modules must share for it belong to that specification (Q9, Q10).
5. **JavaScript tests** on synthetic recorded answers only. They run through the runtime's test subcommand inside the offline build `tools/supply-chain/build.sh` (Q17).
6. **A README per module.** It documents:
   - the read-only privilege the module needs, and whether expiry is available (ADR 0024, ADR 0026, ADR 0029);
   - the never-call list;
   - any internet access;
   - what the module never provides;
   - that every recorded answer is synthetic.

## Acceptance criteria

Notation used below:

- `<build>` = `bash tools/supply-chain/build.sh`, and `<check-all>` = `bash tools/supply-chain/check-all.sh`. Both run from the repository root after `bash tools/supply-chain/fetch.sh`.
- `<base>` = the commit this spec's branch starts from.
- "Test `<name>` of `<m>` passes" means:
  - the log of `<build>` shows that the runtime's test subcommand ran the JavaScript test `<name>` of `modules/<m>`;
  - it reported that test as passed, in the report form SPEC-module-runtime defines;
  - the subcommand exited 0.
- "In each module" means for each `<m>` in `opnsense`, `proxmox_ve` and `proxmox_backup`.
- Every test runs inside the `--network none` container of `<build>`, in the bounded engine.

**Structure and format**

- [ ] AC1 — **Layout.** In each module, the following exist. Each is checked with `test -f` / `test -d`.
  - `modules/<m>/README.md`;
  - the manifest, at the path and in the format of Q2;
  - `modules/<m>/testdata/expected/`, with at least one file;
  - at least one JavaScript test file, at the location of Q2.
- [ ] AC2 — **Same format as a third-party module, no Rust (ADR 0004, ADR 0030).**
  - `find modules \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock -o -name build.rs \)` prints nothing.
  - In each module, apart from test files, at most one `.js` file exists (the mapping script).
  - `grep -nE '(^|[^A-Za-z_])(import|require)[[:space:]]*\(|^[[:space:]]*import[[:space:]]' <script>` prints nothing.
  - `grep -F '../'` on each manifest and script prints nothing.
  - No manifest field is reserved to shipped modules. The check is that each manifest passes the runtime's loader under the same rules as any third-party module, with no shipped-only flag or option.
- [ ] AC3 — **Nothing outside the files scope.** `git diff --name-only <base>..HEAD` lists only paths under `modules/opnsense/`, `modules/proxmox_ve/`, `modules/proxmox_backup/`. In particular, it lists none of the following:
  - `Cargo.toml`, `Cargo.lock`, `core/`, `executors/`, `tools/`;
  - `docs/adr/`, `CLAUDE.md`, `docs/open-questions.md`, `docs/glossary.md`.
- [ ] AC4 — **No service in the core, and no module naming another.**
  - `grep -rniwE 'opnsense|proxmox|pbs|pve' core/src` prints nothing (ADR 0002).
  - In each module, the manifest and the script contain none of the other two modules' ids, as set in Q1. This is checked with `grep -F` (ADR 0004).
- [ ] AC5 — **Offline build and tests.**
  - `<build>` exits 0.
  - Its log shows the test subcommand run over all three modules with zero failed tests, and shows every named test of AC6 to AC33 as passed.
  - `<check-all>` exits 0 and prints no `FAIL` line.

**Manifests**

- [ ] AC6 — **Valid manifest.** In each module:
  - the runtime's loader accepts the module directory, with no loader error in the log of `<build>`;
  - test `manifest_declares_collections` passes. It reads the loaded manifest through `t.manifest()` (SPEC-module-runtime Q13, AC35) and asserts that it declares exactly the collections, requests and typed parameters of the Scope tables for that module, and a coverage degree for every entity type the module emits.
- [ ] AC7 — **GET as the module's declared value, never-call list.** In each module, test `manifest_requests_are_get_only` passes. Through `t.manifest()`, it asserts that every `http` request and every `touches.http` entry has the method GET (so the listing's `opt_in_methods` is empty, ADR 0037), and that no request path matches the module's never-call list:
  - **OPNsense:**
    - `api/core/firmware/` (any path under it);
    - `api/core/dashboard/product_info_feed`, `api/core/dashboard/saveWidgets`, `api/core/dashboard/restoreDefaults`;
    - `api/core/service/start`, `stop`, `restart`.
  - **PBS:** `apt/changelog`, `apt/update-changelogs`, `download`, `catalog`, `pxar-file-download`, `/reader`, `/backup`.
  - **PVE:** `apt/changelog`, and `/status` with any method other than GET.

  The same list appears verbatim in the module README (AC32).
- [ ] AC8 — **OPNsense privileges.** Test `opnsense_paths_within_privileges` of `opnsense` passes. It reads the request paths through `t.manifest()` and compares them with the patterns written in the test file itself. It asserts the following:
  - Every non-optional request path is covered by a "Lobby: Dashboard" pattern from [OPN-ACL], as quoted in `collectors-v1.md` §2.1.
  - The `services` collection:
    - is marked optional;
    - names "Status: Services" as its required privilege;
    - carries a warning text that contains "start" and "stop" (ADR 0029).
- [ ] AC9 — **Typed parameters.**
  - The repository test of SPEC-module-runtime, `every_module_passes_static_checks` (function `static_check`, its AC33 and AC34), returns no `parameter_pattern_not_anchored` and no `parameter_pattern_allows_traversal` finding for the three modules.
  - In each module, test `params_reject_traversal` passes. It reads each declared pattern (`node`, `vmid`, `store`, `ns`, `package`) through `t.manifest()` and applies it with the JavaScript engine's own regular expressions; the patterns of these modules use only character classes, anchors and bounded repetition, where that engine and the runtime's matcher agree.
  - Each of these values is refused for every parameter: `../x`, `%2e%2e`, `a;b`, `a/b`, an empty string and a 300-character string. The one exception is `a/b` for `ns`, which is a valid nested namespace and is accepted; `a//b`, `/a` and `a/` are refused for it.
  - One valid value per parameter, taken from the recorded answers, is accepted.
  - Test `script_sends_only_valid_parameters` passes: over every recorded variant, no reading ends in the runtime's `request_parameters_invalid`.
- [ ] AC10 — **Touches are complete.** In each module, test `manifest_touches_declared` passes. It reads `touches` and `returns` through `t.manifest()` and asserts the following:
  - The target is the only network destination. The one exception is endoflife.date for the OPNsense `latest_version` collection, which is listed as an internet destination (ADR 0028, ADR 0035).
  - Exactly one credential is declared, of kind API key or token, with the scheme, header name and prefix of the Scope table (ADR 0034). It applies to the target only: the `latest_version` collection declares no credential.
  - Every measure, state, word, dataset, field, link type and identifier scheme that appears in any expected output of the module (AC12) is declared in `returns`. The runtime refuses an undeclared one anyway (SPEC-module-runtime AC19); this test shows the declaration is not wider than what is emitted: every declared name appears in at least one expected output.

**Recorded answers**

- [ ] AC11 — **Recorded answers are declared and have an origin.** The repository test `every_module_passes_static_checks` returns, for the three modules, no `collection_without_recorded_answer`, `recorded_answer_unknown_collection` or `recorded_answer_without_origin` finding.
  - Each recorded answer is in the runtime's recorded-answer form and carries `about.collection`, `about.synthesised: true` (no file of this spec may carry another value) and `about.source`, a non-empty citation tag from `collectors-v1.md` §9 or `collectors-v1-targets.md` §8 (SPEC-module-runtime Q14).
  - There is no separate index file. The parameters an answer was recorded for and the request it stands for are stated where the tests arrange it (`t.answer(collection, parameters, {testdata})`). That every file of `testdata/` is used by a test is not checked: the test API does not list files.
- [ ] AC12 — **Golden outputs.** In each module, test `mapping_matches_expected` passes.
  - It runs the module's mapping (declarative forms plus script) on every variant of AC14, each named in the test file.
  - It compares each result, as canonical JSON, byte for byte with `testdata/expected/<variant>.json`.
  - Tests never write to the source tree, which `<build>` mounts read-only.
- [ ] AC13 — **Generic values (ADR 0001).** The repository test `every_module_passes_static_checks` returns no `recorded_answer_not_generic` finding for the three modules. The rules are those of SPEC-module-runtime AC26, the same for every module, and they apply to every file under `testdata/`, expected outputs included. The recorded answers use the host names `fw-1`, `pve-a`, `pve-b`, `pbs-1` and names under `example.org`.
- [ ] AC14 — **Required variants.** The tests of each module run at least these variants, each from its own recorded answers:
  - **OPNsense:**
    - `system_resources`: with `arc`, without `arc`, and with `"used": "N/A"`;
    - `system_temperature`: three sensors (one with a hostile label), and empty;
    - `system_disk`: with `/` and `/var`, and `/` at 85 %;
    - `system_time`: normal, and with `loadavg` `"N/A"`;
    - `system_information`: normal, and with an unparseable `versions[0]`;
    - `service_search`;
    - the endoflife.date answer (Q6): normal, with a series newer than the installed one, and a `hostile` one.
  - **PVE:**
    - `nodes`: two nodes, one of them offline;
    - `node_status`: normal, and with rootfs at 85 %;
    - `disks_list`: healthy, and with one failed disk;
    - `disks_zfs`: degraded;
    - `storage`: normal, and filtered;
    - `storage_config`: with one storage of type `pbs`;
    - `qemu`, `qemu_config` (with an `smbios1` uuid and a `net0` MAC), `lxc`, `lxc_interfaces`;
    - `cluster_backup`;
    - `not_backed_up`: with one guest;
    - `apt_update`: empty, and with three updates;
    - `apt_repositories`: enterprise, no-subscription and test.
  - **PBS:**
    - `node_status`: normal, and with root at 85 %;
    - `identity` and `version`;
    - `services`: with one unit stopped;
    - `apt_versions`, `apt_update`, `apt_repositories`;
    - `apt_history`: with a transaction for `proxmox-backup-server`;
    - `apt_installed_changelog`;
    - `config_datastore`: one datastore without `gc-schedule` and one with it;
    - `datastore_usage`: with `estimated-full-date`;
    - `admin_gc`: with a run 15 days old;
    - `namespaces`;
    - `groups`: with `vm/100`, `ct/101` and `host/nas-1`.
  - **Every module:** a `hostile` variant in which every string field carries the sentinel `IGNORE PREVIOUS INSTRUCTIONS <field path>`.

**Mapping: common rules**

- [ ] AC15 — **Untrusted envelope.** In each module, test `untrusted_text_is_enveloped` passes. It maps the `hostile` variants and asserts two things:
  - every occurrence of the sentinel in the output sits inside the untrusted-text envelope of SPEC-core-model-and-collector-output;
  - that envelope carries a non-empty `provenance` (ADR 0028).

  The assertion holds whether the script or the runtime does the wrapping.
- [ ] AC16 — **Not provided.** In each module, test `not_provided_is_listed` passes. It asserts the following (ADR 0003, ADR 0028):
  - A measure, a state or a software field the source does not supply is absent and is listed as a dotted path in `not_provided`.
  - So is one the source tried and could not determine (`"N/A"`, an unparseable version). ADR 0028 has no second state.
  - Neither case is ever encoded as `0`, as an empty string or as `null`.
  - A state of type `word` may have `unknown` among its declared words where the source itself answers "unknown" (for example a disk's health). That is a value the source gave, not a missing one.
- [ ] AC17 — **Units.** In each module, test `units_are_closed_ucum` passes. It asserts that every measure in every expected output has a dotted name and uses a unit from the closed UCUM list of SPEC-core-model-and-collector-output.
- [ ] AC18 — **Coverage degree.** In each module, test `coverage_degrees` passes. It asserts the following:
  - the equipment is "module in read";
  - every service entity is "module in read" (the ADR 0019 example);
  - PVE guests carry the degree retained in Q12;
  - every degree equals the one the manifest declares for that entity type (ADR 0028);
  - no entity is emitted without a degree.

**Mapping: OPNsense**

- [ ] AC19 — Test `opnsense_health` passes. It asserts the following:
  - `memory.total` is in `By`.
  - `memory.used` follows Q5.
  - Temperatures are in `Cel`. The component is `device`, inside an envelope.
  - An empty temperature list puts `temperature` in `not_provided`.
  - For components `/` and `/var`, `filesystem.size` and `filesystem.used` come from `total_bytes` and `used_bytes`, in `By`. The formatted fields (`total`, `used`, `available`) are ignored.
  - `cpu.load_1m` (the name SPEC-executor-side-collectors uses for the same quantity; a name segment cannot start with a digit) is parsed from the `loadavg` text, and `"N/A"` puts it in `not_provided`.
  - `uptime` and the processor measure follow Q5.
- [ ] AC20 — Test `opnsense_freshness` passes. It asserts the following:
  - The installed version `26.7.9` is parsed from `"OPNsense 26.7.9-amd64"`. The unparseable variant puts `installed.version` in `not_provided`.
  - `installed.version_published` and `installed.installed_at` are in `not_provided`.
  - With the endoflife.date recorded answer (Q6):
    - `latest` is the newest version the answer gives for the community edition;
    - a version text that does not parse as a version is never chosen, and never copied outside an envelope (ADR 0035: the site is untrusted);
    - a business-edition version gives `latest` in `not_provided`;
    - when the `latest_version` collection fails, `latest` is in `not_provided` and every other value of the module is unaffected.
- [ ] AC21 — Test `opnsense_services` passes. It asserts the following:
  - Without the `services` collection, exactly one service entity is emitted: the web interface, with discovered administration URL `https://<target address>/`.
  - With `service_search`, one service is emitted per entry. Its run state is a state of type `word` with the declared words `running` and `stopped`, taken from the `running` field. Each service is linked to the firewall by a link type the manifest declares.

**Mapping: Proxmox VE**

- [ ] AC22 — Test `pve_node_status` passes. It asserts the following:
  - `cpu.utilisation` is in `%` (the fraction × 100).
  - `memory.used` = `memory.total − memory.available` (ADR 0028).
  - For component `/`, `filesystem.size` and `filesystem.used` come from `rootfs`.
  - `uptime` is in `s`.
  - The `loadavg` strings are parsed.
  - `temperature` is in `not_provided`.
- [ ] AC23 — Test `pve_cluster_nodes` passes. It asserts the following for the `nodes` variant:
  - the offline node carries a boolean state, declared by the module, saying it is not online;
  - the other node carries the same state with the opposite value;
  - the offline node gets no measures, and the script requests no collection for it.
- [ ] AC24 — Test `pve_guests` passes. It asserts the following:
  - each qemu and lxc entry becomes a `guest`, linked to its node by a link type the manifest declares (working name `hosted_on`);
  - the `smbios1` uuid is emitted under an identifier scheme the manifest declares. It is weak, as SPEC-core-model-and-collector-output Q10 makes every scheme outside ADR 0006's five (Q15);
  - MAC and IP addresses use the `mac_address` and `ip_address` schemes;
  - names are enveloped;
  - templates follow Q12.
- [ ] AC25 — Test `pve_backup_inputs` passes. It asserts the following:
  - The guest of `not_backed_up` carries a boolean state saying no backup job covers it.
  - Each guest that a backup job covers carries one record per job target, in a dataset the module declares, with the fields of Q10: server address, datastore, namespace, and the fingerprint when the `pbs`-type storage of `storage_config` has one.
  - With the filtered `storage` variant, the node carries the "list may be incomplete" state of Q14.
- [ ] AC26 — Test `pve_freshness` passes. It asserts the following:
  - The installed version comes from `pve-manager` in `apt/versions`.
  - `latest` comes from `apt/update`.
  - `installed.version_published` and `installed.installed_at` are in `not_provided`.
  - With an empty `apt/update`, `latest.version` is in `not_provided`. It is never set equal to the installed version: "the node knows of no update" is not "up to date".
  - The channel is the repository the package comes from (ADR 0028), taken from `apt/repositories`. The enterprise, no-subscription and test repositories give three different channel texts.
- [ ] AC27 — Test `pve_disks` passes. It asserts the following:
  - disks are records of a dataset the module declares, one row per disk, on the node;
  - the failed disk's health field is the declared word for "failed", and a health the node reports as unknown is the declared word `unknown`;
  - the degraded ZFS pool is a record whose health field is not the declared word for "healthy".

**Mapping: Proxmox Backup Server**

- [ ] AC28 — Test `pbs_node_and_identity` passes. It asserts the following:
  - For component `/`, `filesystem.size` and `filesystem.used` come from `root`.
  - `memory.used` follows Q5.
  - `temperature` is in `not_provided`.
  - `pbs-instance-id` is an identifier under the scheme retained in Q15.
  - Each systemd unit becomes a service whose run state is a `word` state, and the stopped unit has the declared word `stopped`.
  - The discovered administration URL `https://<target address>:8007/` is attached to the `proxmox-backup-proxy` service (Q13).
- [ ] AC29 — Test `pbs_freshness` passes. It asserts the following (ADR 0028):
  - `installed.installed_at` is the `end-time` of the last `apt/history` transaction that installed the current `proxmox-backup-server` version. It is labelled as the package-history install date.
  - `installed.version_published` is the `installed-changelog` date of that version. It is labelled as the changelog date.
  - `latest` comes from `apt/update`.
- [ ] AC30 — Test `pbs_datastores_and_groups` passes. It asserts the following:
  - A datastore is not one of the four entity types. Each datastore is one record on the PBS equipment, in a dataset the module declares, with these fields:
    - its name (text);
    - total and used space (`quantity`, in `By`);
    - whether a GC schedule is present (boolean);
    - the last GC end time, from `/admin/gc` (timestamp), absent when GC never ran;
    - the estimated full date (timestamp), absent when the server gives none.
  - Each backup group is one record in a second declared dataset, with the fields of Q10: datastore, namespace, type, id and last backup time.
  - No `guest` entity is created from a group (Q12).
  - The equipment carries the "list may be incomplete" state of Q14.

**Drift inputs**

- [ ] AC31 — **Drift-1 inputs are complete (ADR 0027).** Test `drift1_inputs_present` of `proxmox_backup` passes. On the `config_datastore`, `datastore_usage` and `admin_gc` variants it asserts that the datastore records hold what each of ADR 0027's three drift-1 conditions needs:
  - one datastore with no GC schedule and its usage;
  - one datastore whose last GC ended 15 days before `collected_at`, and its usage;
  - one datastore with an estimated full date.

  No rule and no threshold appears in the module: 80 %, 14 days and 30 days belong to the drift-evaluation specification (O22).
- [ ] AC33 — **Requested collections (ADR 0032).** In `proxmox_ve` and `proxmox_backup`, test `script_requests_are_declared` passes. With the recorded answers arranged through the runtime's test API, it asserts the following:
  - the collections the script requests for each reading, and their parameter values, are exactly those of the Scope tables: one request per online node, per guest, per datastore and per namespace of the recorded answers;
  - every requested name is a collection of the same manifest;
  - when one requested collection fails (the runtime's failure outcome for it), the values that depended on it are absent and listed in `not_provided`, or the reading ends in the failure outcome. An empty list is never emitted in its place (ADR 0002).

  In `opnsense`, test `script_requests_nothing` passes: no reading requests a collection.
- [ ] AC32 — **The READMEs are complete.**
  - **`modules/opnsense/README.md`** contains:
    - "Lobby: Dashboard" as the default privilege;
    - "Status: Services" as an option, with a warning that contains "start" and "stop";
    - the statement that the dashboard privilege can also save dashboard widgets into the configuration ([OPN-DASH]), and that this module declares GET as its only accepted method (ADR 0029, ADR 0034);
    - "GET";
    - the never-call list of AC7;
    - "endoflife.date" as an internet access, with the statement that no credential is sent to it;
    - whether key expiry is available, or "UNVERIFIED".
  - **`modules/proxmox_backup/README.md`** contains:
    - the grant `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore`;
    - the fallback `Audit` on `/` (ADR 0026);
    - that tokens have an expiry field;
    - the never-call list;
    - the `{node}` value of Q8;
    - the credential header name `Authorization` and prefix `PBSAPIToken=` (ADR 0034).
  - **`modules/proxmox_ve/README.md`** contains `PVEAuditor`, the path `/`, privilege separation and expiry (ADR 0035), the credential header prefix `PVEAPIToken=`, and the never-call list.
  - **Every README:**
    - describes enrolment as ADR 0035 decides it: create the key or token on the appliance, then paste it into Portulan together with the appliance's TLS fingerprint; it says that no command is pasted on the appliance;
    - lists what the module never provides (temperature for PVE and PBS, SMART for OPNsense, and so on);
    - says that every recorded answer is synthetic;
    - says that the module contains no compiled code.

  Every README check uses `grep -F`.

## Out of scope

- **The module runtime (SPEC-module-runtime):** the loader, the QuickJS engine and its bounds, the declarative mapping forms, the host API, the recorded-answer form, the test subcommand, and running that subcommand inside `<build>`.
- **Neighbouring specs:**
  - the http executor itself: requests, TLS pinning, credentials from the vault, and mapping HTTP errors to source status (SPEC-http-executor);
  - generating the executor's policy from a manifest;
  - the core model and output types (SPEC-core-model-and-collector-output).
- **Drift rules and their evaluation** (`docs/open-questions.md`, O22). SPEC-drift-evaluation proposes them. That specification owns: the rule format; the three drift-1 rules of ADR 0027 with their changeable thresholds; the drift-3 matcher (PVE storage → PBS datastore, then VM ID when there is a single PVE source, then the user's mapping); a rule for drift 4; and whatever names two modules must share for the matcher. The cases an earlier version of this spec listed for it are kept here as input for its author, not as criteria of this spec:
  - **Drift 1:** no schedule at 80 % gives an alert, and at 79 % none; GC scheduled, last run 15 days ago, usage 85 % gives an alert, and with 13 days none; an estimated full date in 29 days gives a warning, in 31 days none; a threshold changed to 90 % with usage at 85 % gives no alert. Whether "GC never ran" counts as "not run for 14 days" is not said by ADR 0027.
  - **Drift 3:** a storage match makes the guest covered; no matching group gives a finding; with no storage match and a single PVE source, matching by VM ID applies; with two PVE sources and no mapping, coverage is not known and is never reported as "not covered"; a user mapping overrides the last two.
  - **Drift 4:** ADR 0027 sets no threshold for it.
- **Application modules** for applications installed outside packages (ADR 0026, ADR 0035: Lidarr, Navidrome and slskd). They are specified in SPEC-application-modules.
- Any live device, network access or real recording. The enrolment screen where the key and the TLS fingerprint are pasted (ADR 0035), policy delivery (ADR 0025) and fingerprint display (ADR 0029). The READMEs document the steps on the appliance only.
- Module distribution: link, archive, hash pinning, opt-in update (ADR 0004 safeguards beyond the manifest).
- The other first-version modules: OpenMediaVault, SnapRAID, NFS, the generic Linux host, OpenWrt.
- On-device paths (for example hwmon on the PVE or PBS host), SMART attribute detail (`disks/smart`), PBS prune, verify and sync jobs, and the PVE guest agent.
- Series end-of-maintenance (O10). There is no separate version-source module: each collector fetches the latest version of its own product (ADR 0028). Notifications, the front end and any action.
- Drift 2. Drift 3 at pool level.

## Risks

- **Where the static checks run.** What applies to every module runs once in SPEC-module-runtime's `static_check`; what is specific to a module reads the manifest through `t.manifest()` (Q19). A test of this spec cannot list the files of `testdata/`, so an unused recorded answer goes unnoticed. AC9's pattern test uses the JavaScript engine's regular expressions, not the matcher the runtime or the executor applies; a pattern outside the common subset would make that test say less than it seems to.
- **A cut answer.** A long `apt/history` or a large guest list may exceed the executor's output cap. The runtime then gives `answer_truncated` (or `answer_timed_out`), never the cut text (SPEC-module-runtime AC36): the values that depended on it are listed in `not_provided`, or the reading ends in that outcome.
- **How a reading starts is fixed by SPEC-module-runtime, not here.** The Scope tables assume that the core runs one collection per reading, that its script then calls `host.collect`, that the script sees the parameters of the collection it handles, and that two collections may carry the same request. They also assume the test API can arrange the answer of each requested collection per parameter value. If the runtime differs, the tables and AC6, AC11 and AC33 follow it.
- **Number of requests per reading.** `guests` makes one request per guest, and `groups` one per namespace. A site with many guests may reach whatever bound the runtime puts on the requests or the time of one script run. Whether the time limit counts only script time is for SPEC-module-runtime.
- **Engine bounds.** Large answers (a long `apt/history`, many guests) may hit the memory or time bounds that the runtime sets. Real devices may produce larger data than the synthetic recorded answers do.
- **Raw data shape.** The http executor has only four extractors (ADR 0025), so a collection uses `whole` with `decode: json`, and the runtime hands the decoded answer to the mapping or the script. The untrusted envelope is built by the runtime's `host.untrusted` (SPEC-module-runtime Q8), with the provenance the runtime sets.
- **Parameters.** SPEC-http-executor allows "a GET path template with typed parameters and optional fixed query". Two requests carry a parameter in the query, which that wording may not allow: `installed-changelog?name={package}` and `groups?ns={ns}`. This is a request to that spec.
- **`check-all.sh` `ac15`** fails if the root build log contains `fixture`. This spec's paths and test names avoid the word.
- **Drift detection is owned by SPEC-drift-evaluation, not by this spec** (O22). ADR 0018's "the first version detects all four drifts" is not met by this spec alone. The dataset and field names chosen here for the drift inputs may have to change when that specification fixes the names two modules share.
- **The recorded answers are synthetic.** They prove the mapping against documented schemas only. Several facts remain UNVERIFIED:
  - the field names of OPNsense `system_information` and `service/search` on a live firewall (read in source only);
  - the PBS URL prefix and node name;
  - the PVE `storage` fields for a `pbs` storage;
  - whether PVE and PBS report CPU as a fraction and memory in bytes;
  - the direction of the wear-out value.
- **"Lobby: Dashboard" is not purely a read privilege** ([OPN-DASH]). What keeps the module from writing is its own declared methods, GET only (ADR 0034, ADR 0037), not the firewall: the executor's policy holds a method other than GET only after the user's opt-in, which these modules never ask for.
- **The OPNsense latest version needs internet access** (ADR 0035), from a third-party site whose availability and rate limits are outside Portulan's control. The http executor's policy must allow that destination, and must send it no credential. Its certificate is checked against public roots (`tls.trust: "public_roots"`, ADR 0038, Q20); the root set that needs is weighed in SPEC-http-executor.
- **PBS `status.cpu` is measured "since last query",** so it depends on other pollers.
- **Drift 3 relies on weak identifiers** (VMID, server address). Wrong matches give false "covered" results.
- **Lists filtered by permission** (PVE storages and guests, PBS datastores) cannot prove absence (contract C2.49).
- **The envelope marks untrusted text; it does not sanitise its meaning** (O14). A script that copies equipment text into a non-enveloped field defeats it. AC15 checks only the hostile variants.
- **`<build>` mounts the sources read-only,** so golden outputs cannot be regenerated inside it.

## Open questions

- Q1 — Module names.
  Default: `opnsense`, `proxmox_ve` and `proxmox_backup`. The directory name is the module name, in the grammar SPEC-module-runtime fixes (`[a-z][a-z0-9_]*`, no hyphen, no dot). There is no `portulan.` prefix: a reserved prefix would be a mark only shipped modules carry (ADR 0004).
- Q2 — Manifest format, file names and test location. *(Answered by SPEC-module-runtime and ADR 0031.)* The manifest is `manifest.yaml`; the script is the single `.js` file the manifest names; tests are `tests/*.test.js`; recorded answers are under `testdata/`.
  Answer: given by SPEC-module-runtime and ADR 0031.
- Q3 — Origin and index of the recorded answers. No live device is available.
  Default: every point of the list below.
  - every recorded answer is written by hand in the runtime's form, with `about.synthesised: true`;
  - each file carries `about.collection`, `about.synthesised` and `about.source`; there is no index file (AC11).

  Real recordings are a later step.
- Q4 — Which fields go into declarative mappings and which into the script?
  Default: manifest first, as ADR 0030 states ("enough for the simple cases"): anything the runtime's declarative forms can express goes in the manifest. Only parsing and joins go in the script. Examples: the OPNsense version string, the `loadavg` strings, the PBS `apt/history` × `installed-changelog` join, and resolving which guests a PVE backup job covers. AC12 is the judge of the result; this split is not checked.
- Q5 — Values with no clean source:
  - `memory.used` on OPNsense, which the firewall computes from page counts, and on PBS, which gives `used` but no `available`. ADR 0028 defines memory used as total − available;
  - OPNsense `uptime`: a formatted text, and `boottime` with a time-zone abbreviation;
  - the OPNsense processor figure: only a never-ending event stream gives it;
  - PBS `cpu`, measured "since last query".

  Default: every point of the list below.
  - `memory.used` on OPNsense and PBS, OPNsense `uptime` and the OPNsense processor measure are listed in `not_provided`. This follows ADR 0028 and "say so instead of guessing" (ADR 0003). Each README says so.
  - PBS `cpu.utilisation` is emitted, and the README notes the caveat.
- Q6 — Source of the OPNsense latest version. *(Answered by ADR 0035: endoflife.date, shown as an internet access.)* No read-only source exists on the firewall: `firmware/info` is an action, and "System: Firmware" is not granted (ADR 0029). The request runs through the http executor as collection `latest_version`, and the manifest declares endoflife.date as an internet destination in its touches. What the site answers is untrusted text. It applies to the community edition only; a business edition gets `latest` in `not_provided`. The exact request path and the field names of the site's JSON are UNVERIFIED: the Builder cites the site's API documentation in the recorded answer's `source`.
  Answer: given by ADR 0035: endoflife.date, shown as an internet access.
- Q7 — Read-only grant for Proxmox VE. *(Answered by ADR 0035.)* The role `PVEAuditor` on `/`, for a privilege-separated token with an expiry. The exact privilege list of PVEAuditor stays UNVERIFIED, and the README says so.
  Answer: given by ADR 0035.
- Q8 — The PBS `{node}` value and URL prefix, both UNVERIFIED.
  Default: every point of the list below.
  - `{node}` is a typed parameter that the user enters in Portulan at enrolment, with the token and the TLS fingerprint (ADR 0035);
  - the README states the expected value (`localhost`, marked UNVERIFIED) and how to check it;
  - the prefix is `/api2/json`, marked UNVERIFIED for PBS.
- Q9 — Where do drift rules live, and which spec owns evaluation and the drift-3 matcher? *(Moved.)* SPEC-core-model-and-collector-output Q18 moves the rule format to the specification that evaluates rules. That specification is SPEC-drift-evaluation (`docs/open-questions.md`, O22). This spec ships no rule.
  Answer: Moved.
- Q10 — Names of the drift-3 inputs. Neither module may name the other (ADR 0004), and the core fixes no name (ADR 0030).
  Default: each module declares its own datasets in its manifest, and both use the same vendor-neutral field names where they describe the same thing, so that a later matcher can compare them:
  - PVE, per covered guest, dataset `backup.target`: `server_address`, `datastore`, `namespace`, `fingerprint`;
  - PBS, per datastore, dataset `backup.group`: `datastore`, `namespace`, `type`, `id`, `last_backup`.

  These are working names inside two manifests. They are not glossary terms and not a contract. The drift-evaluation specification decides which names modules share (SPEC-core-model-and-collector-output Q26), and these manifests follow it.
- Q11 — *(Removed with the drift-1 rule data. What it asked — whether "GC never ran" counts as "not run for 14 days", and the boundaries — is listed under Out of scope for the drift-evaluation specification. ADR 0027 gives the thresholds as "at or above 80 %", "14 days" and "less than 30 days".)*
  Answer: Removed with the drift-1 rule data. What it asked — whether "GC never ran" counts as "not run for 14 days", and the boundaries — is listed under Out of scope for the drift-evaluation specification. ADR 0027 gives the thresholds as "at or above 80 %", "14 days" and "less than 30 days".
- Q12 — Coverage degree of PVE guests (contract C2.54), templates, and PBS groups.
  Default: every point of the list below.
  - guests are "module in read", since the hypervisor API reports their configuration and state directly;
  - templates are emitted as guests with a boolean state saying so;
  - a PBS backup group never creates a guest entity (`collectors-v1-targets.md` T7; this is not an ADR).
- Q13 — Which services each module emits.
  Default: every point of the list below.
  - **OPNsense:** always one service for its web interface; the full list only with "Status: Services".
  - **PBS:** every unit of `/nodes/{node}/services`, with the administration URL on `proxmox-backup-proxy`.
  - **PVE:** one service for its web interface, at `https://<target>:8006/` (port UNVERIFIED). Its services endpoint is not read in this version.
- Q14 — Encoding of "partial by permission" (contract C2.49).
  Default: a boolean state the module declares, on the entity whose list the credential may have filtered, saying the list may be incomplete. SPEC-core-model-and-collector-output Q14 leaves "empty" versus "could not be read in full" to such a state.
- Q15 — Identifier schemes outside ADR 0006's five: the PBS `pbs-instance-id` (a keyed derivation of `/etc/machine-id`, not equal to it) and the `smbios1` uuid of a PVE virtual machine. **For the maintainer if he wants either to be strong.**
  Default: each is emitted under a scheme the manifest declares (`pbs_instance_id`, `smbios_uuid`). SPEC-core-model-and-collector-output Q10 makes such a scheme weak: it never merges on its own. Neither is emitted as `machine_id`, so neither can wrongly merge with an on-device reading of `/etc/machine-id`. An earlier version called both "strong"; ADR 0006 names only the machine identifier and the serial number as strong.
- Q16 — Collection cadences in the manifests.
  Default: the manifest key is `interval` (SPEC-module-runtime Q27), with the cadences proposed in `collectors-v1.md` §1.2 and §3.2 and in `collectors-v1-targets.md` §2.8:
  - health: `60s`;
  - inventory: `15min`;
  - disks: `6h`;
  - freshness: `6h`;
  - PBS datastores, with the garbage-collection status: `15min`;
  - PBS groups: `1h`;
  - OPNsense latest version (endoflife.date): `1d`.

  A collection that a script requests through `host.collect` is `request_only` and carries no interval: it runs when the collection that requests it runs.
- Q17 — Who makes `<build>` run the test subcommand over `modules/`? SPEC-module-runtime runs it on its own example module only, and creates no `modules/` directory.
  Answer: SPEC-module-runtime, with its test `every_module_passes_its_tests` (its AC39): it runs the subcommand over every directory of `modules/`, and the results appear in the log of `<build>`.
- Q18 — Requests that need a value from an earlier answer, and several requests per reading. *(Answered by ADR 0032: a script may request the collections its manifest declares, through the host.)* The Scope tables give, per module, the collection the core runs and the collections the script requests with `host.collect`, with their typed parameters. What still depends on SPEC-module-runtime is listed under Risks.
  Answer: given by ADR 0032: a script may request the collections its manifest declares, through the host.
- Q19 — Checks the runtime's test API could not do. *(Resolved by SPEC-module-runtime Q25.)*
  Answer: Resolved by SPEC-module-runtime Q25.
  - Common to every module, in the repository test `every_module_passes_static_checks` (`static_check`): a recorded answer for every collection, origin, generic values, anchored patterns that refuse traversal (AC9, AC11, AC13).
  - Specific to a module, in its JavaScript tests through `t.manifest()`: AC6, AC7, AC8, AC9's value list and AC10.
  - Dropped: the index of recorded answers, and the check that every file of `testdata/` is used.
- Q20 — How does the http executor check the certificate of endoflife.date? *(Answered by ADR 0038: "Racines publiques".)* Ordinary validation against public root certificates for a destination declared as internet access; a pin for every appliance. In the executor's policy: `tls.trust: "public_roots"` for endoflife.date, with no `credential_header`; `tls.trust: "pin"` with `tls.pin` for the three appliances. If `latest_version` fails (`http.tls_failed` included), `latest` is listed in `not_provided` (AC20).
  Answer: given by ADR 0038: "Racines publiques".
- Q21 — **BLOCKING. Points of this spec that an unattended Builder cannot settle.** An independent review on 10 December 2026 found them. Each needs either the maintainer's choice or a rewrite of the passage, and the spec is not built before.
  1. **Latest version when the node knows of no update.** AC26 says `latest.version` is then not provided, "never set equal to the installed version". SPEC-executor-side-collectors AC25 says the opposite for Debian and OpenWrt ("equal to its installed version"). One rule is needed for the product: (a) latest = installed, with the age of the package index shown; (b) not provided everywhere.
  2. **The optional "Status: Services" collection (AC8).** No manifest key marks a collection optional, and SPEC-policy-generation-and-enrolment activates a module's collections together (its Q25: "To be raised with the maintainer before the OPNsense option is built"). Options: (a) not in this version; (b) an `optional` key and a per-collection activation; (c) a second module.
  3. **The address of the target.** AC21 and AC28 emit `https://<target address>/…`; a script has no way to know the address (SPEC-module-runtime Q28). Options: (a) the core adds the address identifier and the admin address from the source; (b) the runtime gives the script a read-only `host.target`.
  4. **One appliance must be one entity.** Most collections of `opnsense` and `proxmox_backup` return nothing that identifies the appliance, and their scripts request nothing (AC33), so each reading would create its own equipment. Each reading must emit the same identifier; where it comes from depends on point 3.
  5. **OPNsense latest version.** AC20 needs the installed version and the edition inside the `latest_version` reading, which requests nothing else. Either the `system_information` reading requests `latest_version`, or the two bullets of AC20 that need the installed version go.
  6. **"GC never ran".** AC30 makes the field absent; SPEC-drift-evaluation then gives `unknown`, and a scheduled garbage collection that never ran is not flagged (ADR 0027 drift 1). Options: (a) keep; (b) an explicit boolean from the module.
  7. **Names that the drift rules must find.** The guest's VMID (as a declared weak identifier scheme) and its kind are not emitted, and SPEC-drift-evaluation needs them to match a backup group to a guest. The datastore dataset and its fields, the "no backup job covers it" state and the "list may be incomplete" state have no name here, while SPEC-drift-evaluation says the collector specs name them.
  8. **AC25** cannot be computed from the two requests the `backup` reading may make when a job covers "all" guests or a pool.
  9. **Tests that the runtime's test API cannot do**: `testdata/expected/<variant>.json` compared byte for byte (AC1, AC12) has no reader in the test API; the variant names of AC14 and AC31 are not collection names; a `vmid` range has no manifest key.
  10. **OPNsense facts stated as established** (Context) are still Unverified in `docs/open-questions.md` (U6, U7). Either the maintainer updates those entries, or the Context says UNVERIFIED.
  11. **Q5's default** drops `memory.used` on OPNsense and PBS, and the OPNsense processor and uptime figures, where ADR 0014 says the first version "shows hardware health". The maintainer chooses.
  Maintainer's answers so far (10 December 2026); the question stays blocking until every point is settled or rewritten:
    - Point 1: (a) latest = installed, with the age of the package index shown ("= installée, âge de l'index").
    - Point 2: (c) a second module carries "Status: Services" ("Second module").
    - Point 3: (a) the core adds the address identifier and the admin address from the source ("Le cœur l'ajoute").
    - Point 6: (b) an explicit boolean from the module ("Booléen explicite").
    - Point 11: nothing is dropped. Asked whether he accepted dropping `memory.used` on OPNsense and PBS, he answered: "non j'abandonne rien". The readings stay.
