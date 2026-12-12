# Supply chain: Rust safeguards

This document explains how to run the Rust supply-chain safeguards that ADR 0013 requires and ADR 0016 settles, with the additions of ADR 0021 (refusal of `[patch]`/`[replace]`, yanked check at fetch), ADR 0039 and ADR 0042 (corrections after review). It describes what the code does; the decisions are in the ADRs.

The audit tools are `cargo-deny` and two Python scripts of the image, `tools/supply-chain/container/overrides.py` (refusal of `[patch]`/`[replace]`) and `tools/supply-chain/container/yanked.py` (yanked check), as ADR 0039 amends ADR 0016's "cargo-deny alone". A third script, `tools/supply-chain/container/lints.py`, refuses a workspace member that does not take the workspace lints (see unsafe below).

This policy reduces and confines the risk. It does not remove it. In particular, a container shares the host's kernel and rootful Docker gives root-equivalent power to whoever controls its socket (ADR 0016).

## Prerequisites

- **Docker**, installed in rootful mode, with a reachable daemon. Nothing else is needed on the host: no Rust toolchain, no `cargo-deny`. The Rust toolchain and `cargo-deny` live in the image.
- **bash**, `tar`, `awk`, `sed`, `grep`, `git` and the coreutils (`sha256sum`, `mktemp`, `cut`) on the host, for the scripts in `tools/supply-chain/`.
- **python3** on the host, for `check-all.sh` only: it creates the Unix socket used by the socket-mount negative test, runs the override scan on a host directory, and parses the `cargo metadata` output in AC1 (workspace members, targets and direct dependencies).
- A default route with a gateway on the host (a default route through a point-to-point interface alone, such as a VPN tunnel, is not enough). The isolation probe reads the host's default gateway at run time and proves that the container cannot reach it. A host with no default route does not build, by decision (ADR 0039): `build.sh` and `audit.sh` stop with `no default route with a gateway on the host` before they start a container, and say that the build needs one. Connect the host to a network that has a default route and run it again.
- **A normal user, not root.** `fetch.sh`, `audit.sh`, `build.sh`, `lock.sh` and `check-all.sh` refuse to run as root: they stop with `FAIL: ... must not run as root` before they start any container. The containers run with the invoking user's UID (ADR 0016); under `sudo` or in a root shell that UID would be 0, and the build would run as root in the container. Run the scripts as your own user, without `sudo`.

All commands are run from the repository root.

## What is where

| Item | Location |
|---|---|
| Workspace | `Cargo.toml` (root), three crates, `core/` (`portulan-core`), `executors/http/` (`portulan-executor-http`, the `http` executor) and `executors/stream/` (`portulan-executor-stream`, the stream receiver, no registry dependency), `Cargo.lock` committed |
| Toolchain pin | `rust-toolchain.toml` (exact version) and the image digest in `tools/supply-chain/Dockerfile` |
| Audit policy | `deny.toml` (advisories, licences, sources) |
| Scripts, Dockerfile, fixtures | `tools/supply-chain/` |
| Cache (never committed) | `.cache/`, git-ignored |

The cache holds `.cache/store/vendor/` (fetched crates), `.cache/store/advisory-dbs/` (RustSec database), `.cache/store/cargo-config.toml` (source replacement), `.cache/image.id` (the built image), `.cache/image.dockerfile.sha256` (the SHA-256 of the Dockerfile the image was built from) and temporary staged copies of the sources, which the scripts delete. Nothing is vendored in the repository: `cargo vendor` writes only into this directory, which is never committed.

`target/` (build output) is not in the sources or in `.cache/`: it lives in a dedicated named Docker volume, one per project, called `portulan-target-<first 16 hex digits of the SHA-256 of the project's absolute path>`, so two projects cannot share a name. The scripts create it and hand it to the invoking UID. A new volume belongs to root, so the first build of a project starts one helper container as root to hand the volume over; it prints one line, `target volume: ownership set`, when it runs, and does not run again while the invoking user owns the volume (the check itself runs as the invoking user). **This helper is the only container the tooling starts as root.** It runs with no network, a read-only root filesystem, no capability but `CHOWN`, `no-new-privileges`, and nothing mounted but the volume; it runs `chown` on the volume and nothing else. `check-all.sh` removes the volumes of the fixtures when it ends and keeps the root workspace's. The image tag is also per checkout (`portulan-supply-chain:local-<hash of the repository path>`) and the scripts run the image by its ID, so two clones do not replace each other's image. List the volumes with `docker volume ls --filter name=portulan-target-`; delete one with `docker volume rm <name>` to force a clean build.

## Fetch

`tools/supply-chain/fetch.sh` is the only step that uses the network.

```sh
bash tools/supply-chain/fetch.sh
```

1. It builds the image if it is absent or if the Dockerfile changed since the image was built (`docker build`): the base image is the official `rust` image of the pinned version, referenced by digest, and `cargo-deny` is built from source at an exact version with `cargo install --locked`. When it builds the image it records the SHA-256 of the Dockerfile in `.cache/image.dockerfile.sha256`, next to `.cache/image.id`. `build.sh` and `audit.sh` compare that value with the Dockerfile and stop with `the build image does not match the Dockerfile. Run tools/supply-chain/fetch.sh` when it is absent or different (a changed base digest or `CARGO_DENY_VERSION` would otherwise go unnoticed).
2. In a container that has network access but no secrets, it runs, in this order. The previous cache is replaced only at the very end, when every step succeeded (ADR 0039):
   1. **The override scan** (ADR 0039, ADR 0021): the same `overrides.py` as the audit's refuses a `[patch]` or `[replace]` section in any manifest of the tree, before anything is downloaded (`cargo vendor` follows a `[patch]` entry). The refusal leaves the cache as it was.
   2. **The yanked check** (ADR 0021): for every registry package of the lockfiles it vendors (the root `Cargo.lock` and the `cfg-if-dep` fixture's), it reads the crate's entry in the crates.io sparse index (`https://index.crates.io`) and checks that the locked version is present and explicitly not yanked: only `"yanked": false` passes. A missing key, `null`, a string, a number or an index line that is not a JSON object blocks. If a locked version is yanked, the fetch **blocks**: it prints `BLOCKED: <crate> <version> is yanked`, exits non-zero, and removes the vendored sources and `cargo-config.toml` from the cache (`yanked.py` exits 3), so `build.sh` refuses with `cache missing or incomplete` until a clean fetch. When the check cannot decide (an unreachable index, a crate or version missing from the index, an unreadable lockfile; `yanked.py` exits 1) the fetch also fails, but the previous valid cache is kept (ADR 0039). On success it prints `yanked check: PASS (<n> registry package(s) checked)`. The script is `tools/supply-chain/container/yanked.py` (Python 3 of the image, standard library only).
   3. `cargo vendor` on the lockfiles, into a new directory `.cache/store/vendor.new`, then `cargo deny fetch db`, which downloads the RustSec advisory database into `.cache/store/`. `cargo vendor` does not run build scripts or procedural macros.
   4. **The swap**: `vendor.new` becomes `vendor` and the configuration that `cargo vendor` printed becomes `cargo-config.toml`, which names `/cache/vendor`, not the temporary directory. A failure at any earlier step keeps the previous `vendor/` and `cargo-config.toml`, and no temporary directory is left in the cache.

The fetch container gets: the sources (a read-only copy, see Staging below), the cache (writable), the read-only scripts and policy. It gets no host home directory, no Docker socket and no SSH agent. Its environment is limited to `PATH`, `HOME` (the container's), `CARGO_HOME` and `CARGO_TARGET_DIR`.

**Staging.** Each container receives a copy of the sources made by `sc_stage` (`tools/supply-chain/lib.sh`). When the project directory is inside a git work tree and is not itself ignored by it, the copy holds what `git ls-files --cached --others --exclude-standard` lists: the tracked files plus the untracked files that are not ignored (ADR 0039), without the tracked files deleted from the work tree. A file that git ignores (an `.env` file, a key left in the checkout) does not enter. The four local exclusions stay on top of the git list, narrower than the letter of ADR 0039 (ADR 0042): `factory-logs`, `.harness`, `.claude` and `specs`, plus `.cache` and `target`. Git is run with the user's and the system's configuration left out. Otherwise (a project outside any repository, or in an ignored directory such as the throw-away copies of `check-all.sh` under `.cache/`) the copy is the whole directory with the same exclusions. In both cases the copy is filtered again, so that no entry named `.git` is left at any depth (git lists a nested repository as one directory), and the probe refuses a container whose `/src` holds one. A directory that cannot be read makes the staging fail.

To rebuild the image (for example after changing the digest): `bash tools/supply-chain/fetch.sh --rebuild-image`.

## Add crates to `Cargo.lock`

```sh
bash tools/supply-chain/lock.sh
```

`lock.sh` runs cargo's resolution in the supply-chain image, with the network, with no secret and no host home mounted, as the invoking UID (never root). The container gets a writable copy of the sources and the read-only scripts, and the only file taken back is `Cargo.lock`. It adds the entries that the manifests need and changes no version that is already locked; where nothing is missing it leaves `Cargo.lock` byte-identical. It refuses `[patch]` and `[replace]` like the fetch. Run `bash tools/supply-chain/fetch.sh` after it, so that the yanked check covers the new packages and the new crates are vendored.

## Add a dependency

A dependency is added deliberately (ADR 0013): it needs a written reason, and a row in the table below. The steps:

1. Add the crate to the `[dependencies]` table of the member's `Cargo.toml`, and a row to the table below with the reason and the licence expression.
2. Resolve it into `Cargo.lock`: `bash tools/supply-chain/lock.sh`.
3. Fetch it, so that the yanked check covers it and it is vendored into the cache: `bash tools/supply-chain/fetch.sh`.
4. Build: `bash tools/supply-chain/build.sh`. The audit refuses a licence outside the allow-list of `deny.toml`; adding an exception is a decision of the maintainer.

Direct dependencies of `portulan-core`:

| Crate | Reason | Licence expression |
|---|---|---|
| `serde` (feature `derive`) | Serialisation of the data model and the collector output (ADR 0028). | MIT OR Apache-2.0 |
| `serde_json` | JSON reading and writing, with strict rejection of unknown fields and duplicate keys. | MIT OR Apache-2.0 |
| `rquickjs` 0.15 (`default-features = false`, so no feature is enabled) | The bounded JavaScript engine that runs module scripts (ADR 0030). It exposes the memory limit, the stack limit and the interrupt handler through safe functions, so the runtime needs no `unsafe`. | MIT |
| `yaml-rust2` 0.13 | Reads YAML manifests through its event interface, so that anchors, aliases, tags, merge keys, duplicate keys and several documents can be refused (ADR 0031). | MIT OR Apache-2.0 |
| `postgres` 0.19 (resolved to 0.19.15) | The synchronous PostgreSQL client of the store (ADR 0013). It is built on `tokio-postgres`; the core uses standard-library threads and exposes no async runtime. Only Unix-socket and plain loopback connections are tested; TLS to a remote server waits for its own decision. The maintainer accepted it with the 70 packages listed below on 12 December 2026. | MIT OR Apache-2.0 |
| `argon2` 0.6 (resolved to 0.6.0, default features) | Argon2id password hashing for the login (ADR 0029, Q4 of SPEC-login-and-local-accounts, RFC 9106). Adds `argon2`, `blake2`, `password-hash`, `phc` and `base64ct`: 5 packages. | MIT OR Apache-2.0 |
| `getrandom` 0.4 | The operating system's CSPRNG, for session tokens and the setup token (Q3). Already in `Cargo.lock` through `postgres` and `argon2`: 0 packages added. | MIT OR Apache-2.0 |
| `sha2` 0.11 | SHA-256 of a session token, so the store keeps only a hash of it. Already in `Cargo.lock` through `postgres`: 0 packages added. | MIT OR Apache-2.0 |
| `hyper` 1 (resolved to 1.13.1, features `server` and `http1`) | The HTTP/1.1 server of the core (ADR 0013, Q1 of SPEC-login-and-local-accounts: "hyper sur tokio"). Adds `hyper`, `http`, `http-body`, `httparse`, `httpdate`, `atomic-waker`: 6 packages (`bytes`, `itoa`, `smallvec`, `pin-project-lite`, `futures-core` and `tokio` were present). | MIT |
| `hyper-util` 0.1 (feature `tokio`) | `TokioIo` and `TokioTimer`, which run hyper on tokio. Adds `hyper-util`: 1 package. | MIT |
| `http-body-util` 0.1 | Reads a request body with a size cap (`Limited`) and builds a response body (`Full`). Adds `http-body-util`: 1 package. | MIT |
| `tokio` 1 (features `rt-multi-thread` and `net`) | The runtime the server runs on. Already in `Cargo.lock` through `postgres`: 0 packages added. The core's synchronous PostgreSQL clients run on `spawn_blocking` threads. | MIT |

The login adds 13 registry packages to `Cargo.lock`, measured as a diff against the base commit (ceiling of Q17: 40): `argon2`, `atomic-waker`, `base64ct`, `blake2`, `http`, `http-body`, `http-body-util`, `httparse`, `httpdate`, `hyper`, `hyper-util`, `password-hash` and `phc`. Each comes from crates.io and has its checksum. `deny.toml` is unchanged. The licence expressions are read from the vendored `Cargo.toml` of each crate; the transitive ones are `MIT`, `MIT OR Apache-2.0` or `Apache-2.0 OR MIT`.

No `[dev-dependencies]` and no `[build-dependencies]` are added: the storage tests use `postgres` itself.

The lists below are read from `Cargo.lock`. `rquickjs` resolves to exactly the 10 packages that ADR 0030 records: `rquickjs`, `rquickjs-core`, `rquickjs-sys` (which compiles QuickJS), `cc`, `find-msvc-tools`, `shlex`, `hashbrown`, `foldhash`, `equivalent` and `allocator-api2`. `yaml-rust2` resolves to 14 packages: `yaml-rust2`, `arraydeque`, `encoding_rs`, `hashlink`, `hashbrown`, `allocator-api2`, `equivalent`, `foldhash`, `cfg-if`, `core_detect`, `multiversion_no_op`, `rustversion`, `scopeguard` and `simdutf8`. The two lists share `hashbrown`, `allocator-api2`, `equivalent` and `foldhash`, so `Cargo.lock` gains 20 packages in all. `cfg-if`, `core_detect`, `multiversion_no_op`, `rustversion`, `scopeguard` and `simdutf8` come in through `encoding_rs`. Each comes from crates.io and has its checksum in `Cargo.lock`.

`rquickjs-sys` compiles C (QuickJS) in the build container, so the image must provide a C compiler. The pinned image has `cc`, `gcc` and `ar` (ADR 0030); the build runs offline and `unsafe` stays denied in the core's own sources.

`postgres` resolves to 70 packages that `Cargo.lock` gains, all from crates.io with their checksums: `async-trait`, `base64` 0.23.1, `bitflags`, `block-buffer`, `bumpalo`, `byteorder`, `bytes`, `chacha20`, `cmov`, `const-oid`, `cpufeatures`, `crypto-common`, `ctutils`, `digest`, `fallible-iterator`, `futures-channel`, `futures-core`, `futures-sink`, `futures-task`, `futures-util`, `getrandom` 0.4.4, `hmac`, `hybrid-array`, `js-sys`, `libredox`, `lock_api`, `log`, `md-5`, `mio`, `objc2-core-foundation`, `objc2-system-configuration`, `parking_lot`, `parking_lot_core`, `percent-encoding`, `phf`, `phf_shared`, `pin-project-lite`, `postgres` 0.19.15, `postgres-protocol`, `postgres-types`, `r-efi`, `rand` 0.10.5, `rand_core`, `redox_syscall`, `sha2`, `siphasher`, `slab`, `smallvec`, `socket2`, `stringprep`, `tinyvec`, `tokio` 1.54.2, `tokio-postgres` 0.7.19, `tokio-util`, `typenum`, `unicode-bidi`, `unicode-normalization`, `unicode-properties`, `wasi` 0.14.7, `wasip2`, `wasite`, `wasm-bindgen`, `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared`, `web-sys`, `whoami`, `windows-link`, `windows-sys` 0.61.2 and `wit-bindgen`. About 25 of them are Windows, wasm or macOS stubs that are never built on Linux. `deny.toml` is unchanged. The count was above the 60 that the specification proposed as a threshold; the maintainer accepted the measured set, and any package beyond it stops a cycle.

### The test server

The storage tests of the core need a PostgreSQL server inside the build container, which has no network. `tools/supply-chain/Dockerfile` installs the distribution's `postgresql` and `libnss-wrapper` packages at image build time, when the network is available, as it is for `cargo-deny`. No cluster is created at install time (`create_main_cluster = false`). The tests start a throwaway cluster in `/tmp` (a tmpfs) on a Unix socket, with the container's non-root user, and a watchdog removes it when the test program ends. `libnss-wrapper` lets `initdb` and `postgres` find a user name for the container's numeric UID, which has no `/etc/passwd` entry.

These packages come from the distribution, not from crates.io. `Cargo.lock` does not pin them and `cargo-deny` does not audit them; the image digest pins the base image only, so the server version is the one that the distribution ships on the day the image is built. `container/run.sh` is unchanged.

No JSON Schema generator or validator and no date crate is used: the schemas are written by hand and dates are validated in the core.

## Audit

```sh
bash tools/supply-chain/audit.sh
```

Runs `cargo-deny` on advisories, licences and sources with the policy in `deny.toml`, offline, in the isolated container described below. It exits non-zero if anything is found.

- **Advisories**: the RustSec database from the cache. Yanked crates are not checked by the audit, which is offline: `yanked = "allow"` in `deny.toml` stays, because the check is done by the fetch step (ADR 0021, see Fetch).
- **Overrides**: the audit fails as soon as any file named `Cargo.toml` in the audited tree (any letter case, no path excluded, `tools/` included) has a top-level `[patch]` or `[replace]` section, whatever its TOML form (table, dotted key, inline table). The scan, `tools/supply-chain/container/overrides.py`, parses each manifest with the Python 3 `tomllib` of the image, so a comment, a string or `[package.metadata.patch]` is not refused. A manifest that cannot be parsed is refused too, and so is a symlink to a directory (the scan does not follow it, so it could hide a manifest). The message names the section and the manifest. Any exception is decided by the maintainer (ADR 0021); there is no way to record one.
- **Licences**: the allow-list of ADR 0016. An `A OR B` expression passes if one branch is allowed. A package with no declared licence and no licence file that `cargo-deny` recognises as an allowed licence is refused; a package with no `license` field but a licence file that it recognises passes (ADR 0042, which amends ADR 0016). Any other licence needs a written, justified exception in `deny.toml`.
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
   - there is no container-runtime socket, no SSH agent and no `.git` entry at any depth in `/src`, and the host home directory is not mounted;
   - the mounts are exactly: `/src` (sources, read-only), `/sc` (scripts, read-only), `/policy/deny.toml` (read-only), `/cache` (read-only), `/target` (the writable named volume) and `/tmp` (tmpfs), plus the pseudo-filesystems Docker creates itself (`/proc`, `/sys`, `/dev`, `/dev/pts`, `/dev/shm`, `/dev/mqueue`, their standard masks and the three `/etc` network files). Those are skipped only when path, filesystem type, mount root, mount source and (for the masks) device and options are the standard ones, so a host directory bind-mounted at one of those paths is refused; any other mount, including one under `/dev`, `/proc` or `/sys`, is checked and refused. Every mount point and every entry of the working directories is also tested to be a socket, including a socket bind-mounted over a single file.
2. The audit (above). A failing audit stops the build.
3. The `unsafe` rules on every workspace member (see unsafe below), then `cargo clippy`, `cargo build` and `cargo test`, all with `--locked --offline`. A change that would require updating `Cargo.lock` makes the build fail and never rewrites the lockfile.

The container runs as the invoking user's UID, with a read-only root filesystem, no capabilities and `no-new-privileges`. The rustc version is printed in the log and must equal the version in `rust-toolchain.toml`. The container does not use `rustup`: it puts the pinned toolchain's `bin` directory on `PATH`, and the script compares `rustc --version` with `rust-toolchain.toml` itself.

If the cache is missing or incomplete, `build.sh` stops with the message `cache missing or incomplete` and asks for `fetch.sh`.

To build another project, for example the fixture that depends on `cfg-if`: `bash tools/supply-chain/build.sh tools/supply-chain/fixtures/cfg-if-dep`. The default build never compiles the fixtures.

## Check everything

```sh
bash tools/supply-chain/check-all.sh
```

Runs every acceptance check of the specifications `specs/SPEC-rust-supply-chain-safeguards.md` (AC1 to AC17), `specs/SPEC-rust-supply-chain-patch-and-yanked.md` (lines `PY-AC<n>`) and `specs/SPEC-rust-supply-chain-corrections.md` (lines `SC-AC<n>`) and prints one `PASS` or `FAIL` line per criterion. It exits 0 only if all pass. It refuses to run as root: the root test lives in one function of `lib.sh` that reads the UID through one overridable function, and `check-all.sh` shows the refusal of each entry script by replacing that function inside a subshell (an entry script is a new process, so an override set by `check-all.sh` would not reach it; each entry script holds only one call to a `sc_main_*` function of `lib.sh`). The test-only settings of `lib.sh` (the extra `docker run` arguments, the extra environment words after `env -i`, the routing table file, the raw staging) are assigned inside `lib.sh` and are never read from the caller's environment. `check-all.sh` labels the containers it starts and removes only those: when a target volume is held by another container, it stops with a message that names the volume and the container, and removes nothing. The `PY-AC` cases for yanked crates use no live network: they run in a `--network none` container, after the isolation probe, against a synthetic index that only `check-all.sh` selects (an explicit `--index-dir` option; neither the audited tree nor an environment variable can). The `[patch]`/`[replace]` cases work on throw-away copies of the workspace. The fixtures that must fail on purpose are in `tools/supply-chain/fixtures/`:

| Fixture | Proves |
|---|---|
| `licence-forbidden/` | a dependency under `GPL-2.0-only` is rejected |
| `licence-none/` | a dependency with no `license`, no `license-file` and no licence file is rejected, and the output names it |
| `licence-or/` | a dependency under `GPL-2.0-only OR MIT` passes (one branch is allowed) |
| `licence-file/` | a dependency with no `license` field and a `LICENSE` file holding the MIT text passes (ADR 0042) |
| `advisory-synthetic/` | a dependency covered by an advisory in a local, synthetic database is rejected |
| `source-disallowed/` | a git dependency is rejected |
| `cfg-if-dep/` | fetch, then cache, then offline build with a real crates.io dependency and the hash in its `Cargo.lock` |
| `yanked-index/` | a synthetic crates.io index (one generic crate, one yanked version) and synthetic lockfiles: a yanked version blocks, a non-yanked one passes, a path-only lockfile checks 0 packages, an unreachable index or a crate or version missing from the index fails closed; versions whose `yanked` value is absent, `null`, `"false"` or `1` block; an index line that is not a JSON object fails with a message and no traceback |
| `unsafe/` | `unsafe` is denied; the documented override works; a missing `// SAFETY:` comment is caught |

The `unsafe/` fixtures are three single files (`denied.rs`, `allowed.rs`, `allowed-undocumented.rs`), not three crates. Each one is copied over `core/src/lib.rs` inside a throw-away copy of the real workspace and compiled with the real `[workspace.lints]`, so that it inherits exactly the lints the product crate has. This was chosen over three minimal crates because a separate crate would need its own copy of the lint configuration, which could drift from the real one.

The specification `specs/SPEC-core-model-and-collector-output.md` amends the checks AC1 to AC3 for the first dependencies (one member `portulan-core` with a lib target, direct dependencies exactly `serde` and `serde_json`, every other lock entry from crates.io with a checksum) and adds two lines:

- `CORE-AC1`: the core knows no service (ADR 0002, ADR 0030). `grep -rniwE` over `core/src` and `core/migrations` (each when it exists) fails, and prints each match, when it finds a product or protocol name. The list of names lives in `check-all-checks.sh` only, never in the core. Adding a product to the list needs no decision; removing one does.
- `CORE-AC1-G`: the guard's own test. It copies `core/src` to a scratch directory, adds a file that contains a listed name, and asserts that the guard fails there and names the file.

Two checks need a committed state and are meaningful only after the work is committed: AC2 (`Cargo.lock` is tracked by git) and AC5 (on a fresh `git clone` of HEAD, `fetch.sh` leaves `git status --porcelain` empty; the check reuses the image already built). Before the commit, both report FAIL. SC-AC37 does not depend on a commit: it compares `Cargo.lock` before and after `lock.sh`.

## unsafe: deny by default, allow case by case

`Cargo.toml` sets `unsafe_code = "deny"` in `[workspace.lints.rust]`, and every crate inherits it with `[lints] workspace = true`. `[workspace.lints.clippy]` sets `undocumented_unsafe_blocks = "deny"`.

To allow `unsafe` at one site:

1. put `#[allow(unsafe_code)]` on the smallest item that needs it (the function or the block);
2. put a `// SAFETY:` comment immediately above each `unsafe` block, stating why the block is sound. This written justification is mandatory;
3. `bash tools/supply-chain/build.sh` runs `cargo clippy -- -D warnings -D unsafe_code -F clippy::undocumented_unsafe_blocks`, which fails when a `// SAFETY:` comment is missing.

```rust
#[allow(unsafe_code)]
pub fn read(x: &u8) -> u8 {
    // SAFETY: the pointer comes from a valid reference.
    unsafe { std::ptr::read(x) }
}
```

**The rules reach every crate of the workspace, whatever its manifest says.** The lints of `[workspace.lints]` apply to a crate only if its manifest says `[lints] workspace = true`, so the build uses two barriers (ADR 0016, `specs/SPEC-rust-supply-chain-corrections.md`):

1. Before anything is compiled, `tools/supply-chain/container/lints.py` reads the manifest of every workspace member (from `cargo metadata`) and refuses a member whose `[lints]` table is not exactly `workspace = true`: a member without it, or with a lint table of its own such as `[lints.rust] unsafe_code = "allow"`, stops the build with a `REFUSED:` line. It does not apply to a project whose root defines no `[workspace.lints]` (the test projects).
2. The clippy command line carries the rules itself: `-D unsafe_code`, and `-F clippy::undocumented_unsafe_blocks` (forbid), so that `#![allow(clippy::undocumented_unsafe_blocks)]` in a source file is an error. `#[allow(unsafe_code)]` on an item still overrides the deny, which is the documented way to allow `unsafe`. These flags only apply to clippy, which is why the build runs clippy before `cargo build`.

`check-all.sh` shows each of these refusals on throw-away copies of the workspace (SC-AC4 to SC-AC7). The `unsafe` test mode of the container script compiles the library target of `portulan-core` only (`cargo clippy -p portulan-core --lib`), so a binary or an integration test of that crate does not make the `unsafe` test cases fail for a reason unrelated to `unsafe`.

Never add `#![allow(unsafe_code)]` at crate level, or edit `[workspace.lints]`, without the maintainer's decision: no tool enforces it, it stays a review rule (Limits). A reviewer must read each `// SAFETY:` comment: the lint checks only that one is present.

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
- The yanked check does not compare the index checksum with the one in `Cargo.lock`.
- Licence checks rely on the licence declared in each manifest, or, when none is declared, on a licence file that `cargo-deny` recognises (ADR 0042); they do not read the source files.
- Probe conditions tested negatively: (a) (an extra network is refused, AC8), (b) (a name made to resolve locally is refused, SC-AC24), the TCP function of (c) and (d) (on loopback, against a peer that answers and a port that refuses, SC-AC25), the gateway address of (d) (empty and malformed, SC-AC26), the environment, the sockets and the mounts (AC9, SC-AC27). Not tested negatively: conditions (c) and (d) as such, which cannot be made to fail for real without a network; a connection that is dropped silently counts as a pass by design.
- `#![allow(unsafe_code)]` at crate level is not refused by any tool: a text search on Rust source is easy to defeat and a real check needs a parser that the image does not have. It stays a review rule.
- Whether clippy applies the lints to a member's `build.rs` was not checked.
- A container confines the build, it does not isolate it like a virtual machine.
- npm and the front end are not covered yet (`docs/open-questions.md`, O16).
