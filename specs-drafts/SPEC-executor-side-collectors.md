# SPEC — First executor-side collector modules (generic Linux host, NFS server, OpenMediaVault with SnapRAID, OpenWrt) run by the shell executor
Status: PROPOSED
Blocking questions: Q4
Files scope: modules/linux-host/**, modules/nfs-server/**, modules/openmediavault/**, modules/openwrt/**, tools/modules/**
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
    - "SnapRAID is not backup": it is shown as "parity only".
  - ADR 0027:
    - drift 2 uses the declared clients, or else clients that are retired, unreachable or unknown;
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
    - "each collector fetches the latest version of its own product".
  - ADR 0029: on OpenWrt, "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router."
- **Maintainer decision of 2026-12-10 (ADR 0030, pending; the main session writes it).**
  1. A module is a directory. It holds a manifest, with declarative mappings for the simple cases, and optionally one JavaScript script for what the manifest cannot express. The script runs in a QuickJS engine (crate `rquickjs`) embedded in the core. Recorded fixtures and tests are written in JavaScript and run offline by the test subcommand of the Portulan binary.
  2. Shipped modules are written exactly like third-party ones. There is no Rust code per module and no Cargo change for a module.
  3. The engine is bounded: memory, time, and no I/O. Scripts receive the executor's collected results and return data.

  This settles the former questions on where the mapping lives and how the core runs it without recompiling (ADR 0004).
- **Specs this one builds on (drafts, not yet in `specs/`):**
  - `SPEC-module-runtime` (Priority 5, being drafted in parallel) delivers four things: the loader, the declarative mapping forms of the manifest, the script host API, and the test subcommand. This spec refers to them **by role only**. Everything it assumes about them is listed under Risks.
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
    - strict rejection of unknown fields.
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
  - `docs/open-questions.md` keeps U3, U4 and U9 as Unverified, and O15 (temperature sources) as Open.

## Scope

1. Four modules, one directory each, written exactly as a third-party module would be (ADR 0004, ADR 0030):
   - `modules/linux-host/`: CPU, memory, disks and the root filesystem, temperature, package versions.
   - `modules/nfs-server/`: exports and allowed clients from `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`.
   - `modules/openmediavault/`: the OMV version; SMART through `smartctl`; SnapRAID status through `snapraid`, with an exact sudo rule for each. The SnapRAID version is read without sudo (Q7).
   - `modules/openwrt/`: `ubus` board and system information, `opkg` installed packages, board and release files.
2. Each module directory holds:
   - (a) a manifest. It declares the named collections and what each returns, `touches`, the coverage degree, and the declarative mappings in the forms SPEC-module-runtime defines.
   - (b) at most one JavaScript mapping script, for what the declarative forms cannot express;
   - (c) the policy fragment that the pasted enrolment command installs, with its `grants`. For OpenMediaVault, the grants include the exact sudoers lines.
   - (d) recorded fixtures of executor results, each one marked as synthetic or captured;
   - (e) JavaScript tests, run offline by the runtime's test subcommand.
3. One executor-matrix test under `tools/modules/`. It runs the unmodified shell executor against each module's fragment in the pinned busybox, dash and OpenWrt images, with `--network none`. It touches no live device.

## Acceptance criteria

**Shared definitions.**
- `<base>` is the commit the Builder starts from. `<name>` ranges over `linux-host`, `nfs-server`, `openmediavault` and `openwrt`.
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
  - `fixtures/`, with its provenance file (Q20);
  - the JavaScript tests, where the runtime's test subcommand reads them;
  - at most one `.js` mapping script.

  The following command prints nothing: `find modules -name '*.rs' -o -name Cargo.toml -o -name build.rs`. `git diff <base> -- Cargo.toml Cargo.lock core/ executors/` is empty.
- [ ] AC2 — **Loaded like a third-party module** (ADR 0004).
  - The runtime's loader accepts each `modules/<name>/`.
  - Each module directory, copied alone into an empty directory outside the repository and given to the test subcommand there, gives the same list of passed tests as in place.
  - For each module, `grep -rn` of the ids of the other three modules over its directory finds nothing.
- [ ] AC3 — **Manifest content.** Test `manifest_is_complete` of each `<name>` passes. It checks that the manifest declares:
  - the module id (Q1), the version, and the licence `AGPL-3.0-or-later`;
  - the executor requirement `base` only;
  - one entry per named collection. Each name has the form `<module id>/<collection>`. Each entry says what the collection returns: measures with names in the core's measure-name grammar and units from its closed list, software items, or the facts that Q4 settles;
  - `touches`: the files read, the argv run, and the privileges;
  - the coverage degree the module brings (Q22).
- [ ] AC4 — **Manifest and fragment agree.** Test `manifest_and_fragment_agree` of each `<name>` passes. It checks three things:
  - the set of collection names in the manifest equals the set of capability names in the fragment;
  - every `read_file` path or glob and every `run` argv in the fragment appears in the manifest's `touches`;
  - every grant in the fragment appears in the manifest's declared privileges.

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
  - every fixture value used for a parameter is accepted.
- [ ] AC7 — **Exact sudoers lines (OpenMediaVault).** The fragment's grants contain only sudoers lines (Q5–Q7).
  - Test `omv_sudoers_lines_are_exact` passes. After expansion with fixture values, it checks every line:
    - (a) the line grants only to the executor account, and runs as root;
    - (b) its command is the absolute path of `smartctl` or `snapraid`, followed by a complete, fixed argument list;
    - (c) it contains no `*`, `?`, `[` or `!`, no `ALL` in the command field, no `sudoedit`, and no tag other than `NOPASSWD`. `SETENV` in particular is refused;
    - (d) the number of lines equals the number of expanded values.
  - Test `omv_policy_argv_matches_sudoers` passes. It checks that every `run` step that uses sudo starts with `sudo -n`. After substitution with the same fixture value, the rest of its argv equals one expanded sudoers command byte for byte.
- [ ] AC8 — **No other privilege.** Test `grants_are_minimal` of each `<name>` passes. It checks that:
  - the `linux-host` and `nfs-server` fragments have empty `grants`;
  - the `openwrt` fragment has no sudo line, and its only grants are those of Q17 and Q18.

**Mappings** (each test feeds recorded executor results to the module's mapping, declarative and script, through the runtime's test subcommand)

- [ ] AC9 — **Generic Linux host.** These tests of `linux-host` pass:
  - `memory_used_is_total_minus_available`. From a `/proc/meminfo` fixture:
    - `memory.total` is `MemTotal`;
    - `memory.used` is `MemTotal` − `MemAvailable`;
    - both are in `KiBy`.

    If `MemAvailable` is missing, `memory.used` is absent and `measures.memory.used` is in `not_provided`.
  - `root_filesystem_from_df`: a `df -P -k` fixture yields `filesystem.size` and `filesystem.used` in `KiBy`, for the component `/` and for every other mount point (Q13).
  - `temperature_millidegrees`: a `temp1_input` of `47500` is emitted as `temperature` with value `47500` and unit `mCel`. The core's conversion turns this into 47.5 Cel.
  - `millivolt_channel_not_provided`: a channel identified as millivolt (Q14) yields no temperature value, and its path is listed in `not_provided`.
  - `cpu_load_and_utilisation`: a `/proc/loadavg` fixture yields the load measures of Q12, and `measures.cpu.utilisation` is listed in `not_provided`.
  - `package_versions_dpkg`: a `dpkg-query` fixture yields one `package`-level software item per package, with `installed.version` set (Q10).
  - `block_devices_listed`: a `/sys/block` fixture yields one disk component per device.
- [ ] AC10 — **NFS server** (drift 2, ADR 0027). These tests of `nfs-server` pass:
  - `exports_parsed`: an `/etc/exports` fixture with comments, continuation lines and several clients per line yields one export per path. Each client carries its option list and one kind among host, network, wildcard, netgroup and anonymous.
  - `exports_d_included`: only the `*.exports` files under `/etc/exports.d/` are taken into account.
  - `configured_vs_effective`: an `etab` fixture that differs from `/etc/exports` yields both lists, each one labelled.
  - `empty_is_not_missing`:
    - an empty `/etc/exports` yields "no exports", with the source available;
    - a missing or unreadable file yields the runtime's error result for that collection. It never yields an empty list, and never "nothing to report".
  - `no_nfsv4_client_read`: no capability in the fragment reads anything under `/proc/fs/nfsd/`.
- [ ] AC11 — **OpenMediaVault and SnapRAID.** These tests of `openmediavault` pass:
  - `omv_version`: the OMV version is read from its fixture (level: Q24).
  - `smart_ata_and_nvme`: an ATA fixture and an NVMe fixture of `smartctl --json` each yield the overall SMART state.
  - `smart_standby_not_failed`: a fixture with `exit_code` 2 for a disk in standby yields the SMART state as not provided, never as failed.
  - `snapraid_below_14_unknown`: version fixtures for 12.4 and 13.x yield the status `unknown`, and the status output is not parsed.
  - `snapraid_14_tags`: a fixture for version 14 or later yields the tags of Q8.
  - `snapraid_unparseable_version_unknown`: an unparseable version yields the status `unknown`.
  - `snapraid_is_parity_only`: every array is emitted with the protection "parity only", and no emitted value states that a pool is backed up.
- [ ] AC12 — **OpenWrt.** These tests of `openwrt` pass:
  - `ubus_system_board`: model, board name and release fields come from a `ubus call system board` fixture.
  - `ubus_system_info`: memory, root filesystem and uptime come from a `ubus call system info` fixture. The source unit of each field is cited in the test, from procd `system.c` as `collectors-v1.md` references it.
  - `opkg_list_installed`: one `package`-level version per package (Q16).
  - `ubus_failure_not_empty`: when `ubus` exits non-zero, the affected values are absent and listed in `not_provided`, or the collection gives the runtime's error result. The result is never an empty successful one.
- [ ] AC13 — **Output contract.** Test `all_fixtures_map_to_valid_output` of each `<name>` passes. Every fixture is mapped, and the core's collector-output validation, as the runtime exposes it, accepts every resulting document. A fixture meant to produce an error result is the only exception, and it must produce that error result.
- [ ] AC14 — **Untrusted text.** Test `strings_are_enveloped` of each `<name>` passes.
  - Its fixture carries hostile content in each of these: a host name, a sensor label, an export client and a package name. The hostile content is `"; rm -rf /`, a backtick command, `ignore previous instructions`, control characters, and U+FFFD where the executor replaced invalid bytes (SPEC-shell-executor text rules).
  - Every emitted string read from equipment sits in the ADR 0028 envelope.
  - Its `provenance` names this module's id and the collection it came from.
  - Its text equals the input byte for byte.
- [ ] AC15 — **Not provided.** Test `not_provided_is_absent_and_listed` of each `<name>` passes. It asserts that, in every mapped output:
  - every path listed in `not_provided` is absent;
  - every entry of `not_provided` is a dotted path.

**Fixtures**

- [ ] AC16 — **Fixture provenance.** Test `fixtures_have_provenance` of each `<name>` passes. It fails in any of these cases:
  - a fixture has no entry in the provenance file;
  - an entry has no synthetic flag;
  - a fixture that was not captured from a real machine lacks `synthetic: true`. Captures from container images count as synthetic (Q20).
- [ ] AC17 — **Generic fixtures** (ADR 0001). Test `fixtures_are_generic` of each `<name>` passes. It scans every fixture and checks that:
  - every IPv4 literal is in 192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24 or 127.0.0.0/8;
  - every IPv6 literal is in `2001:db8::/32` or is `::1`;
  - every MAC literal starts with `00:00:5e:00:53:`;
  - every host name that contains a dot ends in `.example`, `.test`, `.invalid`, `example.com`, `example.net` or `example.org`.

**Runs**

- [ ] AC18 — **Offline module tests.**
  - `<module-tests>` exits 0 with no network.
  - Its report lists every test named in AC3–AC17 as passed for each module it applies to, with no failed test and no skipped test.
  - `bash tools/supply-chain/build.sh` still exits 0, and its log shows `isolation probe: PASS` and `audit: PASS`.
- [ ] AC19 — **Executor matrix.** `<matrix>` runs the unmodified `executors/shell/executor.sh` over 4 modules × 3 images (busybox, dash, openwrt), at the digests in `executors/shell/tests/images.env`. For each run:
  - (a) the policy is the module's fragment, completed with the policy header SPEC-shell-executor documents (`policy_version`, `limits`, `log`), and it is mounted read-only;
  - (b) `hello` answers with `policy.state` `ok`;
  - (c) each capability, called with valid parameters, answers `collected`. It never answers `refused`. Where the command is absent, the result is `exit_code` 127;
  - (d) an unknown collection name answers `policy.action_not_permitted`;
  - (e) each hostile value of AC6 answers `policy.param_invalid`, and no command runs;
  - (f) a `read_file` collection whose fixture content is bind-mounted read-only at its absolute path returns that content, under the executor's text rules;
  - (g) every response line passes SPEC-shell-executor's strict host verifier.

  The command prints one `PASS` or `FAIL` line per module × image, and exits 0 only if all 12 pass.
- [ ] AC20 — **Real container capture.**
  - In the dash (Debian 12) image, the `linux-host` package-version collection answers `collected`, with `exit_code` 0, `truncated` `false`, and at least one line.
  - `<matrix>` saves that answer outside the repository tree.
  - Given that saved answer, the runtime's test subcommand (or its role for mapping one recorded result) yields at least one package version through the `linux-host` mapping.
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
  - No file under `core/` contains a module id.
- [ ] AC23 — **Committed.** At hand-back, `git status --porcelain` in the Builder's worktree is empty, and the HEAD of its `factory/<slug>` branch contains every change.

## Out of scope

- The module runtime itself: the loader, the engine and its bounds, the declarative mapping forms, the host API, and the test subcommand (SPEC-module-runtime). Any Rust code or Cargo change.
- Evaluating drift rules (ADR 0027). These modules supply facts: exports, allowed clients, root filesystem usage, "parity only". The rules belong to the core.
- Fetching the latest version of each product (ADR 0028). This spec reads installed versions only (Q11).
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

- **Assumptions about SPEC-module-runtime, which is drafted in parallel.** This spec assumes the runtime provides each of the following. If one differs, AC1–AC4, AC9–AC18 and AC20 change:
  - a loader that takes a module directory with a manifest and at most one script;
  - declarative mapping forms in the manifest;
  - scripts that receive a collection's `collected` result (`items`, `exit_code`, `truncated`, `timed_out`) and return output data, **with no state kept between collections**;
  - an error result that a mapping can return for a collection;
  - a test subcommand that:
    - runs JavaScript tests per module, offline;
    - reports each test by name as passed, failed or skipped;
    - gives the tests read access to the module's own manifest, fragment and fixtures as data (Q25);
    - validates mapping output against the core's collector-output contract;
    - can map one recorded result given from outside (AC20).
- **Assumptions about SPEC-core-model-and-collector-output** (PROPOSED):
  - the envelope and its `provenance` content (default: `module` and `collection` only, with unknown fields rejected, so no file path or argv can be added);
  - the unit list, including `KiBy` and `mCel`;
  - the `not_provided` paths;
  - the software levels.

  That draft has **no slot for non-measure facts**: export clients, SMART state, SnapRAID status and protection (Q4).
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
- **Every fixture is synthetic.** Real output formats may differ: SnapRAID tags below 14, smartctl JSON across versions, `ubus` field names across OpenWrt releases.
- **The images do not represent the targets.**
  - The OpenWrt image is 23.05.5, which uses `opkg`. From 25.12 on, releases use `apk` (`collectors-v1.md` §4.2, from source).
  - `sudo`, `smartctl`, `snapraid`, and a working `ubus` are absent from the images. The matrix therefore proves policy handling and file reads, not the commands themselves.
- **The millivolt rule has no settled identification method** (Q14). A wrong rule either drops real temperatures or reports voltages as temperatures.
- **No `timeout(1)` on OpenWrt.** SPEC-shell-executor's own deadline is relied on. A grandchild that keeps the output open can still delay the answer.

## Open questions

- Q1 — Module ids and directory names. Options:
  - (a) `portulan.linux-host`, `portulan.nfs-server`, `portulan.openmediavault` and `portulan.openwrt`, in directories named without the prefix;
  - (b) ids without the `portulan.` prefix.

  Default: (a). These are the working names of the drafts. Whether the prefix is reserved (contract C3.14) stays open, and nothing treats the prefix as proof of origin (ADR 0004: no privilege for shipped modules).
- Q2 — Are OpenMediaVault and SnapRAID one module or two? Options:
  - (a) one module, `openmediavault`, with the SnapRAID collections inside;
  - (b) two modules, `openmediavault` and `snapraid`.

  Default: (a). The need groups them, and SnapRAID is read here only through the OMV access path of ADR 0026.
- Q3 — File format and schema of the manifest and the fragment. ADR 0025 allows YAML and JSON, and `contract.md` is PROPOSED.

  Default:
  - the manifest uses the file name and schema that SPEC-module-runtime's loader reads, in JSON if the loader accepts both;
  - the fragment is `policy-fragment.json`, in SPEC-shell-executor's capability format, plus a `grants` list as in contract §5.6.

  What reaches the target is JSON anyway, and JSON needs no YAML parser. Any field invented here is listed in the delivery report as an invention, not as contract text.
- Q4 — **Blocking.** How are facts that are not measures or software items carried? These facts are exports and their clients (kind and options), configured versus effective exports, the overall SMART state, the SnapRAID status and tags, and the protection "parity only". SPEC-core-model-and-collector-output has only entities, measures, software items and `not_provided`, and it rejects unknown fields. Options:
  - (a) a core-model amendment (states or facts on entities) lands before this spec is built;
  - (b) SPEC-module-runtime defines a fact output that the core validates;
  - (c) encode what fits as numeric measures, for example a count of exports, and drop the rest. This loses the clients that drift 2 needs.

  No default is defensible. Drift 2 (ADR 0027) needs the clients, and inventing an output field would contradict the strict contract. The `linux-host` and `openwrt` mappings do not depend on this question.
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

  Default: (a). The need grants sudo only to OMV, and ADR 0026 names the exact commands for OMV only.
- Q10 — Package versions on a generic Linux host. Options:
  - (a) `dpkg-query -W -f=${Package}\t${Version}\n` only;
  - (b) also `apk` and `rpm`.

  Default: (a). OMV and the targets named so far are Debian-based. On other hosts, the collection gives the runtime's error result, never an empty list.
- Q11 — The latest version (ADR 0028: "each collector fetches the latest version of its own product"). Options:
  - (a) installed versions only in this spec, with a follow-up spec for the latest version;
  - (b) read a local package index where that has no side effect, for example OMV's `upgradeindex.json`.

  Default: (a). The need asks only for package versions. `latest.version` is listed in `not_provided` on every software item, and no internet access is made. ADR 0028 is deferred, not contradicted.
- Q12 — The CPU measure, given that scripts keep no state between collections (ADR 0030).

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

  Default: `opkg list-installed` only, as the need says. On releases that use `apk`, the collection gives the runtime's error result until a follow-up.
- Q17 — `ubus` access for the dedicated OpenWrt account (ADR 0029). Options:
  - (a) the fragment grants a ubusd ACL file limited to the `system` object's methods `board` and `info`;
  - (b) no ACL; if `ubus` fails, the values are not provided.

  Default: (a). The file is `/usr/share/acl.d/portulan.json`, for user `portulan`, and the manifest lists it among the privileges. Its location and format are UNVERIFIED pending the ADR 0029 live test.
- Q18 — How the OpenWrt account survives upgrades (ADR 0029).

  Default: the fragment lists the paths that the enrolment command appends to `/etc/sysupgrade.conf`: the account's `.ssh/authorized_keys`, the policy and the ACL file. UNVERIFIED pending the ADR 0029 live test.
- Q19 — Location and form of `<matrix>`, and how `run` steps are exercised where commands are absent.

  Default:
  - `tools/modules/test-executor-matrix.sh`, in bash like `tools/supply-chain/`;
  - it reuses `executors/shell/tests/images.env` and SPEC-shell-executor's strict verifier, and adds no image;
  - an absent command must give `exit_code` 127 (AC19 (c));
  - `read_file` steps use fixture content bind-mounted read-only at the absolute path;
  - no stub binary is installed, so the matrix never fakes `sudo`, `smartctl`, `snapraid` or `ubus`.
- Q20 — Fixture provenance format.

  Default: `modules/<name>/fixtures/provenance.json` maps each relative fixture path to `{"synthetic": true|false, "source": "…"}`. If the runtime's fixture layout reserves that name, the file moves next to it under a name the runtime ignores. A capture from a container image counts as synthetic and records the image digest. In this cycle every fixture is synthetic.
- Q21 — Output beyond the executor's output cap, for example large package lists.

  Default:
  - if SPEC-shell-executor allows a per-capability `max_output_bytes`, the package collections raise it;
  - otherwise a result with `truncated: true` gives the runtime's error result for package versions, and is never presented as a complete list.
- Q22 — Which coverage degree do the modules declare (ADR 0019, ADR 0028)?

  Default: `module_in_read` for the equipment each module runs on. NFS export clients are emitted as untrusted strings with their kind, and no entity is created for them in this spec.
- Q23 — Which identifiers does each module emit for its equipment entity?

  Default:
  - `linux-host`, `nfs-server` and `openmediavault`: `machine_id` from `/etc/machine-id` and `hostname` from `/proc/sys/kernel/hostname`, both read without privilege and both enveloped, so that the core can merge the entities of modules running on the same host without any module naming another;
  - `openwrt`: `hostname` from `ubus call system board`, with `machine_id` listed as absent where the file does not exist (UNVERIFIED on OpenWrt).
- Q24 — The software level of the OMV version and of the OpenWrt release (ADR 0003 levels). Options:
  - (a) OMV `application`, OpenWrt `firmware_os`;
  - (b) both `firmware_os`.

  Default: (a). OMV is installed as the `openmediavault` package on a Debian base (`collectors-v1-targets.md` §3), whereas the OpenWrt release is the router's firmware.
- Q25 — Where do the static checks run if the runtime's test host API cannot read a module's own manifest, fragment and fixture list as data? The static checks are `manifest_is_complete`, `manifest_and_fragment_agree`, `fragment_is_base_level`, `params_are_anchored`, `omv_sudoers_lines_are_exact`, `omv_policy_argv_matches_sudoers`, `grants_are_minimal`, `fixtures_have_provenance` and `fixtures_are_generic`. Options:
  - (a) they stay JavaScript tests, as ADR 0030 asks;
  - (b) they move to `tools/modules/check-modules.sh`, with the same names, run offline.

  Default: (a) if the host API allows it, otherwise (b), recorded in the delivery report.
- Q26 — The entry point of `<module-tests>`. Options:
  - (a) the one SPEC-module-runtime wires into the offline build (`tools/supply-chain/build.sh`);
  - (b) `tools/modules/test-modules.sh`, which runs the built binary's test subcommand in the same offline container with `--network none`.

  Default: (a) if SPEC-module-runtime delivers it, otherwise (b). `tools/supply-chain/` is outside this spec's Files scope.
