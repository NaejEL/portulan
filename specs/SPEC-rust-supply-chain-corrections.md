# SPEC — Rust supply chain: corrections after review (root refusal first)

Status: DELIVERED
Blocking questions: none
Files scope: tools/supply-chain/**, deny.toml, docs/supply-chain.md
Depends on: SPEC-rust-supply-chain-safeguards, SPEC-rust-supply-chain-patch-and-yanked
Priority: 1

## Context

- **The maintainer's decision (10 December 2026).** A review of the supply-chain tooling found defects. Asked how to handle them, the maintainer chose a dedicated correction specification, starting with the refusal to run as root. This is that specification. It is built first. The cycle of `specs/SPEC-rust-supply-chain-patch-and-yanked.md` is merged, and this spec is written against the merged code.
- **ADR 0013 and ADR 0016 (Accepted)** set what the tooling must guarantee. The sentences this spec relies on:
  - "The container runs as a non-root user with the invoking user's UID."
  - "Before each compilation, a probe proves the isolation", with four network conditions: only loopback exists; DNS resolution of a public name fails; a TCP connection to a public IP fails; a connection to the host's gateway, read at run time, fails.
  - What enters the build container: "the sources, read-only, without `.git`".
  - "Fetching runs in a container that has network access but no secrets."
  - "An `A OR B` expression passes if one branch is allowed. A package with no declared licence is refused."
  - "`unsafe_code = "deny"` is set at workspace level. A site may allow it with `#[allow(unsafe_code)]` and a mandatory `// SAFETY:` comment. The clippy lint `undocumented_unsafe_blocks` checks that the comment is present."
- **ADR 0021 (Accepted)**: the audit fails as soon as a `Cargo.toml` contains a `[patch]` or `[replace]` section; the fetch step checks for yanked crates and blocks when one is found.
- **ADR 0039 (Accepted, 10 December 2026)** settles five points of this spec, in the maintainer's words "Oui, tout":
  - when the index cannot be reached at fetch, the previous valid cache is kept;
  - the fetch step refuses `[patch]` and `[replace]` before `cargo vendor`;
  - the copy of the sources given to a container holds tracked files plus untracked files that are not ignored;
  - a host with no default route does not build;
  - the audit tools are cargo-deny and the two Python scripts of ADR 0021. ADR 0039 amends ADR 0016's "cargo-deny alone"; the Builder changes no ADR.
- **Findings**, each confirmed by reading the merged code (file and line numbers are those of the merge commit `87b7cbc`):

  | # | Finding | Where |
  |---|---|---|
  | D1 | The containers run as `--user "$(id -u):$(id -g)"`. Nothing refuses UID 0, so under `sudo` or in a root shell the build and the fetch run as root in the container, against ADR 0016. | `lib.sh` l. 127, l. 156 |
  | D2 | The `unsafe` lints reach a crate only if its manifest says `[lints] workspace = true`. The build passes only `-D warnings` to clippy. A second workspace member without that line, or with its own `[lints]` table, compiles `unsafe` freely. `check-all.sh` checks the line in `core/Cargo.toml` only. An in-source `#![allow(clippy::undocumented_unsafe_blocks)]` switches the comment check off. | `container/run.sh` l. 139, l. 151; `check-all.sh` l. 303–304 |
  | D3 | "A package with no declared licence is refused" and "`A OR B` passes if one branch is allowed" are stated in `deny.toml` and `docs/supply-chain.md`, and no test covers either. Whether cargo-deny 0.22.3 accepts a package that has no `license` field but ships a licence file is UNVERIFIED. | `deny.toml` l. 26–28; `fixtures/licence-forbidden/` is the only licence case |
  | D4 | Every build and audit starts a helper container as root (`--user 0:0`, capability `CHOWN`) to hand the target volume to the invoking user, even when the volume is already owned by that user. `docs/supply-chain.md` says only "The scripts create it and hand it to the invoking UID". | `lib.sh` l. 81–86, l. 152 |
  | D5 | The fetch deletes the vendored sources before the yanked check and before vendoring. An unreachable index, or a network failure during `cargo vendor`, destroys a cache that was valid. | `container/fetch.sh` l. 26–35 |
  | D6 | In the yanked check, a version passes unless its entry says exactly `"yanked": true`. A missing `yanked` key, or a value of another type, passes. A line that is valid JSON but not an object raises an uncaught error: the check exits non-zero with a Python traceback and without its `yanked check:` line. | `container/yanked.py` l. 74–77 |
  | D7 | The fetch runs `cargo vendor` with the network before any audit, and `cargo vendor` follows a `[patch]` entry (for example a git URL). The refusal of ADR 0021 comes only at the next audit. `docs/supply-chain.md` (Limits) records the gap. | `container/fetch.sh` l. 33; `docs/supply-chain.md` l. 154 |
  | D8 | The production fetch is never checked for its pass line: AC5 runs a real fetch on a fresh clone and does not look for `yanked check: PASS`; PY-AC17 of the previous spec has no line. | `check-all.sh` `ac5` |
  | D9 | PY-AC15 runs the probe in one container and the fetch script in another, so the probe line in its log does not prove that the fetch case ran isolated. | `check-all.sh` `py_ac15`, `py_ac16` |
  | D10 | `remove_target_volume` force-removes every container that holds the target volume. A build of the same checkout running at the same time is killed. | `check-all.sh` l. 31–39, l. 143, l. 147 |
  | D11 | The negative test of AC8 starts a container on the bridge network. The probe stops at condition (a), so conditions (b), (c) and (d) are never shown to fail on their own. | `check-all.sh` `ac8`; `container/probe.sh` l. 39 |
  | D12 | The test `SSH_AUTH_SOCK is set` cannot be reached: the environment check three lines above already fails on any variable outside the four allowed. | `container/probe.sh` l. 92, l. 95 |
  | D13 | The image is rebuilt only when it is absent or when `--rebuild-image` is given. After a change of the base digest or of `CARGO_DENY_VERSION` in the Dockerfile, the build and the audit keep using the old image without a word. | `lib.sh` l. 49–56; `fetch.sh` l. 12 |
  | D14 | The staged copy is the working tree: untracked and git-ignored files (an `.env` file, a key left in the checkout) enter the build container and the fetch container, which has the network. Only the top-level `.git` is excluded, and the probe tests only `/src/.git`: a nested `.git` directory enters. | `lib.sh` l. 91–99; `container/probe.sh` l. 110 |
  | D15 | The `[patch]`/`[replace]` scan walks the tree with `os.walk` and no error handler. A directory it cannot read is skipped silently, with the manifests it holds. | `container/overrides.py` l. 23 |
  | D16 | The build needs a default route with a gateway on the host and stops without one. ADR 0039 keeps that rule. What is missing is a test: no check shows the refusal, and the message does not say what to do. | `lib.sh` l. 104–109 |
  | D17 | Two points were applied by default in the previous spec without the maintainer's answer: whether the fetch refuses `[patch]` (D7), and whether a check outside cargo-deny is consistent with "The tool is cargo-deny alone" (ADR 0016). Both are now answered by ADR 0039; `docs/supply-chain.md` must say so. | previous spec, Q3 and Q6 |

- **Findings dropped or downgraded**:
  - D6, second part (non-object line): it already fails closed, by a crash. It is kept only as a message defect.
  - D12: no effect on safety. It is kept as a cleanup with a test of the behaviour.
- **Existing rule kept**: test setups are chosen only by `check-all.sh`, never by the content of the audited tree or by an inherited environment variable.
- **Existing constraint**: AC15 fails if the root build log or the root audit log contains the string `fixture`. No message added by this spec to a production path contains that word.
- **Network in `check-all.sh`**: AC5 has always run a live fetch (previous spec, Q1). Every check this spec adds runs with no live network, except SC-AC18, which only reads the output of that existing live fetch.

## Scope

1. **Refuse UID 0.** Every entry script stops before it starts a container when the invoking user is root.
2. **`unsafe` rules on every crate of the workspace**, whatever its manifest says, and no in-source switch for the comment check.
3. **Licence tests**: no declared licence; `A OR B`.
4. **Target volume ownership**: the root helper runs only when needed, and the documentation says what it is.
5. **Fetch keeps a valid cache**: vendoring goes to a new directory, swapped in on success only.
6. **Yanked check**: only an explicit `false` passes; a malformed index line gives a message, not a traceback.
7. **Fetch refuses `[patch]`/`[replace]`** before `cargo vendor` (ADR 0039).
8. **Staging**: tracked files plus untracked files that are not ignored (ADR 0039), and no `.git` directory at any depth.
9. **Override scan**: a directory that cannot be read is refused.
10. **Stale image**: a Dockerfile that changed since the image was built is detected.
11. **Probe tests**: each network condition is shown to fail on its own where that is possible offline; the dead test goes.
12. **Check-all**: the missing lines, the same-container proof, and no removal of another run's containers.
13. **No default route, no build** (ADR 0039): the refusal gets a clear message and a test.
14. **Documentation** in `docs/supply-chain.md`.
15. **The `unsafe` test mode survives a crate that grows.** Today the `unsafe` mode of `container/run.sh` copies a candidate file over `core/src/lib.rs` and runs `cargo clippy --workspace`. As soon as `core/` has a binary or an integration test that uses the library (SPEC-module-runtime and SPEC-login-and-local-accounts add them), the candidate no longer compiles and AC16 and AC17 fail for a reason unrelated to `unsafe`. The mode compiles the library target of `portulan-core` only.
16. **One command to add crates to `Cargo.lock`**: `tools/supply-chain/lock.sh`. The specs that add a dependency need it, and an unattended Builder may only run scripts under `tools/supply-chain/`.

## Acceptance criteria

**Acceptance command:** `bash tools/supply-chain/check-all.sh`, run directly as a non-root user, after `bash tools/supply-chain/fetch.sh`. The permitted command forms are those of the execution note of `specs/SPEC-rust-supply-chain-safeguards.md`.

Each criterion below has its own line in `check-all.sh` with the ID `SC-AC<n>`, unless it says otherwise. The line prints PASS or FAIL and its log goes to `.cache/logs/SC-AC<n>.log`. Every case runs in a `--network none` container or on the host without network use, except where stated.

**Root (D1)**

- [ ] SC-AC1 — `fetch.sh`, `audit.sh`, `build.sh` and `check-all.sh` each exit non-zero when the effective UID is 0, with a message that starts with `FAIL:` and contains `must not run as root`. The test lives in one function of `lib.sh` that reads the UID through one overridable command, and `check-all.sh` shows the refusal with that command replaced by one that prints `0` (a function or a variable assigned inside `lib.sh`, never read from the caller's environment: the rule of `SC_FIXTURE`). An entry script is a new process that sources `lib.sh` again, so an override set by `check-all.sh` would not reach it. Therefore each entry script holds, after sourcing `lib.sh`, only one call to a function of `lib.sh` (`sc_main_fetch`, `sc_main_audit`, `sc_main_build`, `sc_main_check_all`) whose first statement is the root refusal; `check-all.sh` calls each of these functions in a subshell after setting the override, and a `grep` shows that each entry script holds nothing else. For each script, no container was started: `docker ps -a` lists the same container IDs before and after.
- [ ] SC-AC2 — No `docker run` in `tools/supply-chain/` passes the invoking UID without going through that function first: `grep -n 'id -u' tools/supply-chain/*.sh` shows `id -u` only inside that function; every `--user` argument uses the function's output. Checked with `grep`.
- [ ] SC-AC3 — The root helper of the target volume (D4) starts only when the volume was just created or is not owned by the invoking UID. Two builds in a row of the same project: the log of the second has no helper start (the scripts print one line, `target volume: ownership set`, when the helper runs, and none otherwise). `docs/supply-chain.md` states that this helper is the only container the tooling starts as root, with its options (no network, read-only root, capability `CHOWN` only, nothing mounted but the volume).

**unsafe (D2)**

- [ ] SC-AC4 — A second workspace member without `[lints] workspace = true`, whose only source has an `unsafe` block, makes `build.sh` exit non-zero, and the output names `unsafe_code` (rustc may spell it `unsafe-code`). The case works on a throw-away copy of the root workspace, like the `PY-AC` cases. In the copy, `Cargo.lock` gains the member's `[[package]]` entry and the member takes its licence from the workspace, so that the lint is the only reason to fail (the audit and clippy run with `--locked`, and the audit refuses a member with no licence).
- [ ] SC-AC5 — Same as SC-AC4 with a member whose manifest has its own table `[lints.rust]` with `unsafe_code = "allow"`. The build exits non-zero.
- [ ] SC-AC6 — A copy whose `core/src/lib.rs` has `#![allow(clippy::undocumented_unsafe_blocks)]`, `#[allow(unsafe_code)]` and an `unsafe` block without a `// SAFETY:` comment makes the build exit non-zero. The output names `undocumented_unsafe_blocks`.
- [ ] SC-AC7 — The existing AC16 and AC17 still print PASS: the documented override (`#[allow(unsafe_code)]` on the item and a `// SAFETY:` comment) still compiles.
- [ ] SC-AC8 — The mechanism is the Builder's to choose and to document in `docs/supply-chain.md`. Two candidates, both UNVERIFIED: lint flags on the clippy command line (`-D unsafe_code -F clippy::undocumented_unsafe_blocks`), whose precedence over a manifest `[lints]` table nobody has checked; or a refusal, before compilation, of any workspace member manifest that lacks `[lints] workspace = true` or carries its own `[lints]` table. The two may be combined (a manifest check alone cannot see an `allow` written in a source file, which SC-AC6 needs). If no combination passes SC-AC4 to SC-AC7 together, the Builder stops and reports. No line of its own.

**Licences (D3)**

- [ ] SC-AC9 — A new project under `tools/supply-chain/fixtures/` has a path dependency with no `license` and no `license-file` field and no licence file. The audit on it exits non-zero and the output names that package.
- [ ] SC-AC10 — A new project there has a path dependency whose licence expression is `GPL-2.0-only OR MIT`. The audit on it exits 0.
- [ ] SC-AC11 — A new project there has a path dependency with no `license` field and a file `LICENSE` holding the MIT text. The audit result is recorded: if the audit refuses it, the line prints PASS. **If the audit accepts it, the Builder stops and reports** (Q2): `deny.toml` and `docs/supply-chain.md` then promise something the tool does not do, and the choice of what to do is the maintainer's. The Builder does not change the licence policy on its own.

**Fetch (D5, D6, D7)**

- [ ] SC-AC12 — Only `false` passes. The synthetic index gains versions of the generic crate whose `yanked` value is absent, `null`, the string `"false"`, and `1`. A lockfile on each of them makes the yanked check exit non-zero, with a line `BLOCKED:` that names the crate and the version, and without the pass line.
- [ ] SC-AC13 — A synthetic index entry holding a line that is valid JSON and not an object (`[]`, `"x"`) makes the check exit non-zero. The last line of the output starts with `yanked check: FAIL`, and the output has no `Traceback`.
- [ ] SC-AC14 — **A valid cache survives a fetch that cannot decide** (ADR 0039). On a copy of the cache that holds the vendored sources, the fetch container script runs with no network and no `--index-dir`: it exits non-zero with `cannot reach the index`. Afterwards the copy still has `vendor/` and `cargo-config.toml`, identical to before (`diff -r`), and `build.sh` on the root workspace passes with it. The real cache is moved away and restored as in `py_ac15`.
- [ ] SC-AC15 — **A positive answer still blocks the build.** The existing PY-AC15 still prints PASS: after the fetch blocks on a version that the index marks as yanked, `build.sh` refuses with `cache missing or incomplete`.
- [ ] SC-AC16 — **Swap on success only.** The fetch vendors into a new directory inside the cache and replaces `vendor/` and `cargo-config.toml` only after the yanked check, `cargo vendor` and the advisory-database fetch have all succeeded. A reader of `container/fetch.sh` can confirm the order. After a successful swap, `cargo-config.toml` names `/cache/vendor`, not the temporary directory that `cargo vendor` printed (checked with `grep`). One exception to "only on success": when the yanked check finds at least one locked version that the index marks as yanked, `vendor/` and `cargo-config.toml` are removed, as SC-AC15 requires; `yanked.py` then exits with a status of its own (3), distinct from the one it gives when it could not decide (1). A `[patch]`/`[replace]` refusal (SC-AC17) leaves the cache as it was. After any fetch, passed or failed, the cache holds no leftover temporary directory. Checked by listing the cache copy after SC-AC14 and after the `py_ac15` case.
- [ ] SC-AC17 — **The fetch refuses `[patch]`/`[replace]` before it downloads** (ADR 0039). The fetch container script, run with no network on a throw-away copy of the root workspace whose `Cargo.toml` has a `[patch.crates-io]` table, exits non-zero with the refusal line of `overrides.py` (`REFUSED: Cargo.toml has a [patch] section`), before the yanked check: the output has no line starting with `yanked check:`. It is the same script as the audit's, with no second implementation.
- [ ] SC-AC18 — **Production fetch shows its pass line** (D8). The existing AC5 keeps its live fetch on a fresh clone and now also requires, in the output of that fetch, a line matching `^yanked check: PASS \([1-9][0-9]* registry package`. This is the only criterion of this spec that depends on the live network, through a check that already did. It has no line of its own: AC5 attests it.

**Staging and scan (D14, D15)**

- [ ] SC-AC19 — **Ignored files do not enter** (ADR 0039). In a throw-away copy that is a git repository with an ignored file `secret.env` and an untracked, not ignored file `new.rs`, the staged directory holds `new.rs` and does not hold `secret.env`. Checked on the host on the directory that `sc_stage` returns.
- [ ] SC-AC20 — **No `.git` at any depth.** In a copy with a nested git repository (`git init sub`, with one file in it), the staged directory holds no entry named `.git`: git lists a nested repository as the single entry `sub/`, so the staged copy is filtered again for any entry named `.git`. In addition the probe refuses a container whose `/src` holds one: with a test-only staging that leaves `sub/.git` in place, the build exits non-zero with `PROBE FAIL` and compiles nothing.
- [ ] SC-AC21 — **A project that git does not list** is still built. Staging uses git only when the project directory is inside a work tree and is not itself ignored by it (`git -C <project> rev-parse --show-toplevel` succeeds and `git check-ignore -q <project>` fails). Otherwise it falls back to the copy of today, without any entry named `.git`. That covers a project outside any repository (the test projects are passed by path) and an ignored directory: the throw-away copies of `check-all.sh` live under `.cache/`, which is ignored, and `git ls-files` run there lists nothing. The existing AC7 (the `cfg-if-dep` build) still prints PASS.
- [ ] SC-AC22 — **Unreadable directory refused.** `overrides.py` run on a tree that holds a directory with mode `000` exits non-zero with a line `REFUSED:` naming that directory, and without the pass line. The mode is set in the staged directory, through the test-only staging of SC-AC20, because `tar` on the host fails on such a directory before the scan sees it; separately, `build.sh` on a project that holds such a directory exits non-zero at staging. The directory is made readable again before the copy is removed.

**Image (D13)**

- [ ] SC-AC23 — `fetch.sh` records the SHA-256 of `tools/supply-chain/Dockerfile` next to `.cache/image.id` when it builds the image. `build.sh` and `audit.sh` exit non-zero with `the build image does not match the Dockerfile. Run tools/supply-chain/fetch.sh` when the recorded value is absent or differs. `fetch.sh` rebuilds the image in that case without `--rebuild-image`. The check-all case changes the recorded value, not the Dockerfile, expects the refusal, and puts the value back. The fresh clone of AC5 receives the recorded value together with `image.id`, so that it does not rebuild the image.

**Probe (D11, D12)**

- [ ] SC-AC24 — **Condition (b) fails on its own.** A `--network none` container started with one extra argument that makes `example.com` resolve locally (`--add-host example.com:192.0.2.1`) is refused: the log has `probe (a) PASS`, then `PROBE FAIL: (b)`, and no line matching `Compiling|Checking`. If Docker refuses `--add-host` together with `--network none` (UNVERIFIED), the line prints `PASS (condition (b) not testable offline: see Limits)` and `docs/supply-chain.md` says so under its limits.
- [ ] SC-AC25 — **The TCP test of conditions (c) and (d) rejects a peer that answers.** A test-only mode of the container script, selected only by `check-all.sh`, runs after the real probe inside the `--network none` container and calls the same function `probe_tcp` on loopback: against a listening port it must fail with `succeeded`; against a closed port it must fail with `refused the connection`. Conditions (c) and (d) cannot be made to fail for real without a network; the log says so in one line.
- [ ] SC-AC26 — **Condition (d) rejects a missing or malformed gateway.** The same mode calls the probe with an empty gateway and with `not-an-address`: both give `PROBE FAIL: (d)`.
- [ ] SC-AC35 — **No default route, no build** (ADR 0039, D16). `sc_host_gateway` reads the routing table through one overridable source (a variable assigned inside `lib.sh`, never read from the caller's environment). `check-all.sh` points it at a file with no default route, and at a file whose only default route has no gateway. In both cases `sc_main_build` and `sc_main_audit` (SC-AC1), called in a subshell, exit non-zero, with a message that starts with `FAIL:`, contains `no default route with a gateway on the host` and says that the build needs one. No container was started (`docker ps -a` before and after).
- [ ] SC-AC27 — The unreachable test at `container/probe.sh` l. 95 is removed. Every container starts through `env -i`, so a variable given with `docker run -e` never reaches the probe: with `-e SSH_AUTH_SOCK=/tmp/agent.sock` the build still passes the environment check. The refusal is shown another way: a list of extra `NAME=value` words placed after `env -i`, assigned empty inside `lib.sh` (the rule of `SC_FIXTURE`) and set only by `check-all.sh`; with `SSH_AUTH_SOCK=/tmp/agent.sock` in it, the log has `PROBE FAIL: environment variables are`.

**Check-all hygiene (D9, D10)**

- [ ] SC-AC28 — **Same container.** In the PY-AC15 case, the fetch script runs in a container whose log shows `isolation probe: PASS` printed by that same container before the fetch output (the fetch container script runs the network part of the probe itself when it is started with no network for a test, or the case goes through the probing entry point). PY-AC16 keeps passing and its comment no longer overstates what it proves.
- [ ] SC-AC29 — **No container of another run is removed.** `check-all.sh` removes only containers it started itself (by a label it sets on its own runs, or by recorded IDs). When a target volume is held by another container, it stops with a message naming the volume and the container, and removes nothing. The case starts an idle labelled-as-foreign container on a scratch volume and checks that it is still there afterwards, then removes it.
- [ ] SC-AC30 — **The missing lines.** `check-all.sh` either has a line for PY-AC8, PY-AC14 and PY-AC17 or states in its header comment, for each, which line attests it (PY-AC8: AC11 and AC15; PY-AC14: by reading; PY-AC17: AC5 through SC-AC18). No line of its own.

**Documentation and open questions**

- [ ] SC-AC31 — `docs/supply-chain.md` (one check-all line, done with `grep`):
  - names this specification in "Check everything" and lists the new test projects in the table;
  - says that the scripts refuse to run as root, and why;
  - describes the root helper (SC-AC3);
  - describes the fetch order of SC-AC16 and SC-AC17, and no longer says that the previous vendored sources are deleted first;
  - describes what is staged (SC-AC19 to SC-AC21);
  - describes the image check (SC-AC23);
  - names the audit tools as ADR 0039 does: cargo-deny and the two Python scripts;
  - in Prerequisites: says that a host with no default route does not build, by decision (ADR 0039);
  - in Limits: no longer lists the fetch following a `[patch]` entry as a gap; says which probe conditions are tested negatively and which are not; keeps the sentence on licence files accurate with the result of SC-AC11.
- [ ] SC-AC32 — `docs/open-questions.md` is not changed by this spec: the two points of D17 are answered by ADR 0039. Checked with `git diff`; no check-all line.
- [ ] SC-AC36 — **The `unsafe` mode compiles the library only.** In a throw-away copy where `core/` also has `src/main.rs` and `tests/uses_lib.rs`, each calling a public function of the library, AC16 and AC17 give the same results as on the real tree: the `unsafe` mode runs clippy on the library target of `portulan-core` (for example `-p portulan-core --lib`), with the workspace lints and `-D warnings`. One check-all line.
- [ ] SC-AC37 — **`lock.sh`.** `bash tools/supply-chain/lock.sh` runs cargo's resolution in the supply-chain image, with network, with no secret and no host home mounted, as the invoking UID (never root, SC-AC1), and writes only `Cargo.lock`. It adds the entries that the manifests need and changes no version already locked: on the real tree, where nothing is missing, it leaves `Cargo.lock` byte-identical (one check-all line, run only when the network is there, like AC5). `docs/supply-chain.md` documents it, and says that `fetch.sh` is run after it so that the yanked check covers the new packages.
- [ ] SC-AC33 — **Global run.** `bash tools/supply-chain/check-all.sh` exits 0 and prints PASS for every `AC`, `PY-AC`, `PY-X` and `SC-AC` line, then `check-all: PASS`. The Builder commits before this run, because AC5 clones HEAD. Afterwards `git status --porcelain` is empty, no `.cache/stage.*` directory is left, no test target volume is left, and `bash tools/supply-chain/build.sh` exits 0 without a new fetch.
- [ ] SC-AC34 — **Decisions and product untouched.** Against the base commit, `git diff --name-only` lists only paths inside the Files scope. Nothing changes under `docs/adr/`, `CLAUDE.md`, `LICENSE`, `Cargo.toml`, `Cargo.lock`, `core/` or `specs/`, except the `Status:` line of this specification, which the factory sets itself (maintainer's decision, 11 December 2026). The check guards the branch of this specification only: once it is `DELIVERED` on `main`, SC-AC34 is skipped, since later specifications change other paths by design (maintainer's decision, 12 December 2026).

## Out of scope

- The npm side (`docs/open-questions.md`, O16).
- Rootless Docker or another container runtime. ADR 0016 sets rootful Docker.
- Comparing the index checksum with the one in `Cargo.lock`.
- Path dependencies outside `[patch]`/`[replace]`.
- Any mechanism for exceptions (licences, sources, overrides). None has been decided.
- Removing the live network from AC5.
- Enforcing "never `#![allow(unsafe_code)]` at crate level" by a tool (Q6).
- Changing any ADR. Where a correction needs a choice that ADR 0016, ADR 0021 and ADR 0039 do not make, it is an open question below.

## Risks

- **Lint precedence is UNVERIFIED.** Whether command-line lint flags given to `cargo clippy` win over a member's `[lints]` table has not been checked on cargo 1.100.1 (SC-AC8). Clippy flags also do not apply to `cargo build`; the refusal must come from the clippy step or from a manifest check, both before `cargo build`.
- **Build scripts.** Whether clippy applies the lints to a member's `build.rs` is UNVERIFIED. The Builder reports what it observes; no criterion depends on it.
- **cargo-deny and licence files** (SC-AC11): the answer may show that a sentence of ADR 0016 is not enforced by the tool as configured. The spec stops there on purpose.
- **Staging through git** (SC-AC19) needs `git` on the host (already a prerequisite) and must not read the user's git configuration in a way that changes the file list between runs. A file that is ignored and needed by the build stops being built; today there is none.
- **Unreadable directory test** (SC-AC22): a directory with mode `000` in a scratch copy breaks `rm -rf` if the mode is not restored. The case restores it in a trap.
- **Mode `000` and staging**: `tar` on the host fails on an unreadable directory before the scan sees it. That is a refusal too, and the case must show which of the two refused.
- **`--add-host` with `--network none`** (SC-AC24) is UNVERIFIED on the installed Docker. If Docker refuses the combination, the Builder uses another offline way to make the name resolve (a read-only bind mount over `/etc/hosts` is refused by the mount check first, so it does not qualify) or reports that condition (b) cannot be tested negatively, and the Limits say so.
- **Word `fixture`**: any new message printed on the production path must not contain it (existing AC15).
- **Interrupted runs**: the cases that move the real cache away rely on the existing `restore_cache` trap. The new temporary vendoring directory must be covered by it.

## Open questions

- Q1 — When the index cannot be reached, what happens to a cache that was valid? *(Answered by ADR 0039: the previous valid cache is kept.)* The cache is made unusable only when the index positively marks a locked version as yanked (SC-AC15, SC-AC16). A failed fetch is then the same as a fetch that was not run.
  Answer: given by ADR 0039: the previous valid cache is kept.
- Q2 — If cargo-deny accepts a package that has no `license` field and ships a licence file (SC-AC11), what should the policy do? Options: (a) refuse it by configuration, if cargo-deny allows that; (b) accept it and correct the sentence in `docs/supply-chain.md`, with an ADR that amends ADR 0016's "A package with no declared licence is refused"; (c) add a check outside cargo-deny.
  Default: none. The Builder stops and reports; the maintainer chooses once the fact is known (ADR 0039, Consequences). This does not block the build of the rest.
  Answer: (b) accept it: a package whose licence file cargo-deny recognises as an allowed licence passes, and the sentence in `docs/supply-chain.md` is corrected; ADR 0042 amends ADR 0016's "A package with no declared licence is refused". Decided by the maintainer on 11 December 2026 ("Accepter le fichier LICENSE"). SC-AC11 asserts this behaviour instead of stopping.
- Q3 — Does the fetch step refuse `[patch]`/`[replace]` before `cargo vendor`? *(Answered by ADR 0039: yes.)* The same scan as the audit's runs first in the fetch container (SC-AC17).
  Answer: given by ADR 0039: yes.
- Q4 — What does the staged copy contain? *(Answered by ADR 0039: tracked files, plus untracked files that are not ignored.)* That is the list of `git ls-files -co --exclude-standard` (SC-AC19).
  Answer: given by ADR 0039: tracked files, plus untracked files that are not ignored.
- Q5 — Is "The tool is cargo-deny alone" consistent with `overrides.py` and `yanked.py`? *(Answered by ADR 0039, which amends ADR 0016 and names the two scripts.)* The Builder edits no ADR; `docs/supply-chain.md` names the three tools (SC-AC31).
  Answer: given by ADR 0039, which amends ADR 0016 and names the two scripts.
- Q6 — `docs/supply-chain.md` says "Never add `#![allow(unsafe_code)]` at crate level … without the maintainer's decision". Nothing enforces it. Should the build refuse a crate-level allow?
  Default: no tool; it stays a review rule and is listed in Limits. A text search on Rust source is easy to defeat, and a real check needs a parser the image does not have.
  Answer: no tool; it stays a review rule and is listed in Limits. A text search on Rust source is easy to defeat, and a real check needs a parser the image does not have. (default applied automatically)
- Q7 — A host with no default route. *(Answered by ADR 0039: no build.)* The refusal is tested and its message is clear (SC-AC35).
  Answer: given by ADR 0039: no build.
- Q8 — IDs of the new check-all lines.
  Default: `SC-AC<n>`, matching this spec's numbers; the header comment of `check-all.sh` cites the three specifications.
  Answer: `SC-AC<n>`, matching this spec's numbers; the header comment of `check-all.sh` cites the three specifications. (default applied automatically)
- Q9 — Do today's explicit exclusions of the staged copy survive? `sc_stage` leaves out `factory-logs`, `.harness`, `.claude` and `specs`. ADR 0039 says the copy holds "tracked files, plus untracked files that are not ignored". `.claude/**` and `specs/**` are tracked, and a local file such as `.claude/settings.local.json` is untracked and not ignored: by the letter of the ADR they would enter the fetch container, which has the network. Options: (a) keep the four exclusions on top of the git list; (b) drop them and follow the git list alone.
  Default: (a). It sends less to a container that has the network, and it changes nothing of today's behaviour. It is narrower than the letter of ADR 0039, so the delivery report says so and the maintainer confirms or reverses it.
  Answer: (a), confirmed by the maintainer on 11 December 2026 ("Garder les exclusions"): the four exclusions stay, narrower than the letter of ADR 0039. Recorded in ADR 0042.
