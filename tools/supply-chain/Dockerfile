# Build and audit image (ADR 0016). The base is the official `rust` image of the
# pinned toolchain, referenced by digest, never by tag alone. To update it, follow
# "Update the image digest" in docs/supply-chain.md; the maintainer does this by hand.
#
# The image build is the only place where the network is used besides the fetch
# step: `cargo install --locked` downloads cargo-deny and its own dependencies.
FROM rust@sha256:df62ac7989cb1de3fe91497ed50fdb5148534baafcb75bdabef0a5f7b965f7a2

ARG CARGO_DENY_VERSION=0.22.3

# clippy is needed by the `undocumented_unsafe_blocks` check (ADR 0016).
# cargo-deny is built at an exact version, from its own lockfile (--locked).
RUN rustup component add clippy \
 && cargo install --locked --root /opt/tools cargo-deny --version "${CARGO_DENY_VERSION}" \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git \
 && ln -s /usr/local/rustup/toolchains/* /opt/toolchain

# A PostgreSQL server for the storage tests of the core (ADR 0013; SPEC-collection-
# scheduling-and-storage Q1, the maintainer's answer of 10 December 2026): the
# distribution's server packages, installed here, at image build time, like cargo-deny.
# The tests start a throwaway cluster in /tmp, on a Unix socket, as the container's
# non-root user. No cluster is created at install time. libnss-wrapper lets postgres
# find a user name for the container's numeric UID, which has no /etc/passwd entry.
# These packages come from the distribution, not from crates.io: Cargo.lock does not
# pin them and cargo-deny does not audit them (docs/supply-chain.md, "The test server").
RUN mkdir -p /etc/postgresql-common \
 && printf 'create_main_cluster = false\n' > /etc/postgresql-common/createcluster.conf \
 && apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends postgresql libnss-wrapper \
 && rm -rf /var/lib/apt/lists/*
