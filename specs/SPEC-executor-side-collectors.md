# SPEC — First executor-side collector modules (generic Linux host, NFS server, OpenMediaVault with SnapRAID, OpenWrt) run by the shell executor
Status: PROPOSED
Blocking questions: none
Files scope: modules/linux_host/**, modules/nfs_server/**, modules/openmediavault/**, modules/openwrt/**, tools/modules/**
Depends on: SPEC-module-runtime, SPEC-shell-executor
Priority: 7

## Context

- **What the ADRs decide (all Accepted).**
  - ADR 0002: the core knows no service, so everything specific is a module. "A source that cannot be reached is never confused with 'nothing to report'". Drift 2 is "a network file share (e.g. an NFS export) still open to a machine that no longer needs it". Drift 4 is "the root filesystem of a remote server filling up". Consequence: "The core contains no code specific to any service."
  - ADR 0003: "not provided" is a normal state.
  - ADR 0004:
    - a third party can add a module "without recompiling";
    - "Shipped modules and third-party modules have **the same format**";
    - "No module ever names another module";
    - the manifest declares everything the module touches;
    - "Shipped modules get no privilege that third-party modules lack."
  - ADR 0006 and ADR 0019: every entity has a coverage degree.
  - ADR 0008: the core asks and the target decides. The executor runs under a dedicated unprivileged account, and each privilege is an explicit grant. The default posture is observation only.
  - ADR 0011: the base level runs a command, reads a file and extracts a field. SSH is the reference transport.
  - ADR 0013, ADR 0016 and ADR 0021:
    - offline build in Docker with `--network none`;
    - images pinned by digest;
    - few dependencies;
    - `unsafe` denied;
    - `[patch]` and `[replace]` refused in the audit.
  - ADR 0017: the core sends only a collection name and typed parameters. The local policy maps the name to an argv, a file read and an extraction. An unknown name is refused.
  - ADR 0022: the manifest declares the module's named collections and what each one returns.
  - ADR 0025:
    - policies and manifests can be written in YAML or JSON, but what reaches a target is JSON;
    - the user pastes a command at each module installation;
    - the mandatory base is named collection, file read and simple extraction;
    - there are four executor extractors (whole output, line, field, key=value), and the core extracts everything else.
  - ADR 0026:
    - OpenMediaVault is read "by an executor on the NAS over SSH, under an unprivileged account … sudo is limited to exact commands (`smartctl`, `snapraid`)";
    - a generic Linux host module covers "CPU, memory, disks, temperature and package versions";
    - "SnapRAID is not backup": it is shown as "parity only", and a pool protected only by SnapRAID still counts as not backed up;
    - the OpenMediaVault RPC API is not used;
    - applications installed outside packages are read through each application's own API, one module per application. The first ones are Lidarr, Navidrome and slskd (ADR 0035); they are specified in SPEC-application-modules, not here.
  - ADR 0027:
    - drift 2: when the user has declared which clients need a share, any difference is an alert; otherwise a retired, unreachable or unknown client is a warning, and no observed use is information;
    - root reads go through sudo rules limited to exact commands;
    - "NFSv4 clients are not read";
    - "A SnapRAID older than version 14 reports its status as 'unknown'".
  - ADR 0028:
    - every string read from equipment is wrapped in an envelope with a `provenance` field;
    - measures use dotted names and a closed list of UCUM units, and the core converts units;
    - "Memory used = total − available";
    - "Sensor channels reported in millivolts are 'not provided'";
    - a value that is not provided is absent, and its dotted path is listed in `not_provided`;
    - each module declares the coverage degree it brings;
    - "each collector fetches the latest version of its own product", and the internet access this needs is made visible;
    - for a distribution package, "same channel" is the repository the package comes from.
  - ADR 0029: on OpenWrt, "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router."
- **ADR 0030 and ADR 0031 (Accepted, 10 December 2026).**
  1. A module is a directory. It holds a declarative manifest, which is enough for the simple cases, and a JavaScript script for what the manifest cannot express. The script runs in QuickJS, embedded in the core. Tests are written in JavaScript.
  2. Shipped modules are written exactly like third-party ones. There is no Rust code per module.
  3. The engine is bounded: a memory limit, a maximum time per script, and no access to the system.
  4. The core stays agnostic: the names of what a module reports are declared by its manifest, never fixed in the core.
  5. YAML manifests are read with `yaml-rust2` (ADR 0031).
- **ADR 0032 and ADR 0035 (Accepted, 10 December 2026).**
  - ADR 0032: a script may request the collections its own manifest declares, through a host function. Each request still goes through the executor and its local policy, so the target still decides (ADR 0008, ADR 0017). This spec uses the host request function of SPEC-module-runtime, `host.collect(name, parameters)`. An earlier version of this spec was blocked on that point.
  - ADR 0032 also says what ADR 0011's "no language is imposed" covers: executors, and the part of a module that runs on a target. On the core side a module is a manifest plus JavaScript.
  - ADR 0035: the pasted command of ADR 0025 and ADR 0029 concerns targets that run an executor. The four modules of this spec are all read through an executor on the target, so each has a policy fragment that the pasted command installs.
- **Specs this one builds on (drafts, not yet in `specs/`):**
  - `SPEC-module-runtime` (Priority 5, drafted) delivers four things: the loader, the declarative mapping forms of the manifest, the script host API, and the test subcommand (`portulan module test <dir>`, tests in `tests/*.test.js`, recorded answers in `testdata/`). This spec refers to them **by role only**. Everything it assumes about them is listed under Risks.
  - `SPEC-shell-executor` delivers:
    - `executors/shell/executor.sh`;
    - the policy format: `policy_version` `"0.1"`, `capabilities` of `kind: collect`, `params` typed `integer` or `string` with a pattern, `steps` `run` (argv) and `read_file` (optional glob), the extractors `whole` / `line` / `field` / `key_value`, `limits.max_output_bytes`, `limits.timeout_s`, `log`;
    - the codes `policy.action_not_permitted`, `policy.param_invalid`, `protocol.malformed`, `executor.policy_unavailable` and `executor.policy_invalid`;
    - the result fields `items`, `exit_code` (`127` for a missing command, `null` for `read_file`), `truncated` and `timed_out`;
    - the image digests in `executors/shell/tests/images.env`;
    - the container confinement flags;
    - the strict host verifier, run with `python3 -I`.
  - `SPEC-core-model-and-collector-output`, through SPEC-module-runtime, delivers the output contract that mapping output must satisfy:
    - the envelope `{"untrusted_text", "provenance"}`, with `provenance` defaulting to `{module, collection}`;
    - the coverage wire values (`module_in_read` and the others);
    - the measure-name grammar;
    - the closed unit list (`By`, `KiBy`, `mCel`, `Cel`, `s`, `%`, `1` and the others);
    - per-entity and per-software-item `not_provided` relative paths, including `measures.<name>`;
    - the software `level` values;
    - strict rejection of unknown fields;
    - **what is not a number**: *states* (one typed value on an entity: boolean, word, text or timestamp), *records* (rows of a dataset the module declares, each field typed) and *links*. Every such name is declared in the module's manifest (`returns`); none is fixed in the core. This is what an earlier version of this spec called "facts" and had no way to carry (Q4, now answered).
- **Proposals this spec draws on (not decisions).**
  - `docs/drafts/contract.md` is PROPOSED. Its §5.6 gives a policy shape with `grants`.
  - `docs/drafts/collectors-v1.md` §4 (OpenWrt) and `docs/drafts/collectors-v1-targets.md` §3–§4 (OMV, SnapRAID, NFS) list candidate files and argv. Many of them are marked UNVERIFIED: file modes, whether commands run unprivileged, ubus access for a non-root account, and how sudoers handles `>&1`.
- **Prototype facts** (`prototypes/shell-executor/`, untracked):
  - the prototype passed on `busybox@sha256:a7dbc319…`, `openwrt/rootfs@sha256:a44cce5d…` (x86-64-23.05.5) and `node@sha256:be979e55…` (Debian 12 slim, dash), each run with `--network none`, uid 1000, a read-only root and all capabilities dropped;
  - `timeout(1)` is absent from the OpenWrt image;
  - no image contains `sudo`.
- **Current repository state, from reading it:**
  - there is no `modules/`, no `executors/` and no `tools/modules/`;
  - `tools/supply-chain/container/run.sh` (build mode) runs the probe, the audit, clippy, build and `cargo test` on a read-only `/src`;
  - `docs/open-questions.md` keeps U3, U4 and U9 as Unverified, and O15 (temperature sources) as Open;
  - `tools/supply-chain/check-all.sh` function `ac15` fails if the root build log contains the string `fixture`. Recorded answers live under `testdata/`, and no path or test name of this spec contains that word.

## Scope

1. Four modules, one directory each, written exactly as a third-party module would be (ADR 0004, ADR 0030):
   - `modules/linux_host/`: CPU, memory, disks and the root filesystem, temperature, package versions.
   - `modules/nfs_server/`: exports and allowed clients from `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`.
   - `modules/openmediavault/`: the OMV version; SMART through `smartctl`; SnapRAID status through `snapraid`, with an exact sudo rule for each. The SnapRAID version is read without sudo (Q7).
   - `modules/openwrt/`: `ubus` board and system information, `opkg` installed packages, board and release files.
2. Each module directory holds:
   - (a) a manifest, in the format SPEC-module-runtime fixes (`manifest.yaml`). It declares the named collections with their request (`read_file` or `run`) and typed parameters, what each returns (`returns`: measures, states with their type and words, datasets with their fields, link types, identifier schemes, software levels), `touches`, the coverage degree, and the declarative mappings.
   - (b) at most one JavaScript mapping script, for what the declarative forms cannot express;
   - (c) the policy fragment that the pasted enrolment command installs, with its `grants`. For OpenMediaVault, the grants include the exact sudoers lines.
   - (d) recorded answers of the executor under `testdata/`, each one marked as synthetic or captured;
   - (e) JavaScript tests, run offline by the runtime's test subcommand.
3. **Collections the script requests (ADR 0032).** A reading starts with one collection that the core runs. Its script requests the other collections of the same manifest through `host.collect(name, parameters)`. Collection names below are working names; the file paths and argv are those of Q6, Q7, Q13, Q14, Q15 and Q23.

   | Module | Collection the core runs | Collections the script requests |
   |---|---|---|
   | every module except `openwrt` | each one below | `machine_id`, `hostname` (no parameter), to identify the equipment (Q23) |
   | linux_host | `memory`, `filesystems`, `load`, `block_devices`, `packages` | only the two above |
   | linux_host | `temperature` (the `temp*_input` channels and the thermal zones) | `hwmon_names` (no parameter), to tell a millivolt channel apart (Q14) |
   | nfs_server | `exports_configured`, `exports_effective` | only the two above |
   | openmediavault | `omv_version` | only the two above |
   | openmediavault | `smart` (the list of block devices) | per disk: `smart_disk {disk}` |
   | openmediavault | `snapraid` (the list of SnapRAID configuration files) | `snapraid_version`; then, only when the version is 14 or later, per configuration: `snapraid_status {conf}` |
   | openwrt | `system_info`, `packages` | `system_board` (no parameter), for the host name (Q23) |
   | openwrt | `system_board` | none |

   | Parameter | Type | Pattern |
   |---|---|---|
   | `disk` | string | the disk pattern of Q6 |
   | `conf` | string | the configuration pattern of Q7 |

   The executor's policy checks each parameter against its pattern, and the sudoers lines expanded at enrolment (Q5) decide which values root will run. A disk or a configuration that appeared after enrolment is refused by sudo: its record says the health was not read, and it is never reported as healthy or failed.
4. **Inputs for the drifts, and no rule.** These modules deliver what ADR 0027's drifts read: the exports and their allowed clients (drift 2), the usage of `/` (drift 4), and the "parity only" protection of a SnapRAID array (drift 3 at pool level). The rules, their thresholds and their evaluation belong to a drift-evaluation specification that is not written yet (`docs/open-questions.md`, O22).
5. One executor-matrix test under `tools/modules/`. It runs the unmodified shell executor against each module's fragment in the pinned busybox, dash and OpenWrt images, with `--network none`. It touches no live device.

## Acceptance criteria

**Shared definitions.**
- `<base>` is the commit the Builder starts from. `<name>` ranges over `linux_host`, `nfs_server`, `openmediavault` and `openwrt`.
- `<module-tests>` is the runtime's test subcommand, run on every `modules/<name>/` inside the offline build container (no network), through the entry point Q26 settles.
- "Test `X` of `<name>` passes" means three things:
  - `<module-tests>` reports the JavaScript test named `X` in `modules/<name>/` as passed;
  - it reports no failed test for that module;
  - it reports no skipped test for that module.
- `<matrix>` is the executor-matrix command (Q19).
- Every check below runs with no network and no live device.

**Layout and module format**

- [ ] AC1 — **Layout.** Each `modules/<name>/` contains:
  - the manifest (Q3);
  - the policy fragment `policy-fragment.json`;
  - `testdata/`, with its index (Q20);
  - the JavaScript tests, where the runtime's test subcommand reads them;
  - at most one `.js` mapping script.

  The following command prints nothing: `find modules -name '*.rs' -o -name Cargo.toml -o -name build.rs`. `git diff <base> -- Cargo.toml Cargo.lock core/ executors/` is empty.
- [ ] AC2 — **Loaded like a third-party module** (ADR 0004).
  - The runtime's loader accepts each `modules/<name>/`.
  - Each module directory, copied alone into an empty directory outside the repository and given to the test subcommand there, gives the same list of passed tests as in place.
  - For each module, `grep -rn` of the names of the other three modules over its directory finds nothing.
- [ ] AC3 — **Manifest content.** Test `manifest_is_complete` of each `<name>` passes. It checks that the manifest declares:
  - the module name (Q1) and the version;
  - `capability: base` on every collection;
  - one entry per named collection, those the script requests included (Scope 3), each with its typed parameters. Each entry says in `returns` what the collection gives: measures with names in the core's measure-name grammar and units from its closed list, software levels, states (type, and words for a `word`), datasets with their fields, link types and identifier schemes;
  - `touches`: the files read and the argv run. Sudo rules have no key in the runtime's `touches` (`files_read`, `commands_run`, `http`, `credentials`): see Q28 and SPEC-module-runtime Q23, which proposes `touches.installs`;
  - the coverage degree the module brings (Q22).
- [ ] AC4 — **Manifest and fragment agree.** Test `manifest_and_fragment_agree` of each `<name>` passes. It checks three things:
  - the set of collection names in the manifest equals the set of capability names in the fragment;
  - every `read_file` path or glob and every `run` argv in the fragment appears in the manifest's `touches`;
  - every grant in the fragment appears in what the manifest declares (Q28).

**Policy fragments**

- [ ] AC5 — **Base level only, observation only.** Test `fragment_is_base_level` of each `<name>` passes. It checks that:
  - the fragment follows SPEC-shell-executor's capability format;
  - every capability is `kind: collect`;
  - every step is either `run`, with a JSON array of strings and never a single string, or `read_file`;
  - every extractor is `whole`, `line`, `field` or `key_value`;
  - there is no `act`, `script`, `http` or `stream`.
- [ ] AC6 — **Typed parameters.** Test `params_are_anchored` of each `<name>` passes. It checks that:
  - every parameter has a type;
  - every `string` parameter has a pattern anchored with `^` and `$`;
  - no pattern accepts any of these hostile values: `-x`, `../etc/shadow`, `/dev/sda;id`, `$(id)`, a value that contains a newline, and a 300-byte value;
  - every recorded value used for a parameter is accepted.
- [ ] AC7 — **Exact sudoers lines (OpenMediaVault).** The fragment's grants contain only sudoers lines (Q5–Q7).
  - Test `omv_sudoers_lines_are_exact` passes. After expansion with the recorded values, it checks every line:
    - (a) the line grants only to the executor account, and runs as root;
    - (b) its command is the absolute path of `smartctl` or `snapraid`, followed by a complete, fixed argument list;
    - (c) it contains no `*`, `?`, `[` or `!`, no `ALL` in the command field, no `sudoedit`, and no tag other than `NOPASSWD`. `SETENV` in particular is refused;
    - (d) the number of lines equals the number of expanded values.
  - Test `omv_policy_argv_matches_sudoers` passes. It checks that every `run` step that uses sudo starts with `sudo -n`. After substitution with the same recorded value, the rest of its argv equals one expanded sudoers command byte for byte.
- [ ] AC8 — **No other privilege.** Test `grants_are_minimal` of each `<name>` passes. It checks that:
  - the `linux_host` and `nfs_server` fragments have empty `grants`;
  - the `openwrt` fragment has no sudo line, and its only grants are those of Q17 and Q18.

**Mappings** (each test feeds recorded executor results to the module's mapping, declarative and script, through the runtime's test subcommand)

- [ ] AC9 — **Generic Linux host.** These tests of `linux_host` pass:
  - `memory_used_is_total_minus_available`. From a recorded `/proc/meminfo`:
    - `memory.total` is `MemTotal`;
    - `memory.used` is `MemTotal` − `MemAvailable`;
    - both are in `KiBy`.

    If `MemAvailable` is missing, `memory.used` is absent and `measures.memory.used` is in `not_provided`.
  - `root_filesystem_from_df`: a recorded `df -P -k` yields `filesystem.size` and `filesystem.used` in `KiBy`, for the component `/` and for every other mount point (Q13).
  - `temperature_millidegrees`: a `temp1_input` of `47500` is emitted as `temperature` with value `47500` and unit `mCel`. The core's conversion turns this into 47.5 Cel.
  - `millivolt_channel_not_provided`: a channel identified as millivolt (Q14) yields no temperature value, and its path is listed in `not_provided`.
  - `cpu_load_and_utilisation`: a recorded `/proc/loadavg` yields the load measures of Q12, and `measures.cpu.utilisation` is listed in `not_provided`.
  - `package_versions_dpkg`: a recorded `dpkg-query` yields one `package`-level software item per package, with `installed.version` set (Q10).
  - `block_devices_listed`: a recorded `/sys/block` yields one record per device, in a dataset the module declares, with its size as a `quantity`.
- [ ] AC10 — **NFS server** (inputs of drift 2, ADR 0027). These tests of `nfs_server` pass:
  - `exports_parsed`: a recorded `/etc/exports` with comments, continuation lines and several clients per line yields one record per export path and client, in a dataset the module declares. Its fields are the path (text), the client (text), the client's kind (a declared word among host, network, wildcard, netgroup and anonymous) and the option list (text).
  - `exports_d_included`: only the `*.exports` files under `/etc/exports.d/` are taken into account.
  - `configured_vs_effective`: a recorded `etab` that differs from `/etc/exports` yields both lists, as two declared datasets (configured, effective).
  - `empty_is_not_missing`:
    - an empty `/etc/exports` yields no record, and a boolean state the module declares says the source was read (SPEC-core-model-and-collector-output Q14);
    - a missing or unreadable file ends in the runtime's failure outcome for that collection. It never yields an empty list, and never "nothing to report".
  - `no_nfsv4_client_read`: no capability in the fragment reads anything under `/proc/fs/nfsd/`.
- [ ] AC11 — **OpenMediaVault and SnapRAID.** These tests of `openmediavault` pass:
  - `omv_version`: the OMV version is read from its recorded answer (level: Q24).
  - `smart_ata_and_nvme`: a recorded ATA answer and a recorded NVMe answer of `smartctl --json` each yield one disk record whose health field is a declared word.
  - `smart_standby_not_failed`: a recorded answer with `exit_code` 2 for a disk in standby never yields the word for "failed": the health is given as not read.
  - `snapraid_below_14_unknown`: recorded versions 12.4 and 13.x yield the SnapRAID status state with the declared word `unknown` (ADR 0027), and the status output is not parsed.
  - `snapraid_14_tags`: a recorded answer of version 14 or later yields the tags of Q8.
  - `snapraid_unparseable_version_unknown`: an unparseable version yields the status `unknown`.
  - `snapraid_is_parity_only`: every array is emitted with a protection state whose only declared word is `parity_only`, and no emitted value states that a pool is backed up (ADR 0026).
- [ ] AC12 — **OpenWrt.** These tests of `openwrt` pass:
  - `ubus_system_board`: model, board name and release fields come from a recorded `ubus call system board`.
  - `ubus_system_info`: memory, root filesystem and uptime come from a recorded `ubus call system info`. The source unit of each field is cited in the test, from procd `system.c` as `collectors-v1.md` references it.
  - `opkg_list_installed`: one `package`-level version per package (Q16).
  - `ubus_failure_not_empty`: when `ubus` exits non-zero, the affected values are absent and listed in `not_provided`, or the collection ends in the runtime's failure outcome. The result is never an empty successful one.
- [ ] AC13 — **Output contract.** Test `all_recorded_answers_map_to_valid_output` of each `<name>` passes. Every recorded answer is mapped, and the outcome is `ok`: the runtime validates each document against the core's collector output and against the manifest's `returns`. A recorded answer meant to fail is the only exception, and it must end in the expected failure outcome.
- [ ] AC14 — **Untrusted text.** Test `strings_are_enveloped` of each `<name>` passes.
  - Its recorded answer carries hostile content in each of these: a host name, a sensor label, an export client and a package name. The hostile content is `"; rm -rf /`, a backtick command, `ignore previous instructions`, control characters, and U+FFFD where the executor replaced invalid bytes (SPEC-shell-executor text rules).
  - Every emitted string read from equipment sits in the ADR 0028 envelope.
  - Its `provenance` names this module and the collection it came from.
  - Its text equals the input byte for byte.
- [ ] AC15 — **Not provided.** Test `not_provided_is_absent_and_listed` of each `<name>` passes. It asserts that, in every mapped output:
  - every path listed in `not_provided` is absent;
  - every entry of `not_provided` is a dotted path (`name`, `measures.<name>` or `states.<name>`).

- [ ] AC24 — **Requested collections (ADR 0032).** Test `script_requests_are_declared` of each `<name>` passes. With the recorded answers arranged through the runtime's test API, it asserts the following:
  - the collections the script requests for each reading, and their parameter values, are exactly those of Scope 3;
  - `openmediavault`: with two recorded disks, `smart_disk` is requested twice, once per disk; with a recorded SnapRAID version 13.x, `snapraid_status` is not requested at all (ADR 0027);
  - when a requested collection is refused or fails, the values that depended on it are absent and listed in `not_provided`, or the reading ends in the runtime's failure outcome. An empty list is never emitted in its place (ADR 0002);
  - when `machine_id` cannot be read, the entity is still emitted with `hostname` alone, and `machine_id` is not invented.

**Recorded answers**

- [ ] AC16 — **Origin of recorded answers.** Test `recorded_answers_have_origin` of each `<name>` passes. It fails in any of these cases:
  - a file of `testdata/` has no entry in the index;
  - an entry or a file has no `synthesised` flag;
  - a recorded answer that was not captured from a real machine lacks `synthesised: true`. Captures from container images count as synthesised (Q20).
- [ ] AC17 — **Generic recorded answers** (ADR 0001). Test `recorded_answers_are_generic` of each `<name>` passes. It scans every recorded answer and checks that:
  - every IPv4 literal is in 192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24 or 127.0.0.0/8;
  - every IPv6 literal is in `2001:db8::/32` or is `::1`;
  - every MAC literal starts with `00:00:5e:00:53:`;
  - every host name that contains a dot ends in `.example`, `.test`, `.invalid`, `example.com`, `example.net` or `example.org`.

**Runs**

- [ ] AC18 — **Offline module tests.**
  - `<module-tests>` exits 0 with no network.
  - Its report lists every test named in AC3–AC17 and AC24 as passed for each module it applies to, with no failed test and no skipped test.
  - `bash tools/supply-chain/build.sh` still exits 0, and its log shows `isolation probe: PASS` and `audit: PASS`.
- [ ] AC19 — **Executor matrix.** `<matrix>` runs the unmodified `executors/shell/executor.sh` over 4 modules × 3 images (busybox, dash, openwrt), at the digests in `executors/shell/tests/images.env`. For each run:
  - (a) the policy is the module's fragment, completed with the policy header SPEC-shell-executor documents (`policy_version`, `limits`, `log`), and it is mounted read-only;
  - (b) `hello` answers with `policy.state` `ok`;
  - (c) each capability, called with valid parameters, answers `collected`. It never answers `refused`. Where the command is absent, the result is `exit_code` 127;
  - (d) an unknown collection name answers `policy.action_not_permitted`;
  - (e) each hostile value of AC6 answers `policy.param_invalid`, and no command runs;
  - (f) a `read_file` collection whose recorded content is bind-mounted read-only at its absolute path returns that content, under the executor's text rules;
  - (g) every response line passes SPEC-shell-executor's strict host verifier.

  The command prints one `PASS` or `FAIL` line per module × image, and exits 0 only if all 12 pass.
- [ ] AC20 — **Real container capture.**
  - In the dash (Debian 12) image, the `linux_host` package-version collection answers `collected`, with `exit_code` 0, `truncated` `false`, and at least one line.
  - `<matrix>` saves that answer outside the repository tree.
  - Given that saved answer, the runtime's test subcommand (or its role for mapping one recorded result) yields at least one package version through the `linux_host` mapping.
- [ ] AC21 — **Isolation of the matrix.** Every `docker run` under `tools/modules/` carries:
  - `--network none` and `--pull never`;
  - an image referenced as `@sha256:` followed by 64 hex characters;
  - `--user 1000:1000 --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m --pids-limit 256`;
  - only read-only mounts.

  No script under `tools/modules/` contains `docker pull`, `docker build`, `curl`, `wget`, `ssh`, `scp` or a host name. A `grep` over `tools/modules/` shows each of these points.

**Hygiene**

- [ ] AC22 — **Scope and decisions untouched.**
  - `git diff --name-only <base>` lists only paths that match the Files scope.
  - Nothing changes in any of these: `CLAUDE.md`, `docs/adr/`, `docs/open-questions.md`, `docs/drafts/`, `Cargo.toml`, `Cargo.lock`, `core/`, `executors/`, `tools/supply-chain/`.
  - No file under `core/` contains a module name of this spec.
- [ ] AC23 — **Committed.** At hand-back, `git status --porcelain` in the Builder's worktree is empty, and the HEAD of its `factory/<slug>` branch contains every change.

## Out of scope

- The module runtime itself: the loader, the engine and its bounds, the declarative mapping forms, the host API, and the test subcommand (SPEC-module-runtime). Any Rust code or Cargo change.
- Drift rules and their evaluation (ADR 0027; `docs/open-questions.md`, O22). No specification covers them yet. These modules supply inputs only: exports, allowed clients, root filesystem usage, "parity only". No rule, no threshold and no shared "common" name is delivered here.
- Application modules for applications installed outside packages (ADR 0026, ADR 0035): see SPEC-application-modules.
- Fetching the latest version of each product, unless the maintainer answers Q11 otherwise. ADR 0028 requires it of each collector; leaving it out is a gap this spec declares, not a decision.
- The enrolment command itself: account creation, executor installation, printing the host key (ADR 0029 pinning). This spec delivers only the fragment that the command installs.
- Any test on a live device or over a real SSH or Dropbear session, including the ADR 0029 live test of the OpenWrt account and U4.
- Excluded reads:
  - NFSv4 client state (ADR 0027);
  - running `exportfs`;
  - `snapraid diff` and `snapraid smart`;
  - the SnapRAID Daemon;
  - SMART on the generic Linux host (Q9).
- Proxmox Backup Server, OPNsense, Proxmox VE and HTTP collections (ADR 0023).
- Any change to `executors/shell` or its test bench.

## Risks

- **Assumptions about SPEC-module-runtime.** This spec assumes the runtime provides each of the following. If one differs, AC1–AC4, AC9–AC18 and AC20 change:
  - a loader that takes a module directory with a manifest and at most one script;
  - declarative mapping forms in the manifest;
  - scripts that receive one collection's `collected` result (`items`, `exit_code`, `truncated`, `timed_out`) and return output data, with no state kept between calls (its AC16);
  - the host request function `host.collect(name, parameters)` (ADR 0032), which returns the requested collection's result in the same form, a refusal included, and a test API that can arrange the answer of each requested collection per parameter value;
  - a failure outcome that a mapping can end in for a collection;
  - a test subcommand that:
    - runs JavaScript tests per module, offline;
    - reports each test by name as passed, failed or skipped;
    - gives the tests read access to the module's own manifest, fragment and `testdata/` list as data. **It does not**: its test API is closed to `collect`, `equal`, `assert` and `fail` (Q25);
    - validates mapping output against the core's collector-output contract;
    - can map one recorded result given from outside (AC20).
- **Assumptions about SPEC-core-model-and-collector-output** (PROPOSED):
  - the envelope and its `provenance` content (default: `module` and `collection` only, with unknown fields rejected, so no file path or argv can be added);
  - the unit list, including `KiBy` and `mCel`;
  - the `not_provided` paths;
  - the software levels.

  That spec now carries what is not a number as states, records and links (Q4). A record cannot be listed in `not_provided`; whether a record field may be absent ("health not read") is a request to that spec.
- **Stateless scripts and CPU.** A script with no state cannot compute utilisation from two `/proc/stat` samples. `cpu.utilisation` stays not provided until the runtime or the core offers a rate (Q12).
- **Patterns run on two regex engines.** The executor applies patterns with `grep -E` (POSIX ERE). The JavaScript tests apply them with QuickJS `RegExp`. A pattern whose meaning differs between the two can pass AC6 and fail AC19 (e). Patterns must stay within the common subset (anchors, bracket classes, `{m,n}`, `|`), and AC19 (e) is the authority.
- **Engine bounds versus large outputs.** A full package list may approach the engine's memory or time bound, as well as the executor's 64 KiB default cap (Q21).
- **Sudoers exactness versus parameters.**
  - A disk or SnapRAID configuration passed as a parameter cannot be covered by one exact sudoers line, and a wildcard would break "exact commands".
  - With one line per value, expanded at enrolment, a new disk needs a re-pasted command.
  - Whether sudoers accepts the literal argument `>&1` without escaping is UNVERIFIED.
  - No pinned image has `sudo` or `visudo`, so the lines are checked lexically only (AC7), never by `visudo -c`.
- **Paths, units and privileges are UNVERIFIED on real systems:**
  - the paths of `smartctl` and `snapraid` on OMV;
  - the modes of `/etc/exports`, `/var/lib/nfs/etab` and the hwmon files;
  - whether `snapraid --version` and `dpkg-query` run without root;
  - the format of the ubusd ACL file, and whether a non-root account can call `ubus` (Q17);
  - the `kB` of `/proc/meminfo` meaning KiB (general knowledge).
- **Every recorded answer is synthetic.** Real output formats may differ: SnapRAID tags below 14, smartctl JSON across versions, `ubus` field names across OpenWrt releases.
- **The images do not represent the targets.**
  - The OpenWrt image is 23.05.5, which uses `opkg`. From 25.12 on, releases use `apk` (`collectors-v1.md` §4.2, from source).
  - `sudo`, `smartctl`, `snapraid`, and a working `ubus` are absent from the images. The matrix therefore proves policy handling and file reads, not the commands themselves.
- **The millivolt rule has no settled identification method** (Q14). A wrong rule either drops real temperatures or reports voltages as temperatures.
- **No `timeout(1)` on OpenWrt.** SPEC-shell-executor's own deadline is relied on. A grandchild that keeps the output open can still delay the answer.

## Open questions

- Q1 — Module names.
  Default: `linux_host`, `nfs_server`, `openmediavault` and `openwrt`. The directory name is the module name, in the grammar SPEC-module-runtime fixes (`[a-z][a-z0-9_]*`: no hyphen, no dot). There is no `portulan.` prefix: a reserved prefix would be a mark only shipped modules carry (ADR 0004).
- Q2 — Are OpenMediaVault and SnapRAID one module or two? Options:
  - (a) one module, `openmediavault`, with the SnapRAID collections inside;
  - (b) two modules, `openmediavault` and `snapraid`.

  Default: (a). The need groups them, and SnapRAID is read here only through the OMV access path of ADR 0026.
- Q3 — File format of the manifest and the fragment.
  - *Manifest: answered* by SPEC-module-runtime and ADR 0031: `manifest.yaml`, with the keys that spec fixes.
  - *Fragment: open.* SPEC-module-runtime puts "generating the target's policy from the manifest" out of its scope, and SPEC-shell-executor puts privilege grants (sudo rules) out of its own. No specification owns the fragment or `grants`.

  Default: the fragment is `policy-fragment.json`, in SPEC-shell-executor's capability format, plus a `grants` list as in contract §5.6 (PROPOSED). What reaches the target is JSON (ADR 0025). Any field invented here is listed in the delivery report as an invention. If a later specification generates the policy from the manifest, the hand-written fragment goes away and AC4 becomes its test.
- Q4 — How are values that are neither measures nor software items carried? *(Answered by the revised SPEC-core-model-and-collector-output, scope 3a to 3c; no longer blocking.)* They are states, records and links whose names each module declares in its manifest:
  - exports and their clients: records (AC10);
  - configured versus effective exports: two datasets;
  - a disk's SMART health: a `word` field of a disk record;
  - the SnapRAID status: a `word` state, with `unknown` among its words; its tags: record fields or states;
  - the protection "parity only": a `word` state.

  The names are the module's own. Which names several modules must share for a drift rule is for the drift-evaluation specification (O22).
- Q5 — The executor account and the sudoers file.

  Default:
  - the account is `portulan`;
  - the file is `/etc/sudoers.d/portulan-openmediavault`, mode 0440;
  - each line has the form `portulan ALL=(root) NOPASSWD: <absolute path> <fixed arguments>`;
  - lines are expanded at enrolment, one per concrete disk or array configuration, never with a wildcard.
- Q6 — The exact `smartctl` command.

  Default: `/usr/sbin/smartctl --json -H -A -n standby /dev/<disk>`, with the disk pattern `^/dev/(sd[a-z]{1,2}|nvme[0-9]+n[0-9]+)$` (`collectors-v1-targets.md` §3.2). The path is UNVERIFIED on OMV.
- Q7 — The exact `snapraid` commands.

  Default:
  - status: `/usr/bin/snapraid --conf <conf> --log >&1 status`, through sudo, with the configuration pattern `^/etc/snapraid/omv-snapraid-[0-9a-f-]{36}\.conf$`;
  - version: `/usr/bin/snapraid --version`, run without sudo. If it fails unprivileged, the version is unknown, and so is the status.
- Q8 — Which SnapRAID tags are mapped for version 14 and later?

  Default: `summary:exit`, `content_info:block_unsynced`, `content_info:block_bad` and `summary:scrub_oldest_days` (`collectors-v1-targets.md` §3.3). Other tags are ignored.
- Q9 — Does the generic Linux host read SMART? Options:
  - (a) no;
  - (b) yes, with its own sudo rule.

  Default: (a). ADR 0026 names the exact sudo commands for OpenMediaVault only. "Disks" on the generic host (ADR 0026) is then the list of block devices and their size, without health.
- Q10 — Package versions on a generic Linux host. Options:
  - (a) `dpkg-query -W -f=${Package}\t${Version}\n` only;
  - (b) also `apk` and `rpm`.

  Default: (a). OMV and the targets named so far are Debian-based. On other hosts, the collection ends in the runtime's failure outcome, never in an empty list. The channel of each package (ADR 0028: the repository it comes from) is not given by `dpkg-query`; it is listed as not provided unless Q11 adds a reading.
- Q11 — **For the maintainer.** The latest version (ADR 0028: "each collector fetches the latest version of its own product"). ADR 0028 is Accepted, so leaving it out is his call, not this spec's. Options:
  - (a) installed versions only in this spec, with a follow-up spec for the latest version;
  - (b) read a local package index where that has no side effect, for example OMV's `upgradeindex.json`.

  - (c) read what the host's own package manager already knows, without refreshing it (for example `apt-cache policy`, `opkg list-upgradable`): no internet access from the collector, but the answer is only as fresh as the host's last index update.

  Recommendation: (c) for packages, since it also gives the repository (the "same channel" of ADR 0028), and (a) for what (c) cannot give. Until he answers, the spec is written for (a): `latest.version` is listed in `not_provided` on every software item and no internet access is made. That leaves ADR 0028 unmet for these four modules.
- Q12 — The CPU measure, given that a script keeps no state between calls (SPEC-module-runtime AC16; ADR 0030 does not say it).

  Default:
  - `/proc/loadavg` gives `cpu.load_1m`, `cpu.load_5m` and `cpu.load_15m`, in unit `1`;
  - `measures.cpu.utilisation` is listed in `not_provided`.

  Computing utilisation from successive `/proc/stat` counters is a follow-up, and needs a runtime or core role for rates.
- Q13 — What "disks and root filesystem" covers.

  Default:
  - block devices come from `/sys/block/*/size` (512-byte sectors, emitted as `disk.size` in `By`), with `queue/rotational` and `removable`;
  - filesystem usage comes from `df -P -k`, which is POSIX and present in BusyBox;
  - every mount point is emitted, and `/` is the drift-4 component;
  - pseudo-filesystems are filtered by rules in the core, not by the module.
- Q14 — How is a millivolt hwmon channel identified (ADR 0028, contract C2.48)?

  Default:
  - the module holds a list of hwmon chip `name` values that report `temp*_input` in millivolts, each entry citing the kernel source it comes from;
  - if the Builder finds no citable entry, the list is empty, and a test-only chip name proves the mechanism;
  - `/sys/class/thermal` zones are always read as millidegrees.
- Q15 — Which NFS sources are read?

  Default:
  - only `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`;
  - no `exportfs` run, and no read under `/proc/fs/nfsd`;
  - if `etab` cannot be read, the effective exports are unknown, and the configured exports are still reported.
- Q16 — The OpenWrt package manager.

  Default: `opkg list-installed` only, as the need says. On releases that use `apk`, the collection ends in the runtime's failure outcome until a follow-up.
- Q17 — `ubus` access for the dedicated OpenWrt account (ADR 0029). Options:
  - (a) the fragment grants a ubusd ACL file limited to the `system` object's methods `board` and `info`;
  - (b) no ACL; if `ubus` fails, the values are not provided.

  Default: (a). The file is `/usr/share/acl.d/portulan.json`, for user `portulan`, and the manifest declares it (Q28). Its location and format are UNVERIFIED pending the ADR 0029 live test.
- Q18 — How the OpenWrt account survives upgrades (ADR 0029).

  Default: the fragment lists the paths that the enrolment command appends to `/etc/sysupgrade.conf`: the account's `.ssh/authorized_keys`, the policy and the ACL file. UNVERIFIED pending the ADR 0029 live test.
- Q19 — Location and form of `<matrix>`, and how `run` steps are exercised where commands are absent.

  Default:
  - `tools/modules/test-executor-matrix.sh`, in bash like `tools/supply-chain/`;
  - it reuses `executors/shell/tests/images.env` and SPEC-shell-executor's strict verifier, and adds no image;
  - an absent command must give `exit_code` 127 (AC19 (c));
  - `read_file` steps use recorded content bind-mounted read-only at the absolute path;
  - no stub binary is installed, so the matrix never fakes `sudo`, `smartctl`, `snapraid` or `ubus`.
- Q20 — Origin of recorded answers.

  Default: `modules/<name>/testdata/INDEX.json` lists each file of `testdata/` with the `synthesised` flag and `source` that the file itself carries in `about` (SPEC-module-runtime Q14). A capture from a container image counts as synthesised and records the image digest. In this cycle every recorded answer is synthesised.
- Q21 — Output beyond the executor's output cap, for example large package lists.

  Default:
  - if SPEC-shell-executor allows a per-capability `max_output_bytes`, the package collections raise it;
  - otherwise a result with `truncated: true` ends in the runtime's failure outcome for package versions, and is never presented as a complete list.
- Q22 — Which coverage degree do the modules declare (ADR 0019, ADR 0028)?

  Default: `module_in_read` for the equipment each module runs on. NFS export clients are emitted as untrusted strings with their kind, and no entity is created for them in this spec.
- Q23 — Which identifiers does each module emit for its equipment entity?

  Default:
  - `linux_host`, `nfs_server` and `openmediavault`: `machine_id` from `/etc/machine-id` and `hostname` from `/proc/sys/kernel/hostname`, both read without privilege and both enveloped, so that the core can merge the entities of modules running on the same host without any module naming another. These are two collections that each script requests next to its own (Scope 3);
  - `openwrt`: `hostname` from `ubus call system board`, with `machine_id` listed as absent where the file does not exist (UNVERIFIED on OpenWrt).
- Q24 — The software level of the OMV version and of the OpenWrt release (ADR 0003 levels). Options:
  - (a) OMV `application`, OpenWrt `firmware_os`;
  - (b) both `firmware_os`.

  Default: (a). OMV is installed as the `openmediavault` package on a Debian base (`collectors-v1-targets.md` §3), whereas the OpenWrt release is the router's firmware.
- Q25 — Where do the static checks run if the runtime's test host API cannot read a module's own manifest, fragment and `testdata/` list as data? The static checks are `manifest_is_complete`, `manifest_and_fragment_agree`, `fragment_is_base_level`, `params_are_anchored`, `omv_sudoers_lines_are_exact`, `omv_policy_argv_matches_sudoers`, `grants_are_minimal`, `recorded_answers_have_origin` and `recorded_answers_are_generic`. Options:
  - (a) they stay JavaScript tests, which needs SPEC-module-runtime to add read-only test functions (the loaded manifest, the files of the module directory);
  - (b) they move to `tools/modules/check-modules.sh`, with the same names, run offline.

  Default: (b). SPEC-module-runtime's test API, as written, does not allow (a). They keep the same names.
- Q26 — The entry point of `<module-tests>`. Options:
  - (a) the one SPEC-module-runtime wires into the offline build (`tools/supply-chain/build.sh`);
  - (b) `tools/modules/test-modules.sh`, which runs the built binary's test subcommand in the same offline container with `--network none`.

  Default: (a) if SPEC-module-runtime delivers it, otherwise (b). `tools/supply-chain/` is outside this spec's Files scope.
- Q27 — Readings that need a value from an earlier answer, or several results for one output. *(Answered by ADR 0032: a script may request the collections its manifest declares, through the host.)* Scope 3 gives, per module, the collection the core runs and the collections its script requests with `host.collect`, with their typed parameters. Sudoers lines expanded at enrolment (Q5) still fix which values root will run; the script only decides which values it asks for.
- Q28 — **Where does the manifest declare a privilege grant?** ADR 0004 requires the manifest to declare everything the module touches, and the user to see it before activating. ADR 0026 and ADR 0027 require exact sudo rules for `smartctl` and `snapraid`. SPEC-module-runtime's `touches` has `files_read`, `commands_run`, `http` and `credentials` (its Q23 proposes adding `installs`), and nothing yet for a sudo rule, a ubusd ACL file (Q17) or lines added to `/etc/sysupgrade.conf` (Q18). Options:
  - (a) SPEC-module-runtime adds a `touches` key for what the enrolment command installs on the target;
  - (b) a `commands_run` entry that starts with `sudo -n` is the declaration, and the README lists the sudoers lines.

  Recommendation: (a). A user must see a sudoers line or an ACL file before pasting the command, and (b) hides the ACL file and the upgrade list. The change is in SPEC-module-runtime.
