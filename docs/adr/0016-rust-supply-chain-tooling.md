# 0016. Rust supply-chain tooling

- Status: Accepted
- Decided by: the maintainer, 9 December 2026
- Amended by: ADR 0039 (the audit tools are cargo-deny and two Python scripts; fetch, staged copy and default-route rules)

## Context

ADR 0013 states the supply-chain policy but leaves the tools open. Choosing Rust holds only on condition of that protection, so it must exist before the first dependency. The maintainer settled the choices below as answers to the specification `specs/SPEC-rust-supply-chain-safeguards.md`.

## Decision

### Workspace

- The Rust workspace root is the repository root.
- The first crate lives in `core/` and is named `portulan-core`. It is empty for now and has `publish = false`.
- The crate's licence expression is `AGPL-3.0-or-later` (this refines ADR 0001).
- `Cargo.lock` is committed, and builds never rewrite it.

### Toolchain and isolation

- Rust 1.100.1 is pinned in `rust-toolchain.toml` and by the official `rust` Docker image of that version, referenced by digest. The edition is the newest one that this toolchain stabilises. The maintainer updates the digest by hand, with a documented command.
- Builds are isolated with **Docker** (installed in rootful mode). The build runs with `--network none`.
- Before each compilation, a probe proves the isolation. Compilation does not start unless all of these hold:
  - only the loopback interface exists;
  - DNS resolution of a public name fails;
  - a TCP connection to a public IP fails;
  - a connection to the host's gateway, read at run time, fails.
- What enters the build container:
  - the sources, read-only, without `.git`;
  - the dependency cache, read-only;
  - `target/`, in a dedicated volume outside the sources.

  The container runs as a non-root user with the invoking user's UID. Its environment is limited to `PATH`, `HOME` (the container's own), `CARGO_HOME` and `CARGO_TARGET_DIR`. It gets no host home directory, no Docker socket and no SSH agent.

### Fetch and cache

- Fetching runs in a container that has network access but no secrets.
- The cache lives in a git-ignored directory inside the repository and is never committed. Running `cargo vendor` into that directory is accepted as the cache mechanism. ADR 0013's rejection of vendoring covers committing dependencies, not this mechanism.
- The RustSec advisory database is fetched in the same step, so the audit runs offline.

### Audit

- The tool is **cargo-deny** alone. It is built at an exact version with `cargo install --locked` inside the pinned image.
- **Every build runs the audit first and refuses to compile if it fails.**
- Sources: crates.io only. Git dependencies are forbidden. Any other source needs a written, justified exception.
- Allowed licences:
  - MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception;
  - BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD;
  - CC0-1.0, Unicode-3.0, MPL-2.0;
  - GPL-3.0-or-later, LGPL-3.0-or-later;
  - AGPL-3.0-only, AGPL-3.0-or-later.

  An `A OR B` expression passes if one branch is allowed. A package with no declared licence is refused. Any other licence needs a written, justified exception.

### unsafe

- `unsafe_code = "deny"` is set at workspace level.
- A site may allow it with `#[allow(unsafe_code)]` and a mandatory `// SAFETY:` comment. The clippy lint `undocumented_unsafe_blocks` checks that the comment is present.

### Tooling

- The Dockerfile, the bash scripts and the test fixtures live in `tools/supply-chain/`.

## Consequences

- The first factory cycle, which produced documents only, is over. Code, build files and dependency manifests are now allowed, and they go through pull requests.
- Moving to a new Rust version or a new image digest is a deliberate act by the maintainer.
- Rootful Docker gives root-equivalent power to whoever controls its socket. The container shares the host kernel: it confines the build but does not isolate it the way a VM would.
- The npm and front-end side of ADR 0013 is still to be done (`docs/open-questions.md`).
