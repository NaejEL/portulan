# SPEC — Rust supply chain: refuse [patch]/[replace], block yanked crates at fetch (ADR 0021)

Status: DELIVERED
Blocking questions: none
Files scope: tools/supply-chain/**, deny.toml, docs/supply-chain.md, docs/open-questions.md
Depends on: specs/SPEC-rust-supply-chain-safeguards.md
Priority: 1

## Context

- **ADR 0021** (Accepted, the maintainer, 9 December 2026, complements ADR 0016) decides:
  - "The audit fails as soon as a `Cargo.toml` contains a `[patch]` or `[replace]` section. Any exception is decided by the maintainer."
  - "The fetch step, which has the network, checks for yanked crates and blocks when one is found. The offline audit stays as it is."
  - Consequence: "`yanked = "allow"` in `deny.toml` stays valid for the offline audit, because the check moves to the fetch step."
- **ADR 0016** (Accepted) settles the tooling this spec extends:
  - the fetch step is the only step with network, running in a container with no secrets;
  - the audit is "cargo-deny alone" and runs first in every build, which refuses to compile if it fails;
  - sources are crates.io only;
  - scripts, Dockerfile and fixtures live in `tools/supply-chain/`.
- The current state, from reading the repository:
  - `tools/supply-chain/container/run.sh` runs `cargo deny check advisories licenses sources` on a copy of `/src`. It refuses any `.cargo` entry in the tree, but nothing in it looks at `[patch]` or `[replace]`.
  - `docs/supply-chain.md` (l. 55 and l. 148) says these overrides "fall to review" because cargo-deny ignores path packages.
  - `tools/supply-chain/container/fetch.sh` runs `cargo vendor --locked` on the root `Cargo.lock` and syncs `fixtures/cfg-if-dep/Cargo.toml`, then runs `cargo deny fetch db`. It has no yanked check.
  - `deny.toml` (l. 16–19) sets `yanked = "allow"` with the comment "Provisional: the maintainer has not decided this yet".
  - `docs/supply-chain.md` l. 53 and l. 147 call yanked handling "pending a decision by the maintainer".
  - `docs/open-questions.md` l. 20 holds O17 (the policy for yanked crates). ADR 0021 now answers it. The file's own rule (l. 3) says "Settled entries move to an ADR and are removed from here".
- Fixture setups are chosen only by `check-all.sh`, through `SC_FIXTURE` / `--fixture`, and never by what the audited tree contains (`lib.sh` l. 19–23, `run.sh` l. 5–8, check `ac13`). This spec keeps that rule for every new fixture.
- Contradictions and tensions found (raised again in Open questions):
  1. The need asks for "no live network in check-all", but the existing check AC5 (`check-all.sh` l. 79–97) runs a real `fetch.sh` on a fresh clone, so it uses the network. Once this spec is built, that fetch will also run the yanked check against live crates.io (Q1).
  2. The need says "any Cargo.toml in the workspace", but ADR 0021 says "a `Cargo.toml`". The root workspace excludes `tools/` (`Cargo.toml` l. 5), while the audit stages and reads the whole tree, `tools/` included. This spec follows the ADR: every `Cargo.toml` in the audited tree (Q2).
  3. ADR 0016 says the audit tool is "cargo-deny alone". `docs/supply-chain.md` records that cargo-deny does not see `[patch]` entries. So ADR 0021 requires a check that cargo-deny does not provide (Q3).
  4. With `[patch]` refused only in the audit, the fetch step (`cargo vendor` with network) still follows a `[patch]` entry before any audit runs (Q6).

## Scope

1. **[patch]/[replace] refusal in the audit.** The audit (`audit.sh`, and so the first step of `build.sh`) exits non-zero when any file named `Cargo.toml` in the audited tree has a top-level `patch` or `replace` table. The audit fails even when cargo-deny would pass.
2. **Yanked check in the fetch step.** The fetch step checks the registry packages of the lockfiles it vendors against the crates.io index, and blocks when a locked version is yanked.
3. **Tests in `check-all.sh`.** The fixtures and check-all cases for both rules: rejection cases, cases that must pass, and the yanked cases, which run with no network against a synthetic or recorded index.
4. **Documentation.** Update `docs/supply-chain.md` and the comment in `deny.toml` to match ADR 0021.
5. **O17.** Close O17 in `docs/open-questions.md`.

## Acceptance criteria

**Acceptance command:** `bash tools/supply-chain/check-all.sh`. Run it directly, after `bash tools/supply-chain/fetch.sh`. Never pass a quoted shell string after `quiet --`. The permitted command forms are the ones listed in the execution note of `specs/SPEC-rust-supply-chain-safeguards.md`.

**Builder commit:** The Builder commits all its work on its `factory/<slug>` branch before handing back. The existing AC2 and AC5 checks are meaningful only against that commit.

Each criterion below has its own line in `check-all.sh`, with the ID `PY-AC<n>` (Q8), unless it says otherwise. That line prints PASS or FAIL, and its log goes to `.cache/logs/PY-AC<n>.log`. Unless stated otherwise, every case runs with no fixture setup, which is the production path (`SC_FIXTURE` empty).

**[patch] / [replace]**

- [ ] AC1 — `[patch.crates-io]` in the root manifest. Take a throw-away copy of the root workspace and add a `[patch.crates-io]` table to its root `Cargo.toml`. `audit.sh` on that copy exits non-zero. Its output has a refusal line that names the section (`[patch]`) and the manifest path relative to the audited root (`Cargo.toml`).
- [ ] AC2 — `[replace]` in the root manifest. Same as AC1 with a `[replace]` table. The refusal line names `[replace]`.
- [ ] AC3 — Non-root manifest. Same as AC1, with the table in `core/Cargo.toml` of the copy. The refusal line names `core/Cargo.toml`.
- [ ] AC4 — No exclusion for `tools/`. Same as AC1, with the table in a `Cargo.toml` under `tools/supply-chain/fixtures/<any>/` of the copy. The refusal line names that relative path.
- [ ] AC5 — Syntactic variants. Each variant below is a separate case in the AC5 log, and each must be refused with a refusal line:
  - (a) `[patch."https://github.com/rust-lang/crates.io-index"]`;
  - (b) `[ patch.crates-io ]`, with inner spaces;
  - (c) a top-level dotted key `patch.crates-io.<name> = { path = "…" }`;
  - (d) a top-level dotted key `replace."<name>:<version>" = { … }`;
  - (e) a top-level inline table `patch = { crates-io = { … } }`.
- [ ] AC6 — No false positive. Take a copy whose `core/Cargo.toml` has all three of the following, and no real `patch` or `replace` table. `audit.sh` on that copy exits 0:
  - a comment `# [patch.crates-io]`;
  - a string value that contains `[patch]`;
  - a `[package.metadata.patch]` table.
- [ ] AC7 — Blocks the build before compilation. `build.sh` on the AC1 copy exits non-zero. The log has the refusal line and no line matching `Compiling|Checking`.
- [ ] AC8 — Committed tree clean. No tracked file named `Cargo.toml` has a `patch` or `replace` table. The existing AC11 (root audit passes) and AC15 (fixtures isolated, no `fixture` in the root logs) still print PASS. This criterion has no line of its own: AC11 and AC15 attest it.

**Yanked crates (fetch step)**

- [ ] AC9 — Yanked version blocks. The input is a synthetic or recorded index in which version V of a generic fixture crate C is yanked, and a lockfile that locks C at V. The yanked check exits non-zero, and its output names C and V.
- [ ] AC10 — Non-yanked version passes. With the same index and a lockfile that locks a non-yanked version of C, the check exits 0. It prints a pass line with the number of registry packages it checked (≥ 1).
- [ ] AC11 — No registry package. A lockfile that holds only path packages, shaped like the root `Cargo.lock`, passes with 0 packages checked.
- [ ] AC12 — Fail closed (Q4). The check exits non-zero with an explicit message in each of these cases:
  - the index cannot be reached;
  - the index has no entry for a locked registry package;
  - the index has no entry for the locked version.
- [ ] AC13 — The index cannot be chosen by the tree. Run the check on the AC9 fixture tree without the explicit check-all option that selects the synthetic index, in a container with no network. It exits non-zero because crates.io cannot be reached, and it does not print the pass line. The synthetic index is selected only by `check-all.sh`, never by a file in the fetched tree or by an inherited environment variable, the same rule as `SC_FIXTURE`.
- [ ] AC14 — Same code as production. The check-all yanked cases run the same check that the fetch container runs. The only difference is the index location, selected by the explicit option. `container/fetch.sh` has no other yanked-check code path. A reader of `container/fetch.sh` and `check-all.sh` can confirm this; it has no line of its own.
- [ ] AC15 — Block reaches the build (Q5). After the fetch step blocks on a yanked crate, `bash tools/supply-chain/build.sh` exits non-zero with `cache missing or incomplete`. The check-all case runs against a cache that it moves away and restores, like the existing `ac6`. After check-all ends, the real cache is intact, and `bash tools/supply-chain/build.sh` exits 0 without a new fetch.
- [ ] AC16 — No live network in the new cases. The log of every PY yanked case shows that it ran in a `--network none` container: `isolation probe: PASS` appears before the check output. The existing AC5 is not covered by this rule (Q1).
- [ ] AC17 — Production fetch. On the delivered commit, `bash tools/supply-chain/fetch.sh` exits 0. Its output has the yanked-check pass line with at least 1 package checked (cfg-if, from the `cfg-if-dep` lockfile, Q7). The verifier runs this before check-all, with network. It has no check-all line.
- [ ] AC18 — Offline audit unchanged. `deny.toml` still contains the line `yanked = "allow"`. Its comment cites ADR 0021 and no longer contains "has not decided".

**Documentation, open questions, hygiene**

- [ ] AC19 — Documentation (one check-all line, done with `grep`):
  - `docs/supply-chain.md` contains `ADR 0021`;
  - it no longer contains "pending a decision by the maintainer" or "a decision the maintainer has not made yet";
  - its Fetch section describes the yanked check and the block;
  - its Audit section and its Limits describe the `[patch]`/`[replace]` refusal. The sentence saying such entries "fall to review" is removed or corrected;
  - the "Check everything" section names this spec next to `specs/SPEC-rust-supply-chain-safeguards.md`;
  - the fixtures table lists the new fixtures.
- [ ] AC20 — O17 closed. Diffed against the base commit, `docs/open-questions.md` loses exactly one line, the one that starts with `| O17 `. No line is added. This is checked with `git diff`; it has no check-all line.
- [ ] AC21 — Global run. `bash tools/supply-chain/check-all.sh` exits 0. It prints PASS for AC1–AC17 of the previous spec and for every `PY-AC<n>` line, then `check-all: PASS`. Afterwards, `git status --porcelain` is empty, no `.cache/stage.*` directory is left, and no fixture target volume is left.
- [ ] AC22 — Decisions and product untouched. Against the base commit, `git diff --name-only` lists only paths inside the Files scope. Nothing changes under `docs/adr/`, `CLAUDE.md`, `LICENSE`, `Cargo.toml`, `Cargo.lock` or `core/`.
- [ ] AC23 — Committed. At hand-back, `git status --porcelain` in the Builder's worktree is empty, and HEAD of the `factory/<slug>` branch contains all changes.

## Out of scope

- Any mechanism for exceptions to the `[patch]`/`[replace]` refusal. ADR 0021 says exceptions are "decided by the maintainer"; there is none to implement yet (Q9).
- Making the offline audit check yanked crates. ADR 0021 says "the offline audit stays as it is".
- Checking that the checksum in the index matches the one in `Cargo.lock`.
- Path dependencies that are not inside a `[patch]` or `[replace]` table. ADR 0021 does not cover them, and `docs/supply-chain.md` keeps them under review.
- Removing the network from the existing AC5 check.
- The npm side (O16).
- `docs/drafts/` (for example `contract.md` l. 1970, which mentions O17).

## Risks

- **Index access is UNVERIFIED.** Nobody has checked whether cargo-deny's yanked check can be pointed at a synthetic or local index, or whether the pinned image has a tool that can read the sparse index (for example `curl`). The Builder reports which approach it used. Changing the Dockerfile means rebuilding the image (`fetch.sh --rebuild-image`).
- **Text matching on TOML.** A line-based match can miss the dotted-key or inline forms (AC5), or flag comments and strings (AC6). Nobody has checked whether the image contains a TOML parser.
- **Lowercase manifest name.** Whether cargo 1.100.1 still accepts a lowercase `cargo.toml` is UNVERIFIED. If it does, a `[patch]` table in such a file would escape a scan that looks only for `Cargo.toml`.
- **AC5 now depends on live crates.io.** AC5 now also runs the live yanked check, so it fails if cfg-if 1.0.5 is ever yanked or if crates.io cannot be reached.
- **The cache can be damaged.** The block test (AC15) moves the real cache away. An interrupted run must restore it, through the existing `restore_cache` trap or an equivalent.
- **Fetch follows `[patch]`.** `cargo vendor`, run with network, follows a `[patch]` entry (for example a git URL) before the audit refuses it (Q6).
- **`fixture` in the root logs.** Any refusal message or log text in the root audit that contains `fixture` breaks the existing AC15 (`check-all.sh` l. 268).

## Open questions

- Q1 — The need says "no live network in check-all", but the existing AC5 runs a live `fetch.sh`, which will now include the yanked check. Options: (a) the rule covers only the new yanked cases, and AC5 keeps its live fetch; (b) also make AC5 work offline; (c) take the yanked check out of AC5's fetch.
  Default: (a). The need is about testing the yanked check. AC5 checks something else (cache not committed) and has always needed the network. Changing it is outside ADR 0021.
  Answer: (a). The need is about testing the yanked check. AC5 checks something else (cache not committed) and has always needed the network. Changing it is outside ADR 0021. (default applied automatically)
- Q2 — Which manifests are scanned: every `Cargo.toml` in the audited tree, or only the manifests of the workspace members?
  Default: every file named `Cargo.toml` in the audited tree, with no path excluded. ADR 0021 says "a `Cargo.toml`", and an excluded path would be a place to hide a patch. The need's "in the workspace" is read as "in the audited tree".
  Answer: every file named `Cargo.toml` in the audited tree, with no path excluded. ADR 0021 says "a `Cargo.toml`", and an excluded path would be a place to hide a patch. The need's "in the workspace" is read as "in the audited tree". (default applied automatically)
- Q3 — ADR 0016 says "cargo-deny alone", but cargo-deny does not see `[patch]`, so a check outside cargo-deny is needed. Is that consistent with ADR 0016?
  Default: yes. ADR 0021 is later, complements ADR 0016, and requires a behaviour that cargo-deny lacks. The check uses only what is already in the image and adds no audit tool and no dependency. The main session should confirm this with the maintainer.
  Answer: yes. ADR 0021 is later, complements ADR 0016, and requires a behaviour that cargo-deny lacks. The check uses only what is already in the image and adds no audit tool and no dependency. The main session should confirm this with the maintainer. (default applied automatically)
- Q4 — What happens when the yanked check cannot decide (index unreachable, crate or version missing from the index)?
  Default: fail closed, so fetch exits non-zero (AC12). This matches the probe rule that "a missing tool is a failure, not a pass".
  Answer: fail closed, so fetch exits non-zero (AC12). This matches the probe rule that "a missing tool is a failure, not a pass". (default applied automatically)
- Q5 — What does "blocks" mean for the cache? Options: (a) fetch exits non-zero and leaves the previous cache unchanged; (b) fetch exits non-zero and leaves the cache incomplete, so `build.sh` refuses with `cache missing or incomplete` until a clean fetch; (c) the check runs before vendoring, and (b) applies as well.
  Default: (c). With (a), a stale cache that already holds the yanked crate would still build, which defeats the block (AC15).
  Answer: (c). With (a), a stale cache that already holds the yanked crate would still build, which defeats the block (AC15). (default applied automatically)
- Q6 — Should the fetch step also refuse `[patch]`/`[replace]` before `cargo vendor`?
  Default: no. ADR 0021 puts that refusal in the audit, and adding it to fetch would be a new decision. The gap is listed in Risks so the maintainer can decide.
  Answer: no. ADR 0021 puts that refusal in the audit, and adding it to fetch would be a new decision. The gap is listed in Risks so the maintainer can decide. (default applied automatically)
- Q7 — Which lockfiles does the yanked check cover?
  Default: every lockfile that the fetch step vendors, today the root `Cargo.lock` and `fixtures/cfg-if-dep/Cargo.lock`. Those are exactly the crates that fetch downloads.
  Answer: every lockfile that the fetch step vendors, today the root `Cargo.lock` and `fixtures/cfg-if-dep/Cargo.lock`. Those are exactly the crates that fetch downloads. (default applied automatically)
- Q8 — What IDs do the new check-all lines use? The previous spec's AC18 to AC21 already use the numbers that would come next.
  Default: `PY-AC<n>`, matching the AC numbers of this spec, and the `check-all.sh` header comment cites both specs.
  Answer: `PY-AC<n>`, matching the AC numbers of this spec, and the `check-all.sh` header comment cites both specs. (default applied automatically)
- Q9 — Should the refusal give any way to record an exception the maintainer has granted?
  Default: no mechanism for now. ADR 0021 reserves exceptions to the maintainer, and none has been decided. The refusal message says that an exception needs his decision.
  Answer: no mechanism for now. ADR 0021 reserves exceptions to the maintainer, and none has been decided. The refusal message says that an exception needs his decision. (default applied automatically)
