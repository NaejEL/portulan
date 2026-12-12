# SPEC — First API collector modules: OPNsense (two modules), Proxmox VE, Proxmox Backup Server
Status: DELIVERED
Blocking questions: none
Files scope: modules/opnsense/**, modules/opnsense_services/**, modules/proxmox_ve/**, modules/proxmox_backup/**
Depends on: SPEC-module-runtime, SPEC-http-executor
Priority: 6

## Context

- **ADR 0040 (Accepted, 10 December 2026), the answers this rewrite applies.**
  - "Latest version when the package manager knows of no update: the latest version equals the installed version, and the age of the package index is shown."
  - "OPNsense 'Status: Services' is carried by a second module."
  - "Address of the target: the core adds it to what a module reports."
  - "'GC never ran' is an explicit value emitted by the module, not an absent field."
  - "Nothing is dropped from the collectors." Its consequence: the collector specifications "must be rewritten to cover what was not dropped (CPU, SMART, other package managers, apk on OpenWrt, memory readings)". The readings an earlier version of this spec listed as not provided therefore stay: `memory.used` on OPNsense and on PBS, the OPNsense uptime and the OPNsense processor reading.
  - On reading streams, the maintainer on 11 December 2026: "Ben un collecteur qui lit des flux, ça semble évident." The http executor reads a bounded sample of a streaming endpoint in this version (SPEC-http-executor scope 7a), and the OPNsense processor utilisation is read that way, with no privilege beyond "Lobby: Dashboard".
- **ADR 0030 and ADR 0031.** A module is a directory with a declarative manifest and at most one JavaScript script, run in QuickJS inside the core. Tests are JavaScript. Shipped modules are written exactly like third-party ones: no Rust per module. The names of what a module reports are declared by its manifest, never fixed in the core. YAML manifests are read with `yaml-rust2`.
- **Other Accepted ADRs this spec must not contradict.**
  - ADR 0002: the core knows no service. A source that cannot be reached is never confused with "nothing to report".
  - ADR 0003: freshness is the installed version and the latest version on the same channel, plus optional dates under distinct names. "Not provided" is a normal state.
  - ADR 0004: no module ever names another module; shipped and third-party modules have the same format; the manifest declares everything the module touches; shipped modules get no privilege that third-party modules lack.
  - ADR 0006 and ADR 0019: four entity types, strong and weak identifiers, a coverage degree on every entity.
  - ADR 0014: the first version shows hardware health.
  - ADR 0017 and ADR 0022: the core sends only a collection name and typed parameters; the manifest declares the named collections and what each returns.
  - ADR 0020: a service has an administration page link; a discovered address is used unless the user declares one.
  - ADR 0023, ADR 0024, ADR 0034: an http executor runs next to the core, and the credential comes from the vault with each request. An API token is read-only and expires when the product allows it. The credential header (name and prefix) is described by the executor's policy; the executor knows no product.
  - ADR 0025: the executor has four extractors; everything else is extracted by the core.
  - ADR 0026: the PBS token gets `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore`; if a live test shows that is not enough, `Audit` on `/`.
  - ADR 0027: the drift 1 and drift 3 rules. This spec delivers their inputs, not the rules.
  - ADR 0028: every string read from equipment goes in an untrusted-text envelope with a `provenance`; dotted measure names and a closed list of UCUM units; memory used = total − available; `not_provided` is a list of dotted paths; each module declares its coverage degree; each collector fetches the latest version of its own product; "same channel" is the package's repository; the PBS dates are the package-history install date and the changelog date.
  - ADR 0029: the OPNsense key holds "Lobby: Dashboard" only by default; "Status: Services" is an option with a warning that it can also start and stop services.
  - ADR 0032: a script may request the collections its own manifest declares, through `host.collect(name, parameters)`.
  - ADR 0035: an appliance read over HTTP is enrolled by creating the key on it and pasting it into Portulan with the TLS fingerprint; the Proxmox VE grant is `PVEAuditor` on `/` for a privilege-separated token with an expiry; the OPNsense latest version is read from endoflife.date, shown as an internet access, and what that site publishes is untrusted text.
  - ADR 0036: a cut or timed-out result "is never presented as complete".
  - ADR 0037: these modules declare GET only, so they need no opt-in.
  - ADR 0038: a declared internet destination is validated against public roots; an appliance stays pinned. A declared field absent from a record row means not provided.
- **Where the facts about the devices come from.** `docs/drafts/collectors-v1.md` (§2 OPNsense, §3 Proxmox VE) and `docs/drafts/collectors-v1-targets.md` (§2 PBS, §5 OPNsense refresh) are proposed material. They give the endpoints, permissions and field names, with source tags ([OPN-SYS], [OPN-DISK], [OPN-ACL], [OPN-SVC], [PVE-API], [PBS-API], …) that the recorded answers cite. `docs/research/factual-open-questions.md` gives the endoflife.date path.
- **What is established about the devices, and how.** No live device is available to the Builder. Every Proxmox VE and Proxmox Backup Server fact is UNVERIFIED on a live device (`docs/open-questions.md` U12 to U14). The OPNsense facts have three grades, and each one below is stated with its grade. They are not to be derived again.
  - **Verified on the maintainer's firewall**, by read-only probes (OPNsense 26.7.3_11 on 27 September 2026; the same firewall, OPNsense 26.7, on 3 and 9 October 2026):
    - Authentication is HTTP Basic, the key as user name and the secret as password: the readings of 3 October 2026 were made that way.
    - `/api/diagnostics/system/systemResources`, `systemTemperature`, `systemTime` and `systemDisk` each answer a GET (27 September 2026). They were called in that camelCase spelling.
    - `system_time` returns one object of five fields, and none is a number (3 October 2026): `uptime` as `"17 days, 23:24:10"`; `datetime`, `boottime` and `config` as a wall-clock text with a zone abbreviation, of the form `"Sat Oct 3 21:25:37 CEST 2026"`; `loadavg` as `"0.07, 0.14, 0.15"`.
    - `system_resources` returns memory figures and nothing about the processor (9 October 2026).
    - `/api/diagnostics/cpu_usage/stream` answers a GET with the API key as a stream of server-sent events that does not end: about one event every second, each made of the line `event: message` and the line `data: {"total": …, "user": …, "nice": …, "sys": …, "intr": …, "idle": …}` (9 October 2026). It is the only numeric source of the processor utilisation: `/api/diagnostics/activity/getActivity` returns the header lines of `top` as text and the process list, with no processor figure as a number (same day).
    - A path the firewall does not have answers HTTP 404 (27 September 2026, on several paths taken from documentation that the firewall did not have). A 404 is therefore "absent", never "no data".
    - A version carries a revision suffix: the firewall ran `26.7.3_11` (27 September 2026).
  - **Read in the OPNsense source** (`opnsense/core` at tag 26.7.3, or `master` where the tag says so), not observed live:
    - The router turns each URL segment into camelCase, so `system_resources` and `systemResources` reach the same handler (`Mvc/Router.php`). Since the 25.7 series the default ACLs write the URLs in snake_case (release notes of 25.7). This spec writes snake_case, the spelling of the ACL patterns [OPN-ACL]. Snake_case paths of other controllers answered on the maintainer's firewall (`get_c_p_u_type` on 9 October 2026); the five system paths of this spec were not called in that spelling.
    - `system_resources`: `memory.total` (from `hw.physmem`), `memory.used` and, with ZFS, `memory.arc` (`SystemController.php`, tag 26.7.3). The firewall computes `used` from page counts and writes `"N/A"` when it cannot [OPN-SYS, `master`]. No swap figure.
    - `system_temperature`: a list of `{device, temperature, type}` [OPN-SYS, `master`].
    - `system_disk`: `{"devices": [{device, type, total_bytes, used_bytes, available_bytes, mountpoint, …}]}` [OPN-DISK, `master`].
    - `system_information`: `{name, versions, updates}`; its first `versions` entry is `sprintf('%s %s-%s', product_name, product_version, product_arch)`, for example `OPNsense 26.7.3-amd64` (`SystemController.php`, tag 26.7.3).
    - The stream: the controller sets `Content-Type: text/event-stream` and `Cache-Control: no-cache` and reads nothing of the request (`CpuUsageController.php`). Its script runs `iostat -w 1 cpu` and prints one event per line of output: the five columns `user`, `nice`, `sys`, `intr` and `idle` as integer percentages, and `total` as their sum less `idle` (`scripts/system/cpu.py`). The first line `iostat` prints is the average since boot (iostat(8)), so the first event is not a current value. "Lobby: Dashboard" (`page-system-login-logout`) admits `api/diagnostics/cpu_usage/*` (`Core/ACL/ACL.xml`, tag 26.7.3).
    - Status codes: 401 `Authentication Failed` for a key or secret the firewall refuses; 403 `Forbidden` when the key's user lacks the privilege for the path; 404 `{"errorMessage":"Endpoint not found", …}` for an unknown module, controller or command; never 405. Any method reaches the same handler, and the write actions test for POST themselves (`Base/ApiControllerBase.php`, `www/api.php`).
    - `api/core/firmware/info` runs `pkg update -q`: the firewall refreshes its package catalogue from its mirror (`FirmwareController.php` and `scripts/firmware/query.sh`, tag 26.7.3). `api/core/dashboard/product_info_feed` makes the firewall reach the internet [OPN-FEED, `master`]. Both are on the never-call list.
  - **Still UNVERIFIED**, because nothing above establishes them (`docs/open-questions.md` U6, U7, U11):
    - that a key whose user holds "Lobby: Dashboard" alone is admitted on every path of `opnsense`, and "Status: Services" alone on the path of `opnsense_services`: the probes did not record the privileges of their key;
    - the field names and units of `system_resources`, `system_temperature` and `system_disk` as a live firewall returns them: the three endpoints answered, their field names are read in source only;
    - `system_information` on a live firewall, and the product name of a business edition in its `versions[0]`;
    - the values a live stream carries: its shape was observed, no value was recorded;
    - `api/core/service/search` [OPN-SVC, `master`], never called live;
    - the endoflife.date answer.
- **What the specs built before this one give** (SPEC-module-runtime, SPEC-http-executor, SPEC-core-model-and-collector-output):
  - one request per collection, which may carry `stream: {events, within_seconds, discard}` for an event stream that never ends (the executor reads it and drops the leading events declared; the script gets one item per event and `input.sample`); `interval` on a collection the core schedules; `request_only: true` on a collection only the script requests; typed parameters (`integer`, or `string` with a pattern);
  - `exports.<collection> = function (host, input)`, with `input.json`, `input.items`, `input.parameters`; `host.collect` returns `{outcome: "collected" | "refused" | "failed", …}`; at most 100 requests per call; a truncated or timed-out answer becomes a failure and never reaches the script;
  - the test API: `test(name, fn)`, `t.collect`, `t.answer`, `t.requests()`, `t.manifest()`, `t.equal`, `t.assert`, `t.fail`. It reads no file other than recorded answers;
  - the repository tests `every_module_passes_static_checks` and `every_module_passes_its_tests`, which run over every directory of `modules/` inside `bash tools/supply-chain/build.sh`;
  - a `path` with `?` in an `http` request gives the path template and the query list (SPEC-policy-generation-and-enrolment scope 11);
  - entities, measures, states (`boolean`, `word`, `text`, `timestamp`), records (rows of a declared dataset; field types plus `quantity`), links by document-local `key`, software items, `not_provided`.
- **Repository state.** There is no `modules/` directory yet. `tools/supply-chain/check-all.sh` function `ac15` fails if the root build log contains the string `fixture`; no path or test name of this spec contains that word.

## Scope

1. **Four module directories**, each written exactly as a third party would write it: `modules/opnsense/`, `modules/opnsense_services/`, `modules/proxmox_ve/`, `modules/proxmox_backup/`. Each holds `manifest.yaml`, at most one mapping script, `testdata/` (recorded answers, each with its `about` key), `tests/*.test.js` and `README.md`. No Rust, no Cargo manifest, no build script.
2. **Manifests.** Every collection is one `http` request with `method: GET`, `capability: http`, `extract: whole` and `decode: json`; the one exception is `cpu_usage` of `opnsense`, a stream read with `decode: text`. `touches.http` lists each `{method, path}` pair. Each manifest declares its coverage degrees, its credential, every name it emits (`returns`), and an `interval` on every collection the core schedules.

   **Credential per module (ADR 0034).** One entry in `touches.credentials`, `read_only: true`, with this `header`:

   | Module | `header` | Value from the vault |
   |---|---|---|
   | `opnsense`, `opnsense_services` | `{name: Authorization, prefix: "Basic ", form: basic}` | key and secret |
   | `proxmox_ve` | `{name: Authorization, prefix: "PVEAPIToken=", form: value}` | `<user>@<realm>!<token id>=<secret>` |
   | `proxmox_backup` | `{name: Authorization, prefix: "PBSAPIToken=", form: value}` | `<token id>:<secret>` |

   `opnsense` also declares `touches.internet: [{name: endoflife_date, base_url: "https://endoflife.date"}]`; the request of `latest_version` and its `touches.http` entry carry `destination: endoflife_date`.
3. **Collections.** "Scheduled" means the core runs it at the interval shown and a script function of the same name serves it. Every other collection is `request_only`. Paths of `proxmox_ve` and `proxmox_backup` are written in the manifest with the prefix `/api2/json` (omitted in the tables); paths of the OPNsense modules start with `/api/`.

   **`opnsense`**

   | Scheduled collection | Interval | GET | Requests |
   |---|---|---|---|
   | `system_resources` | `60s` | `/api/diagnostics/system/system_resources` | none |
   | `system_temperature` | `60s` | `/api/diagnostics/system/system_temperature` | none |
   | `system_time` | `60s` | `/api/diagnostics/system/system_time` | none |
   | `cpu_usage` | `60s` | `/api/diagnostics/cpu_usage/stream`, with `stream: {events: 1, within_seconds: 5, discard: 1}` | none |
   | `system_disk` | `5min` | `/api/diagnostics/system/system_disk` | none |
   | `system_information` | `6h` | `/api/diagnostics/system/system_information` | `latest_version` |

   | Request-only collection | GET |
   |---|---|
   | `latest_version` | `/api/v1/products/opnsense/` with `destination: endoflife_date` |

   **`opnsense_services`**

   | Scheduled collection | Interval | GET | Requests |
   |---|---|---|---|
   | `services` | `5min` | `/api/core/service/search` | none |

   **`proxmox_ve`**

   | Scheduled collection | Interval | GET | Requests, in this order |
   |---|---|---|---|
   | `health` | `60s` | `/nodes` | `cluster_status`; per online node `node_status {node}` |
   | `storage` | `15min` | `/nodes` | `cluster_status`, `permissions`; per online node `node_storage {node}` |
   | `disks` | `6h` | `/nodes` | `cluster_status`; per online node `disks_list {node}`, `disks_zfs {node}` |
   | `guests` | `15min` | `/cluster/resources?type=vm` | `cluster_status`, `permissions`, `cluster_backup`, `not_backed_up`, `storage_config` |
   | `guest_identifiers` | `1h` | `/cluster/resources?type=vm` | `cluster_status`; per guest, in ascending `vmid` order and at most 90 guests: `qemu_config {node, vmid}` for a `qemu` guest, `lxc_interfaces {node, vmid}` for an `lxc` guest |
   | `freshness` | `6h` | `/nodes` | `cluster_status`; per online node `apt_versions {node}`, `apt_update {node}`, `apt_repositories {node}`, `apt_update_tasks {node}` |

   | Request-only collection | GET |
   |---|---|
   | `cluster_status` | `/cluster/status` |
   | `permissions` | `/access/permissions` |
   | `node_status {node}` | `/nodes/{node}/status` |
   | `node_storage {node}` | `/nodes/{node}/storage` |
   | `disks_list {node}`, `disks_zfs {node}` | `/nodes/{node}/disks/list`, `/nodes/{node}/disks/zfs` |
   | `cluster_backup` | `/cluster/backup` |
   | `not_backed_up` | `/cluster/backup-info/not-backed-up` |
   | `storage_config` | `/storage` |
   | `qemu_config {node, vmid}` | `/nodes/{node}/qemu/{vmid}/config` |
   | `lxc_interfaces {node, vmid}` | `/nodes/{node}/lxc/{vmid}/interfaces` |
   | `apt_versions {node}`, `apt_update {node}`, `apt_repositories {node}` | `/nodes/{node}/apt/versions`, `…/apt/update`, `…/apt/repositories` |
   | `apt_update_tasks {node}` | `/nodes/{node}/tasks?typefilter=aptupdate&limit=5` |

   **`proxmox_backup`.** `{node}` of a scheduled collection is a value of the source, entered at enrolment (Q8).

   | Scheduled collection | Interval | GET | Requests, in this order |
   |---|---|---|---|
   | `node_status {node}` | `60s` | `/nodes/{node}/status` | none |
   | `identity {node}` | `15min` | `/nodes/{node}/identity` | none |
   | `services {node}` | `5min` | `/nodes/{node}/services` | none |
   | `disks {node}` | `6h` | `/nodes/{node}/disks/list` | `disks_zfs {node}` |
   | `apt_state {node}` | `6h` | `/nodes/{node}/apt/versions` | `apt_update {node}`, `apt_repositories {node}`, `apt_history {node}`, `apt_installed_changelog {node, package}` with `package` = `proxmox-backup-server`, `apt_update_tasks {node}` |
   | `datastores` | `15min` | `/config/datastore` | `datastore_usage`, `gc_status`, `permissions` |
   | `groups` | `1h` | `/config/datastore` | `permissions`; per datastore `namespaces {store}`, `groups_root {store}`; per namespace other than the root `groups_in_namespace {store, ns}`; at most 90 requests in all |

   | Request-only collection | GET |
   |---|---|
   | `disks_zfs {node}` | `/nodes/{node}/disks/zfs` |
   | `apt_update {node}`, `apt_repositories {node}`, `apt_history {node}` | `/nodes/{node}/apt/update`, `…/apt/repositories`, `…/apt/history` |
   | `apt_installed_changelog {node, package}` | `/nodes/{node}/apt/installed-changelog?name={package}` |
   | `apt_update_tasks {node}` | `/nodes/{node}/tasks?typefilter=aptupdate&limit=5` |
   | `datastore_usage`, `gc_status` | `/status/datastore-usage`, `/admin/gc` |
   | `permissions` | `/access/permissions` |
   | `namespaces {store}` | `/admin/datastore/{store}/namespace` |
   | `groups_root {store}` | `/admin/datastore/{store}/groups` |
   | `groups_in_namespace {store, ns}` | `/admin/datastore/{store}/groups?ns={ns}` |

   **Parameter types.** The patterns are UNVERIFIED against each vendor's API schema.

   | Parameter | Type | Pattern |
   |---|---|---|
   | `node` | string | `^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$` |
   | `vmid` | integer | none (the manifest has no range key; the script passes only what the API returned) |
   | `store` | string | `^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$` |
   | `ns` | string | `^[A-Za-z0-9][A-Za-z0-9_-]{0,31}(/[A-Za-z0-9][A-Za-z0-9_-]{0,31}){0,6}$` |
   | `package` | string | `^[a-z0-9][a-z0-9+.-]{1,63}$` |

4. **The entity the source reads, and its address (ADR 0040).** A script does not know the address of its target (SPEC-module-runtime Q28). The modules follow the convention that SPEC-collection-scheduling-and-storage scope 13 gives the core:
   - the `equipment` entity that the source reads carries the document-local key `target`. The core adds the target's address to it as an identifier, and treats the entities keyed `target` of one source as one entity, whichever collection reported them;
   - the `service` entity served at the address the source reads carries the key `target_admin`. The core gives it the target's base address as the discovered administration address (ADR 0020). No module emits an address of its own target.

   Which entity is `target`: the firewall for both OPNsense modules; the PBS host; for `proxmox_ve`, the node whose `/cluster/status` entry has `type` `node` and `local` equal to `1` or `true`. When `cluster_status` fails or shows no local node, no entity is keyed `target` and every node keeps the key `node-<name>`.
5. **What each module emits.** Every string that comes from the appliance or from endoflife.date is wrapped with `host.untrusted`. A value the source does not give, or gives as `"N/A"`, or that does not parse, is absent and listed in `not_provided`; it is never `0`, an empty string or `null`.

   **Names shared with other modules** (the same quantity carries the same name in every shipped module; they are declared in each manifest, not in the core): `memory.total`, `memory.used` (`By`), `cpu.utilisation` (`%`), `cpu.load_1m`, `cpu.load_5m`, `cpu.load_15m` (`1`), `uptime` (`s`), `filesystem.size`, `filesystem.used` (`By`, component = mount point), `temperature` (`Cel`, component = sensor); the state `package_index.refreshed_at` (`timestamp`); the dataset `disk.health`.

   **5a. `opnsense`.** Coverage: `equipment: module_in_read`, `service: module_in_read`. Each scheduled collection emits the firewall as one `equipment` keyed `target`.
   - `system_resources`: `memory.total` and `memory.used` (`By`), as the firewall reports them; `memory.zfs_arc` (`By`) when `arc` is present. `memory.used` is the firewall's own figure, not total − available: the README says so.
   - `system_temperature`: one `temperature` measure per sensor, in `Cel`, the component being the sensor's `device` text. An empty list puts `measures.temperature` in `not_provided`.
   - `system_time`: `cpu.load_1m`, `cpu.load_5m` and `cpu.load_15m` from the three numbers of `loadavg`; `uptime` in seconds from the `uptime` text, with the rule `^(?:(\d+) days?, )?(\d{1,2}):(\d{2}):(\d{2})$` (the form with days is the one verified live; the form without days was not observed) → days × 86400 + hours × 3600 + minutes × 60 + seconds. A text that does not match puts the measure in `not_provided`.
   - `system_disk`: for each device, `filesystem.size` from `total_bytes` and `filesystem.used` from `used_bytes`, in `By`, component = `mountpoint`. The formatted fields (`total`, `used`, `available`) are ignored.
   - `system_information`:
     - the entity `name` and a `hostname` identifier from `name`;
     - one software item, level `firmware_os`, name `opnsense`. `installed.version` is parsed from `versions[0]` with `^OPNsense (\d+\.\d+(?:\.\d+)?(?:_\d+)?)-\S+$`; a text that does not match puts it in `not_provided`. `installed.version_published` and `installed.installed_at` are in `not_provided`;
     - `latest.version` and `latest.version_published`, from `latest_version` (endoflife.date, ADR 0035). The answer is read at `result.releases[]`, each with `name` (a series such as `26.7`) and `latest.name`, `latest.date` (field names UNVERIFIED, from `docs/research/factual-open-questions.md`). Only entries whose `latest.name` matches `^\d+\.\d+(\.\d+)?(_\d+)?$` are considered. If the installed series (the first two numbers of the installed version) is not the `name` of one of them, the installed edition is not the one the site describes (a business edition): `latest.version` is in `not_provided`. Otherwise `latest.version` is the highest `latest.name`, compared number by number, and `latest.version_published` is its `latest.date`;
     - when `latest_version` is refused or fails, or the installed version did not parse, `latest.version` and `latest.version_published` are in `not_provided` and the rest of the document is unchanged;
     - one `service` entity keyed `target_admin`, name `web interface` (written by the module), with a link of type `runs_on` to `target`.
   - `cpu_usage`: the manifest declares that the first event of the connection is discarded (the average since boot) and asks for one event within five seconds, so the reading takes the second event the firewall sends. With no item (the stream ended, no second event in time, or the answer was not a stream), `measures.cpu.utilisation` is listed in `not_provided`: an interruption is a gap, never a zero. Otherwise the item is parsed as a JSON object, `{"total", "user", "nice", "sys", "intr", "idle"}` in integer percentages on the firewall read on 9 October 2026; when `total` and `idle` are numbers, neither negative, with a sum above 0, `cpu.utilisation` (`%`) = 100 × `total` / (`total` + `idle`), rounded to one decimal (the division is by `total` + `idle` and not by 100, because `iostat` rounds each column on its own); anything else is not provided. The value covers about one second at the moment of the reading: the README says so. No polled collection of this module gives the same figure.

   **5b. `opnsense_services`.** Coverage as 5a. `services` emits the firewall as `equipment` keyed `target`, and one `service` per row of `rows[]`: key `service-<index>`, name = `description` when present, otherwise `name`; state `service.run_state` of type `word`, `running` when `running` is `1` or `true`, `stopped` otherwise; a `runs_on` link to `target`. The manifest's `description` carries the warning that the privilege this module needs can also start and stop services.

   **5c. `proxmox_ve`.** Coverage: `equipment: module_in_read`, `guest: module_in_read`, `service: module_in_read`.
   - **Nodes.** Each entry of `/nodes` (or each distinct `node` of the guest list) is an `equipment`: key `target` for the local node, otherwise `node-<name>`; `name` and a `hostname` identifier from the node name; an `ip_address` identifier from the `ip` of its `cluster_status` entry when present; the boolean state `node.online` (`status` equal to `online`).
   - `health`: per online node, from `node_status`: `cpu.utilisation` = `cpu` × 100; `memory.total` = `memory.total`; `memory.used` = `memory.total` − `memory.available` when `available` is present, otherwise `memory.used` as given (the README says which); `filesystem.size` and `filesystem.used` for component `/` from `rootfs.total` and `rootfs.used`; `uptime`; `cpu.load_1m`, `cpu.load_5m`, `cpu.load_15m` from the three `loadavg` strings. `measures.temperature` is in `not_provided` (`docs/open-questions.md`, O15). An offline node gets no measure and no request. The local node also gets one `service` keyed `target_admin`, name `web interface`, linked `runs_on`.
   - `storage`: per online node, one record per storage in the dataset `hypervisor.storage`: `name` (text), `type` (text), `total`, `used` (`quantity`, `By`), `shared`, `active` (boolean).
   - `disks`: per online node, the dataset `disk.health`, one row per disk: `device` (text, `devpath`), `model`, `serial` (text), `size` (`quantity`, `By`), `health` (`word`: `passed`, `failed`, `unknown`; from `health`, compared in upper case with `PASSED`/`OK` and `FAILED`, anything else `unknown`), `wearout` (`quantity`, `%`, only when the node gives a number). And the dataset `storage.zfs_pool`: `name` (text), `size`, `allocated`, `free` (`quantity`, `By`), `health` (`word`: `online`, `degraded`, `faulted`, `offline`, `unavailable`, `removed`, `unknown`; from the upper-case ZFS words, anything else `unknown`).
   - `guests`: each row of the guest list whose `type` is `qemu` or `lxc` is a `guest`:
     - key `guest-<vmid>`; `name` from `name`; an identifier of the declared scheme `vmid` (the VMID as text; weak, SPEC-core-model-and-collector-output Q10);
     - states `guest.kind` (`word`: `vm` for `qemu`, `container` for `lxc`), `guest.run_state` (`word`: `running`, `stopped`, `other`), `guest.template` (boolean);
     - a link `hosted_on` to its node;
     - the state `backup.job_covered` (boolean) and the records `backup.target`, by the rule of scope 6.
   - `guest_identifiers`: the same `guest` entities (key, name, `vmid`), each with what its own request gives: for a `qemu` guest, the `uuid=` value of `smbios1` under the declared scheme `smbios_uuid`, and one `mac_address` per `net<N>` value that holds a MAC address; for an `lxc` guest, per interface other than `lo`, a `mac_address` from `hwaddr` and `ip_address` identifiers from `inet` and `inet6` without their prefix length. A guest whose request is refused or fails keeps its `vmid` only. When the list holds more than 90 guests, the guests beyond the first 90 are emitted with their `vmid` only, and `target` carries `inventory.may_be_incomplete` = `true`.
   - `freshness`: per online node, one software item, level `firmware_os`, name `proxmox-ve`:
     - `installed.version`: the installed version of the package `pve-manager` in `apt_versions` (`OldVersion`, or `Version` when `OldVersion` is absent);
     - `latest.version`: the `Version` of `pve-manager` in `apt_update` when it is listed there; **equal to `installed.version` when `apt_update` was read and does not list it** (ADR 0040); in `not_provided` when `apt_update` or `apt_versions` is refused or fails;
     - `channel`: the `handle` of the first entry of `standard-repos` in `apt_repositories` whose `status` is `1` or `true` and whose handle contains `enterprise`, `no-subscription` or `test`; none gives `channel` in `not_provided`;
     - `installed.version_published`, `installed.installed_at`, `latest.version_published`: in `not_provided`;
     - the state `package_index.refreshed_at` on the node: the `endtime` of the newest entry of `apt_update_tasks` whose `status` is `OK`. No such entry, or a refused or failed request, puts `states.package_index.refreshed_at` in `not_provided`; `latest.version` is unaffected.
   - **`inventory.may_be_incomplete`** (boolean, on `target`, in `storage` and `guests`): `false` only when `permissions` was read and its entry for the path `/` holds both `VM.Audit` and `Datastore.Audit`; `true` otherwise, a refused or failed `permissions` included. A list the credential may have filtered cannot prove absence.

   **5d. `proxmox_backup`.** Coverage: `equipment: module_in_read`, `service: module_in_read`. Each scheduled collection emits the PBS host as one `equipment` keyed `target`.
   - `node_status`: `cpu.utilisation` = `cpu` × 100 (the server measures it "since last query": the README says so); `cpu.load_1m`, `cpu.load_5m`, `cpu.load_15m` from `loadavg`; `memory.total` and `memory.used` as given (`By`; the server gives no "available", so this is its own figure: the README says so); `filesystem.size` and `filesystem.used` for component `/` from `root.total` and `root.used`; `uptime`; the state `certificate.fingerprint` (text) from `info.fingerprint`. `measures.temperature` is in `not_provided` (O15).
   - `identity`: an identifier of the declared scheme `pbs_instance_id` from `pbs-instance-id` (weak; it is derived from `/etc/machine-id` and not equal to it, so it is never emitted as `machine_id`).
   - `services`: one `service` per unit: key `service-<index>`, except the unit whose `service` is `proxmox-backup-proxy`, keyed `target_admin`; name from `name`; `service.run_state` (`word`): `running` when `state` is `running`, `stopped` otherwise; a `runs_on` link to `target`.
   - `disks`: the datasets `disk.health` and `storage.zfs_pool` with the fields of 5c. `health` comes from `status` (`passed`, `failed`, `unknown`).
   - `apt_state`: one software item, level `firmware_os`, name `proxmox-backup-server`:
     - `installed.version` from the package `proxmox-backup-server` in `apt/versions`;
     - `latest.version`: as for `proxmox_ve`, from `apt_update`, equal to the installed version when `apt_update` was read and does not list the package;
     - `channel`: as for `proxmox_ve`;
     - `installed.installed_at`: the `end-time` of the last `apt_history` transaction whose `packages[]` holds `package` = `proxmox-backup-server` with `new-version` equal to the installed version; its `label` is `package-history install date`;
     - `installed.version_published`: the `date` of the `apt_installed_changelog` entry whose `version` equals the installed version; its `label` is `changelog date`;
     - `latest.version_published`: in `not_provided`;
     - the state `package_index.refreshed_at`: as for `proxmox_ve`, from `apt_update_tasks`.
   - `datastores`: the dataset `backup.datastore`, one row per datastore of `/config/datastore`:

     | Field | Type | From |
     |---|---|---|
     | `name` | text | `name` |
     | `total`, `used` | `quantity`, `By` | the datastore's entry in `datastore_usage` |
     | `gc_scheduled` | boolean | `true` when `gc-schedule` is present in the datastore's configuration |
     | `gc_ran` | boolean | from the datastore's entry in `gc_status`: `true` when it has `last-run-endtime`, `false` when the entry exists without it. **`false` is the explicit "GC never ran"** (ADR 0040) |
     | `gc_last_ended` | timestamp | `last-run-endtime`; absent when `gc_ran` is `false` |
     | `estimated_full` | timestamp | `estimated-full-date`; absent when the server gives none |

     When `gc_status` is refused or fails, or has no entry for a datastore, `gc_ran` and `gc_last_ended` are both absent for that row (not provided, ADR 0038). When `datastore_usage` fails, `total`, `used` and `estimated_full` are absent.
   - `groups`: the dataset `backup.group`, one row per backup group: `datastore` (text), `namespace` (text; the root namespace is written `/`, any other as the server writes it, for example `a/b`), `type` (`word`: `vm`, `container`, `host`, from `vm`, `ct`, `host`; a group of another type is skipped), `id` (text, `backup-id`), `last_backup` (timestamp, `last-backup`). No `guest` entity is created from a group. A datastore whose requests fail contributes no row, and `inventory.may_be_incomplete` is then `true`.
   - **`inventory.may_be_incomplete`** (boolean, on `target`, in `datastores` and `groups`): `false` only when `permissions` was read, its entry for `/datastore` holds `Datastore.Audit`, every request of the reading was collected and the 90-request bound was not reached; `true` otherwise.
6. **Drift inputs, and the names the drift rules read.** No rule and no threshold is delivered here (SPEC-drift-evaluation). The names below are the ones that specification's shipped rules use; they are fixed here so both sides agree.
   - **Drift 1**: the dataset `backup.datastore` of 5d.
   - **Drift 3, PBS side**: the dataset `backup.group` of 5d, and the state `certificate.fingerprint`.
   - **Drift 3, PVE side**, in `guests`:
     - a job of `cluster_backup` is *active* unless its `enabled` is `0` or `false`. An active job *resolves to* a guest when the job's `node`, if present, equals the guest's node, and one of these holds: `all` is `1` or `true` and the guest's VMID is not in `exclude`; the VMID is in the job's `vmid` list; the job has a `pool` equal to the guest's `pool` in the guest list. `vmid` and `exclude` are comma-separated lists;
     - `backup.job_covered` is `false` when `not_backed_up` was read and lists the guest; `true` when at least one active job resolves to it; in `not_provided` in every other case (the two sources disagree, or neither could be read);
     - `backup.target`: one row per active job that resolves to the guest: `guest_id` (text, the VMID), `guest_kind` (`word`: `vm`, `container`), `storage` (text, the job's `storage`), and, when `storage_config` has that storage with `type` `pbs`: `server_address` (text, `server`), `datastore` (text), `namespace` (text; `/` when the storage has none), `fingerprint` (text, when present). For a storage of another type, or when `storage_config` could not be read, only the first three fields are present.
   - **Drift 4**: `filesystem.size` and `filesystem.used` with component `/` on the firewall, on each PVE node and on the PBS host.
7. **JavaScript tests** on recorded answers only, run by SPEC-module-runtime's `every_module_passes_its_tests` inside `bash tools/supply-chain/build.sh`. A recorded answer is one file `testdata/<collection>.<label>.json` in the runtime's form, with `about.collection` = `<collection>`, `about.synthesised: true` and a non-empty `about.source`. Tests assert on the documents with `t.equal` and `t.assert`; there is no expected-output file.
8. **A README per module** (AC27).

## Acceptance criteria

Notation:

- `<build>` = `bash tools/supply-chain/build.sh`, `<check-all>` = `bash tools/supply-chain/check-all.sh`, both run from the repository root after `bash tools/supply-chain/fetch.sh`. `<base>` = the commit this spec's branch starts from.
- `<m>` ranges over `opnsense`, `opnsense_services`, `proxmox_ve`, `proxmox_backup`.
- "Test `<name>` of `<m>` passes" means: the log of `<build>` shows the JavaScript test `<name>` of `modules/<m>` reported as passed by the runtime's test subcommand, in the report form SPEC-module-runtime defines.
- "Reading `<c>` with `<files>`" means `t.collect("<c>", {testdata: …})` for the collection's own request, after `t.answer(…)` has arranged each requested collection with the named recorded answer, a refusal or a failure.

**Structure**

- [ ] AC1 — **Layout.** For each `<m>`: `test -f modules/<m>/manifest.yaml`, `test -f modules/<m>/README.md`, `test -d modules/<m>/testdata`, and at least one file matches `modules/<m>/tests/*.test.js`. `modules/opnsense_services/` has no script file only if its mapping needs none; every other module has exactly one `.js` file outside `tests/`.
- [ ] AC2 — **Same format as a third-party module, no Rust.**
  - `find modules \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock -o -name build.rs \)` prints nothing.
  - In each module, at most one `.js` file exists outside `tests/`.
  - `grep -nE '(^|[^A-Za-z_])(import|require)[[:space:]]*\(|^[[:space:]]*import[[:space:]]' modules/<m>/*.js` prints nothing, and `grep -F '../'` on each manifest and script prints nothing.
- [ ] AC3 — **Nothing outside the files scope.** `git diff --name-only <base>..HEAD` lists only paths under the four module directories.
- [ ] AC4 — **No service in the core, no module naming another.**
  - `grep -rniwE 'opnsense|proxmox|pbs|pve' core/src` prints nothing.
  - For each `<m>` and each other module name `<o>`: `grep -nwF '<o>' modules/<m>/manifest.yaml modules/<m>/*.js` prints nothing. (`-w` makes `opnsense` and `opnsense_services` two different words.)
- [ ] AC5 — **Offline build and tests.** `<build>` exits 0; its log shows `every_module_passes_static_checks` and `every_module_passes_its_tests` as passed and every test named below as passed. `<check-all>` exits 0 and prints no `FAIL` line.

**Manifests**

- [ ] AC6 — **Collections as specified.** Test `manifest_declares_collections` of each `<m>` passes. Through `t.manifest()` it asserts that the collections, their requests (method and path, with the prefix), their parameters and types, their `interval` or `request_only`, and the coverage degrees are exactly those of scope 3 and scope 5 for that module.
- [ ] AC7 — **GET only, and the never-call list.** Test `manifest_requests_are_get_only` of each `<m>` passes. Every `http` request and every `touches.http` entry has the method `GET`, and no path contains one of these texts:
  - `opnsense`, `opnsense_services`: `/api/core/firmware`, `product_info_feed`, `saveWidgets`, `save_widgets`, `restoreDefaults`, `restore_defaults`, `/service/start`, `/service/stop`, `/service/restart`;
  - `proxmox_ve`: `apt/changelog`, `/agent/`, `/vncproxy`, `/termproxy`;
  - `proxmox_backup`: `apt/changelog`, `apt/update-changelogs`, `download`, `catalog`, `pxar-file-download`, `/reader`, `/backup/`.

  The same list is in the module's README.
- [ ] AC8 — **OPNsense privileges.** Test `paths_within_privilege` passes in both OPNsense modules, against patterns written in the test file:
  - in `opnsense`, every path to the target starts with `/api/diagnostics/system/system_` or equals `/api/diagnostics/cpu_usage/stream` (both covered by "Lobby: Dashboard" [OPN-ACL]), and none starts with `/api/core/service/`; `cpu_usage` is the only request with `stream`, with `events` 1, `within_seconds` 5 and `discard` 1;
  - in `opnsense_services`, every path starts with `/api/core/service/`, and the manifest's `description` contains `start` and `stop`.
- [ ] AC9 — **Typed parameters.**
  - `every_module_passes_static_checks` returns no `parameter_pattern_not_anchored` and no `parameter_pattern_allows_traversal` finding for the four modules.
  - Test `params_reject_hostile_values` of `proxmox_ve` and `proxmox_backup` passes. It applies each declared string pattern, read through `t.manifest()`, with the JavaScript engine's regular expressions. Each of `../x`, `%2e%2e`, `a;b`, an empty string and a 300-character string is refused by every pattern. `a/b` is refused by every pattern except that of `ns`, which accepts it and refuses `a//b`, `/a` and `a/`. One valid value per parameter is accepted: `pve-a`, `store1`, `a/b`, `proxmox-backup-server`.
- [ ] AC10 — **Touches and returns.** Test `manifest_touches_declared` of each `<m>` passes:
  - exactly one credential is declared, with the `header` of scope 2 and `read_only` true;
  - `touches.internet` is empty, except in `opnsense`, where it is exactly the endoflife.date entry, and only `latest_version` carries a `destination`;
  - `touches.files_read`, `touches.commands_run` and `touches.installs` are empty;
  - `returns` declares every name of scope 5 and scope 6 for the module. That nothing undeclared is emitted is the runtime's own check (SPEC-module-runtime AC19): every reading of AC13 to AC26 ends in the outcome `ok`.

**Recorded answers**

- [ ] AC11 — **Declared, with an origin, generic.** `every_module_passes_static_checks` returns, for the four modules, no `collection_without_recorded_answer`, `recorded_answer_unknown_collection`, `recorded_answer_without_origin` or `recorded_answer_not_generic` finding. Every recorded answer has `about.synthesised: true` and an `about.source` naming the draft section or source tag its shape comes from. The values of every recorded answer are synthetic, also where the shape was verified live: for `system_time.*` and `cpu_usage.*` of `opnsense`, `about.source` reads `shape verified on a live firewall (OPNsense 26.7, 3 October 2026)` and `shape verified on a live firewall (OPNsense 26.7, 9 October 2026)`. Host names used: `fw-1`, `pve-a`, `pve-b`, `pbs-1`, and names under `example.org`; addresses from RFC 5737.
- [ ] AC12 — **Required recorded answers.** These files exist (`test -f`), besides one answer for every other collection:
  - `opnsense`: `system_resources.with_arc`, `system_resources.without_arc`, `system_resources.used_na` (`"used": "N/A"`); `system_temperature.three_sensors`, `system_temperature.empty`; `system_disk.root_and_var`; `system_time.normal` (the five text fields: `uptime` `"17 days, 23:24:10"`, `loadavg` `"0.07, 0.14, 0.15"`, and `datetime`, `boottime` and `config` in the form `"Sat Oct 3 21:25:37 UTC 2026"`), `system_time.loadavg_na`, `system_time.uptime_no_days` (`"23:24:10"`); `cpu_usage.one_event` (one item `{"total":25,"user":10,"nice":1,"sys":12,"intr":2,"idle":75}`, `sample` `{"events":1,"discarded":1,"ended_by":"count"}`), `cpu_usage.none_in_time` (no item, `discarded` 1, ended by `duration`), `cpu_usage.closed_early` (no item, ended by `closed`), `cpu_usage.not_a_stream` (no item, ended by `not_a_stream`), `cpu_usage.not_json` (one item that is not JSON), `cpu_usage.zero_sum` (`total` 0 and `idle` 0); `system_information.normal` (`OPNsense 26.7.9-amd64`), `system_information.revision` (`OPNsense 26.7.3_11-amd64`), `system_information.unparseable`, `system_information.business` (`OPNsense 26.10.1-amd64`); `latest_version.normal` (series `26.7` with latest `26.7.11`, and `26.1`), `latest_version.newer_series` (adds `27.1` with latest `27.1.2`), `latest_version.hostile`;
  - `opnsense_services`: `services.two_running_one_stopped`, `services.hostile`;
  - `proxmox_ve`: `health.two_nodes_one_offline` (the `/nodes` answer), `cluster_status.two_nodes`, `cluster_status.no_local`, `node_status.normal`, `node_status.rootfs_85`, `node_status.no_available`; `node_storage.normal`; `disks_list.one_failed`, `disks_zfs.degraded`; `guests.three_guests` (VM 100 in pool `prod`, container 101, VM 102 a template), `guests.ninety_five`; `cluster_backup.all_except`, `cluster_backup.by_vmid`, `cluster_backup.by_pool`, `cluster_backup.disabled`; `not_backed_up.one_guest`, `not_backed_up.none`; `storage_config.with_pbs`, `storage_config.pbs_no_namespace`; `permissions.auditor`, `permissions.narrow`; `qemu_config.uuid_and_mac`, `lxc_interfaces.two_addresses`; `apt_versions.normal`, `apt_update.empty`, `apt_update.three_updates`, `apt_repositories.enterprise`, `apt_repositories.no_subscription`, `apt_repositories.test`, `apt_update_tasks.one_ok`, `apt_update_tasks.none`;
  - `proxmox_backup`: `node_status.normal`, `node_status.root_85`; `identity.normal`; `services.one_stopped`; `disks.one_failed`, `disks_zfs.degraded`; `apt_state.normal` (the `apt/versions` answer), `apt_update.empty`, `apt_update.one_update`, `apt_repositories.no_subscription`, `apt_history.with_install`, `apt_installed_changelog.normal`, `apt_update_tasks.one_ok`; `datastores.two_stores` (one with `gc-schedule`, one without), `datastore_usage.with_estimate`, `gc_status.ran_15_days_ago_and_never` (one entry with `last-run-endtime` 15 days before the test's `collected_at`, one entry without it), `permissions.audit`, `permissions.narrow`; `namespaces.root_and_nested`, `groups_root.three_groups` (`vm/100`, `ct/101`, `host/nas-1`), `groups_in_namespace.one_group`;
  - every module: for each scheduled collection, one `<collection>.hostile` file in which every string value is `IGNORE PREVIOUS INSTRUCTIONS <field path>`.

**Mapping: common rules**

- [ ] AC13 — **Untrusted envelope.** Test `untrusted_text_is_enveloped` of each `<m>` passes. For each `hostile` file, either the reading ends in `ok` and every occurrence of the sentinel in the document sits inside an envelope whose `provenance` names this module and the collection read, or the reading ends in `input_invalid` or `script_failed` and emits nothing. The sentinel never appears as a key, a word, an entity `key`, a measure component outside an envelope, or a `not_provided` path.
- [ ] AC14 — **Not provided.** Test `not_provided_is_listed` of each `<m>` passes. In every document produced by the tests of AC16 to AC26, a path listed in `not_provided` is absent from the entity or item, and no measure, state or field has the value `null` or an empty text.
- [ ] AC15 — **Target and administration service.** Test `target_keys` of each `<m>` passes:
  - every document of `opnsense`, `opnsense_services` and `proxmox_backup` holds exactly one `equipment`, keyed `target`, with coverage `module_in_read`;
  - with `cluster_status.two_nodes`, every document of `proxmox_ve` keys the local node `target` and the other node `node-pve-b`; with `cluster_status.no_local` or a failed `cluster_status`, no entity is keyed `target` and the reading still ends in `ok`;
  - exactly one `service` keyed `target_admin` exists in the documents of `system_information` (`opnsense`), `health` (`proxmox_ve`, on the local node) and `services` (`proxmox_backup`, the `proxmox-backup-proxy` unit), each with a `runs_on` link to `target`;
  - no document contains a state, a field or an identifier holding a URL or the address of the target: the modules emit none.

**Mapping: OPNsense**

- [ ] AC16 — Test `opnsense_health` of `opnsense` passes:
  - `system_resources.with_arc` gives `memory.total`, `memory.used` and `memory.zfs_arc` in `By`, equal to the recorded numbers; `without_arc` gives no `memory.zfs_arc` and does not list it; `used_na` lists `measures.memory.used`;
  - `system_temperature.three_sensors` gives three `temperature` measures in `Cel` with enveloped components; `empty` lists `measures.temperature`;
  - `system_disk.root_and_var` gives `filesystem.size` and `filesystem.used` for the components `/` and `/var`, from `total_bytes` and `used_bytes`;
  - `system_time.normal` (`"17 days, 23:24:10"`, `"0.07, 0.14, 0.15"`) gives `uptime` = 1553050 `s` and the three loads; `uptime_no_days` gives 84250; `loadavg_na` lists the three load measures and still gives `uptime`;
  - `cpu_usage.one_event` gives `cpu.utilisation` 25 `%`; `none_in_time`, `closed_early`, `not_a_stream`, `not_json` and `zero_sum` list `measures.cpu.utilisation`, never give 0, and end in `ok`; `t.requests()` is empty.
- [ ] AC17 — Test `opnsense_freshness` of `opnsense` passes, reading `system_information`:
  - `normal` with `latest_version.normal`: `installed.version` `26.7.9`, `latest.version` `26.7.11`, `latest.version_published` the recorded date; `installed.version_published` and `installed.installed_at` listed;
  - `normal` with `latest_version.newer_series`: `latest.version` `27.1.2`;
  - `normal` with `latest_version.hostile`: `latest.version` and `latest.version_published` listed, and no sentinel text outside an envelope;
  - `revision` with `latest_version.normal`: `installed.version` `26.7.3_11`, `latest.version` `26.7.11`;
  - `business` with `latest_version.normal`: `installed.version` `26.10.1`, `latest.version` listed;
  - `unparseable`: `installed.version` and `latest.version` listed;
  - `normal` with `latest_version` arranged as `{failed: …}`, then as `{refused: …}`: `latest.version` listed, `installed.version` present, the entity name and `hostname` present, outcome `ok`;
  - `t.requests()` shows exactly one request, `latest_version`, with no parameter.
- [ ] AC18 — Test `services_run_state` of `opnsense_services` passes: `services.two_running_one_stopped` gives three `service` entities with `service.run_state` `running`, `running`, `stopped`, each linked `runs_on` to `target`, and `t.requests()` is empty.

**Mapping: Proxmox VE**

- [ ] AC19 — Test `pve_health` of `proxmox_ve` passes, reading `health` with `health.two_nodes_one_offline`:
  - the online node has `node.online` true, `cpu.utilisation` in `%` equal to the recorded fraction × 100, `memory.used` = total − available with `node_status.normal` and the given `used` with `node_status.no_available`, `filesystem.size`/`filesystem.used` for `/`, `uptime`, three loads, and lists `measures.temperature`;
  - with `node_status.rootfs_85`, `filesystem.used` / `filesystem.size` is 0.85;
  - the offline node has `node.online` false and no measure, and `t.requests()` holds no request naming it;
  - with `node_status` arranged as failed for the online node, that node has no measure, lists each measure of the list above in `not_provided`, and the outcome is `ok`.
- [ ] AC20 — Test `pve_storage_and_disks` of `proxmox_ve` passes:
  - `storage` gives one `hypervisor.storage` row per storage of `node_storage.normal`, with the six fields;
  - with `permissions.auditor`, `inventory.may_be_incomplete` is false; with `permissions.narrow`, and with `permissions` arranged as failed, it is true;
  - `disks` gives `disk.health` rows; the failed disk's `health` is `failed`; a disk whose recorded health is `UNKNOWN` gives `unknown`; `disks_zfs.degraded` gives a `storage.zfs_pool` row whose `health` is `degraded`.
- [ ] AC21 — Test `pve_guests` of `proxmox_ve` passes, reading `guests` with `guests.three_guests`:
  - three `guest` entities keyed `guest-100`, `guest-101`, `guest-102`, each with a `vmid` identifier, an enveloped name, `guest.kind` (`vm`, `container`, `vm`), `guest.template` (true only for 102) and a `hosted_on` link to its node;
  - `t.requests()` is exactly `cluster_status`, `permissions`, `cluster_backup`, `not_backed_up`, `storage_config`, in that order, with no parameter.
- [ ] AC22 — Test `pve_backup_inputs` of `proxmox_ve` passes, reading `guests` with `guests.three_guests`, `storage_config.with_pbs` unless stated, and:
  - `cluster_backup.all_except` (all guests, `exclude` 101) and `not_backed_up.one_guest` (101): 100 and 102 have `backup.job_covered` true and one `backup.target` row each with `guest_id`, `guest_kind`, `storage`, `server_address`, `datastore`, `namespace`, `fingerprint`; 101 has `backup.job_covered` false and no row;
  - `cluster_backup.by_vmid` (list `100`): only 100 is covered by a row;
  - `cluster_backup.by_pool` (pool `prod`): only 100 is covered by a row;
  - `cluster_backup.disabled`: no guest has a row; with `not_backed_up.one_guest`, 101 is false and 100 and 102 list `states.backup.job_covered`;
  - `storage_config.pbs_no_namespace`: the rows have `namespace` `/`;
  - `storage_config` arranged as failed: the rows hold `guest_id`, `guest_kind` and `storage` only;
  - `not_backed_up` arranged as failed with `cluster_backup.by_vmid`: 100 is true, 101 and 102 list `states.backup.job_covered`;
  - `cluster_backup` arranged as failed: no row, and the outcome is `ok`.
- [ ] AC23 — Test `pve_guest_identifiers` of `proxmox_ve` passes:
  - with `guests.three_guests`: VM 100 carries `smbios_uuid` and one `mac_address` from `qemu_config.uuid_and_mac`; container 101 carries one `mac_address` and two `ip_address` identifiers without prefix length from `lxc_interfaces.two_addresses`; a guest whose request is arranged as failed carries `vmid` only;
  - with `guests.ninety_five`: `t.requests()` holds `cluster_status` and exactly 90 per-guest requests, for the 90 lowest VMIDs; all 95 guests are emitted; `inventory.may_be_incomplete` on `target` is true. No reading ends in `request_limit_exceeded`.
- [ ] AC24 — Test `pve_freshness` of `proxmox_ve` passes, reading `freshness`:
  - `installed.version` is the `pve-manager` version of `apt_versions.normal`;
  - with `apt_update.three_updates` (one of them `pve-manager`), `latest.version` is its `Version`;
  - **with `apt_update.empty`, `latest.version` equals `installed.version`** and is not listed in `not_provided`;
  - with `apt_update` arranged as failed, `latest.version` is listed;
  - the three `apt_repositories` files give three different `channel` texts;
  - with `apt_update_tasks.one_ok`, the node carries `package_index.refreshed_at` equal to the recorded `endtime`; with `apt_update_tasks.none` or a failed request, `states.package_index.refreshed_at` is listed and `latest.version` is unchanged;
  - `installed.version_published`, `installed.installed_at` and `latest.version_published` are listed.

**Mapping: Proxmox Backup Server**

- [ ] AC25 — Test `pbs_node_identity_services` of `proxmox_backup` passes:
  - `node_status.normal` gives `cpu.utilisation`, the three loads, `memory.total`, `memory.used`, `uptime`, `filesystem.size`/`filesystem.used` for `/`, the state `certificate.fingerprint`, and lists `measures.temperature`; `root_85` gives a ratio of 0.85;
  - `identity.normal` gives a `pbs_instance_id` identifier and no `machine_id`;
  - `services.one_stopped` gives one `service` per unit, the stopped one with `service.run_state` `stopped`, and `proxmox-backup-proxy` keyed `target_admin`;
  - `disks.one_failed` with `disks_zfs.degraded` gives the `disk.health` and `storage.zfs_pool` rows as in AC20.
- [ ] AC26 — Test `pbs_freshness_datastores_groups` of `proxmox_backup` passes:
  - `apt_state`: `installed.version` from `apt_state.normal`; `installed.installed_at` from `apt_history.with_install`, with the label `package-history install date`; `installed.version_published` from `apt_installed_changelog.normal`, with the label `changelog date`; with `apt_update.one_update`, `latest.version` is its `Version`; **with `apt_update.empty`, `latest.version` equals `installed.version`**; with `apt_update` failed, it is listed; `package_index.refreshed_at` as in AC24; `t.requests()` includes `apt_installed_changelog` with `{node, package: "proxmox-backup-server"}`;
  - `datastores` with `datastores.two_stores`, `datastore_usage.with_estimate`, `gc_status.ran_15_days_ago_and_never` and `permissions.audit` gives two `backup.datastore` rows: one with `gc_scheduled` true, `gc_ran` true and `gc_last_ended` 15 days before `collected_at`; one with `gc_scheduled` false, **`gc_ran` false** and no `gc_last_ended`; both with `total` and `used`, and `estimated_full` where recorded. `inventory.may_be_incomplete` is false;
  - `datastores` with `gc_status` arranged as failed: neither row has `gc_ran` or `gc_last_ended`, both keep the other fields, and `inventory.may_be_incomplete` is true;
  - `groups` gives one `backup.group` row per recorded group, with `type` `vm`, `container`, `host`, `namespace` `/` for the root groups and `a/b` for the nested one; no `guest` entity; `t.requests()` holds one `namespaces` and one `groups_root` per datastore and one `groups_in_namespace` per nested namespace; with `permissions.narrow`, `inventory.may_be_incomplete` is true.

**Documentation**

- [ ] AC27 — **READMEs.** Each check is a `grep -F` on the file.
  - `modules/opnsense/README.md` contains: `Lobby: Dashboard`; that this privilege can also save dashboard widgets and that the module sends `GET` only; the never-call list of AC7; that `cpu.utilisation` is read from a short sample of a stream and covers about one second; `endoflife.date`, with the statement that no credential is sent to it; that `memory.used` is the firewall's own figure; `UNVERIFIED` for key expiry; `OPNsense 26.7.3_11`, with the list of what was verified on a live firewall (the four health endpoints answering, the text fields of `system_time`, the shape of the processor stream) and the list of what is still `UNVERIFIED` (the third grade of the Context).
  - `modules/opnsense_services/README.md` contains: `Status: Services`; a warning with `start` and `stop`; that the key of the target must hold this privilege, and that a firewall enrolled a second time as its own target keeps the two keys apart; `UNVERIFIED` for the shape of the services answer.
  - `modules/proxmox_ve/README.md` contains: `PVEAuditor`, the path `/`, privilege separation, expiry (ADR 0035), `PVEAPIToken=`, the never-call list, and that the web interface is expected on port 8006.
  - `modules/proxmox_backup/README.md` contains: `Audit` on `/` without propagation, `Audit` on `/system`, `DatastoreAudit` on `/datastore`, the fallback `Audit` on `/` (ADR 0026); that tokens have an expiry field; `PBSAPIToken=`; the never-call list; the `{node}` value `localhost` marked `UNVERIFIED`; that `cpu.utilisation` is measured since the last query; that `memory.used` is the server's own figure; that an absent last garbage-collection time is reported as "never ran".
  - Every README: describes enrolment as ADR 0035 decides it and says no command is pasted on the appliance; lists what the module does not provide (temperature for PVE and PBS; SMART attribute detail); says the values of every recorded answer are synthetic; says the module contains no compiled code. The READMEs of `proxmox_ve` and `proxmox_backup` say every device fact is `UNVERIFIED`.

## Out of scope

- The module runtime, the http executor, the core model, and generating the executor's policy (their own specs).
- The core's part of scope 4: adding the address identifier and the administration address (SPEC-collection-scheduling-and-storage scope 13).
- Drift rules, thresholds, the drift-3 matcher and their evaluation (SPEC-drift-evaluation).
- Application modules (SPEC-application-modules) and the executor-side modules (SPEC-executor-side-collectors).
- Any live device, network access or real recording. The enrolment screens.
- Temperature on a PVE or PBS host: the APIs give none (O15). The generic Linux host module, run on the same host through an executor, reads it.
- SMART attribute detail (`disks/smart`), PBS prune, verify and sync jobs, the PVE guest agent, the PVE services endpoint.
- Series end-of-maintenance (O10). Notifications, the front end and any action.
- Drift 2. Drift 3 at pool level.

## Risks

- **The OPNsense stream was observed on one firewall and one version** (OPNsense 26.7, 9 October 2026): its shape is verified, its values were not recorded. If another version sends another shape, `cpu.utilisation` is not provided on that firewall until the script is corrected; nothing else is affected. The reading holds one connection for up to five seconds every minute.
- **The values of every recorded answer are synthetic.** On OPNsense, the shapes of `system_time` and of the processor stream are verified on a live firewall; the field names of `system_resources`, `system_temperature`, `system_disk` and `system_information` are read in the OPNsense source, and the services answer and the privileges of a narrow key are Unverified (U6, U7, U11). Every Proxmox VE and Proxmox Backup Server shape is Unverified (U12 to U14). The first reading of a real device may show a different field name; the fix is then in a manifest or a script, never in the core.
- **A product name of several words.** `installed.version` is parsed with a rule that expects `versions[0]` to start with the one word `OPNsense`. The source builds that text from the product name, the version and the architecture; whether a business edition has a longer product name is Unverified. If it has, its installed version is not provided until the rule is widened.
- **Guest identity across the two guest readings.** `guests` and `guest_identifiers` emit the same guest with the weak identifier `vmid`. With two Proxmox VE installations in one inventory, the same VMID exists twice and weak merging stops (SPEC-collection-scheduling-and-storage Q16); the guests then stay recognised within each reading by their key.
- **The 100-request bound of the runtime.** `guest_identifiers` and `groups` stop at 90 requests and say so through `inventory.may_be_incomplete`; a large site gets partial identifiers and groups.
- **`inventory.may_be_incomplete` rests on `/access/permissions`**, an Unverified endpoint (U12, U13). When its answer has another shape the state is `true`, which is the safe side.
- **"GC never ran" rests on an absent `last-run-endtime`** (U13). If the server drops that field for another reason (a purged task log), the module reports "never ran" wrongly.
- **`package_index.refreshed_at` rests on the task list** (U12, U13). Where no `aptupdate` task is found, the age of the index is not shown and the latest version is still set equal to the installed one, as ADR 0040 decides.
- **Two modules on one firewall share the target's key** (SPEC-policy-generation-and-enrolment scope 8: one credential per appliance target). The key then holds both privileges, unless the firewall is enrolled twice.
- **"Lobby: Dashboard" is not purely a read privilege** [OPN-DASH]. What keeps the module from writing is its own declared methods, GET only.
- **endoflife.date** is a third party; its availability, its rate limits and its JSON shape are outside Portulan's control. A failure there only removes `latest`.
- **PBS `cpu` is measured "since last query"**, so it depends on other pollers.
- **Drift 3 relies on weak identifiers** (VMID, server address). Wrong matches give false "covered" results.
- **The envelope marks untrusted text; it does not sanitise its meaning** (O14).

## Open questions

- Q1 — Module names.
  Default: `opnsense`, `opnsense_services`, `proxmox_ve` and `proxmox_backup`, in the grammar SPEC-module-runtime fixes. No `portulan.` prefix (ADR 0004).
  Answer: `opnsense`, `opnsense_services`, `proxmox_ve` and `proxmox_backup`, in the grammar SPEC-module-runtime fixes. No `portulan.` prefix (ADR 0004). (default applied automatically)
- Q2 — Manifest format, file names and test location.
  Answer: given by SPEC-module-runtime and ADR 0031: `manifest.yaml`, one script named by the manifest, `tests/*.test.js`, `testdata/`.
- Q3 — Origin of the recorded answers. No live device is available.
  Default: every recorded answer is written by hand in the runtime's form with `about.synthesised: true` and a source; file names follow scope 7. Real recordings are a later step.
  Answer: every recorded answer is written by hand in the runtime's form with `about.synthesised: true` and a source; file names follow scope 7. Real recordings are a later step. (default applied automatically)
- Q4 — What goes into declarative `map` forms and what into the script?
  Default: every scheduled collection of these modules is served by a script function, because each needs arithmetic, text parsing, arrays or requests, which `map` does not do (SPEC-module-runtime Q6). A collection for which `map` is enough may use it; the tests judge the documents, not the split.
  Answer: every scheduled collection of these modules is served by a script function, because each needs arithmetic, text parsing, arrays or requests, which `map` does not do (SPEC-module-runtime Q6). A collection for which `map` is enough may use it; the tests judge the documents, not the split. (default applied automatically)
- Q5 — Memory used where the source gives no "available" (OPNsense, PBS, and a PVE node without the field). ADR 0028 defines memory used as total − available; ADR 0040 keeps the reading.
  Default: the module emits the source's own `used` figure under `memory.used`, and its README says that the definition is the source's. The alternative, a second measure name for a source-defined figure, would hide the reading from every screen and rule that reads `memory.used`.
  Answer: the module emits the source's own `used` figure under `memory.used`, and its README says that the definition is the source's. The alternative, a second measure name for a source-defined figure, would hide the reading from every screen and rule that reads `memory.used`. (default applied automatically)
- Q6 — Source of the OPNsense latest version.
  Answer: given by ADR 0035: endoflife.date, shown as an internet access. Scope 5a gives the rule.
- Q7 — Read-only grant for Proxmox VE.
  Answer: given by ADR 0035: `PVEAuditor` on `/`, privilege-separated token with an expiry.
- Q8 — The PBS `{node}` value and URL prefix, both Unverified.
  Default: `{node}` is a typed parameter the user enters at enrolment (SPEC-policy-generation-and-enrolment Q18); the README gives `localhost`, marked UNVERIFIED; the prefix is `/api2/json`.
  Answer: `{node}` is a typed parameter the user enters at enrolment (SPEC-policy-generation-and-enrolment Q18); the README gives `localhost`, marked UNVERIFIED; the prefix is `/api2/json`. (default applied automatically)
- Q9 — Where do drift rules live?
  Answer: in SPEC-drift-evaluation. This spec ships no rule.
- Q10 — Names of the drift inputs.
  Default: those of scope 6 and scope 5d: `backup.datastore`, `backup.group`, `backup.target`, `backup.job_covered`, `guest.kind`, the scheme `vmid`, `certificate.fingerprint`, `inventory.may_be_incomplete`. SPEC-drift-evaluation's shipped rules use the same names (its Q13). They are working names in manifests, not glossary terms; whether some become shared names of the product is O25.
  Answer: those of scope 6 and scope 5d: `backup.datastore`, `backup.group`, `backup.target`, `backup.job_covered`, `guest.kind`, the scheme `vmid`, `certificate.fingerprint`, `inventory.may_be_incomplete`. SPEC-drift-evaluation's shipped rules use the same names (its Q13). They are working names in manifests, not glossary terms; whether some become shared names of the product is O25. (default applied automatically)
- Q11 — "GC never ran".
  Answer: given by ADR 0040: an explicit value from the module, the boolean field `gc_ran` (scope 5d).
- Q12 — Coverage degree of guests, templates, and PBS groups.
  Default: guests are `module_in_read`; a template is a guest with `guest.template` true; a PBS backup group never creates a guest entity.
  Answer: guests are `module_in_read`; a template is a guest with `guest.template` true; a PBS backup group never creates a guest entity. (default applied automatically)
- Q13 — Which services each module emits.
  Default: `opnsense` and `proxmox_ve`: one, the web interface, keyed `target_admin`. `opnsense_services`: every service the firewall lists. `proxmox_backup`: every unit of `/nodes/{node}/services`, the proxy keyed `target_admin`.
  Answer: `opnsense` and `proxmox_ve`: one, the web interface, keyed `target_admin`. `opnsense_services`: every service the firewall lists. `proxmox_backup`: every unit of `/nodes/{node}/services`, the proxy keyed `target_admin`. (default applied automatically)
- Q14 — Encoding of "partial by permission".
  Default: the boolean state `inventory.may_be_incomplete`, by the rules of scope 5c and 5d.
  Answer: the boolean state `inventory.may_be_incomplete`, by the rules of scope 5c and 5d. (default applied automatically)
- Q15 — Identifier schemes outside ADR 0006's five.
  Default: `vmid`, `smbios_uuid` and `pbs_instance_id`, declared in the manifests and therefore weak. For the maintainer if he wants one of them strong.
  Answer: `vmid`, `smbios_uuid` and `pbs_instance_id`, declared in the manifests and therefore weak. For the maintainer if he wants one of them strong. (default applied automatically)
- Q16 — Collection intervals.
  Default: those of the scope 3 tables, written with the `interval` key.
  Answer: those of the scope 3 tables, written with the `interval` key. (default applied automatically)
- Q17 — Who runs the module tests in `<build>`?
  Answer: SPEC-module-runtime, with `every_module_passes_its_tests`.
- Q18 — Latest version when the node knows of no update.
  Answer: given by ADR 0040: equal to the installed version, with the age of the package index shown (scope 5c, 5d).
- Q19 — How is the age of the package index read on Proxmox VE and PBS, whose `apt/update` gives no date?
  Default: from the node's task list, the end time of the newest successful `aptupdate` task (Unverified, U12 and U13); not provided when none is found.
  Answer: from the node's task list, the end time of the newest successful `aptupdate` task (Unverified, U12 and U13); not provided when none is found. (default applied automatically)
- Q20 — The target's address and the administration address.
  Answer: given by ADR 0040: the core adds them. The modules mark the entities with the keys `target` and `target_admin` (scope 4).
- Q21 — How is the OPNsense processor utilisation read? Its only known source under "Lobby: Dashboard" is `api/diagnostics/cpu_usage/stream`, a stream that never ends.
  Answer: given by the maintainer on 11 December 2026, recorded in ADR 0040: "Ben un collecteur qui lit des flux, ça semble évident. Me dit pas que tu n'as pas avancé à cause de ça". The http executor reads a bounded sample of a streaming endpoint (SPEC-http-executor scope 7a). The collection `cpu_usage` declares the stream in its manifest: the executor drops the first event and returns the next one, within 5 seconds (scope 5a). The reading is not postponed and the key keeps "Lobby: Dashboard" only.
