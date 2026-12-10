# Architecture decision records

Each record states its context, the decision and its consequences.

- `Status: Accepted`: decided by the maintainer. Only he accepts a record.
- `Status: Proposed`: drafted by an agent for the maintainer to settle. It binds nobody.
- `Status: Superseded by NNNN`: replaced by a later record. Never edit an accepted decision in place.

Anything not yet decided goes in [`../open-questions.md`](../open-questions.md).

| # | Title |
|---|---|
| [0001](0001-identity-and-scope.md) | Identity and scope |
| [0002](0002-contract-and-service-agnostic-core.md) | A contract and a core that knows no service |
| [0003](0003-software-freshness.md) | Software freshness |
| [0004](0004-modules.md) | Modules |
| [0005](0005-fixed-api-enriched-by-manifests.md) | A fixed API whose content modules enrich |
| [0006](0006-entity-model.md) | Entity model: entities, links, roles |
| [0007](0007-acting-on-the-infrastructure.md) | Acting on the infrastructure |
| [0008](0008-security-and-trust.md) | Security and trust |
| [0009](0009-mcp-and-ai-access.md) | MCP and AI access |
| [0010](0010-vocabulary.md) | Vocabulary |
| [0011](0011-executors-protocol-transport.md) | Executors, protocol and transport |
| [0012](0012-front-end.md) | Front end |
| [0013](0013-stack-and-supply-chain.md) | Stack and supply chain |
| [0014](0014-first-usable-version.md) | First usable version |
| [0015](0015-working-method.md) | Working method |
| [0016](0016-rust-supply-chain-tooling.md) | Rust supply-chain tooling |
| [0017](0017-named-collections.md) | The core names a collection; the target holds the command |
| [0018](0018-first-version-covers-the-four-drifts.md) | The first version covers the four acceptance drifts |
| [0019](0019-coverage-degree-for-every-entity.md) | Every entity has a coverage degree |
| [0020](0020-front-end-first-choices.md) | Front end: first interface choices |
| [0021](0021-rust-supply-chain-follow-ups.md) | Rust supply chain: patch sections and yanked crates |
| [0022](0022-module-manifest-in-scope.md) | The module manifest is in scope |
| [0023](0023-http-collection-executor.md) | HTTP API collection runs in an executor next to the core |
| [0024](0024-api-credentials.md) | API credentials on appliances |
| [0025](0025-policy-delivery-format-capabilities-extraction.md) | Policy delivery, file format, executor capabilities, extraction |
| [0026](0026-first-collectors-access.md) | First collectors: access paths and scope |
| [0027](0027-drift-rules-and-privileged-reads.md) | First-version drift rules and privileged reads |
| [0028](0028-collector-output-conventions.md) | What every collector emits |
| [0029](0029-access-pinning-login.md) | OPNsense and OpenWrt access, pinning, interface login |
| [0030](0030-module-model-manifest-and-embedded-javascript.md) | Modules: a declarative manifest, plus JavaScript run by an engine embedded in the core |
| [0031](0031-yaml-manifests-read-with-yaml-rust2.md) | The core reads YAML manifests with yaml-rust2 |
| [0032](0032-module-scripts-requests-language-names.md) | Module scripts may request collections; scope of "no language imposed"; module names |
| [0033](0033-front-end-phone-menu-and-theme.md) | Front end: drawer menu on a phone; light or dark follows the system |
| [0034](0034-http-credential-header-and-accepted-methods.md) | HTTP collection: a generic credential header, and accepted request methods as a per-module setting |
| [0035](0035-http-appliances-enrolment-grants-sources-applications.md) | Appliances read over HTTP: enrolment, Proxmox VE grant, OPNsense latest version, first application modules |
| [0036](0036-executor-protocol-base-profile.md) | Executor protocol: base wire profile |
| [0037](0037-request-methods-declared-and-opt-in.md) | Request methods: declared by the manifest, opt-in beyond GET |
| [0038](0038-collection-details-roots-package-manager-absent-fields-applications.md) | Collection details: public roots for internet destinations, latest version from the package manager, absent record fields, application modules |
| [0039](0039-rust-supply-chain-corrections.md) | Rust supply chain: corrections after review |
