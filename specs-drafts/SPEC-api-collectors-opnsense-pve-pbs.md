# SPEC — First API collector modules: OPNsense, Proxmox VE, Proxmox Backup Server
Status: PROPOSED
Blocking questions: none
Files scope: modules/opnsense/**, modules/proxmox-ve/**, modules/proxmox-backup/**, docs/glossary.md
Depends on: SPEC-module-runtime, SPEC-http-executor
Priority: 6

## Context

- **Maintainer decision of 10 December 2026 (ADR 0030 pending; the main session writes it).** It overrules the earlier default of "one Rust mapping crate per module":
  1. A module is a directory. It holds a manifest, with declarative mappings for simple cases, and optionally **one** JavaScript script for what the manifest cannot express. The script runs in a QuickJS engine (crate `rquickjs`) embedded in the core. Recorded fixtures and tests are written in JavaScript and run offline by the test subcommand of the Portulan binary. Shipped modules are written exactly like third-party modules: **no Rust per module, and no Cargo change for modules**.
  2. The engine is bounded: memory, time, and no I/O. Scripts receive collected raw data and return data.
- **The runtime is specified separately** as SPEC-module-runtime (Priority 5, depends on SPEC-core-model-and-collector-output), which is being drafted in parallel. This spec refers to its parts by role only: the **loader**, the **declarative mapping forms**, the **host API** given to scripts and tests, the **recorded-fixture form** and the **test subcommand**. Every assumption about them is listed under Risks.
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
  - ADR 0024: an API token must have a read-only role, and must expire when the product allows it. Each collector documents its role and whether expiry is available.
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
  - ADR 0029: the OPNsense key holds "Lobby: Dashboard" only, and Portulan sends GET requests only. "Status: Services" is an option, with a warning that it can also start and stop services.
- **Proposed material, not decisions:** `docs/drafts/collectors-v1.md` (§2 OPNsense, §3 Proxmox VE, §9 sources) and `docs/drafts/collectors-v1-targets.md` (§2 PBS, §5 OPNsense refresh, §8 sources).
  - They supply the endpoint lists, permissions, field names and source tags ([OPN-SYS], [OPN-DISK], [OPN-ACL], [OPN-DASH], [OPN-SVC], [PVE-API], [PVE-UM], [PBS-API], [PBS-UM], [PBS-DSCFG], …) that the fixtures must follow.
  - Facts they mark UNVERIFIED stay UNVERIFIED here, as do U7 and O11 in `docs/open-questions.md`.
- **Repository state at the time of writing:**
  - The Cargo workspace has one crate, `core/` (`Cargo.toml`, `src/lib.rs`).
  - There is no `modules/`, `executors/` or `schemas/` directory.
  - SPEC-module-runtime, SPEC-http-executor and SPEC-core-model-and-collector-output are not yet in `specs/`.
  - In `tools/supply-chain/container/run.sh`, the `build` mode runs only `cargo build` and `cargo test`. Nothing in it runs module tests yet (see Q17).
  - `tools/supply-chain/check-all.sh` function `ac15` fails if the root build log contains the string `fixture` (see Q17).
- No live device is available. Every fixture is written from the documented schemas and the cited facts, and is marked synthetic. "Recorded fixture" here names the **form** that the runtime replays, not the origin of the data.

## Scope

1. **Three module directories**, written exactly as a third party would write them. Each contains:
   - a manifest;
   - at most one mapping script;
   - recorded fixtures with an index;
   - the expected outputs;
   - JavaScript tests;
   - a `README.md`.

   The directories are `modules/opnsense/`, `modules/proxmox-ve/` and `modules/proxmox-backup/`. Ids and names: Q1. Manifest format, file names and test location: Q2. There is no Rust code, no Cargo manifest and no build script in any of them.
2. **Manifests.** A manifest declares only GET collections, which the http executor runs (ADR 0023). Path parameters are typed. Each manifest also declares:
   - its touches: network destinations, credential kind, and what it writes to the inventory;
   - the coverage degree it brings per entity type;
   - the measures, states and facts it provides;
   - what it never provides.

   Mappings go into the manifest's declarative forms wherever those forms can express them. The script handles only the rest. Collections and requests (path prefix `/api2/json` for PVE and PBS; UNVERIFIED for PBS, see Q8):

   | Module | Collection | GET requests |
   |---|---|---|
   | opnsense | `health` | `api/diagnostics/system/system_resources`, `system_temperature`, `system_disk`, `system_time` |
   | opnsense | `identity` | `api/diagnostics/system/system_information` |
   | opnsense | `services` (optional, needs "Status: Services") | `api/core/service/search` |
   | opnsense | `latest` (Q6) | the upstream source of the latest version, declared as internet access |
   | proxmox-ve | `health` | `/nodes`, `/nodes/{node}/status`, `/nodes/{node}/storage` |
   | proxmox-ve | `disks` | `/nodes/{node}/disks/list`, `/nodes/{node}/disks/zfs` |
   | proxmox-ve | `guests` | `/nodes/{node}/qemu`, `/nodes/{node}/lxc`, `/nodes/{node}/qemu/{vmid}/config`, `/nodes/{node}/lxc/{vmid}/interfaces` |
   | proxmox-ve | `backup` | `/cluster/backup`, `/cluster/backup-info/not-backed-up`, `/storage` |
   | proxmox-ve | `freshness` | `/version`, `/nodes/{node}/apt/versions`, `/nodes/{node}/apt/update`, `/nodes/{node}/apt/repositories` |
   | proxmox-backup | `node_status` | `/nodes/{node}/status` |
   | proxmox-backup | `disks` | `/nodes/{node}/disks/list`, `/nodes/{node}/disks/zfs` |
   | proxmox-backup | `identity` | `/version`, `/nodes/{node}/identity` |
   | proxmox-backup | `services` | `/nodes/{node}/services` |
   | proxmox-backup | `apt_state` | `/nodes/{node}/apt/versions`, `…/apt/update`, `…/apt/repositories`, `…/apt/history`, `…/apt/installed-changelog?name={package}` |
   | proxmox-backup | `datastores` | `/config/datastore`, `/admin/datastore`, `/status/datastore-usage` |
   | proxmox-backup | `jobs` | `/admin/gc` |
   | proxmox-backup | `groups` | `/admin/datastore/{store}/namespace`, `/admin/datastore/{store}/groups?ns={ns}` |

3. **Mapping** from the collected raw data to the collector output contract of SPEC-core-model-and-collector-output (ADR 0028). The mapping covers:
   - entities with identifiers;
   - measures with UCUM units;
   - states;
   - `software_item` freshness, with the latest version and the channel;
   - `not_provided` lists and `unknown` values;
   - the coverage degree;
   - service entities with their run state and discovered administration URL;
   - the untrusted-text envelope on every string that comes from equipment;
   - "partial by permission" where the credential filters a list (Q14).
4. **Inputs for the drift checks** that these modules enable:
   - **Drift 1:** datastore facts, plus the drift-1 rule **as data** in the rule form of ADR 0027. The rule is module content with no code (ADR 0004). Where it lives: Q9.
   - **Drift 3:** backup-target attributes on PVE guests, and backup groups on PBS, under common attribute names that name no module (Q10).
   - **Drift 4:** measures of `/` usage on the firewall, the PVE nodes and the PBS host.

   Evaluation of the rules, the drift-3 matcher and the generic drift-4 rule need core code. They are out of scope (Q9).
5. **JavaScript tests** on synthetic recorded fixtures only. They run through the runtime's test subcommand inside the offline build `tools/supply-chain/build.sh` (Q17).
6. **A README per module.** It documents:
   - the read-only privilege the module needs, and whether expiry is available (ADR 0024, ADR 0026, ADR 0029);
   - the never-call list;
   - any internet access;
   - what the module never provides;
   - that every fixture is synthetic.
7. **Glossary entries** in `docs/glossary.md`, only for the common attribute names that Q10 introduces. Each is flagged as a Portulan term pending a standards check (CLAUDE.md §3, rank 5).

## Acceptance criteria

Notation used below:

- `<build>` = `bash tools/supply-chain/build.sh`, and `<check-all>` = `bash tools/supply-chain/check-all.sh`. Both run from the repository root after `bash tools/supply-chain/fetch.sh`.
- `<base>` = the commit this spec's branch starts from.
- "Test `<name>` of `<m>` passes" means:
  - the log of `<build>` shows that the runtime's test subcommand ran the JavaScript test `<name>` of `modules/<m>`;
  - it reported that test as passed, in the report form SPEC-module-runtime defines;
  - the subcommand exited 0.
- "In each module" means for each `<m>` in `opnsense`, `proxmox-ve` and `proxmox-backup`.
- Every test runs inside the `--network none` container of `<build>`, in the bounded engine.

**Structure and format**

- [ ] AC1 — **Layout.** In each module, the following exist. Each is checked with `test -f` / `test -d`.
  - `modules/<m>/README.md`;
  - the manifest, at the path and in the format of Q2;
  - `modules/<m>/fixtures/INDEX.json`;
  - `modules/<m>/fixtures/expected/`, with at least one file;
  - at least one JavaScript test file, at the location of Q2;
  - for `proxmox-backup` only, the drift-1 rule data, at the location of Q9.
- [ ] AC2 — **Same format as a third-party module, no Rust (decision of 10 December 2026, ADR 0004).**
  - `find modules \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock -o -name build.rs \)` prints nothing.
  - In each module, apart from test files, at most one `.js` file exists (the mapping script).
  - `grep -nE '(^|[^A-Za-z_])(import|require)[[:space:]]*\(|^[[:space:]]*import[[:space:]]' <script>` prints nothing.
  - `grep -F '../'` on each manifest and script prints nothing.
  - No manifest field is reserved to shipped modules. The check is that each manifest passes the runtime's loader under the same rules as any third-party module, with no shipped-only flag or option.
- [ ] AC3 — **Nothing outside the files scope.** `git diff --name-only <base>..HEAD` lists only paths under `modules/opnsense/`, `modules/proxmox-ve/`, `modules/proxmox-backup/`, and `docs/glossary.md`. In particular, it lists none of the following:
  - `Cargo.toml`, `Cargo.lock`, `core/`, `executors/`, `tools/`;
  - `docs/adr/`, `CLAUDE.md`, `docs/open-questions.md`.
- [ ] AC4 — **No service in the core, and no module naming another.**
  - `grep -rniE 'opnsense|proxmox|pbs|pve' core/` prints nothing (ADR 0002).
  - In each module, the manifest, the script and the rule data contain none of the other two modules' ids, as set in Q1. This is checked with `grep -F` (ADR 0004).
- [ ] AC5 — **Offline build and tests.**
  - `<build>` exits 0.
  - Its log shows the test subcommand run over all three modules with zero failed tests, and shows every named test of AC6 to AC32 as passed.
  - `<check-all>` exits 0 and prints no `FAIL` line.

**Manifests**

- [ ] AC6 — **Valid manifest.** In each module:
  - the runtime's loader accepts the module directory, with no loader error in the log of `<build>`;
  - test `manifest_declares_collections` passes. It asserts that the loaded manifest declares exactly the collections and GET requests of the Scope table for that module, and a coverage degree for every entity type the module emits.
- [ ] AC7 — **GET only, never-call list.** In each module, test `manifest_requests_are_get_only` passes. It asserts that every request has method GET, and that no request path matches the module's never-call list:
  - **OPNsense:**
    - `api/core/firmware/` (any path under it);
    - `api/core/dashboard/product_info_feed`, `api/core/dashboard/saveWidgets`, `api/core/dashboard/restoreDefaults`;
    - `api/core/service/start`, `stop`, `restart`.
  - **PBS:** `apt/changelog`, `apt/update-changelogs`, `download`, `catalog`, `pxar-file-download`, `/reader`, `/backup`.
  - **PVE:** `apt/changelog`, and `/status` with any method other than GET.

  The same list appears verbatim in the module README (AC32).
- [ ] AC8 — **OPNsense privileges.** Test `opnsense_paths_within_privileges` of `opnsense` passes. It asserts the following:
  - Every non-optional request path is covered by a "Lobby: Dashboard" pattern from [OPN-ACL], as quoted in `collectors-v1.md` §2.1.
  - The `services` collection:
    - is marked optional;
    - names "Status: Services" as its required privilege;
    - carries a warning text that contains "start" and "stop" (ADR 0029).
- [ ] AC9 — **Typed parameters.** In each module, test `params_reject_traversal` passes.
  - It passes each of these values as every declared path or query parameter (`node`, `vmid`, `store`, `ns`, `package`): `../x`, `%2e%2e`, `a;b`, `a/b`, an empty string and a 300-character string.
  - Validation uses the declared parameter type, through the validation the runtime's test API exposes. Every one of those values is refused.
  - One valid value per parameter, taken from the fixtures, is accepted.
- [ ] AC10 — **Touches are complete.** In each module, test `manifest_touches_declared` passes. It asserts the following:
  - The target is the only network destination. The one exception is the OPNsense upstream source of Q6, which is listed as an internet destination (ADR 0028 consequence).
  - Exactly one credential is declared, of kind API key or token.
  - Every measure, state and fact attribute that appears in any expected output of the module (AC12) is declared.

**Fixtures**

- [ ] AC11 — **Fixture index.** In each module, test `recorded_index_is_complete` passes.
  - Every file under `modules/<m>/fixtures/`, except `INDEX.json` and `expected/`, appears exactly once in `INDEX.json`.
  - Each entry has these fields:
    - `collection`;
    - `request` (the GET path);
    - `variant`;
    - `origin`, equal to `"synthetic"` (no file in this spec may carry another value);
    - `source`, a non-empty citation tag from `collectors-v1.md` §9 or `collectors-v1-targets.md` §8.
  - Each file is in the runtime's recorded-fixture form.
- [ ] AC12 — **Golden outputs.** In each module, test `mapping_matches_expected` passes.
  - It runs the module's mapping (declarative forms plus script) on every fixture variant in the index.
  - It compares each result, as canonical JSON, byte for byte with `fixtures/expected/<variant>.json`.
  - Tests never write to the source tree, which `<build>` mounts read-only.
- [ ] AC13 — **Generic values (ADR 0001).** In each module, test `recorded_data_is_generic` passes. It scans every fixture and expected file, and fails on any of these:
  - an IPv4 address outside `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24` and `127.0.0.0/8`;
  - a MAC address outside `00:00:5e:00:53:xx`;
  - a host name outside the generic set used by the drafts (`fw-1`, `pve-a`, `pve-b`, `pbs-1`, plus names under `example.org`).
- [ ] AC14 — **Required variants.** `INDEX.json` contains at least these variants:
  - **OPNsense:**
    - `system_resources`: with `arc`, without `arc`, and with `"used": "N/A"`;
    - `system_temperature`: three sensors (one with a hostile label), and empty;
    - `system_disk`: with `/` and `/var`, and `/` at 85 %;
    - `system_time`: normal, and with `loadavg` `"N/A"`;
    - `system_information`: normal, and with an unparseable `versions[0]`;
    - `service_search`;
    - the Q6 upstream response, with a development tag newer than the stable one.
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
- [ ] AC16 — **Not provided vs unknown.** In each module, test `not_provided_and_unknown` passes. It asserts the following (ADR 0003, ADR 0028):
  - A field the source does not supply is absent and is listed as a dotted path in `not_provided`.
  - A field the source tried and could not determine (`"N/A"`, an unparseable version) is encoded as `unknown`.
  - Neither case is ever encoded as `0`, as an empty string, or as `null` without a status.
- [ ] AC17 — **Units.** In each module, test `units_are_closed_ucum` passes. It asserts that every measure in every expected output has a dotted name and uses a unit from the closed UCUM list of SPEC-core-model-and-collector-output.
- [ ] AC18 — **Coverage degree.** In each module, test `coverage_degrees` passes. It asserts the following:
  - the equipment is "module in read";
  - every service entity is "module in read" (the ADR 0019 example);
  - PVE guests carry the degree retained in Q12;
  - no entity is emitted without a degree.

**Mapping: OPNsense**

- [ ] AC19 — Test `opnsense_health` passes. It asserts the following:
  - `memory.total` is in `By`.
  - `memory.used` follows Q5.
  - Temperatures are in `Cel`. The component is `device`, inside an envelope.
  - An empty temperature list puts `temperature` in `not_provided`.
  - For components `/` and `/var`, `filesystem.size` and `filesystem.used` come from `total_bytes` and `used_bytes`, in `By`. The formatted fields (`total`, `used`, `available`) are ignored.
  - `load.average.1m` is parsed, and `"N/A"` gives `unknown`.
  - `uptime` follows Q5.
- [ ] AC20 — Test `opnsense_freshness` passes. It asserts the following:
  - The installed version `26.7.9` is parsed from `"OPNsense 26.7.9-amd64"`. The unparseable variant gives an `unknown` installed version.
  - `installed.version_published` and `installed.installed_at` are in `not_provided`.
  - With the Q6 fixture:
    - `latest` is the newest version on the community stable channel;
    - the development tag is never chosen (ADR 0003);
    - a business-edition version gives `latest` in `not_provided`.
- [ ] AC21 — Test `opnsense_services` passes. It asserts the following:
  - Without the `services` collection, exactly one service entity is emitted: the web interface, with discovered administration URL `https://<target address>/`.
  - With `service_search`, one service is emitted per entry. Its `service.run_state` is `running` or `stopped`, taken from the `running` field.

**Mapping: Proxmox VE**

- [ ] AC22 — Test `pve_node_status` passes. It asserts the following:
  - `cpu.utilisation` is in `%` (the fraction × 100).
  - `memory.used` = `memory.total − memory.available` (ADR 0028).
  - For component `/`, `filesystem.size` and `filesystem.used` come from `rootfs`.
  - `uptime` is in `s`.
  - The `loadavg` strings are parsed.
  - `temperature` is in `not_provided`.
- [ ] AC23 — Test `pve_cluster_nodes` passes. It asserts the following for the `nodes` variant:
  - the offline node is reported unavailable, as SPEC-core-model-and-collector-output defines it;
  - the other node is reported available;
  - the offline node gets no measures.
- [ ] AC24 — Test `pve_guests` passes. It asserts the following:
  - each qemu and lxc entry becomes a `guest`, linked to its node by "hosted on";
  - the `smbios1` uuid is a strong identifier;
  - MAC and IP addresses are weak identifiers;
  - names are enveloped;
  - templates follow Q12.
- [ ] AC25 — Test `pve_backup_facts` passes. It asserts the following:
  - The guest of `not_backed_up` carries the "not covered by any backup job" fact.
  - The `pbs`-type storage of `storage_config` yields the common backup-target attributes of Q10 on the guests its backup jobs cover: datastore, namespace, server address, and the fingerprint when present.
  - The filtered `storage` variant carries the "partial by permission" marker of Q14.
- [ ] AC26 — Test `pve_freshness` passes. It asserts the following:
  - The installed version comes from `pve-manager` in `apt/versions`.
  - `latest` comes from `apt/update`.
  - `latest.checked_at`, `installed.version_published` and `installed.installed_at` are in `not_provided`.
  - An empty `apt/update` is reported as "no update known to the node", never as "up to date".
  - The channel is taken from `apt/repositories`, with stability `testing` for the test repository.
- [ ] AC27 — Test `pve_disks` passes. It asserts the following:
  - the failed disk gives `smart.overall` `failed`;
  - an unknown health gives `unknown`;
  - the degraded ZFS pool gives a `health` state that is not OK.

**Mapping: Proxmox Backup Server**

- [ ] AC28 — Test `pbs_node_and_identity` passes. It asserts the following:
  - For component `/`, `filesystem.size` and `filesystem.used` come from `root`.
  - `memory.used` follows Q5.
  - `temperature` is in `not_provided`.
  - `pbs-instance-id` is an identifier of the kind retained in Q15.
  - Each systemd unit becomes a service with `service.run_state`, and the stopped unit is `stopped`.
  - The discovered administration URL `https://<target address>:8007/` is attached to the `proxmox-backup-proxy` service (Q13).
- [ ] AC29 — Test `pbs_freshness` passes. It asserts the following (ADR 0028):
  - `installed.installed_at` is the `end-time` of the last `apt/history` transaction that installed the current `proxmox-backup-server` version. It is labelled as the package-history install date.
  - `installed.version_published` is the `installed-changelog` date of that version. It is labelled as the changelog date.
  - `latest` comes from `apt/update`.
  - `latest.checked_at` is in `not_provided`.
- [ ] AC30 — Test `pbs_datastores_and_groups` passes. It asserts the following:
  - Each datastore carries:
    - usage in `By` (`total`, `used`);
    - whether a GC schedule is present;
    - the last GC end time, from `/admin/gc`;
    - `estimated-full-date`, when present.
  - Each backup group carries, under the common attribute names of Q10: datastore, namespace, type, id and last backup time.
  - No `guest` entity is created from a group (Q12).
  - The datastore list carries the "partial by permission" marker of Q14.

**Drift inputs**

- [ ] AC31 — **Drift-1 rule data (ADR 0027).** Test `drift1_rule_data` of `proxmox-backup` passes. It loads the rule data of Q9 and asserts the following:
  - It holds three rules:
    - an alert for "no GC schedule and usage ≥ 80 %";
    - an alert for "GC not run for 14 days and usage ≥ 80 %";
    - a warning for "estimated full date less than 30 days away".
  - The values 80, 14 days and 30 days are operands that can be changed, not constants written into the script.
  - Every rule has `id`, `severity` and `condition`.
  - Only the combinators `all` / `any` are used, and only operators from the closed list of SPEC-core-model-and-collector-output.
  - "GC never run" is handled as Q11 states.
  - No rule names a module id.
- [ ] AC32 — **Drift-3 attribute names are common, and the READMEs are complete.**
  - **Drift-3 attribute names.** Each common attribute name of Q10 meets three conditions:
    - it appears in at least one file of `modules/proxmox-ve/fixtures/expected/` and of `modules/proxmox-backup/fixtures/expected/` (`grep -rlF`);
    - it appears in `docs/glossary.md`, flagged as a Portulan term;
    - it contains no module id.
  - **`modules/opnsense/README.md`** contains:
    - "Lobby: Dashboard" as the default privilege;
    - "Status: Services" as an option, with a warning that contains "start" and "stop";
    - the statement that the dashboard privilege can also save dashboard widgets into the configuration ([OPN-DASH]);
    - "GET";
    - the never-call list of AC7;
    - the internet destination of Q6;
    - whether key expiry is available, or "UNVERIFIED".
  - **`modules/proxmox-backup/README.md`** contains:
    - the grant `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore`;
    - the fallback `Audit` on `/` (ADR 0026);
    - that tokens have an expiry field;
    - the never-call list;
    - the `{node}` value of Q8.
  - **`modules/proxmox-ve/README.md`** contains the Q7 role, path, privilege separation and expiry, and the never-call list.
  - **Every README:**
    - lists what the module never provides (temperature for PVE and PBS, SMART for OPNsense, and so on);
    - says that every fixture is synthetic;
    - says that the module contains no compiled code.

  Every README check uses `grep -F`.

## Out of scope

- **The module runtime (SPEC-module-runtime):** the loader, the QuickJS engine and its bounds, the declarative mapping forms, the host API, the recorded-fixture form, the test subcommand, and running that subcommand inside `<build>`.
- **Neighbouring specs:**
  - the http executor itself: requests, TLS pinning, credentials from the vault, and mapping HTTP errors to source status (SPEC-http-executor);
  - generating the executor's policy from a manifest;
  - the core model and output types (SPEC-core-model-and-collector-output).
- **Drift evaluation, in core code, owned by the spec named in Q9.** That covers:
  - evaluating the rules;
  - the drift-3 matcher (PVE storage → PBS datastore, then VMID when there is a single PVE source, then the user mapping);
  - the generic drift-4 rule on `/` usage;
  - user overrides of thresholds;
  - drift-3 severity and the drift-4 threshold, which ADR 0027 does not set.

  The earlier draft's evaluation cases are handed over to that spec as they stand:
  - **Drift 1:**
    - no schedule at 80 % gives an alert, and at 79 % gives no drift-1 finding;
    - GC scheduled, last run 15 days ago, usage 85 % gives an alert; with the last run 13 days ago, there is none;
    - "GC never run" counts as "not run for 14 days";
    - an estimated full date in 29 days gives a warning; in 31 days, there is none;
    - with the threshold overridden to 90 %, usage of 85 % gives no alert.
  - **Drift 3:**
    - (a) a storage match makes the guest covered;
    - (b) no matching group gives a finding;
    - (c) with no storage match and a single PVE source, matching by VMID applies;
    - (d) with two PVE sources and no mapping, the guest's coverage is `unknown`, never "not covered";
    - (e) a user mapping overrides (c) and (d).
  - **Drift 4:** `/` at 85 % gives a finding and 79 % gives none. A non-root mount point at 85 % (OPNsense `/var`) gives none.
- Any live device, network access or real recording. Enrolment commands, policy delivery (ADR 0025) and fingerprint display (ADR 0029).
- Module distribution: link, archive, hash pinning, opt-in update (ADR 0004 safeguards beyond the manifest).
- The other first-version modules: OpenMediaVault, SnapRAID, NFS, the generic Linux host, OpenWrt.
- On-device paths (for example hwmon on the PVE or PBS host), SMART attribute detail (`disks/smart`), PBS prune, verify and sync jobs, and the PVE guest agent.
- Series end-of-maintenance (O10) and a separate version-source module. Notifications, the front end and any action.
- Drift 2. Drift 3 at pool level.

## Risks

- **The runtime is not written yet.** This spec assumes that SPEC-module-runtime delivers all of the following:
  - a loader that validates a module directory and reports in the build log;
  - declarative mapping forms rich enough for field copies and unit scales;
  - a script entry that receives the collected raw data of one collection and returns collector output;
  - a recorded-fixture form;
  - a test host API through which a JavaScript test can:
    - read the loaded manifest and the module's own files (fixtures, expected outputs, rule data);
    - list those files;
    - run the module's mapping on a fixture;
    - validate a value against a declared parameter type;
    - compare canonical JSON;
  - a test subcommand whose per-test results appear in the log of `<build>`.

  Any gap turns the affected ACs into requests to that spec, and they may need rewording.
- **Engine bounds.** Large fixtures (a long `apt/history`, many guests) may hit the memory or time bounds that the runtime sets. Real devices may produce larger data than the synthetic fixtures do.
- **Raw data shape.** The http executor has only four extractors (ADR 0025), so the script probably receives the response body as text and parses JSON in the engine. Where the untrusted envelope is applied (script or runtime) is still open in SPEC-http-executor (its Q21) and in SPEC-module-runtime.
- **Parameters.** SPEC-http-executor allows "a GET path template with typed parameters and optional fixed query". Two requests may not be expressible: `installed-changelog?name={package}` and `groups?ns={ns}`. Deriving `{vmid}`, `{store}` and `{ns}` from an earlier collection's output also needs a mechanism that no written spec provides yet. Without it, those requests can be declared and tested on fixtures but not scheduled.
- **`check-all.sh` `ac15`** fails if the root build log contains `fixture`. Paths under `modules/<m>/fixtures/`, printed by the test subcommand, would trip it (Q17). The test names avoid the word for that reason.
- **Common attributes against the output schema.** If the schema of SPEC-core-model-and-collector-output closes the set of attributes (`additionalProperties: false`), the datastore, backup-target and backup-group attributes may be rejected until that schema admits them.
- **Drift detection is not owned by any written spec** (Q9). ADR 0018's "the first version detects all four drifts" is not met by this spec alone.
- **The fixtures are synthetic.** They prove the mapping against documented schemas only. Several facts remain UNVERIFIED:
  - OPNsense snake_case routing (U7);
  - the PBS URL prefix and node name;
  - the PVE `storage` fields for a `pbs` storage;
  - whether PVE and PBS report CPU as a fraction and memory in bytes;
  - the direction of the wear-out value.
- **"Lobby: Dashboard" is not purely a read privilege** ([OPN-DASH]). The GET-only bound lives on the core side, not on the firewall (ADR 0029 accepts this).
- **The OPNsense latest version needs internet access** (Q6), from a third-party source whose availability and rate limits are outside Portulan's control. If the http executor requires a pinned certificate for every target, certificate rotation upstream will break this collection.
- **PBS `status.cpu` is measured "since last query",** so it depends on other pollers.
- **Drift 3 relies on weak identifiers** (VMID, server address). Wrong matches give false "covered" results.
- **Lists filtered by permission** (PVE storages and guests, PBS datastores) cannot prove absence (contract C2.49).
- **The envelope marks untrusted text; it does not sanitise its meaning** (O14). A script that copies equipment text into a non-enveloped field defeats it. AC15 checks only the hostile variants.
- **`<build>` mounts the sources read-only,** so golden outputs cannot be regenerated inside it.

## Open questions

- Q1 — Module ids and directory names.
  Default:
  - directories `modules/opnsense`, `modules/proxmox-ve` and `modules/proxmox-backup`;
  - ids `portulan.opnsense`, `portulan.proxmox-ve` and `portulan.proxmox-backup` (the drafts' working names).

  Whether the `portulan.` prefix is reserved (contract C3.14) stays open. If it is, it must not give shipped modules a privilege (ADR 0004).
- Q2 — Manifest format, file names and test location. ADR 0025 allows YAML or JSON. Options: (a) whatever SPEC-module-runtime fixes; (b) JSON; (c) YAML.
  Default: (a). If the runtime leaves the choice open:
  - the manifest is JSON at `modules/<m>/manifest.json`, since what reaches a target is JSON anyway;
  - the script is `modules/<m>/module.js`;
  - tests are under `modules/<m>/tests/`.
- Q3 — Origin and index of the fixtures. The decision says "recorded fixtures", and no live device is available.
  Default:
  - every fixture is written by hand in the runtime's recorded-fixture form, with `origin: "synthetic"`;
  - one `fixtures/INDEX.json` per module holds `origin`, `source`, `collection`, `request` and `variant` for each file (AC11);
  - if the runtime's form already carries these fields per file, the index repeats them, so that AC11 stays checkable.

  Real recordings are a later step.
- Q4 — Which fields go into declarative mappings and which into the script?
  Default: manifest first, as the decision states: anything the runtime's declarative forms can express goes in the manifest. Only parsing and joins go in the script. Examples: the OPNsense version string, the `loadavg` strings, the PBS `apt/history` × `installed-changelog` join, and resolving which guests a PVE backup job covers. AC12 is the judge of the result; this split is not checked.
- Q5 — Values with no clean source:
  - `memory.used` on OPNsense, which is computed from page counts, and on PBS, which gives `used` but no `available`, measured against ADR 0028's "total − available";
  - OPNsense `uptime`: a formatted string, and `boottime` with a time-zone abbreviation;
  - PBS `cpu`, measured "since last query".

  Default:
  - `memory.used` on OPNsense and PBS, and OPNsense `uptime`, are listed in `not_provided`. This is the only option consistent with ADR 0028 and with "say so instead of guessing" (ADR 0003).
  - PBS `cpu.utilisation` is emitted, and the README notes the caveat.
- Q6 — Source of the OPNsense latest version. ADR 0028 says the collector fetches it. O11 says no read-only on-device source exists without "System: Firmware", which ADR 0029 does not grant. Options:
  - (a) the endoflife.date JSON API for `opnsense` (latest per series, with its date);
  - (b) the upstream tags Atom feed (needs XML parsing in the script, and includes development tags);
  - (c) `not_provided` in this version.

  Default: (a). The request runs through the http executor as collection `latest` and is declared as an internet destination in the touches (ADR 0028 consequence). It applies to the community edition only; a business edition gets `latest` in `not_provided`.
- Q7 — Read-only grant for Proxmox VE. No ADR sets it, and ADR 0024 requires it to be documented.
  Default: the `PVEAuditor` role on `/`, for a privilege-separated token (`-privsep 1`) with an expiry, as `collectors-v1.md` §3.5 proposes. Several endpoints check `Sys.Audit` on `/` [PVE-API]. The README marks the exact privilege list of PVEAuditor as UNVERIFIED.
- Q8 — The PBS `{node}` value and URL prefix, both UNVERIFIED.
  Default:
  - `{node}` is a typed parameter set at enrolment;
  - the README states the expected value (`localhost`, marked UNVERIFIED) and how to check it;
  - the prefix is `/api2/json`, marked UNVERIFIED for PBS.
- Q9 — Where do drift rules live, and which spec owns evaluation and the drift-3 matcher? Evaluation and matching need core code, which the decision and ADR 0002 keep out of modules. Matching also crosses sources and uses the number of PVE sources and the user's mapping, so it cannot live in a module (ADR 0004). Options:
  - (a) rule data in the module that emits its facts, with evaluation, matching and the generic drift-4 rule in a new core spec;
  - (b) every rule, data included, in that new spec;
  - (c) a separate content-only rule module.

  Default: (a).
  - The drift-1 rule is data under `modules/proxmox-backup/rules/`, or inline in its manifest if the runtime's manifest form requires that.
  - Drift 4 is one generic rule on `/` usage, owned by the new spec, so that three modules do not produce duplicate findings.
  - A new spec, provisionally SPEC-drift-evaluation, depends on SPEC-core-model-and-collector-output and on this spec. It owns the evaluator, the drift-3 matcher and the generic drift-4 rule. Its acceptance cases are the ones listed under Out of scope. It also raises drift-3 severity and the drift-4 threshold, which ADR 0027 does not set.
- Q10 — How are drift-3 inputs expressed without one module naming another (ADR 0004)?
  Default: common attribute names that are keyed on the vendor-neutral notion and name no module:
  - PVE emits on each covered guest a backup target: server address, TLS fingerprint when the storage has one, datastore and namespace;
  - PBS emits backup groups: datastore, namespace, type, id and last backup;
  - the names are added to `docs/glossary.md` as Portulan terms, pending a standards check (CLAUDE.md §3, rank 5);
  - the matcher of Q9 matches a PBS source by fingerprint if present, otherwise by address.
- Q11 — Details of the drift-1 rule data.
  Default:
  - "GC never run" (no `last-run-endtime`) counts as "not run for 14 days";
  - usage = `used / total`, from `/status/datastore-usage`;
  - boundaries are inclusive (≥ 80 %, ≥ 14 days, < 30 days);
  - an absent `estimated-full-date` gives no warning.

  If the operators of SPEC-core-model-and-collector-output cannot express an age, the rule data names the needed operand, and the gap is reported to the Q9 owner.
- Q12 — Coverage degree of PVE guests (contract C2.54), templates, and PBS groups.
  Default:
  - guests are "module in read", since the hypervisor API reports their configuration and state directly;
  - templates are emitted as guests with a template fact;
  - a PBS backup group never creates a guest entity (`collectors-v1-targets.md` T7; this is not an ADR).
- Q13 — Which services each module emits.
  Default:
  - **OPNsense:** always one service for its web interface; the full list only with "Status: Services".
  - **PBS:** every unit of `/nodes/{node}/services`, with the administration URL on `proxmox-backup-proxy`.
  - **PVE:** one service for its web interface, at `https://<target>:8006/` (port UNVERIFIED). Its services endpoint is not read in this version.
- Q14 — Encoding of "partial by permission" (contract C2.49).
  Default: the mechanism of SPEC-core-model-and-collector-output. If it has none, contract C2.49 option (b) applies: a `complete: false` flag on the dataset. That needs a change in the core-model spec, not here.
- Q15 — Identifier kind of the PBS `pbs-instance-id`. It is a keyed derivation of `/etc/machine-id`, not equal to it.
  Default: a strong identifier of its own kind, never compared with a machine-id. It must not wrongly merge with, or block, an on-device reading of `/etc/machine-id`.
- Q16 — Collection cadences in the manifests.
  Default: the cadences proposed in `collectors-v1.md` §1.2 and §3.2 and in `collectors-v1-targets.md` §2.8:
  - health: 60 s;
  - inventory: 15 min;
  - disks: 6 h;
  - freshness: 6 h;
  - PBS datastores: 15 min;
  - jobs and groups: 1 h;
  - OPNsense upstream latest: once a day.
- Q17 — Who makes `<build>` run the test subcommand over `modules/`, and who reconciles `check-all.sh` `ac15` (which fails on the string `fixture` in the root build log) with module tests?
  Default: SPEC-module-runtime owns both, since it delivers the subcommand and the only change needed is in `tools/`, which is outside this spec's files scope. If that spec does not deliver them, the Builder stops and reports the gap instead of editing `tools/`.
