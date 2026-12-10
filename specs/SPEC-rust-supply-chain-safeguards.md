# SPEC — Rust supply-chain safeguards (ADR 0013) on an empty workspace

Status: DELIVERED
Blocking questions: none
Files scope: Cargo.toml, Cargo.lock, rust-toolchain.toml, .cargo/config.toml, deny.toml, core/**, tools/supply-chain/**, docs/supply-chain.md, docs/open-questions.md, README.md, .gitignore
Depends on: none
Priority: 1
Delivered when: the maintainer has run, on his machine and from a fresh clone, the fetch, audit and offline build steps exactly as `docs/supply-chain.md` describes them, and has seen the results that AC7 to AC13 require.
Verified: factory-run-20261209-190437

## Context

- ADR 0013 (Accepted) sets out the supply-chain policy. Versions are pinned by hash through lockfiles. There is no vendoring in the repository, which was "explicitly rejected". The dependency audit is automatic. Builds run with no network, in a container that can reach neither the maintainer's machines nor his secrets. Dependencies go into a cache that is not committed, and fetching them is a separate step from building. `unsafe` is "limited, not forbidden", is denied by default, and is allowed case by case with a written justification. There is one repository with a folder per component, and no other layout is decided.
- ADR 0001 (Accepted) sets the licence to AGPL-3.0, without saying "-only" or "-or-later". Every dependency's licence must be compatible with AGPL-3.0, and every test fixture is generic.
- CLAUDE.md §4 repeats the policy. §1 and ADR 0015 say that only the maintainer decides. §5 says: "The first cycle produces documents only: no code, no scaffolding, no build files, no dependency manifests." This need creates a dependency manifest, so see Q1.
- Current repository state: documents, `LICENSE`, `.gitignore` (`factory-logs/`, `.harness/runs/`, `.harness/tmp/`), the factory under `.claude/`, and `ci/factory.sh` / `ci/factory.ps1`. There is no Rust file, no build command, no test command and no `.editorconfig`. `README.md` says "There is no code yet."
- Host facts reported by the orchestrator (Arch Linux): cargo and rustc 1.100.1 from the Arch package, with no rustup. Docker 29.10.1 is present. podman is absent. bubblewrap 0.13.1 and unshare (util-linux 2.42.4) are present. cargo-deny, cargo-audit and cargo-vet are all absent. No other tool fact is taken as true here. Statements marked UNVERIFIED below have not been checked.
- Every tool and policy choice that the ADRs leave open is a blocking question with no agent default, as the need requires. Under CLAUDE.md §1, the maintainer's answers have to be recorded as decisions before construction starts (see Q21).

## Scope

1. A Rust workspace with exactly one library crate. The crate is empty, has no product feature and no dependency of any kind.
2. `Cargo.lock` is committed. Builds are locked to it: a build never silently rewrites it.
3. Nothing is vendored in the repository. Fetched dependencies go into a cache outside version control.
4. An automatic dependency audit that covers three things: known vulnerabilities (advisories), licences compatible with AGPL-3.0, and allowed sources. It comes with test fixtures that make it fail on purpose.
5. A separate fetch step, then an offline build and test step. The offline step runs in an isolated container that has no network and no access to the host's other machines or to any secret. The isolation is proven by a probe.
6. `unsafe` is denied at workspace level, and there is a documented way to allow it case by case with a written justification.
7. `docs/supply-chain.md` (name: see Q20) explains how to run the fetch, audit and offline build steps, and how to allow `unsafe`.
8. A single command runs every acceptance check (Q18).
9. The npm/front-end side is recorded as a follow-up (Q19).

## Acceptance criteria

`<fetch>`, `<audit>`, `<build>` and `<check-all>` stand for the exact commands written in `docs/supply-chain.md`. Their form depends on Q9, Q13 and Q18.

- [ ] AC1 — **Workspace shape.** The root `Cargo.toml` declares a workspace with exactly one member, at the path settled by Q14. `cargo metadata --offline --no-deps --format-version 1`, run at the root, lists exactly one package, with `targets[0].kind == ["lib"]` and an empty `dependencies` array. The crate's source defines no item besides crate-level documentation and attributes.
- [ ] AC2 — **Lockfile committed.** `git ls-files --error-unmatch Cargo.lock` exits 0. `Cargo.lock` lists exactly the one workspace package.
- [ ] AC3 — **Lockfile enforced.** Make a change to a manifest that would require a lockfile update, for example add a dependency to the crate in a scratch copy of the repository. `<build>` then exits non-zero, and `Cargo.lock` is byte-identical before and after (`cmp` exits 0).
- [ ] AC4 — **Nothing vendored.** The output of `git ls-files` contains no `*.crate` file, no `.cargo-checksum.json`, no path under a `vendor/` directory and no path under the cache location of Q13.
- [ ] AC5 — **Cache not committed.** On a fresh clone, run `<fetch>`. `git status --porcelain` then prints nothing. If the cache is inside the repository, `git check-ignore -q <cache path>` exits 0.
- [ ] AC6 — **Fetch is separate.** `docs/supply-chain.md` names `<fetch>` as the only step that uses the network. With the cache emptied, `<build>` exits non-zero with a message saying the cache is missing or incomplete. This only applies if Q17 brings in at least one dependency to fetch; otherwise the criterion states that there is nothing to fetch.
- [ ] AC7 — **Offline build succeeds.** After `<fetch>`, `<build>` builds the workspace and runs its tests (`cargo test` or equivalent) inside the isolated environment, and exits 0. Its log shows the rustc version, which equals the version pinned under Q12.
- [ ] AC8 — **Network isolation is proven.** In the same isolated environment as AC7, during the same `<build>` invocation, an isolation probe runs first and must pass:
  - (a) the only network interface present is loopback;
  - (b) DNS resolution of a public name fails;
  - (c) a TCP connection to a public IP literal fails;
  - (d) a TCP connection to the host's default gateway fails. The gateway address is read at run time from the host's routing table, never hard-coded (ADR 0001: generic).

  If any of these checks succeeds, `<build>` exits non-zero before compiling anything.
- [ ] AC9 — **No secrets reachable.** In the same environment, a probe checks the following, and `<build>` exits non-zero if any check fails:
  - no host home directory is mounted;
  - no container-runtime socket is present (for example `/var/run/docker.sock`);
  - no SSH agent socket or `SSH_AUTH_SOCK` is present;
  - the environment variables are limited to the allow-list of Q11;
  - the mounts are limited to the list of Q11, with the access modes Q11 specifies.
- [ ] AC10 — **Toolchain and image pinned.** `rust-toolchain.toml`, or the mechanism chosen under Q12, names one exact version. The container image is referenced by digest (`@sha256:` followed by 64 hex characters) wherever it is used, never by tag alone.
- [ ] AC11 — **Audit passes on the clean workspace.** `<audit>` at the root exits 0.
- [ ] AC12 — **Audit rejects a forbidden licence.** `<audit>` run on the licence fixture (Q16) exits non-zero. Its output names the forbidden SPDX identifier and the offending package.
- [ ] AC13 — **Audit rejects a known advisory.** `<audit>` run on the advisory fixture (Q16) exits non-zero. Its output names the advisory identifier.
- [ ] AC14 — **Audit rejects a disallowed source.** `<audit>` run on a fixture that takes a package from a source outside the allow-list of Q6 exits non-zero. Its output names that source.
- [ ] AC15 — **Fixtures are isolated.** The fixtures are not members of the root workspace (AC1 still lists one package). `<build>` never compiles them. `<audit>` at the root does not read them.
- [ ] AC16 — **unsafe denied.** `[workspace.lints.rust]` in the root `Cargo.toml` sets `unsafe_code` to the level chosen under Q15, and the crate inherits workspace lints. A fixture crate that inherits the same workspace lints and contains an `unsafe` block fails to compile, and the compiler output mentions `unsafe_code`.
- [ ] AC17 — **Case-by-case override documented and working.** `docs/supply-chain.md` describes how to allow `unsafe` and where the written justification goes (Q15). A fixture that follows that procedure compiles. If Q15 retains a mechanical check of the justification, the same fixture with the justification removed fails that check.
- [ ] AC18 — **Documentation.** `docs/supply-chain.md` exists. It is in English and has one section each for fetch, audit, offline build and `unsafe` override, each giving the exact command or procedure. It states the prerequisites (runtime, tools) and that the policy "reduces and confines the risk, it does not remove it" (ADR 0013).
- [ ] AC19 — **Single check entry point.** `<check-all>` runs the checks behind AC2 to AC17. It exits 0 only if all of them pass, and prints one PASS/FAIL line per AC.
- [ ] AC20 — **npm follow-up recorded.** `docs/open-questions.md` contains a new entry recording that the ADR 0013 safeguards for npm/front-end are still to be done, including "npm install scripts are disabled".
- [ ] AC21 — **Decisions untouched.** `git diff` from the base commit shows no change to `CLAUDE.md`, `LICENSE` or any existing file under `docs/adr/`.

## Out of scope

- Any product code, the contract (ADR 0002), any real dependency of the crate.
- The npm/front-end side, which is only recorded as a follow-up (AC20).
- CI publishing, release, and publishing the crate to crates.io.
- Choosing formatting or linting rules (rustfmt, clippy), apart from the `unsafe` mechanism if Q15 relies on one.
- Changing `CLAUDE.md` or any Accepted ADR.

## Risks

- **The minimal workspace proves little about the cache.** With zero dependencies, "fetch, then offline build" is only exercised trivially, and `Cargo.lock` contains no checksum, so pinning by hash is not demonstrated (Q17).
- **Docker is root-equivalent.** Docker in its default rootful mode gives anyone who controls its daemon or socket root-equivalent power over the host (general knowledge, UNVERIFIED for this host's configuration). A container also shares the host kernel: it confines the build, it does not isolate it like a VM.
- **The fetch step handles untrusted code while online.** Whether fetching ever runs code from a package (build scripts, procedural macros) is UNVERIFIED. Where the fetch runs and what it can reach matters (Q13).
- **The audit tool is a supply-chain item too.** Installing it with `cargo install` pulls its own dependency tree from the network (UNVERIFIED for each tool) (Q3).
- **Advisory fixture.** A fixture that refers to a real vulnerable crate may require downloading it into the cache (UNVERIFIED whether the audit tool needs the sources or only the lockfile) (Q16).
- **Advisory database freshness versus reproducibility.** A pinned database misses new advisories, while an unpinned one makes the audit result depend on the day it runs (Q7).
- **Licence checks have limits.** They rely on the licence declared in each manifest, not on the actual source files. Whether a given licence is compatible with AGPL-3.0 is a legal judgement and is UNVERIFIED for every licence until the maintainer settles the list (Q4).
- **Toolchain mismatch.** The host has cargo 1.100.1 without rustup. Whether `rust-toolchain.toml` has any effect without rustup is UNVERIFIED. Host and container toolchains may also differ (Q12).
- **`forbid` versus "limited, not forbidden".** `unsafe_code = "forbid"` cannot be overridden by a local `#[allow]`, which conflicts with "allowed case by case". Whether a crate can override it through its own `[lints]` table instead of inheriting is UNVERIFIED (Q15).
- **Mounting `.git` can expose secrets.** Mounting `.git` into the container may expose repository configuration, for example credential helpers or remote URLs with tokens (Q11).

## Open questions

- Q1 — **BLOCKING.** CLAUDE.md §5 says: "The first cycle produces documents only: no code, no scaffolding, no build files, no dependency manifests." This need creates `Cargo.toml` and `Cargo.lock`. Options:
  - (a) the first cycle is over, and this need starts the next one;
  - (b) this need is an explicit exception to §5;
  - (c) postpone this need.

  Whether CLAUDE.md is then updated is the maintainer's call. No agent edits it.
  Answer: (a) The first cycle (documents) is over; this need starts the next one. The main session updates CLAUDE.md §5 accordingly (not the Builder). (the maintainer, 9 December 2026)
- Q2 — **BLOCKING.** Which audit tool or tools? Options:
  - (a) cargo-deny alone (advisories, licences and sources in one tool; capabilities UNVERIFIED);
  - (b) cargo-audit for advisories plus a separate licence and source check;
  - (c) cargo-deny plus cargo-vet (adds human-review attestations);
  - (d) another combination named by the maintainer.

  All three tools are absent from the host.
  Answer: (a) cargo-deny alone. (the maintainer, 9 December 2026)
- Q3 — **BLOCKING.** How is the audit tool obtained and pinned? Options:
  - (a) `cargo install --locked` at an exact version, inside the isolated environment;
  - (b) an Arch package, if one exists (UNVERIFIED);
  - (c) an upstream prebuilt binary checked against a published hash;
  - (d) baked into the build image pinned by digest.
  Answer: (d) Built at an exact version with `cargo install --locked` inside the Docker image, the image itself pinned by digest. (the maintainer, 9 December 2026)
- Q4 — **BLOCKING.** Licence policy: which SPDX identifiers are allowed, given compatibility with AGPL-3.0 (ADR 0001)? Options:
  - (a) an explicit allow-list written by the maintainer;
  - (b) a proposed list (for example MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0, LGPL/GPL-3.0-or-later, AGPL-3.0), submitted to him for approval. Every compatibility claim in it is UNVERIFIED;
  - (c) allow-list plus case-by-case exceptions written down with a justification.

  Also to settle: how dual-licensed expressions (`OR`) and packages with no declared licence are treated.
  Answer: Allow-list: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, CC0-1.0, Unicode-3.0, MPL-2.0, GPL-3.0-or-later, LGPL-3.0-or-later, AGPL-3.0-only, AGPL-3.0-or-later. An `A OR B` expression passes if one branch is allowed. A package with no declared licence is refused. Any other licence needs a written, justified exception. (the maintainer, 9 December 2026)
- Q5 — **BLOCKING.** The workspace crate's own licence expression: `AGPL-3.0-only` or `AGPL-3.0-or-later`? ADR 0001 says only "AGPL-3.0".
  Answer: `AGPL-3.0-or-later`. (the maintainer, 9 December 2026)
- Q6 — **BLOCKING.** Allowed sources. Options:
  - (a) crates.io registry only;
  - (b) crates.io plus listed git repositories pinned by commit;
  - (c) crates.io plus a mirror or private registry.

  Also: are git dependencies forbidden outright?
  Answer: (a) crates.io only. Git dependencies are forbidden. Any other source needs a justified exception. (the maintainer, 9 December 2026)
- Q7 — **BLOCKING.** Advisory database. Options:
  - (a) fetched during `<fetch>`, with the audit then running offline;
  - (b) fetched by the audit itself, which then needs network;
  - (c) pinned to a recorded revision and updated deliberately.

  Also: where does it live, and is it kept out of git like the cache?
  Answer: (a) The RustSec database is fetched during `<fetch>`, into the uncommitted cache; the audit then runs offline. (the maintainer, 9 December 2026)
- Q8 — **BLOCKING.** Does a failing audit block?
  - (a) `<build>` refuses to run unless `<audit>` passes;
  - (b) the audit is a separate mandatory command that reports failure without blocking the build;
  - (c) it blocks on advisories and licences and only warns on something else (say what).

  Also, what does "automatic" mean here, given CI is out of scope? It could mean part of every `<build>`, a git hook, or part of `<check-all>` only.
  Answer: (a) Every `<build>` runs the audit first and refuses to compile if it fails. That is what "automatic" means here. (the maintainer, 9 December 2026)
- Q9 — **BLOCKING.** Isolation runtime. Options:
  - (a) Docker as installed (rootful);
  - (b) Docker in rootless mode;
  - (c) bubblewrap (present, no daemon);
  - (d) install podman (absent today).
  Answer: (a) Docker as installed (rootful). (the maintainer, 9 December 2026)
- Q10 — **BLOCKING.** How is the network cut, and how is the isolation proven? Options:
  - (a) the runtime's "no network" mode (for example `--network none` for Docker, `--unshare-net` for bubblewrap), leaving loopback only;
  - (b) a dedicated network namespace via `unshare`;
  - (c) (a) plus host firewall rules.

  Also: does the AC8 probe list suit the maintainer, or are some targets missing?
  Answer: (a) Docker `--network none`, with the AC8 probe exactly as listed (loopback only, public DNS fails, public IP fails, host gateway read at run time fails). (the maintainer, 9 December 2026)
- Q11 — **BLOCKING.** What goes into the container?
  - Mounts: the source tree read-only or read-write; whether `.git` is included; the cache read-only; where `target/` lives.
  - The environment-variable allow-list.
  - The user: root or non-root, and which UID.
  - Anything else that must be excluded explicitly.
  Answer: Sources mounted read-only, without `.git`; dependency cache read-only; `target/` in a dedicated volume outside the sources; non-root user with the invoking user's UID; environment limited to PATH, HOME (the container's), CARGO_HOME, CARGO_TARGET_DIR; no host home, no Docker socket, no SSH agent. (the maintainer, 9 December 2026)
- Q12 — **BLOCKING.** Toolchain and image.
  - Exact Rust version: match the host's 1.100.1, or another version.
  - Edition.
  - Pinning mechanism: `rust-toolchain.toml`, or the image only (the host has no rustup).
  - Base image: for example an official Rust image or a distribution image plus a packaged toolchain (availability UNVERIFIED). It is pinned by digest.
  - Who updates the digest, and how.
  Answer: Rust 1.100.1 (the host's version), pinned in `rust-toolchain.toml` and by the official `rust` Docker image of that version, referenced by digest (availability of the exact tag UNVERIFIED: the Builder checks it and reports). Edition: the newest one this toolchain stabilises. The maintainer updates the digest by hand, with a documented command. (the maintainer, 9 December 2026)
- Q13 — **BLOCKING.** Fetch step and cache.
  - Where `<fetch>` runs: (a) on the host with the host's cargo; (b) in a container that has network but no secrets; (c) in the same image as the build, with network enabled.
  - Where the cache lives: (a) a git-ignored directory in the repository; (b) a directory outside the repository (for example under the user's cache directory).
  - Is `cargo vendor` into an uncommitted directory acceptable as the cache mechanism, or does the rejection of vendoring in ADR 0013 cover that too?
  Answer: `<fetch>` runs in a container that has network but no secrets. The cache lives in a git-ignored directory inside the repository. `cargo vendor` into that never-committed directory is accepted as the cache mechanism. (the maintainer, 9 December 2026)
- Q14 — **BLOCKING.** Crate name and folder. ADR 0013 says only "a folder per component". Options:
  - (a) `core/` with crate `portulan-core`;
  - (b) `crates/<name>/`;
  - (c) another name.

  Also: is the workspace root the repository root? Is `publish = false` set?
  Answer: (a) Folder `core/`, crate `portulan-core`. The workspace root is the repository root. `publish = false`. (the maintainer, 9 December 2026)
- Q15 — **BLOCKING.** How is `unsafe` denied, and where are justifications written?
  - Level: (a) `unsafe_code = "deny"`, overridable with a local `#[allow(unsafe_code)]`; (b) `"forbid"`, overridable only by a crate opting out of the workspace lints (UNVERIFIED), which conflicts with "limited, not forbidden".
  - Justification: (a) a `// SAFETY:` comment at each site; (b) a register file in `docs/`; (c) both.
  - Is the justification checked mechanically (for example a clippy lint, UNVERIFIED), or only by review?
  Answer: `unsafe_code = "deny"` at workspace level; allowed locally with `#[allow(unsafe_code)]` and a mandatory `// SAFETY:` comment, checked by the clippy lint `undocumented_unsafe_blocks`. (the maintainer, 9 December 2026)
- Q16 — **BLOCKING.** Fixture design.
  - Licence fixture: (a) a local path crate declaring a forbidden licence; (b) a real crates.io crate under a forbidden licence.
  - Advisory fixture: (a) a lockfile referring to a real crate version with a published advisory (requires network and possibly downloading it); (b) a local synthetic advisory database with a fake advisory against a local fixture crate (feasibility UNVERIFIED for the chosen tool).
  - Where the fixtures live.
  Answer: Licence fixture: a local path crate declaring a forbidden licence. Advisory fixture: the Builder first tries a local synthetic advisory database with a fake advisory against a local fixture crate; if cargo-deny does not allow it, it uses a real crate version with a published RustSec advisory. The report says which one was done. Fixtures live in `tools/supply-chain/fixtures/`. (the maintainer, 9 December 2026)
- Q17 — **BLOCKING.** The need says "no dependency". Should one fixture still carry a real dependency, so that fetch, then cache, then offline build and the hash in `Cargo.lock` are actually exercised? Options:
  - (a) no, and AC6 is reduced to stating there is nothing to fetch;
  - (b) yes, one small fixture-only dependency chosen by the maintainer.
  Answer: (b) Yes: one fixture outside the workspace depends on `cfg-if`, to prove fetch → cache → offline build → hash in the lockfile. The workspace crate itself has no dependency. (the maintainer, 9 December 2026)
- Q18 — **BLOCKING.** How are the acceptance checks run (`<check-all>`)? No build tool is decided. Options:
  - (a) POSIX/bash scripts, like `ci/factory.sh`;
  - (b) Python, the harness core's interpreter;
  - (c) a Rust `xtask` crate in the workspace (this breaks AC1's "one crate" unless excluded);
  - (d) a Makefile or a task runner.
  Answer: (a) Bash scripts. Dockerfile, scripts and fixtures live in `tools/supply-chain/`. (the maintainer, 9 December 2026)
- Q19 — Where and how is the npm/front-end follow-up recorded?
  Default: a new row in the Open table of `docs/open-questions.md` (next free number, O16), with source "ADR 0013", stating that the same safeguards plus "npm install scripts disabled" remain to be applied.
  Answer: Default accepted by the maintainer: new row O16 in `docs/open-questions.md`. (the maintainer, 9 December 2026)
- Q20 — Name of the document in `docs/`.
  Default: `docs/supply-chain.md`, the term ADR 0013 uses.
  Answer: Default accepted by the maintainer: `docs/supply-chain.md`. (the maintainer, 9 December 2026)
- Q21 — Who records the answers to Q1 to Q18 as decisions (CLAUDE.md §1)?
  Default: the main session writes a new ADR (0016) from the maintainer's answers before construction. The Builder does not write ADRs, so `docs/adr/` stays out of the Builder's files scope (AC21).
  Answer: The main session writes ADR 0016 from these answers, before construction, and pushes it to main. The Builder never touches `docs/adr/` or `CLAUDE.md`. (the maintainer, 9 December 2026)
- Q22 — Should `README.md` ("There is no code yet") be updated?
  Default: yes. One sentence saying that the repository holds an empty Rust workspace for the supply-chain safeguards and no product code.
  Answer: Default accepted by the maintainer: one sentence in `README.md`. (the maintainer, 9 December 2026)
- Q23 — AC2 and AC5 need the work committed, but delivery is what commits it. How can the Verifier check them?
  Answer: The Builder commits its work on the `factory/<slug>` branch of the worktree before handing back, and the Verifier checks AC2 and AC5 against that commit. Nothing reaches `main` before the pull request. (the maintainer, 9 December 2026)

## Execution note

In an unattended cycle only these command forms are permitted: `bash tools/supply-chain/<script>.sh` (or `tools/supply-chain/<script>.sh`), `docker …`, `git …`, and `python .claude/harness/harness.py quiet -- tools/supply-chain/<script>.sh` with the script path **unquoted**. A quoted shell string after `quiet --` is refused. Run `bash tools/supply-chain/check-all.sh` directly.
