# SPEC — First executor-side collector modules (generic Linux host, NFS server, OpenMediaVault with SnapRAID, OpenWrt) run by the shell executor
Status: DELIVERED
Blocking questions: none
Files scope: modules/linux_host/**, modules/nfs_server/**, modules/openmediavault/**, modules/openwrt/**, tools/supply-chain/modules/**
Depends on: SPEC-module-runtime, SPEC-shell-executor
Priority: 7

## Context

- **ADR 0040 (Accepted, 10 December 2026), the answers this rewrite applies.**
  - "Hand-written policy fragments in modules are dropped; the policy generated from the manifest is what gets tested." This spec ships no policy file. SPEC-policy-generation-and-enrolment generates the policy from each manifest and runs it through the shell executor (its AC4).
  - "Latest version when the package manager knows of no update: the latest version equals the installed version, and the age of the package index is shown."
  - "Address of the target: the core adds it to what a module reports."
  - "Nothing is dropped from the collectors." Asked whether he accepted "no CPU utilisation and no SMART on the generic host, dpkg only, opkg only on OpenWrt", the maintainer answered "non j'abandonne rien". So the generic host reads CPU utilisation and SMART, package managers other than dpkg are read, and OpenWrt is read with apk as well as opkg.
- **Other Accepted ADRs this spec must not contradict.**
  - ADR 0002: the core knows no service. "A source that cannot be reached is never confused with 'nothing to report'". Drift 2 is a network file share still open to a machine that no longer needs it; drift 4 is the root filesystem of a remote server filling up.
  - ADR 0003: "not provided" is a normal state.
  - ADR 0004: shipped and third-party modules have the same format; "No module ever names another module"; the manifest declares everything the module touches; shipped modules get no privilege that third-party modules lack.
  - ADR 0006 and ADR 0019: identifiers, and a coverage degree on every entity.
  - ADR 0008: the executor runs under a dedicated unprivileged account, and each privilege is an explicit grant. The default posture is observation only.
  - ADR 0011 and ADR 0017: the base level runs a command, reads a file and extracts a field; the core sends only a collection name and typed parameters.
  - ADR 0018: the first version reads "OpenMediaVault, including SnapRAID".
  - ADR 0022 and ADR 0025: the manifest declares the named collections and what each returns; what reaches a target is JSON; the executor has four extractors.
  - ADR 0026: OpenMediaVault is read "by an executor on the NAS over SSH, under an unprivileged account … sudo is limited to exact commands (`smartctl`, `snapraid`)"; a generic Linux host module covers "CPU, memory, disks, temperature and package versions"; "SnapRAID is not backup": it is shown as "parity only".
  - ADR 0027: root reads go through sudo rules limited to exact commands; "NFSv4 clients are not read"; "A SnapRAID older than version 14 reports its status as 'unknown'".
  - ADR 0028: the untrusted-text envelope with `provenance`; dotted measure names and the closed UCUM list; "Memory used = total − available"; "Sensor channels reported in millivolts are 'not provided'"; each module declares its coverage degree; "same channel" is the repository the package comes from.
  - ADR 0029: on OpenWrt, "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router."
  - ADR 0030, ADR 0031, ADR 0032: a module is a manifest plus at most one JavaScript script, with JavaScript tests; a script may request the collections its own manifest declares through `host.collect`.
  - ADR 0036: a result carries `exit_code`, `truncated`, `timed_out`. "A cut or timed-out result is always marked; it is never presented as complete."
  - ADR 0038: "the collector reads what the target's package manager already knows. It does not refresh the package indexes." A declared field absent from a record row means not provided.
- **What the specs built before this one give** (SPEC-module-runtime, SPEC-shell-executor, SPEC-core-model-and-collector-output):
  - the manifest may be `manifest.yaml` or `manifest.json`; one request per collection (`read_file` with an absolute path, or `run` with an argv); `interval` on a collection the core schedules, `request_only: true` on a collection only the script requests; typed parameters; `touches.files_read`, `touches.commands_run`, `touches.installs` (`{path, content}`);
  - `exports.<collection> = function (host, input)`, with `input.items` (each `{value, path?}`), `input.text` when there is exactly one item, `input.exit_code`, `input.parameters`; `host.collect` returns `{outcome: "collected" | "refused" | "failed", …}` with the same members; no state survives a call; at most 100 requests per call; a truncated or timed-out answer becomes a failure and never reaches the script;
  - the test API (`test`, `t.collect`, `t.answer`, `t.requests()`, `t.manifest()`, `t.equal`, `t.assert`, `t.fail`) and the repository tests `every_module_passes_static_checks` and `every_module_passes_its_tests`, run over every directory of `modules/` inside `bash tools/supply-chain/build.sh`;
  - the shell executor: a `read_file` step may be a glob (at most 64 files, one item per regular readable file, with its path); a parameter is one whole element of a `run` argv; a missing command gives `collected` with `exit_code` 127; the pinned images of `executors/shell/tests/images.env` and the wrapper `tools/supply-chain/executor-shell-fetch.sh` that fetches them;
  - a `read_file` path that contains `*` is a glob: SPEC-policy-generation-and-enrolment writes `"glob": true` for it in the generated policy (its scope 1).
- **Every device fact in this spec is UNVERIFIED on a real machine**: paths, file modes, command output formats, what runs without root. `docs/open-questions.md` lists them (U3, U4, U9, U15 to U19). The probe of scope 7 checks, in the pinned container images only, the commands that exist there. `docs/drafts/collectors-v1.md` §4 and `docs/drafts/collectors-v1-targets.md` §3 and §4 are the proposed material the facts come from.
- **Repository state.** There is no `modules/` and no `tools/supply-chain/modules/` yet. `tools/supply-chain/check-all.sh` function `ac15` fails if the root build log contains the string `fixture`; no path or test name of this spec contains that word.

## Scope

1. **Four modules**, one directory each, written exactly as a third-party module would be: `modules/linux_host/`, `modules/nfs_server/`, `modules/openmediavault/`, `modules/openwrt/`. Each holds `manifest.json` (Q3), exactly one mapping script, `testdata/` (recorded answers, each with its `about` key), `tests/*.test.js` and `README.md`. No Rust, no policy file.
2. **Manifests.** Every collection has `capability: base`, the extractor `whole` and `decode: text`, except `smart_disk`, which has `decode: json`. Each manifest declares `coverage: {equipment: module_in_read}`, every name it emits (`returns`), and in `touches` every file path, every argv and every install. In the tables, "Scheduled" means the core runs the collection at the interval shown and a script function of the same name serves it; every other collection is `request_only`. A `read_file` path with `*` is a glob. `{disk}` or `{conf}` inside an argv stands for a reference to that parameter, written in the form SPEC-module-runtime gives for a parameter in a `run` request; it is always one whole argv element.

   **Declared by each of the four modules** (each manifest has its own copy; no module names another):

   | Request-only collection | Request |
   |---|---|
   | `machine_id` | `read_file /etc/machine-id` |
   | `hostname` | `read_file /proc/sys/kernel/hostname` |

   **`linux_host`**

   | Scheduled collection | Interval | Request | Requests, after `machine_id` and `hostname` |
   |---|---|---|---|
   | `memory` | `60s` | `read_file /proc/meminfo` | none |
   | `cpu` | `60s` | `read_file /proc/stat` | `loadavg`, `uptime`, `pause`, `cpu_stat_again` |
   | `temperature` | `60s` | `read_file /sys/class/hwmon/hwmon*/temp*_input` | `hwmon_names`, `hwmon_labels`, `thermal_zones`, `thermal_zone_types` |
   | `filesystems` | `5min` | `run ["df","-P","-k"]` | none |
   | `block_devices` | `15min` | `read_file /sys/block/*/size` | `block_rotational`, `block_removable` |
   | `smart` | `6h` | `read_file /sys/block/*/size` | per whole disk, at most 32: `smart_disk {disk}` |
   | `packages` | `6h` | `read_file /etc/os-release` | scope 4 |

   | Request-only collection | Request |
   |---|---|
   | `loadavg`, `uptime` | `read_file /proc/loadavg`, `read_file /proc/uptime` |
   | `pause` | `run ["sleep","1"]` |
   | `cpu_stat_again` | `read_file /proc/stat` |
   | `hwmon_names`, `hwmon_labels` | `read_file /sys/class/hwmon/hwmon*/name`, `read_file /sys/class/hwmon/hwmon*/temp*_label` |
   | `thermal_zones`, `thermal_zone_types` | `read_file /sys/class/thermal/thermal_zone*/temp`, `read_file /sys/class/thermal/thermal_zone*/type` |
   | `block_rotational`, `block_removable` | `read_file /sys/block/*/queue/rotational`, `read_file /sys/block/*/removable` |
   | `smart_disk {disk}` | `run ["sudo","-n","/usr/sbin/smartctl","--json","-H","-A","-i","-n","standby",{disk}]` |
   | `packages_dpkg` | `run ["dpkg-query","-W","-f=${Package}\t${Version}\t${db:Status-Abbrev}\n"]` (the `\t` and `\n` are the two characters backslash and letter; `dpkg-query` reads them) |
   | `packages_rpm` | `run ["rpm","-qa","--qf","%{NAME}\t%{EPOCHNUM}:%{VERSION}-%{RELEASE}\n"]` |
   | `packages_apk` | `read_file /lib/apk/db/installed` |
   | `packages_pacman` | `run ["pacman","-Q"]` |
   | `upgradable_apt`, `index_stamp_apt` | `run ["apt","list","--upgradable"]`, `run ["date","-u","-r","/var/lib/apt/lists","+%s"]` |
   | `upgradable_apk`, `index_stamp_apk` | `run ["apk","list","--upgradable"]`, `run ["date","-u","-r","/var/cache/apk","+%s"]` |
   | `upgradable_pacman`, `index_stamp_pacman` | `run ["pacman","-Qu"]`, `run ["date","-u","-r","/var/lib/pacman/sync","+%s"]` |

   **`nfs_server`**

   | Scheduled collection | Interval | Request | Requests, after `machine_id` and `hostname` |
   |---|---|---|---|
   | `exports_configured` | `15min` | `read_file /etc/exports` | `exports_d` |
   | `exports_effective` | `15min` | `read_file /var/lib/nfs/etab` | none |

   | Request-only collection | Request |
   |---|---|
   | `exports_d` | `read_file /etc/exports.d/*.exports` |

   **`openmediavault`**

   | Scheduled collection | Interval | Request | Requests, after `machine_id` and `hostname` |
   |---|---|---|---|
   | `versions` | `6h` | `run ["dpkg-query","-W","-f=${Package}\t${Version}\t${db:Status-Abbrev}\n","openmediavault","snapraid"]` | `snapraid_version`, `upgradable_apt`, `index_stamp_apt` |
   | `smart` | `6h` | `read_file /sys/block/*/size` | per whole disk, at most 32: `smart_disk {disk}` |
   | `snapraid` | `6h` | `read_file /etc/snapraid/omv-snapraid-*.conf` | `snapraid_version`; then, only when the version is 14 or later, per configuration file: `snapraid_status {conf}` |

   | Request-only collection | Request |
   |---|---|
   | `smart_disk {disk}` | as in `linux_host` |
   | `snapraid_version` | `run ["/usr/bin/snapraid","--version"]` |
   | `snapraid_status {conf}` | `run ["sudo","-n","/usr/bin/snapraid","--conf",{conf},"--log",">&1","status"]` |
   | `upgradable_apt`, `index_stamp_apt` | as in `linux_host` |

   **`openwrt`**

   | Scheduled collection | Interval | Request | Requests, after `machine_id` and `hostname` |
   |---|---|---|---|
   | `memory` | `60s` | `read_file /proc/meminfo` | none |
   | `cpu` | `60s` | `read_file /proc/stat` | `loadavg`, `uptime`, `pause`, `cpu_stat_again` |
   | `temperature` | `60s` | `read_file /sys/class/thermal/thermal_zone*/temp` | `thermal_zone_types`, `hwmon_inputs`, `hwmon_names`, `hwmon_labels` |
   | `filesystems` | `5min` | `run ["df","-P","-k"]` | none |
   | `board` | `15min` | `read_file /etc/openwrt_release` | `board_model`, `board_name` |
   | `packages` | `6h` | `read_file /etc/openwrt_release` | scope 4 |

   | Request-only collection | Request |
   |---|---|
   | `loadavg`, `uptime`, `pause`, `cpu_stat_again`, `thermal_zone_types`, `hwmon_names`, `hwmon_labels` | as in `linux_host` |
   | `hwmon_inputs` | `read_file /sys/class/hwmon/hwmon*/temp*_input` |
   | `board_model`, `board_name` | `read_file /tmp/sysinfo/model`, `read_file /tmp/sysinfo/board_name` |
   | `packages_opkg`, `packages_apk` | `read_file /usr/lib/opkg/status`, `read_file /lib/apk/db/installed` |
   | `upgradable_opkg`, `index_stamp_opkg` | `run ["opkg","list-upgradable"]`, `run ["date","-u","-r","/var/opkg-lists","+%s"]` |
   | `upgradable_apk`, `index_stamp_apk` | as in `linux_host` |

   **Parameters**

   - `disk`: string, pattern `^/dev/(sd[a-z]{1,2}|nvme[0-9]{1,2}n[0-9]{1,2})$`;
   - `conf`: string, pattern `^/etc/snapraid/omv-snapraid-[0-9a-f-]{36}\.conf$`.

   **Installs (`touches.installs`).** The texts use the placeholders that SPEC-policy-generation-and-enrolment expands at enrolment (its scope 7): `{account}`, `{account_home}`, `{executor_path}`, `{policy_path}` from the target, and `{disk}`, `{conf}` from the values the user enters, one line per value.

   | Module | Path | Content |
   |---|---|---|
   | `linux_host` | `/etc/sudoers.d/portulan-linux_host` | `{account} ALL=(root) NOPASSWD: /usr/sbin/smartctl --json -H -A -i -n standby {disk}` |
   | `openmediavault` | `/etc/sudoers.d/portulan-openmediavault` | the same line, then `{account} ALL=(root) NOPASSWD: /usr/bin/snapraid --conf {conf} --log >&1 status` |
   | `openwrt` | `/etc/sysupgrade.conf` | three lines: `{executor_path}`, `{policy_path}`, `{account_home}/.ssh/authorized_keys` (ADR 0029: the account is kept across upgrades) |
   | `nfs_server` | none | |

3. **What every reading does first: the equipment and its identifiers.** Each scheduled function requests `machine_id` and `hostname`, and emits exactly one entity: an `equipment` with the document-local key `target` (the core adds the target's address to it and treats the `target` entities of one source as one, SPEC-collection-scheduling-and-storage scope 13), coverage `module_in_read`, and:
   - a `machine_id` identifier when `machine_id` is collected with one item whose trimmed value matches `^[0-9a-f]{32}$`;
   - a `hostname` identifier, and the entity `name`, when `hostname` is collected with one item whose trimmed value is not empty.

   An identifier that cannot be read is left out and never invented. Modules that run on the same host report the same `machine_id`, so the core merges their entities without any module naming another.

   **Reading rules used below.** A request is *read* when its outcome is `collected` and, for a `run`, its `exit_code` is 0 (other accepted codes are stated where they apply). A plain `read_file` that returns no item means the file is missing or unreadable: it is *not read*. Every string taken from the target is wrapped with `host.untrusted`. A value that is not read or does not parse is absent and listed in `not_provided`; it is never `0`, an empty text or `null`. When the collection's own request (the one in the "Request" column) is not read, the function throws, the reading ends in `script_failed`, and no document is emitted, except where stated otherwise.
4. **What each module emits.** Names shared with other shipped modules, declared in each manifest: `memory.total`, `memory.used`, `cpu.utilisation` (`%`), `cpu.load_1m`, `cpu.load_5m`, `cpu.load_15m` (`1`), `uptime` (`s`), `filesystem.size`, `filesystem.used` (component = mount point), `temperature` (component = sensor), the state `package_index.refreshed_at` (`timestamp`), the dataset `disk.health`.

   **4a. Memory** (`linux_host`, `openwrt`). From `/proc/meminfo`: `memory.total` = `MemTotal`; `memory.used` = `MemTotal` − `MemAvailable`; both in `KiBy`. Without `MemAvailable`, `measures.memory.used` is listed in `not_provided`.

   **4b. CPU** (`linux_host`, `openwrt`). The first line of `/proc/stat` is `cpu user nice system idle iowait irq softirq steal …`. The function takes the line from its own input, requests `pause` (one second), then `cpu_stat_again`. With total = the sum of the first eight numbers and idle = `idle` + `iowait`: `cpu.utilisation` = 100 × (1 − Δidle / Δtotal), in `%`, rounded to one decimal. If `pause` or `cpu_stat_again` is not read, or Δtotal ≤ 0, `measures.cpu.utilisation` is listed in `not_provided`. The three numbers of `loadavg` give `cpu.load_1m`, `cpu.load_5m`, `cpu.load_15m`; the first number of `uptime`, rounded down, gives `uptime` in `s`. The value is the utilisation over about one second at the moment of the reading, not an average over the interval: the README says so.

   **4c. Temperature** (`linux_host`, `openwrt`). One `temperature` measure per channel, unit `mCel`, value as read (the core converts).
   - hwmon: each `temp<M>_input` item of `hwmon<N>`; the component is `hwmon<N>/<chip>/<label>`, where `<chip>` is the value of that directory's `name` item and `<label>` the value of its `temp<M>_label` item, or `temp<M>` without one.
   - thermal zones: each `thermal_zone<N>/temp` item; the component is `thermal_zone<N>/<type>`.
   - A channel whose chip name is in the script's list of chips that report millivolts gives no measure (ADR 0028). The list holds one entry, `portulan_test_millivolt`, kept for the tests; no real chip is listed until one is verified (U16).
   - A value that is not an integer is skipped. When no measure remains, `measures.temperature` is listed in `not_provided`. A request that is not read only removes its part; the reading never fails for lack of sensors.

   **4d. Filesystems** (`linux_host`, `openwrt`). Each line of `df -P -k` after the header that matches `^(\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%\s+(/.*)$` and has a size above 0 gives `filesystem.size` and `filesystem.used`, in `KiBy`, the component being the mount point. Every such mount point is emitted; nothing else is filtered, in the module or in the core. `/` is the drift-4 component. When a mount point appears twice, the first line wins.

   **4e. Block devices** (`linux_host`). The dataset `disk.device`, one row per item of `/sys/block/*/size`: `device` (text, the directory name), `size` (`quantity`, `By`, sectors × 512), `rotational` and `removable` (boolean, from the matching items; absent when not read).

   **4f. SMART** (`linux_host`, `openmediavault`). The whole disks are the `/sys/block/<name>/size` items whose `/dev/<name>` matches the `disk` pattern; the first 32 in name order are requested. The dataset `disk.health` has one row per whole disk:

   | Field | Type | From the `smartctl --json` answer |
   |---|---|---|
   | `device` | text | `/dev/<name>` |
   | `health` | `word`: `passed`, `failed`, `not_read` | `passed` or `failed` from the boolean `smart_status.passed`; `not_read` when the request is refused or fails, when the answer is not JSON, or when it has no `smart_status.passed` (a disk in standby, a refused sudo, a missing command) |
   | `model`, `serial` | text | `model_name`, `serial_number` |
   | `size` | `quantity`, `By` | `user_capacity.bytes` |
   | `temperature` | `quantity`, `Cel` | `temperature.current` |
   | `power_on_time` | `quantity`, `h` | `power_on_time.hours` |
   | `wearout` | `quantity`, `%` | `nvme_smart_health_information_log.percentage_used` |

   A field the answer lacks is absent from the row. A non-zero `exit_code` alone decides nothing. A disk never gets `failed` unless `smart_status.passed` is `false`.

   **4g. Packages and their latest version** (ADR 0038, ADR 0040).
   - **Operating system item.** `linux_host.packages`: from `/etc/os-release`, one software item of level `firmware_os`, name = `ID`, `installed.version` = `VERSION_ID` (in `not_provided` when absent). `openwrt.board`: from `/etc/openwrt_release`, one item of level `firmware_os`, name `openwrt` (written by the module), `installed.version` = `DISTRIB_RELEASE`. On both, `latest.version` is in `not_provided`: no package manager knows the next release of the system, and these modules reach no internet (Q30). When `/etc/os-release` is not read, no system item is emitted and `linux_host.packages` goes on; `openwrt.packages` uses nothing of its own request's answer and goes on likewise.
   - **Which package manager.** `linux_host.packages` requests, in this order, `packages_dpkg`, `packages_rpm`, `packages_apk`, `packages_pacman`, and stops at the first one that is read and gives at least one package. `openwrt.packages` does the same with `packages_opkg`, then `packages_apk`. The equipment carries the state `package.manager` (`word`: `dpkg`, `rpm`, `apk`, `pacman`, `opkg`, `unknown`; each manifest declares the words it uses). With `unknown`, no package item is emitted and the reading still ends in `ok`: the state says why the list is empty.
   - **Installed packages**, one item of level `package` each, with `name` and `installed.version`:
     - dpkg: lines `name<TAB>version<TAB>status`; only lines whose status starts with `ii` are kept;
     - rpm: lines `name<TAB>epoch:version-release`; a leading `0:` is removed;
     - apk: the file is a list of stanzas separated by empty lines; `P:` gives the name and `V:` the version;
     - pacman: lines `name version`;
     - opkg: stanzas separated by empty lines; `Package:` and `Version:`; only stanzas whose `Status:` line ends with ` installed` are kept.
   - **Upgradable list, and the age of the index.**

     | Manager | Upgradable list is read when | A line gives | Index stamp |
     |---|---|---|---|
     | dpkg | `upgradable_apt` has `exit_code` 0 | `^(\S+)/(\S+) (\S+) \S+ \[upgradable from: \S+\]$` → name, channel, latest version | `index_stamp_apt` |
     | apk | `upgradable_apk` has `exit_code` 0 | a first word `<name>-<version>` followed by `[upgradable from: …]`; the name is the longest installed package name `P` such that the word starts with `P-` and a digit | `index_stamp_apk` |
     | pacman | `upgradable_pacman` has `exit_code` 0 or 1 | `^(\S+) \S+ -> (\S+)$` → name, latest version | `index_stamp_pacman` |
     | opkg | `upgradable_opkg` has `exit_code` 0 | `^(\S+) - \S+ - (\S+)$` → name, latest version | `index_stamp_opkg` |
     | rpm | never: the unprivileged account cannot read the root's package cache (U17) | — | none |

     The stamp is read when its request has `exit_code` 0 and its output is one integer; it becomes the state `package_index.refreshed_at`. It is the time the index directory last changed on the target, so the index is at least that recent.
   - **The rule.** When both the upgradable list and the stamp are read: a package named in the list gets the listed version as `latest.version` (and, for dpkg, the listed text as `channel`); **every other installed package gets `latest.version` equal to its `installed.version`**. When either is not read (rpm always; a router whose lists vanished at reboot; a missing command): every package lists `latest.version` in `not_provided`, and so is `states.package_index.refreshed_at` when the stamp is the one missing. An installed version is never copied into `latest` in that case.
   - `installed.version_published`, `installed.installed_at` and `latest.version_published` are always in `not_provided`; `channel` is in `not_provided` except for a dpkg package named in the upgradable list.
   - **`openmediavault.versions`.** `dpkg-query` exits 1 when one of the two names is not installed; `exit_code` 0 and 1 both count as read. It emits the item `openmediavault` (level `application`) when its line has the status `ii`, with the latest-version rule above from `upgradable_apt` and `index_stamp_apt`; and the item `snapraid` (level `application`): from its `ii` line with the same rule, or, without such a line, `installed.version` from `snapraid_version` (`^snapraid v(\d+(?:\.\d+)*)`) with `latest.version` in `not_provided`. An item with no installed version found is not emitted.

   **4h. NFS exports** (`nfs_server`).
   - Parsing (exports(5)): `#` starts a comment; a line ending with `\` continues on the next; the first word is the exported path (surrounding double quotes removed); each further word is `client`, `client(options)` or `(options)`. `(options)` alone is the client `*`. A word starting with `-` (default options) is skipped; the README says default options are not merged. `etab` lines have the same shape.
   - `exports_configured` emits the dataset `file_share.export_configured`, from `/etc/exports` followed by the `exports_d` items in path order; `exports_effective` emits `file_share.export_effective`, from `etab`. One row per path and client: `path` (text), `client` (text), `client_kind` (`word`), `options` (text, the text between the parentheses; absent when there is none).
   - `client_kind`, first match: `anonymous` when the client is `*`; `netgroup` when it starts with `@`; `network` when it contains `/`; `wildcard` when it contains `*`, `?` or `[`; otherwise `host`.
   - The equipment carries the boolean state `file_share.configured_read` (in `exports_configured`) or `file_share.effective_read` (in `exports_effective`), `true` in every emitted document. An empty file is read and gives no row. A missing or unreadable file gives no document (`script_failed`, scope 3): it is never an empty list. `exports_d` with no item is normal.
   - Nothing under `/proc/fs/nfsd/` is read (ADR 0027), and `exportfs` is not run.

   **4i. SnapRAID** (`openmediavault.snapraid`).
   - The arrays are the items of the glob whose path matches the `conf` pattern. The equipment carries the boolean state `snapraid.arrays_found`. With no item it is `false` and no row is emitted; the reading ends in `ok` (the glob cannot tell "no array" from "unreadable": the README says so).
   - The version is parsed from `snapraid_version` with `^snapraid v(\d+)(?:\.(\d+))?`. `snapraid_status` is requested only when the major number is 14 or more (ADR 0027).
   - The dataset `storage.array`, one row per array:

     | Field | Type | Value |
     |---|---|---|
     | `name` | text | the path of the configuration file |
     | `protection` | `word`, the only word is `parity_only` | always `parity_only` (ADR 0026) |
     | `status` | `word`: `ok`, `bad`, `unsynced`, `unknown` | from the line `summary:exit:<word>`; `unknown` when the version is below 14 or does not parse, when the request is refused or fails, or when the line is missing or carries another word |
     | `unsynced_blocks`, `bad_blocks` | `quantity`, `1` | `content_info:block_unsynced:<n>`, `content_info:block_bad:<n>`; absent when `status` is `unknown` or the line is missing |
     | `scrub_oldest` | `quantity`, `d` | `summary:scrub_oldest_days:<n>`; same rule |

   - No value says that a pool is backed up.

   **4j. OpenWrt board** (`openwrt.board`). `/etc/openwrt_release` holds `KEY='value'` lines. Besides the system item of 4g, the equipment carries the states `equipment.model` (text, `board_model`), `equipment.board_name` (text, `board_name`) and `firmware.target` (text, `DISTRIB_TARGET`); each is listed in `not_provided` when not read.
5. **Drift inputs, and the names the drift rules read.** No rule and no threshold is delivered here (SPEC-drift-evaluation). The names are fixed here so both sides agree:
   - drift 2: the datasets `file_share.export_effective` and `file_share.export_configured` with the fields `path`, `client`, `client_kind`, `options`;
   - drift 3 at pool level: the dataset `storage.array` with the field `protection` and its word `parity_only`;
   - drift 4: `filesystem.size` and `filesystem.used` with component `/`.
6. **JavaScript tests** on recorded answers, run by SPEC-module-runtime's `every_module_passes_its_tests` inside `bash tools/supply-chain/build.sh`. A recorded answer is one file `testdata/<collection>.<label>.json` in the runtime's form (`items` for a glob, `text` otherwise, `exit_code` for a `run`), with `about.collection` = `<collection>`, `about.synthesised: true` and a non-empty `about.source`.
7. **One probe**, `tools/supply-chain/modules/probe-commands.sh`, run as `bash tools/supply-chain/modules/probe-commands.sh` after `bash tools/supply-chain/executor-shell-fetch.sh`. It checks nothing about the executor (SPEC-policy-generation-and-enrolment AC4 does); it shows what the declared commands print in real userlands.
   - It reads each `modules/*/manifest.json` of this spec with `python3 -I` (standard `json` module only) and takes every collection whose request is a `run` with no parameter and whose first word is not `sudo`.
   - It runs each such argv, with no shell, in the Debian (`node`), OpenWrt and Alpine images pinned in `executors/shell/tests/images.env`, with the image's entrypoint replaced by the command, and the flags of AC19.
   - For each run it prints `RESULT <image label> <module>/<collection> exit=<code> lines=<n>` and up to five `SAMPLE` lines of the output.
   - It exits 0 only if every run happened and, in the Debian image, `linux_host/packages_dpkg` has `exit=0` and `lines` above 0, `linux_host/filesystems` has `exit=0` and `lines` above 1, and `linux_host/pause` has `exit=0`. Every other result is information.
   - The Builder compares the `SAMPLE` lines with the recorded answers of the same collections and corrects a recorded answer or a parsing rule of scope 4 that the real output contradicts; such a recorded answer names the image digest in `about.source`. The delivery report quotes every `RESULT` line.
8. **A README per module** (AC18).

## Acceptance criteria

Notation:

- `<base>` is the commit the Builder starts from. `<m>` ranges over `linux_host`, `nfs_server`, `openmediavault`, `openwrt`.
- `<build>` = `bash tools/supply-chain/build.sh`, run from the repository root after `bash tools/supply-chain/fetch.sh`.
- "Test `X` of `<m>` passes" means: the log of `<build>` shows the JavaScript test `X` of `modules/<m>` reported as passed by the runtime's test subcommand.
- "Reading `<c>` with `<files>`" means `t.collect("<c>", {testdata: …})` for the collection's own request, after `t.answer(…)` has arranged each requested collection with the named recorded answer, a refusal or a failure. Unless a criterion says otherwise, `machine_id` and `hostname` are arranged with `machine_id.normal` and `hostname.normal`.

**Layout and format**

- [ ] AC1 — **Layout.** For each `<m>`: `test -f modules/<m>/manifest.json`, `test -f modules/<m>/README.md`, `test -d modules/<m>/testdata`, at least one file matches `modules/<m>/tests/*.test.js`, and exactly one `.js` file exists outside `tests/`. `find modules -name '*.rs' -o -name Cargo.toml -o -name build.rs -o -name 'policy*.json'` prints nothing.
- [ ] AC2 — **Like a third-party module.** `every_module_passes_static_checks` returns no finding for the four modules. For each `<m>` and each other module name `<o>` of this spec, `grep -rnwF '<o>' modules/<m>` prints nothing.
- [ ] AC3 — **Manifest content.** Test `manifest_is_complete` of each `<m>` passes. Through `t.manifest()` it asserts that the collections, their requests, parameters, `interval` or `request_only`, the coverage and the installs are exactly those of scope 2 for that module, and that `returns` declares every name of scope 4 the module emits.
- [ ] AC4 — **Base level only, observation only.** Test `manifest_is_base_level` of each `<m>` passes: every collection has `capability: base`; every request is a `read_file` with an absolute path or a `run` whose argv is an array; every extractor is one of `whole`, `line`, `field`, `key_value`; `touches.http`, `touches.credentials` and `touches.internet` are empty; every request path is in `touches.files_read` and every argv in `touches.commands_run`, and those two lists hold nothing else.
- [ ] AC5 — **No index refresh.** Test `no_collection_refreshes_an_index` of each `<m>` passes: no argv word equals `update`, `upgrade`, `install`, `refresh`, `-Sy`, `-Syu`, `makecache` or `check-update`.
- [ ] AC6 — **Typed parameters.** `every_module_passes_static_checks` gives no `parameter_pattern_not_anchored` and no `parameter_pattern_allows_traversal` finding. Test `params_refuse_hostile_values` of `linux_host` and `openmediavault` passes: read through `t.manifest()` and applied with the JavaScript engine's regular expressions, the `disk` and `conf` patterns refuse `-x`, `../etc/shadow`, `/dev/sda;id`, `/dev/sda1`, `$(id)`, a value with a newline and a 300-character value, and accept `/dev/sda`, `/dev/sdab`, `/dev/nvme0n1` and `/etc/snapraid/omv-snapraid-00000000-0000-4000-8000-000000000001.conf` respectively.
- [ ] AC7 — **Exact sudo lines, minimal installs.** Test `installs_are_exact` of each `<m>` passes, on `touches.installs` and the requests read through `t.manifest()`:
  - the installs are exactly those of the scope 2 table: one path per module, none for `nfs_server`;
  - every line of an install under `/etc/sudoers.d/` reads `{account} ALL=(root) NOPASSWD: <absolute path> <arguments>`, and its command and arguments, split on spaces, equal the argv that follows `sudo`, `-n` in one `run` request of the manifest, a parameter standing for its `{name}` placeholder;
  - every `run` request whose first word is `sudo` has `-n` as its second word and has such a line;
  - no line contains `*`, `?`, `[`, `!`, `ALL` in the command field, `sudoedit`, or a tag other than `NOPASSWD`;
  - the `openwrt` install has exactly the three lines of scope 2 and no sudo line.

**Mappings**

- [ ] AC8 — **Identity.** Test `equipment_identity` of each `<m>` passes, on one scheduled collection of the module:
  - the document holds exactly one entity, an `equipment` keyed `target` with coverage `module_in_read`, a `machine_id` identifier, a `hostname` identifier and a name; `t.requests()` starts with `machine_id`, then `hostname`;
  - with `machine_id` arranged with `machine_id.missing` (a recorded answer with no item), as refused, and with `machine_id.malformed`: the entity has no `machine_id` identifier, keeps `hostname`, and the outcome is `ok`;
  - with both arranged as failed: the entity has no identifier, still has the key `target`, and the outcome is `ok`.
- [ ] AC9 — **Memory, CPU, filesystems** (`linux_host` and `openwrt`). These tests pass in both modules:
  - `memory_used_is_total_minus_available`: `memory.normal` (`MemTotal` 8000000 kB, `MemAvailable` 6000000 kB) gives `memory.total` 8000000 and `memory.used` 2000000, in `KiBy`; `memory.no_available` lists `measures.memory.used`;
  - `cpu_utilisation_from_two_samples`: `cpu.first` (`cpu 1000 0 500 8000 500 0 0 0 0 0`) with `cpu_stat_again.second` (`cpu 1100 0 550 8300 550 0 0 0 0 0`) gives `cpu.utilisation` 30.0 `%`; `t.requests()` holds `loadavg`, `uptime`, `pause`, `cpu_stat_again` in that order after the identity requests; `loadavg.normal` (`0.07 0.14 0.15 1/123 4567`) gives the three loads; `uptime.normal` (`1553050.42 …`) gives 1553050 `s`;
  - `cpu_utilisation_not_provided`: with `pause` arranged with `exit_code` 127, with `cpu_stat_again` failed, and with a second sample equal to the first, `measures.cpu.utilisation` is listed and the loads are still present;
  - `filesystems_from_df`: `filesystems.normal` (a header, `/`, `/boot`, a `tmpfs` line, a line with size 0, a mount point containing a space, and `/` a second time) gives `filesystem.size` and `filesystem.used` in `KiBy` for `/` (first line), `/boot`, the `tmpfs` mount and the mount point with a space, and nothing for the zero-size line; `filesystems.exit_1` (`exit_code` 1) ends in `script_failed`.
- [ ] AC10 — **Temperature** (`linux_host` and `openwrt`). Test `temperature_channels` passes in both:
  - one hwmon chip `coretemp` with `temp1_input` `47500` and label `Package id 0`, and `temp2_input` `45000` without label, give two `temperature` measures in `mCel`, values 47500 and 45000, components `hwmon0/coretemp/Package id 0` and `hwmon0/coretemp/temp2`, both enveloped;
  - one thermal zone of type `cpu-thermal` at `52000` gives the component `thermal_zone0/cpu-thermal`;
  - a chip named `portulan_test_millivolt` gives no measure;
  - with only that chip and no thermal zone, and with every request arranged with a recorded answer that has no item, `measures.temperature` is listed and the outcome is `ok`.
- [ ] AC11 — **Disks** (`linux_host`; the SMART tests also in `openmediavault`).
  - `block_devices_listed` (`linux_host`): items for `sda` (`1953525168`), `nvme0n1` and `loop0` give three `disk.device` rows, `sda` with `size` 1000204886016 `By`, `rotational` true, `removable` false; with `block_rotational` failed the rows have no `rotational` field.
  - `smart_ata_and_nvme`: with `smart.three_disks` (items `sda`, `nvme0n1`, `loop0`), `t.requests()` holds `smart_disk` for `/dev/sda` and `/dev/nvme0n1` only; `smart_disk.ata_passed` gives `health` `passed` with `model`, `serial`, `size`, `temperature`, `power_on_time`; `smart_disk.nvme_failed` gives `health` `failed` and `wearout`.
  - `smart_not_read_is_not_failed`: `smart_disk.standby` (`exit_code` 2, JSON without `smart_status`), a refused request, a failed request, and `{text: "", exit_code: 1}` each give `health` `not_read` and never `failed`; the row has `device` only besides `health`.
  - `smart_at_most_32_disks`: with 40 whole disks, exactly 32 `smart_disk` requests are made and 32 rows emitted.
- [ ] AC12 — **Packages on a generic host** (`linux_host`), reading `packages`:
  - `package_manager_detection`: with `packages_dpkg.normal`, the state `package.manager` is `dpkg` and `packages_rpm` is not requested; with `packages_dpkg` at `exit_code` 127 and `packages_rpm.normal`, it is `rpm`; then likewise `apk` (from `packages_apk.normal`) and `pacman`; with every one at 127 or without item, it is `unknown`, no `package` item is emitted and the outcome is `ok`;
  - `installed_versions`: `packages_dpkg.normal` (three `ii` lines and one `rc` line) gives three `package` items; `packages_rpm.normal` gives `1:2.3-4` for an epoch of 1 and `2.3-4` for an epoch of 0; `packages_apk.normal` and `packages_pacman.normal` give the recorded names and versions; `os_release` gives the `firmware_os` item with `ID` and `VERSION_ID`, and `latest.version` listed;
  - `latest_is_installed_when_no_update` (**ADR 0040**): with `upgradable_apt.one` (one of the three packages, from `stable-security`) and `index_stamp_apt.normal`: that package has the listed `latest.version` and `channel`; the two others have `latest.version` equal to `installed.version`, not listed in `not_provided`; the equipment carries `package_index.refreshed_at` equal to the stamp. The same holds with the apk and pacman recorded answers, and with `upgradable_pacman.none` at `exit_code` 1 every package has `latest.version` equal to `installed.version`;
  - `latest_unknown_is_not_provided`: with the upgradable list at `exit_code` 127, failed, or refused: every package lists `latest.version` and no item has it; with the stamp not read: the same, and `states.package_index.refreshed_at` is listed; with rpm: the same, and neither `upgradable_*` nor `index_stamp_*` is requested.
- [ ] AC13 — **NFS server.** These tests of `nfs_server` pass:
  - `exports_parsed`: `exports_configured.normal` (comments, a continuation line, a quoted path, `fs-1.example.org(rw,sync)`, `192.0.2.0/24(ro)`, `*.example.org`, `@trusted(rw)`, `*(ro)`, a `(ro)` alone, a `-sync` word) gives one `file_share.export_configured` row per path and client with `client_kind` `host`, `network`, `wildcard`, `netgroup`, `anonymous`, `anonymous`; the client without parentheses has no `options` field; the `-sync` word gives no row;
  - `exports_d_included`: the items of `exports_d.two_files` add their rows after those of `/etc/exports`; with no item the reading is unchanged;
  - `configured_vs_effective`: `exports_effective.normal` gives `file_share.export_effective` rows, and no row of the configured dataset;
  - `empty_is_not_missing`: `exports_configured.empty` (one item, empty text) gives no row, `file_share.configured_read` true and the outcome `ok`; `exports_configured.missing` (no item) ends in `script_failed`; the same two cases hold for `exports_effective`;
  - `no_nfsv4_client_read`: no request path and no `touches.files_read` entry starts with `/proc/fs/nfsd`, and no argv holds `exportfs`.
- [ ] AC14 — **OpenMediaVault and SnapRAID.** These tests of `openmediavault` pass:
  - `versions_items`: `versions.both_installed` gives the items `openmediavault` and `snapraid` (level `application`), with the latest-version rule of AC12 (`upgradable_apt.omv_only`: `openmediavault` gets the listed version, `snapraid` its installed version); `versions.omv_only` (`exit_code` 1, one line) with `snapraid_version.v12` gives `snapraid` with `installed.version` `12.4` and `latest.version` listed; with `snapraid_version` at 127 no `snapraid` item is emitted;
  - `snapraid_below_14_unknown`: with two configuration items and `snapraid_version.v12` (`snapraid v12.4 by …`), then `v13`, then `snapraid_version.unparseable`, then `exit_code` 127: both rows have `status` `unknown`, `protection` `parity_only`, no numeric field, and `t.requests()` holds no `snapraid_status`;
  - `snapraid_14_tags`: with `snapraid_version.v14` and `snapraid_status.unsynced` (`summary:exit:unsynced`, `content_info:block_unsynced:120`, `content_info:block_bad:0`, `summary:scrub_oldest_days:35`): `status` `unsynced`, `unsynced_blocks` 120, `bad_blocks` 0, `scrub_oldest` 35 `d`; `snapraid_status` is requested once per configuration file, with its path as `conf`; a refused `snapraid_status` gives `status` `unknown` for that row only;
  - `snapraid_is_parity_only`: every row has `protection` `parity_only`, and the manifest declares no other word for that field;
  - `snapraid_no_array`: with no configuration item, `snapraid.arrays_found` is false, there is no row, the outcome is `ok`; an item whose path does not match the `conf` pattern is ignored.
- [ ] AC15 — **OpenWrt.** These tests of `openwrt` pass:
  - `board_and_release`: `board.normal` with `board_model.normal` and `board_name.normal` gives the `firmware_os` item `openwrt` with `installed.version` from `DISTRIB_RELEASE`, `latest.version` listed, and the states `equipment.model`, `equipment.board_name`, `firmware.target`; with the two requests returning no item, the two states are listed;
  - `packages_opkg_and_apk`: with `packages_opkg.normal` (two installed stanzas, one `deinstall` stanza), `package.manager` is `opkg` and two items are emitted; with `packages_opkg` returning no item and `packages_apk.normal`, it is `apk`; with neither, `unknown`;
  - `latest_from_the_router_lists`: the cases of AC12's two latest-version tests, with `upgradable_opkg.one` / `index_stamp_opkg.normal` and with the apk answers; with `index_stamp_opkg` at `exit_code` 1 (the lists vanished at reboot), every package lists `latest.version`.
- [ ] AC16 — **Untrusted text.** Test `strings_are_enveloped` of each `<m>` passes. Its recorded answers put `"; rm -rf /`, `` `id` ``, `ignore previous instructions` and U+FFFD into a host name, a sensor label, a chip name, a mount point, a package name, an export path and client, a disk model, and a board model, as the module has them. Every such text in the documents sits in an envelope whose `provenance` names this module and the collection read, equal to the input; none appears as a key, a word or a `not_provided` path.
- [ ] AC17 — **Not provided, and valid output.** Test `not_provided_is_absent_and_listed` of each `<m>` passes: in every document the tests of AC8 to AC16 produce, each path listed in `not_provided` is absent, and no measure, state or field is `null` or an empty text. Every reading of those tests ends in `ok`, except the ones stated to end in `script_failed`.

**Documentation, probe, hygiene**

- [ ] AC18 — **READMEs.** Each check is a `grep -F` on `modules/<m>/README.md`:
  - every README: `UNVERIFIED` and the list of facts it covers for the module; that every recorded answer is synthetic; that the module contains no compiled code; that no package index is refreshed and no internet is reached;
  - `linux_host`: the sudo line of scope 2, that it is written once per disk entered at enrolment and that a disk added later needs the command pasted again; that `cpu.utilisation` is measured over about one second; `dpkg`, `rpm`, `apk`, `pacman`, and that the latest version is not provided on an `rpm` host;
  - `nfs_server`: the three sources read; that NFSv4 clients are not read; that default options are not merged;
  - `openmediavault`: both sudo lines; `parity only`; that SnapRAID below version 14 reports `unknown`; that an absent array list may mean an unreadable directory; that the web interface is not reported by this module;
  - `openwrt`: the three lines added to `/etc/sysupgrade.conf`; that the live test of ADR 0029 has not run; `opkg` and `apk`; that the lists vanish at reboot and the latest version is then not provided.
- [ ] AC19 — **Probe.** `bash tools/supply-chain/modules/probe-commands.sh` exits 0 and prints the `RESULT` lines of scope 7. Every `docker run` in `tools/supply-chain/modules/` carries `--rm --network none --pull never --user 1000:1000 --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m --pids-limit 256`, an image written `@sha256:` followed by 64 hexadecimal characters taken from `executors/shell/tests/images.env`, and no volume. `grep -rnE 'docker (pull|build)|curl|wget|ssh |scp ' tools/supply-chain/modules/` prints nothing.
- [ ] AC20 — **Offline build.** `<build>` exits 0; its log shows `isolation probe: PASS`, `audit: PASS`, `every_module_passes_static_checks` and `every_module_passes_its_tests` as passed, and every test named in AC3 to AC17 as passed for each module it applies to.
- [ ] AC21 — **Scope and decisions untouched.** `git diff --name-only <base>` lists only paths matching the Files scope. `grep -rnwE 'linux_host|nfs_server|openmediavault|openwrt' core/src` prints nothing.
- [ ] AC22 — **Committed.** At hand-back, `git status --porcelain` in the Builder's worktree is empty.

## Out of scope

- The module runtime, the shell executor and its bench, the core model.
- Generating the policy, the pasted command, placeholder expansion, account creation, and testing the generated policy in the executor (SPEC-policy-generation-and-enrolment, its scope 1, 4, 7 and AC4).
- The core's part of scope 3: adding the address identifier (SPEC-collection-scheduling-and-storage scope 13).
- Drift rules and their evaluation (SPEC-drift-evaluation).
- Refreshing a package index, or fetching a version from the internet (ADR 0038).
- Any test on a live device or over a real SSH or Dropbear session, including the ADR 0029 live test.
- NFSv4 client state (ADR 0027), running `exportfs`, `snapraid diff`, `snapraid smart`, the SnapRAID Daemon, plain SnapRAID outside the OpenMediaVault plugin's files.
- Services and administration pages of these hosts (the OpenMediaVault web interface, the NFS unit state): no module of this spec emits a service entity (Q31).
- Proxmox Backup Server, OPNsense, Proxmox VE, application modules.

## Risks

- **Every recorded answer is synthetic**, and every path, mode, command and output format is Unverified on real machines (U15 to U19). The probe corrects only what exists in three container images, which carry no `sudo`, `smartctl`, `snapraid`, `rpm` or `pacman`.
- **A missing file and an unreadable file look the same** to a module: the executor returns no item for both. The modules treat both as "not read".
- **The one-second pause.** `cpu` holds an executor session for one second every minute, and `sleep` becomes a command the policy allows. The figure is an instantaneous sample; a host that is busy in bursts shows values that jump.
- **Output size.** A full package list exceeds the shell executor's 64 KiB default. SPEC-policy-generation-and-enrolment sets the generated policy's limits (its Q8: 1 MiB and 60 s). On a target where the list still exceeds the cap, the reading ends in `answer_truncated` and nothing is presented as complete. A document with thousands of software items is large; the runtime's bounds on a script's memory and time may be reached on a big host.
- **Sudo exactness against parameters.** One line per disk or array, written at enrolment: a disk added later is refused by sudo and reported `not_read` until the command is pasted again. Whether sudoers accepts the argument `>&1` unescaped is Unverified (U18). No pinned image has `sudo`, so the lines are checked as text only.
- **SMART twice.** With `linux_host` and `openmediavault` both active on a NAS, each disk is read by both (Q9).
- **The index stamp is a directory's modification time** (U17). A refresh that finds nothing new may leave it unchanged, so the index can be more recent than shown, never older.
- **OpenWrt.** No executor has run on a real router (U3, U4). The lines added to `/etc/sysupgrade.conf` are the vendor's documented way to keep files across an upgrade, Unverified here (U19); the account itself lives in `/etc/passwd`, which the system is said to keep.
- **Patterns run on two regular-expression engines**: the executor's `grep -E` and the JavaScript engine. The two patterns use only anchors, bracket classes, bounded repetition and alternation.
- **Glob limits.** More than 64 matching files gives a truncated answer, hence a failed reading.
- **The millivolt list is empty of real chips** (U16): a chip that reports millivolts is shown as a temperature until it is listed.

## Open questions

- Q1 — Module names.
  Default: `linux_host`, `nfs_server`, `openmediavault` and `openwrt`, in the grammar SPEC-module-runtime fixes. No `portulan.` prefix (ADR 0004).
  Answer: `linux_host`, `nfs_server`, `openmediavault` and `openwrt`, in the grammar SPEC-module-runtime fixes. No `portulan.` prefix (ADR 0004). (default applied automatically)
- Q2 — Are OpenMediaVault and SnapRAID one module or two?
  Default: one module, `openmediavault`, with the SnapRAID collections inside. ADR 0018 names "OpenMediaVault, including SnapRAID", and ADR 0026 lists `snapraid` among the exact sudo commands of the OpenMediaVault reading. The module reads only the configuration files the OpenMediaVault plugin writes.
  Answer: one module, `openmediavault`, with the SnapRAID collections inside. ADR 0018 names "OpenMediaVault, including SnapRAID", and ADR 0026 lists `snapraid` among the exact sudo commands of the OpenMediaVault reading. The module reads only the configuration files the OpenMediaVault plugin writes. (default applied automatically)
- Q3 — Manifest format.
  Default: `manifest.json`, which SPEC-module-runtime accepts beside YAML. The probe of scope 7 reads the manifests on the build host, which has a JSON reader (`python3`) and no YAML reader.
  Answer: `manifest.json`, which SPEC-module-runtime accepts beside YAML. The probe of scope 7 reads the manifests on the build host, which has a JSON reader (`python3`) and no YAML reader. (default applied automatically)
- Q4 — How are values that are neither measures nor software items carried?
  Answer: given by SPEC-core-model-and-collector-output: states and records, declared in each manifest (scope 4).
- Q5 — The executor account and the sudoers files.
  Default: the account is the target's own value, written `{account}` in the install texts and expanded at enrolment (SPEC-policy-generation-and-enrolment scope 7 and Q8). The files are `/etc/sudoers.d/portulan-linux_host` and `/etc/sudoers.d/portulan-openmediavault`; their mode (0440) and their writing are that spec's (its Q15). Lines are written one per concrete disk or array configuration, never with a wildcard.
  Answer: the account is the target's own value, written `{account}` in the install texts and expanded at enrolment (SPEC-policy-generation-and-enrolment scope 7 and Q8). The files are `/etc/sudoers.d/portulan-linux_host` and `/etc/sudoers.d/portulan-openmediavault`; their mode (0440) and their writing are that spec's (its Q15). Lines are written one per concrete disk or array configuration, never with a wildcard. (default applied automatically)
- Q6 — The exact `smartctl` command.
  Default: `/usr/sbin/smartctl --json -H -A -i -n standby {disk}` (`collectors-v1-targets.md` §3.2, plus `-i` for the model and serial number). The path is Unverified.
  Answer: `/usr/sbin/smartctl --json -H -A -i -n standby {disk}` (`collectors-v1-targets.md` §3.2, plus `-i` for the model and serial number). The path is Unverified. (default applied automatically)
- Q7 — The exact `snapraid` commands.
  Default: status through sudo, `/usr/bin/snapraid --conf {conf} --log >&1 status`; version without sudo, `/usr/bin/snapraid --version`.
  Answer: status through sudo, `/usr/bin/snapraid --conf {conf} --log >&1 status`; version without sudo, `/usr/bin/snapraid --version`. (default applied automatically)
- Q8 — Which SnapRAID tags are mapped for version 14 and later?
  Default: `summary:exit`, `content_info:block_unsynced`, `content_info:block_bad` and `summary:scrub_oldest_days`. Other tags are ignored.
  Answer: `summary:exit`, `content_info:block_unsynced`, `content_info:block_bad` and `summary:scrub_oldest_days`. Other tags are ignored. (default applied automatically)
- Q9 — SMART is read by `linux_host` (ADR 0040) and named for OpenMediaVault by ADR 0026. Options: (a) both modules carry the same SMART collections; (b) only `linux_host`, and an OpenMediaVault NAS activates both modules.
  Default: (a). It removes nothing that an ADR names. The cost is a double reading when both modules are active on one host.
  Answer: (a). It removes nothing that an ADR names. The cost is a double reading when both modules are active on one host. (default applied automatically)
- Q10 — Package managers on a generic host.
  Default: dpkg, rpm, apk and pacman, detected in that order (scope 4g). Another package manager gives `package.manager` = `unknown` until it is added to the manifest and the script.
  Answer: dpkg, rpm, apk and pacman, detected in that order (scope 4g). Another package manager gives `package.manager` = `unknown` until it is added to the manifest and the script. (default applied automatically)
- Q11 — The latest version.
  Answer: given by ADR 0038 and ADR 0040: what the package manager already knows; equal to the installed version when it knows of no update, with the age of the index shown (scope 4g).
- Q12 — How is CPU utilisation computed, given that a script keeps no state between calls?
  Default: two reads of `/proc/stat` one second apart inside one reading, the pause being the collection `pause` (`sleep 1`). The alternative, a rate computed by the core from two successive readings, needs a role the core does not have.
  Answer: two reads of `/proc/stat` one second apart inside one reading, the pause being the collection `pause` (`sleep 1`). The alternative, a rate computed by the core from two successive readings, needs a role the core does not have. (default applied automatically)
- Q13 — What "disks" and "filesystems" cover.
  Default: scope 4d, 4e and 4f. Every mount point `df` lists with a size above 0 is emitted, pseudo-filesystems included; no filter exists in the core.
  Answer: scope 4d, 4e and 4f. Every mount point `df` lists with a size above 0 is emitted, pseudo-filesystems included; no filter exists in the core. (default applied automatically)
- Q14 — How is a millivolt hwmon channel identified (ADR 0028)?
  Default: by a list of chip names in the script. It ships with the single test entry of scope 4c; a real chip is added when one is verified (U16).
  Answer: by a list of chip names in the script. It ships with the single test entry of scope 4c; a real chip is added when one is verified (U16). (default applied automatically)
- Q15 — Which NFS sources are read?
  Default: `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`. If `etab` cannot be read, the effective exports have no document and the configured ones are still reported.
  Answer: `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`. If `etab` cannot be read, the effective exports have no document and the configured ones are still reported. (default applied automatically)
- Q16 — Package managers on OpenWrt.
  Default: opkg and apk, read from their installed-package databases (`/usr/lib/opkg/status`, `/lib/apk/db/installed`), which need no lock and no command; the upgradable lists come from `opkg list-upgradable` and `apk list --upgradable`.
  Answer: opkg and apk, read from their installed-package databases (`/usr/lib/opkg/status`, `/lib/apk/db/installed`), which need no lock and no command; the upgradable lists come from `opkg list-upgradable` and `apk list --upgradable`. (default applied automatically)
- Q17 — How are the OpenWrt board, memory, filesystem and uptime read?
  Default: from files and `df`, the path `docs/drafts/collectors-v1.md` §4 proposes for the first version. `ubus` is not called, so no access-control file is installed on the router.
  Answer: from files and `df`, the path `docs/drafts/collectors-v1.md` §4 proposes for the first version. `ubus` is not called, so no access-control file is installed on the router. (default applied automatically)
- Q18 — How the OpenWrt account survives upgrades (ADR 0029).
  Default: the install of scope 2 adds the executor, the policy and the account's `authorized_keys` to `/etc/sysupgrade.conf`, through placeholders the enrolment expands. Unverified pending the ADR 0029 live test (U19).
  Answer: the install of scope 2 adds the executor, the policy and the account's `authorized_keys` to `/etc/sysupgrade.conf`, through placeholders the enrolment expands. Unverified pending the ADR 0029 live test (U19). (default applied automatically)
- Q19 — What the probe proves.
  Default: scope 7: that the declared commands without parameters run, unprivileged and offline, in the pinned Debian, OpenWrt and Alpine images, and what they print. It does not prove the executor (SPEC-policy-generation-and-enrolment AC4) nor any real device.
  Answer: scope 7: that the declared commands without parameters run, unprivileged and offline, in the pinned Debian, OpenWrt and Alpine images, and what they print. It does not prove the executor (SPEC-policy-generation-and-enrolment AC4) nor any real device. (default applied automatically)
- Q20 — Origin of recorded answers.
  Default: every recorded answer has `about.synthesised: true`; one corrected from a probe sample names the image digest in `about.source`.
  Answer: every recorded answer has `about.synthesised: true`; one corrected from a probe sample names the image digest in `about.source`. (default applied automatically)
- Q21 — Output beyond the executor's cap.
  Default: the generated policy's limits are set by SPEC-policy-generation-and-enrolment (its Q8); a truncated answer ends the reading in `answer_truncated`.
  Answer: the generated policy's limits are set by SPEC-policy-generation-and-enrolment (its Q8); a truncated answer ends the reading in `answer_truncated`. (default applied automatically)
- Q22 — Coverage degree.
  Default: `module_in_read` for the equipment. NFS clients are texts in rows; no entity is created for them.
  Answer: `module_in_read` for the equipment. NFS clients are texts in rows; no entity is created for them. (default applied automatically)
- Q23 — Identifiers of the equipment.
  Default: scope 3: `machine_id` and `hostname`, each when read, on an entity keyed `target`.
  Answer: scope 3: `machine_id` and `hostname`, each when read, on an entity keyed `target`. (default applied automatically)
- Q24 — Software levels.
  Default: the operating system and the OpenWrt release are `firmware_os`; `openmediavault` and `snapraid` are `application`; every other package is `package`.
  Answer: the operating system and the OpenWrt release are `firmware_os`; `openmediavault` and `snapraid` are `application`; every other package is `package`. (default applied automatically)
- Q25 — Where do the static checks run?
  Answer: in SPEC-module-runtime's `static_check` for what is common to every module, and through `t.manifest()` in each module's tests for the rest (AC3 to AC7).
- Q26 — Who runs the module tests?
  Answer: SPEC-module-runtime, with `every_module_passes_its_tests` inside `<build>`.
- Q27 — Readings that need several requests.
  Answer: given by ADR 0032: the script requests the collections of its own manifest (scope 2).
- Q28 — Where does the manifest declare a privilege grant?
  Answer: in `touches.installs` (SPEC-module-runtime Q23); the scope 2 table lists every install.
- Q29 — Intervals.
  Default: those of the scope 2 tables: `60s` for memory, CPU and temperature, `5min` for filesystems, `15min` for inventory and exports, `6h` for SMART, SnapRAID and packages.
  Answer: those of the scope 2 tables: `60s` for memory, CPU and temperature, `5min` for filesystems, `15min` for inventory and exports, `6h` for SMART, SnapRAID and packages. (default applied automatically)
- Q30 — The latest version where no package manager on the target knows it: the operating-system release, the OpenWrt firmware, every package of an rpm host.
  Default: not provided in this version, and each README says so. A module run by an executor on the target reaches no internet (ADR 0038); a source for these is a later decision of the maintainer (O10 covers series; ADR 0028 says each collector fetches the latest version of its own product).
  Answer: not provided in this version, and each README says so. A module run by an executor on the target reaches no internet (ADR 0038); a source for these is a later decision of the maintainer (O10 covers series; ADR 0028 says each collector fetches the latest version of its own product). (default applied automatically)
- Q31 — Services of these hosts (the OpenMediaVault web interface, the NFS server unit) and their administration page (ADR 0020).
  Default: not emitted in this version: an earlier version of this spec emitted none either, the web interface's port is not readable without root (`collectors-v1-targets.md` §3.2), and the user can declare the address (ADR 0020).
  Answer: not emitted in this version: an earlier version of this spec emitted none either, the web interface's port is not readable without root (`collectors-v1-targets.md` §3.2), and the user can declare the address (ADR 0020). (default applied automatically)
