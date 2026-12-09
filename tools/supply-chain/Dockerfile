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
