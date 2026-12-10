# Supply chain: Rust safeguards

This document explains how to run the Rust supply-chain safeguards that ADR 0013 requires and ADR 0016 settles, with the additions of ADR 0021 (refusal of `[patch]`/`[replace]`, yanked check at fetch). It describes what the code does; the decisions are in the ADRs.

This policy reduces and confines the risk. It does not remove it. In particular, a container shares the host's kernel and rootful Docker gives root-equivalent power to whoever controls its socket (ADR 0016).

## Prerequisites

- **Docker**, installed in rootful mode, with a reachable daemon. Nothing else is needed on the host: no Rust toolchain, no `cargo-deny`. The Rust toolchain and `cargo-deny` live in the image.
- **bash**, `tar`, `awk`, `sed`, `grep`, `git` and the coreutils (`sha256sum`, `mktemp`, `cut`) on the host, for the scripts in `tools/supply-chain/`.
- **python3** on the host, for `check-all.sh` only: it creates the Unix socket used by the socket-mount negative test.
- A default route with a gateway on the host (a default route through a point-to-point interface alone, such as a VPN tunnel, is not enough). The isolation probe reads the host's default gateway at run time and proves that the container cannot reach it.

All commands are run from the repository root.

## What is where

| Item | Location |
|---|---|
| Workspace | `Cargo.toml` (root), one crate in `core/` (`portulan-core`), `Cargo.lock` committed |
| Toolchain pin | `rust-toolchain.toml` (exact version) and the image digest in `tools/supply-chain/Dockerfile` |
| Audit policy | `deny.toml` (advisories, licences, sources) |
| Scripts, Dockerfile, fixtures | `tools/supply-chain/` |
| Cache (never committed) | `.cache/`, git-ignored |

The cache holds `.cache/store/vendor/` (fetched crates), `.cache/store/advisory-dbs/` (RustSec database), `.cache/store/cargo-config.toml` (source replacement), `.cache/image.id` (the built image) and temporary staged copies of the sources, which the scripts delete. Nothing is vendored in the repository: `cargo vendor` writes only into this directory, which is never committed.

`target/` (build output) is not in the sources or in `.cache/`: it lives in a dedicated named Docker volume, one per project, called `portulan-target-<first 16 hex digits of the SHA-256 of the project's absolute path>`, so two projects cannot share a name. The scripts create it and hand it to the invoking UID. `check-all.sh` removes the volumes of the fixtures when it ends and keeps the root workspace's. The image tag is also per checkout (`portulan-supply-chain:local-<hash of the repository path>`) and the scripts run the image by its ID, so two clones do not replace each other's image. List the volumes with `docker volume ls --filter name=portulan-target-`; delete one with `docker volume rm <name>` to force a clean build.

## Fetch

`tools/supply-chain/fetch.sh` is the only step that uses the network.

```sh
bash tools/supply-chain/fetch.sh
```

1. If the image is absent, it builds it (`docker build`): the base image is the official `rust` image of the pinned version, referenced by digest, and `cargo-deny` is built from source at an exact version with `cargo install --locked`.
2. In a container that has network access but no secrets, it runs, in this order:
   1. It deletes the previous vendored sources from the cache.
   2. **The yanked check** (ADR 0021): for every registry package of the lockfiles it vendors (the root `Cargo.lock` and the `cfg-if-dep` fixture's), it reads the crate's entry in the crates.io sparse index (`https://index.crates.io`) and checks that the locked version is present and not yanked. If a locked version is yanked, the fetch **blocks**: it prints `BLOCKED: <crate> <version> is yanked`, exits non-zero, and the cache is left without vendored sources, so `build.sh` refuses with `cache missing or incomplete` until a clean fetch. The check fails closed: an unreachable index, or a crate or version missing from the index, also blocks. On success it prints `yanked check: PASS (<n> registry package(s) checked)`. The script is `tools/supply-chain/container/yanked.py` (Python 3 of the image, standard library only).
   3. `cargo vendor` on the lockfiles, then `cargo deny fetch db`, which downloads the RustSec advisory database. Both go into `.cache/store/`. `cargo vendor` does not run build scripts or procedural macros.

The fetch container gets: the sources (a read-only copy without `.git`), the cache (writable), the read-only scripts and policy. It gets no host home directory, no Docker socket and no SSH agent. Its environment is limited to `PATH`, `HOME` (the container's), `CARGO_HOME` and `CARGO_TARGET_DIR`.

To rebuild the image (for example after changing the digest): `bash tools/supply-chain/fetch.sh --rebuild-image`.

## Audit

```sh
bash tools/supply-chain/audit.sh
```

Runs `cargo-deny` on advisories, licences and sources with the policy in `deny.toml`, offline, in the isolated container described below. It exits non-zero if anything is found.

- **Advisories**: the RustSec database from the cache. Yanked crates are not checked by the audit, which is offline: `yanked = "allow"` in `deny.toml` stays, because the check is done by the fetch step (ADR 0021, see Fetch).
- **Overrides**: the audit fails as soon as any file named `Cargo.toml` in the audited tree (any letter case, no path excluded, `tools/` included) has a top-level `[patch]` or `[replace]` section, whatever its TOML form (table, dotted key, inline table). The scan, `tools/supply-chain/container/overrides.py`, parses each manifest with the Python 3 `tomllib` of the image, so a comment, a string or `[package.metadata.patch]` is not refused. A manifest that cannot be parsed is refused too, and so is a symlink to a directory (the scan does not follow it, so it could hide a manifest). The message names the section and the manifest. Any exception is decided by the maintainer (ADR 0021); there is no way to record one.
- **Licences**: the allow-list of ADR 0016. An `A OR B` expression passes if one branch is allowed. A package with no declared licence is refused. Any other licence needs a written, justified exception in `deny.toml`.
- **Sources**: crates.io only. Git dependencies are forbidden. Any other source needs a written, justified exception in `deny.toml`. `cargo-deny` ignores path packages, so path dependencies are not covered by this check: they stay visible in `Cargo.toml` and `Cargo.lock` (no source, no checksum) and are left to review (see Limits). `[patch]` and `[replace]` are refused by the override scan above.

The audit also runs first in every build. To audit another directory: `bash tools/supply-chain/audit.sh PATH`. The audit database is as fresh as the last fetch: run `fetch.sh` again to refresh it.

The audit always uses the cached RustSec database and crates.io. The fixtures that need a synthetic advisory database or a local git repository are set up only when `check-all.sh` asks for it explicitly (an internal `--fixture` option of the container script); the content of the audited directory never changes what the audit reads. In particular, tree-level cargo configuration is refused: any entry named `.cargo` anywhere in the audited tree, whatever its type (directory, file or symbolic link), stops the audit and the build with an explicit message, before anything is compiled, because such a file could redirect crates.io to another source (for example a local directory that keeps the genuine checksum of `Cargo.lock`) and bypass the crates.io-only policy. This refusal is the only protection against tree-level configuration, including a `paths` override (cargo joins `paths` arrays across configuration sources, so nothing given on the command line could clear one). In addition, the build commands (`cargo clippy`, `build`, `test`, `metadata`) receive only the source-replacement keys (`source.crates-io.replace-with` and the vendored directory) on the command line (`--config`).

## Offline build

```sh
bash tools/supply-chain/build.sh
```

Runs, in this order, inside a Docker container started with `--network none`:

1. **The isolation probe.** The build stops here, before compiling anything, unless all of these hold:
   - the only network interface is loopback;
   - DNS resolution of a public name fails;
   - a TCP connection to a public IP fails (ports 53, 80, 443);
   - a TCP connection to the host's default gateway fails (ports 22, 53, 80, 443; the address is read from `/proc/net/route` on the host at each run, never written down). A refused connection counts as a failure of the probe, because a peer answered;
   - a tool the probe needs is missing: that is a failure of the probe, not a pass;
   - the environment variables are exactly `PATH`, `HOME`, `CARGO_HOME`, `CARGO_TARGET_DIR`;
   - there is no container-runtime socket, no SSH agent and no `.git` in the container, and the host home directory is not mounted;
   - the mounts are exactly: `/src` (sources, read-only), `/sc` (scripts, read-only), `/policy/deny.toml` (read-only), `/cache` (read-only), `/target` (the writable named volume) and `/tmp` (tmpfs), plus the pseudo-filesystems Docker creates itself (`/proc`, `/sys`, `/dev`, `/dev/pts`, `/dev/shm`, `/dev/mqueue`, their standard masks and the three `/etc` network files). Those are skipped only when path, filesystem type, mount root, mount source and (for the masks) device and options are the standard ones, so a host directory bind-mounted at one of those paths is refused; any other mount, including one under `/dev`, `/proc` or `/sys`, is checked and refused. Every mount point and every entry of the working directories is also tested to be a socket, including a socket bind-mounted over a single file.
2. The audit (above). A failing audit stops the build.
3. `cargo clippy`, `cargo build` and `cargo test`, all with `--locked --offline`. A change that would require updating `Cargo.lock` makes the build fail and never rewrites the lockfile.

The container runs as the invoking user's UID, with a read-only root filesystem, no capabilities and `no-new-privileges`. The rustc version is printed in the log and must equal the version in `rust-toolchain.toml`. The container does not use `rustup`: it puts the pinned toolchain's `bin` directory on `PATH`, and the script compares `rustc --version` with `rust-toolchain.toml` itself.

If the cache is missing or incomplete, `build.sh` stops with the message `cache missing or incomplete` and asks for `fetch.sh`.

To build another project, for example the fixture that depends on `cfg-if`: `bash tools/supply-chain/build.sh tools/supply-chain/fixtures/cfg-if-dep`. The default build never compiles the fixtures.

## Check everything

```sh
bash tools/supply-chain/check-all.sh
```

Runs every acceptance check of the specifications `specs/SPEC-rust-supply-chain-safeguards.md` (AC1 to AC17) and `specs/SPEC-rust-supply-chain-patch-and-yanked.md` (lines `PY-AC<n>`) and prints one `PASS` or `FAIL` line per criterion. It exits 0 only if all pass. The `PY-AC` cases for yanked crates use no live network: they run in a `--network none` container, after the isolation probe, against a synthetic index that only `check-all.sh` selects (an explicit `--index-dir` option; neither the audited tree nor an environment variable can). The `[patch]`/`[replace]` cases work on throw-away copies of the workspace. The fixtures that must fail on purpose are in `tools/supply-chain/fixtures/`:

| Fixture | Proves |
|---|---|
| `licence-forbidden/` | a dependency under `GPL-2.0-only` is rejected |
| `advisory-synthetic/` | a dependency covered by an advisory in a local, synthetic database is rejected |
| `source-disallowed/` | a git dependency is rejected |
| `cfg-if-dep/` | fetch, then cache, then offline build with a real crates.io dependency and the hash in its `Cargo.lock` |
| `yanked-index/` | a synthetic crates.io index (one generic crate, one yanked version) and synthetic lockfiles: a yanked version blocks, a non-yanked one passes, a path-only lockfile checks 0 packages, an unreachable index or a crate or version missing from the index fails closed |
| `unsafe/` | `unsafe` is denied; the documented override works; a missing `// SAFETY:` comment is caught |

The `unsafe/` fixtures are three single files (`denied.rs`, `allowed.rs`, `allowed-undocumented.rs`), not three crates. Each one is copied over `core/src/lib.rs` inside a throw-away copy of the real workspace and compiled with the real `[workspace.lints]`, so that it inherits exactly the lints the product crate has. This was chosen over three minimal crates because a separate crate would need its own copy of the lint configuration, which could drift from the real one.

Two checks need a committed state and are meaningful only after the work is committed: AC2 (`Cargo.lock` is tracked by git) and AC5 (on a fresh `git clone` of HEAD, `fetch.sh` leaves `git status --porcelain` empty; the check reuses the image already built). Before the commit, both report FAIL.

## unsafe: deny by default, allow case by case

`Cargo.toml` sets `unsafe_code = "deny"` in `[workspace.lints.rust]`, and every crate inherits it with `[lints] workspace = true`. `[workspace.lints.clippy]` sets `undocumented_unsafe_blocks = "deny"`.

To allow `unsafe` at one site:

1. put `#[allow(unsafe_code)]` on the smallest item that needs it (the function or the block);
2. put a `// SAFETY:` comment immediately above each `unsafe` block, stating why the block is sound. This written justification is mandatory;
3. `bash tools/supply-chain/build.sh` runs `cargo clippy -- -D warnings`, which fails when a `// SAFETY:` comment is missing.

```rust
#[allow(unsafe_code)]
pub fn read(x: &u8) -> u8 {
    // SAFETY: the pointer comes from a valid reference.
    unsafe { std::ptr::read(x) }
}
```

Never add `#![allow(unsafe_code)]` at crate level, or edit `[workspace.lints]`, without the maintainer's decision. A reviewer must read each `// SAFETY:` comment: the lint checks only that one is present.

## Update the image digest

The maintainer updates the Rust version and the image digest by hand.

1. Change `channel` in `rust-toolchain.toml` and `rust-version` in `Cargo.toml`.
2. Read the digest of the new official image:

   ```sh
   docker buildx imagetools inspect rust:<version> --format '{{.Manifest.Digest}}'
   ```

3. Put it in the `FROM rust@sha256:<digest>` line of `tools/supply-chain/Dockerfile`.
4. Rebuild and re-run everything: `bash tools/supply-chain/fetch.sh --rebuild-image`, then `bash tools/supply-chain/check-all.sh`.

Updating `cargo-deny` is the same, through `CARGO_DENY_VERSION` in the Dockerfile.

## Limits

- The tag-to-digest lookup trusts Docker Hub's answer at the moment it is made. Pinning the digest protects later pulls, not this first one.
- `cargo-deny` is built from crates.io at fetch time with `cargo install --locked`: the supply chain of the audit tool is the same as that of any crate, and is not itself audited.
- Yanked crates are not detected by the offline audit, which has no registry index: `deny.toml` keeps `yanked = "allow"`, and the fetch step checks and blocks (ADR 0021). That check trusts the answer of `index.crates.io` at the time of the fetch; a crate yanked later is detected at the next fetch only. The lockfile, which pins each crate by hash, is the protection against a changed crate, provided the crate comes from crates.io: that is why any `.cargo` entry in the tree is refused (including a symbolic link, which a plain file search would miss) and the source-replacement keys are pinned on the command line (see Audit).
- The sources check does not cover path dependencies: `cargo-deny` ignores path packages, so a `path` dependency can swap in local code and the sources check still passes. It is visible in `Cargo.toml` and in `Cargo.lock` (a package with no source and no checksum) and is left to review. `[patch]` and `[replace]` are refused by the audit's override scan (ADR 0021).
- The fetch step itself does not refuse `[patch]`/`[replace]`: `cargo vendor` runs with the network before any audit, and follows a `[patch]` entry (for example a git URL) in a manifest it reads. The refusal comes at the next audit or build, not before the download. ADR 0039 decides that the fetch refuses it too, before `cargo vendor`. That is not built yet (`specs/SPEC-rust-supply-chain-corrections.md`).
- The yanked check does not compare the index checksum with the one in `Cargo.lock`.
- Licence checks rely on the licence declared in each manifest, not on the source files.
- A container confines the build, it does not isolate it like a virtual machine.
- npm and the front end are not covered yet (`docs/open-questions.md`, O16).
