# SPEC — Core data model and collector output contract (Rust, `core/`)
Status: DELIVERED
Blocking questions: none
Files scope: core/**, schemas/**, Cargo.toml, Cargo.lock, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, tools/supply-chain/container/fetch.sh, docs/supply-chain.md, README.md
Depends on: SPEC-rust-supply-chain-corrections
Priority: 2

## Context

- **Decisions this spec builds on (all Accepted, never contradicted here):**
  - **ADR 0002, ADR 0004, ADR 0005, ADR 0022 and ADR 0030. The core is agnostic.**
    - The core knows no service. A module is added without recompiling the core.
    - A module's manifest declares what the module brings: entities, measures and states, links (ADR 0005), and what each named collection returns (ADR 0022).
    - ADR 0030: "The names of what a module reports are declared by the module's manifest. They are never a list fixed in the core." A closed list in the core is acceptable only where an ADR closes it.
    - **Rule this spec applies everywhere:** the core fixes the *shape* of what a collector emits, and the few sets that an ADR closes (entity types, coverage degrees, UCUM units, software levels, the state ranking). It never fixes a measure name, a state name, a state's words, a dataset, a field or a link type. A module that reports something no module reported before needs no change to `core/`. AC23 tests exactly that.
  - **ADR 0006 and ADR 0019. Entity model.**
    - There are four entity types: equipment, guest, service and network.
    - Merging and linking use identifiers that modules supply. Strong identifiers are the machine identifier and the serial number. Weak identifiers are the MAC address, the IP address and the host name.
    - Every entity has one of four coverage degrees, numbered 1 to 4: declared, seen from outside, module in read, module with roles.
  - **ADR 0028. What every collector emits.**
    - Every string read from equipment, host names included, is wrapped in an envelope with a `provenance` field.
    - Measures have dotted names (for example `memory.used`) and use a closed list of UCUM units. The core converts units. "Memory used = total − available." Sensor channels reported in millivolts are "not provided".
    - A value that is not provided has its field absent, and the field is listed in a `not_provided` list of dotted paths. There is no "not applicable" state.
    - Each module declares the coverage degree it brings to each entity.
    - The Proxmox Backup Server version dates are "labelled as such".
  - **ADR 0003. Freshness.**
    - Four levels: firmware and OS, packages, applications, container images.
    - Installed version, the latest version on the same release channel, and lag expressed as a duration.
    - Release series: a newer series is information while the installed series is maintained, and an alert once it is not.
    - Three optional dates with distinct names: publication of the installed version, installation on the device, publication of the latest version.
    - "Not provided" is a normal state for any of them.
  - **ADR 0020. Worst state of an entity.** The order is: unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine. "Unreachable and stale both count in 'needs attention'." The "needs attention" count is alerts plus warnings, and information items are not counted.
  - **ADR 0027. Drift rules.** A fixed set of operators, combined with "all / at least one", and no query language. Drifts 1 to 3 test things that are not numbers: whether a garbage collection is scheduled, which clients a share is open to, whether a pool is protected by parity only. The collector output must therefore carry non-numeric states and multi-valued records, not only measures and versions. The rule format itself is **not** in this spec (see Out of scope and Q18).
  - **ADR 0013, ADR 0016 and ADR 0021. Supply chain.**
    - Few dependencies, and each one needs a reason.
    - Lockfile pinning; the audit runs first in every build.
    - Licence allow-list in `deny.toml`; crates.io is the only source.
    - Offline build in the container through `tools/supply-chain/build.sh`, after `tools/supply-chain/fetch.sh`.
    - `unsafe_code = "deny"`.
  - **ADR 0001.** Every fixture is generic.
  - **ADR 0009 and CLAUDE.md §6.** Text from equipment is untrusted.
- **ADR 0013 and ADR 0010.**
  - ADR 0013 says "The core API is HTTP + JSON, with a published schema". That is about the API; no ADR fixes the format of collector output (Q4).
  - ADR 0010 says the UCUM candidate was "not adopted". ADR 0028, decided later, now requires UCUM units. This spec follows ADR 0028 and borrows UCUM codes only, without implementing UCUM, as ADR 0010's "vocabulary, not the machinery" requires.
- **`docs/drafts/contract.md` is PROPOSED material.** Its §11 recommendations are cited only as the origin of defaults. ADRs 0022–0029 settled several of its questions:
  - item 14 (drift rules) by ADR 0027;
  - items 15, 17 and 18 (envelope, units, value states) by ADR 0028;
  - the "stale vs warning" flag in §2.11 by ADR 0020's "same rank" wording;
  - the draft's C2.25 default ("the core computes coverage; a module never declares it") is contradicted by ADR 0028 ("each module declares the degree"). This spec follows ADR 0028.
- **What an earlier version of this spec got wrong (corrected on 10 December 2026).** It carried only numeric measures and software versions, with the identifier schemes and the drift-rule subjects fixed in Rust. Facts such as "this share is open to that client", "SMART: failed" or "no garbage collection is scheduled" had no place in it, and adding one would have meant changing the core. That contradicts ADR 0002, ADR 0005 and ADR 0030. Scope items 3a to 3d and AC15, AC23, AC24 and AC25 replace it.
- **Current repository state, from reading it:**
  - `core/` is the crate `portulan-core`. `core/src/lib.rs` is one doc line. `core/Cargo.toml` has no dependency and the description "Portulan core (empty for now)".
  - The root `Cargo.toml` has `[workspace.lints]` with `unsafe_code = "deny"`.
  - `Cargo.lock` holds one package.
  - There is no `schemas/` directory, no `.editorconfig`, and no rustfmt or clippy configuration.
- **How builds run.** `tools/supply-chain/container/run.sh` (build mode) runs, in order: the probe, the audit, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo build`, then `cargo test --locked --offline --workspace`. `/src` (the whole repository) is mounted **read-only**, so tests may read `schemas/` and fixtures but must never write into the tree.
- **Conflicts with the existing checks, found by reading `tools/supply-chain/check-all.sh`.** Its checks encode "no dependency and no code" and will fail once this spec is built:
  - `ac1` requires `"dependencies":[]` and a `lib.rs` made only of `//!` lines.
  - `ac2` requires exactly one `[[package]]` in `Cargo.lock`.
  - `ac15` calls `ac1`.
  - `ac3` appends a second `[dependencies]` header to `core/Cargo.toml`. That becomes a TOML duplicate-table error, not the lockfile error it greps for.

  See Q1.
- **Lockfile gap.** `tools/supply-chain/container/fetch.sh` runs `cargo vendor --locked`. No existing script resolves a new dependency into `Cargo.lock` (see Q3). Its comment "The root workspace has no dependency" becomes stale.
- **Points where the ADRs are silent.** Each one is resolved by a default under Open questions:
  - how services and networks are identified (the ADR 0006 schemes describe machines), and what happens to an identifier scheme ADR 0006 does not list;
  - the wire shape of states, records and links, and the value types they may use;
  - how coverage degrees from several modules combine;
  - what a network's coverage degree means;
  - the envelope's text field name and what `provenance` contains;
  - which units the closed list holds;
  - the measure-name grammar;
  - which paths `not_provided` may name;
  - the date and timestamp formats;
  - how `channel` and `series` are represented;
  - how the Proxmox Backup Server date "label" is carried;
  - unknown-field handling;
  - contract versioning;
  - the JSON Schema dialect;
  - the lag definition (draft C2.37).

## Scope

1. **Entity model** (ADR 0006 and ADR 0019):
   - the entity type: four values;
   - identifiers: a scheme and an untrusted value. The five schemes of ADR 0006 have the strength ADR 0006 gives them. Any other scheme a manifest declares is accepted and is weak (Q10);
   - a coverage degree, required on every entity of every type, and ordered 1 to 4;
   - an optional untrusted name.
2. **Untrusted-text envelope** (ADR 0028). It carries the text and `provenance`. It is used for every string field whose content comes from equipment or upstream sources.
3. **Collector output document** (ADR 0028). It holds entities, and each entity holds:
   - its measures: dotted name, finite numeric value, unit from a closed UCUM list, optional untrusted component;
   - its states (3a), its records (3b);
   - its software items;
   - its `not_provided` list of dotted paths.

   The document also holds links between its entities (3c). This item also includes a pure function that converts a value in a listed unit to the canonical unit of its dimension.

   - **3a. States** (ADR 0005 "measures and states"). A state is a dotted name and one typed, non-numeric value about the entity: for example whether a garbage collection is scheduled, or the overall SMART result. The name and, for a `word`, the allowed words are the module's. The core knows only the value types (Q25).
   - **3b. Records.** A record is one row of a dataset the module declares (ADR 0005: "every declared dataset can be queried"): a dataset name and a set of named, typed fields. Records carry what has several values per entity, for example one row per client a share is exported to. The dataset name and the field names are the module's. A row need not carry every field its dataset declares: an absent field means not provided (ADR 0038, Q14).
   - **3c. Links** (ADR 0005, ADR 0006). A link relates two entities of the same document: a link type (a word the module declares) and the document-local keys of its two ends. For example a service running on a guest, or a guest hosted by an equipment. Merging and linking across documents stay out of scope.
   - **3d. Declaration check.** A Rust type describes what a collection declares it returns: measure names with units, state names with types and words, datasets with their fields, link types, software levels, and the coverage degree per entity type. A pure function checks a collector output against a declaration and names the first mismatch. The manifest file format that produces a declaration belongs to SPEC-module-runtime, not to this spec.
4. **Software (freshness) item** (ADR 0003):
   - level: four values;
   - channel, series, and series maintenance;
   - installed and latest versions;
   - the three distinct optional dates;
   - the "not provided" handling.
5. **Display-state and severity model** (ADR 0020 and ADR 0027). These are the states the interface ranks, not the module-declared states of 3a:
   - the eight states and their rank, with warning and stale on the same rank;
   - a worst-of function;
   - a "needs attention" predicate;
   - a three-value finding severity (alert, warning, information) that maps onto the states.
6. *(Removed: drift rule types. They move to the drift-evaluation spec, see Q18.)*
7. **JSON (de)serialisation** of everything above, with serde and serde_json. The JSON handling is strict (Q6).
8. **Published, hand-written JSON Schemas** in `schemas/`. Tests check that they are consistent with the Rust types.
9. **Tests**, run by `cargo test` in the offline container:
   - unit tests and golden JSON fixtures, both valid and invalid, under `core/tests/data/`;
   - a test that checks the fixtures are generic.
10. **Supply-chain upkeep needed by the first dependencies:**
    - amend the checks in `check-all.sh` that assume "no dependency" (Q1);
    - document how a dependency is added and why each one is there (Q3);
    - update the stale comment in `container/fetch.sh`.
11. **Documentation:**
    - one sentence in `README.md`;
    - the description in `core/Cargo.toml`;
    - a dependency table in `docs/supply-chain.md`.

## Acceptance criteria

**Shared definitions.**
- `<build-log>` is the combined output of `bash tools/supply-chain/build.sh` run at the repository root after a successful `bash tools/supply-chain/fetch.sh`. The fetch is the only step that uses the network; every check below runs offline in the container.
- "Test `X` passes" means `<build-log>` contains a line that matches `^test (.*::)?X \.\.\. ok$`.
- "Data dirs" means `core/tests/data/valid/collector-output/` and `core/tests/data/invalid/collector-output/`.

- [ ] AC1 — **Offline build, audit and tests pass.**
  - `bash tools/supply-chain/build.sh` exits 0.
  - `<build-log>` contains `isolation probe: PASS` and `audit: PASS`, and clippy runs with `-D warnings` and passes.
  - Every `test result:` line reads `ok`, with `0 failed` and `0 ignored`.
  - `grep -rn '#\[ignore' core/` finds nothing.
- [ ] AC2 — **Minimal, justified dependencies.**
  - `core/Cargo.toml` has exactly two entries under `[dependencies]`: `serde` (with the `derive` feature) and `serde_json`.
  - It has no `[dev-dependencies]` and no `[build-dependencies]`.
  - In `Cargo.lock`, every `[[package]]` other than `portulan-core` has `source = "registry+https://github.com/rust-lang/crates.io-index"` and a `checksum` line.
  - `git diff <base> -- deny.toml` is empty: no licence exception is added. If a transitive crate needs one, the Builder stops and reports.
- [ ] AC3 — **Supply-chain checks still pass.**
  - `bash tools/supply-chain/check-all.sh` exits 0, and its last line is `check-all: PASS`.
  - AC1, AC2 and AC3 of that script are amended as Q1's default describes: one workspace member `portulan-core`, which has a lib target; its direct dependencies are exactly `serde` and `serde_json`; every non-workspace lock entry comes from crates.io with a checksum; the AC3 manifest edit still triggers the lockfile refusal.
- [ ] AC4 — **Entity types.** Test `entity_type_wire_names` passes. It asserts the following:
  - the four types serialise to `"equipment"`, `"guest"`, `"service"` and `"network"`;
  - any other string is rejected, including `"Equipment"`, `"port"` and `""`.
- [ ] AC5 — **Identifiers.** Test `identifier_strength_follows_adr_0006` passes. It asserts the following:
  - `machine_id` and `serial_number` are strong;
  - `mac_address`, `ip_address` and `hostname` are weak;
  - a scheme outside those five that matches the name grammar (for example `vm_uuid`) deserialises, and its strength is weak;
  - a scheme that does not match the grammar (`Machine-ID`, `""`) is rejected;
  - an identifier object that carries a `strength` key is rejected, because strength is never supplied on the wire.
- [ ] AC6 — **Coverage degree on every entity.** Tests `coverage_degree_order` and `coverage_required_on_every_entity_type` pass. They assert the following:
  - the wire values are `declared`, `seen_from_outside`, `module_in_read` and `module_with_roles`, ordered in that sequence (1 < 2 < 3 < 4);
  - for each of the four entity types, an entity without `coverage` is rejected.
- [ ] AC7 — **Untrusted text.** Tests `bare_string_rejected_where_untrusted_text_expected`, `envelope_requires_provenance` and `untrusted_text_preserved_verbatim` pass. They assert the following:
  - Each wrapped field is rejected when it is given as a bare JSON string. The wrapped fields are: entity `name`, identifier `value`, measure `component`, the value of a state or record field of type `text`, software `name`, `channel`, `series.name`, `installed.version` and `latest.version`.
  - An envelope without `provenance` is rejected.
  - A text that contains control characters, U+202E and U+200B survives a round trip byte for byte: nothing is normalised.
- [ ] AC8 — **Measure names.** Test `measure_name_grammar` passes.
  - Accepted names include `memory.used`, `filesystem.size` and `temperature`.
  - Rejected names include `Memory.used`, `memory..used`, `.memory`, `memory.`, `memory used`, `mémoire.used` and `""`.
- [ ] AC9 — **Closed unit list and conversion.** Tests `unit_list_is_closed` and `unit_conversion_to_canonical` pass. They assert the following:
  - Exactly the units of Q13 are accepted.
  - These are rejected: `mV`, `V`, `degC`, `B`, `by`, `cel`, `kB` and `""`.
  - Conversion results: `2 KiBy → 2048 By`, `3 MiBy → 3145728 By`, `47500 mCel → 47.5 Cel`, `2 h → 7200 s`, `1 d → 86400 s`, and `42 %` unchanged.
- [ ] AC10 — **`not_provided`.** Test `not_provided_rules` passes. An entity may list `name`, `measures.<measure name>` and `states.<state name>`. On a software item and on an entity, each of these is rejected:
  - (a) a path that is both present and listed;
  - (b) a listed path that is not a providable path of that object (Q14);
  - (c) a providable field that is absent and not listed;
  - (d) a malformed path;
  - (e) a path listed twice.

  An object whose providable fields are all absent and all listed is accepted.
- [ ] AC11 — **Software item.** Test `software_item_shape` passes. It asserts the following:
  - `level` accepts exactly `firmware_os`, `package`, `application` and `container_image`.
  - The three dates are the distinct fields `installed.version_published`, `installed.installed_at` and `latest.version_published`. Each is optional and providable.
  - Dates accept `YYYY-MM-DD`, `YYYY-MM` and `YYYY`.
  - Dates reject `2026-13`, `2026-02-30` and `2026-12-10T00:00:00Z`.
  - Series maintenance accepts exactly `maintained` and `end_of_life`.
- [ ] AC12 — **Timestamps.** Test `collected_at_is_rfc3339_utc` passes.
  - Accepted: `2026-12-10T08:30:00Z` and `2026-12-10T08:30:00.123Z`.
  - Rejected: `2026-12-10T08:30:00+01:00`, `2026-12-10 08:30:00Z`, `2026-12-10T25:00:00Z` and `2026-12-10`.
- [ ] AC13 — **Worst state.** Tests `worst_state_order_matches_adr_0020`, `worst_state_tie_and_empty` and `needs_attention_matches_adr_0020` pass. They assert the following:
  - The ranks run in exactly this order: unreachable > alert > warning = stale > unknown > information > nothing_to_report > fine.
  - The worst of {stale, warning} is `warning`. The worst of {stale, unknown} is `stale`. The worst of an empty list is "none".
  - "Needs attention" is true exactly for `unreachable`, `alert`, `warning` and `stale`.
- [ ] AC14 — **Severity.** Test `severity_maps_to_state` passes. It asserts the following:
  - the wire values are exactly `alert`, `warning` and `information`;
  - each one maps to the state of the same name.
- [ ] AC15 — **States.** Test `state_shape` passes. It asserts the following:
  - a state is `{name, type, value}`; the name follows the measure-name grammar;
  - `type` accepts exactly the Q25 list; any other type is rejected;
  - for each type, a value of another JSON type is rejected (for example `"true"` for `boolean`, a bare string for `text`, `"Failed"` or `"failed!"` for `word`, `2026-12-10` for `timestamp`);
  - a number is never a state value: numbers are measures;
  - two states with the same name on one entity are rejected.
- [ ] AC16 — **Strict JSON.** Tests `unknown_field_rejected_everywhere`, `duplicate_key_rejected`, `trailing_data_rejected` and `non_finite_number_rejected` pass.
  - An extra key is rejected at every object level of the document.
  - A key repeated in an object is rejected.
  - Data after the top-level value is rejected.
  - A measure value that overflows f64, such as `1e400`, is rejected.
- [ ] AC17 — **Published schemas.**
  - The file `schemas/collector-output.schema.json` exists.
  - Tests `schemas_declare_draft_2020_12`, `schemas_close_every_object` and `schema_enums_match_rust` pass. They assert the following:
    - the file parses as JSON and has `"$schema": "https://json-schema.org/draft/2020-12/schema"`;
    - every subschema with `"type": "object"` has `"additionalProperties": false`;
    - the `enum` arrays for these sets equal the Rust lists exactly: entity type, coverage degree, unit, software level, series maintenance, value type. These are the only enumerations in the schema;
    - the schema holds no enumeration and no pattern that names a measure, a state, a word, a dataset, a field, a link type or an identifier scheme.
- [ ] AC18 — **Golden fixtures.**
  - Tests `golden_valid_documents_round_trip` and `golden_invalid_documents_rejected` pass.
    - Every file in the `valid/` data dirs deserialises. Serialised again and parsed as a `serde_json::Value`, it equals the file's own `Value`, numbers being compared by their f64 value (`123` and `123.0` are equal).
    - Every file in the `invalid/` data dirs is rejected.
  - `valid/collector-output/` holds at least one document that contains all four entity types, at least one software item per level, at least one `not_provided` entry, at least one state of each value type, at least one record and at least one link.
  - Every file in `invalid/` is named `ac<N>-<slug>.json`, where N is the criterion it exercises. AC4 to AC16, AC24 and AC25 each have at least one such file, except AC12, AC13 and AC14 (functions, not documents).
- [ ] AC19 — **Generic fixtures.** Test `examples_are_generic` passes. It scans every file under `core/tests/data/` and asserts the following:
  - every IPv4 literal is in 192.0.2.0/24, 198.51.100.0/24 or 203.0.113.0/24 (RFC 5737);
  - every IPv6 literal is in 2001:db8::/32 (RFC 3849);
  - every MAC literal starts with `00:00:5e:00:53:` (RFC 7042);
  - every `hostname` identifier text either contains no dot or ends in `.example`, `.test`, `.invalid`, `example.com`, `example.net` or `example.org`.
- [ ] AC20 — **No unsafe, no lint bypass.**
  - `grep -rn 'unsafe' core/src` finds nothing.
  - `grep -rn '#!\[allow' core/` finds nothing.
  - `[workspace.lints]` in `Cargo.toml` is unchanged from the base commit.
- [ ] AC21 — **Documentation.**
  - `docs/supply-chain.md` has a section on adding a dependency, with the exact lockfile-update command of Q3, and a table of the direct dependencies of `portulan-core` (crate, reason, licence expression).
  - The "Status" line of `README.md` no longer says "There is no product code yet". It says that `core/` holds the data model and collector output types.
  - The `description` in `core/Cargo.toml` no longer says "empty".
  - The comment in `tools/supply-chain/container/fetch.sh` no longer says the root workspace has no dependency.
- [ ] AC23 — **A new name needs no change to the core.** Test `undeclared_names_need_no_core_change` passes.
  - The test builds, in the test itself, a declaration and a collector output that use a measure name, a state name with two words, a dataset with three fields, a link type and an identifier scheme that appear nowhere in `core/src/` (the test asserts this by searching the source files for each of them).
  - The output deserialises, and the declaration check of scope 3d accepts it.
  - The same output checked against a declaration that lacks one of those names is refused, and the refusal names the missing name. This is repeated for the measure, the state, a word of the state, the dataset, a field and the link type.
  - A measure whose unit differs from the declared unit, a state whose type differs from the declared type, and an entity whose coverage differs from the degree declared for its type are each refused.
- [ ] AC24 — **Records.** Test `record_shape` passes. It asserts the following:
  - a record is `{dataset, fields}`; the dataset name follows the measure-name grammar, and each field name matches `[a-z][a-z0-9_]*`;
  - a field value is `{type, value}` with the Q25 types, plus `quantity` (`{type: "quantity", value: <finite number>, unit: <closed unit>}`);
  - a record that carries only some of the fields its dataset declares is accepted by the declaration check, and a record with a field the dataset does not declare is refused;
  - a record with no field, a field given as a bare JSON value, and a `quantity` with a unit outside the closed list are rejected;
  - several records of the same dataset on one entity are accepted and keep their order through a round trip.
- [ ] AC25 — **Links.** Test `link_shape` passes. It asserts the following:
  - an entity may carry a document-local `key` matching `[a-z0-9][a-z0-9_.-]{0,63}`; two entities with the same key are rejected;
  - a link is `{type, from, to}`; `type` matches `[a-z][a-z0-9_]*`; `from` and `to` are keys of entities of the same document;
  - a link naming a key no entity carries, a link from an entity to itself, and the same link given twice are rejected.
- [ ] AC26 — **A permanent guard: no product or protocol name in the core** (ADR 0002 "The core knows no service", ADR 0030; Q30). `tools/supply-chain/check-all.sh` gains one line, ID `CORE-AC1`, run on every build from now on. It fails when `grep -rniwE` finds, in `core/src` or `core/migrations` (each when it exists), any of: `opnsense`, `proxmox`, `pve`, `pbs`, `openwrt`, `openmediavault`, `omv`, `snapraid`, `smartctl`, `netflow`, `ipfix`, `syslog`, `filterlog`, `lidarr`, `navidrome`, `slskd`, `endoflife`, `pveapitoken`, `pbsapitoken`, and it prints each match. The list lives in `check-all.sh` only, never in the core. A test of the guard itself creates a temporary file under `core/src` containing `opnsense` in a copy of the tree, and asserts that `CORE-AC1` fails there; it uses no word `fixture`. `docs/supply-chain.md` lists the line and says that adding a product to the list needs no decision, removing one does.
- [ ] AC22 — **Decisions untouched.** `git diff <base> --stat` shows no change to any of these: `CLAUDE.md`, `LICENSE`, `docs/adr/**`, `docs/drafts/**`, `docs/open-questions.md`, `docs/glossary.md`, `specs/SPEC-rust-supply-chain-*.md`, `deny.toml`.

## Out of scope

- Database, HTTP API, SSE, MCP, front end.
- Merging and linking algorithms, aggregation of coverage across modules, core-assigned entity ids.
- Merging and linking across documents and modules, roles and standard actions, network placement, ports, VLANs, physical links. Links inside one document are in scope (3c).
- The drift-rule format, drift-rule evaluation and finding generation (Q18). The values a user declares (the clients a share should have, the services that must run) are not modelled here either.
- Storing or querying states and records (the datasets of ADR 0005), and the catalogue route.
- Module manifest format (ADR 0022), executor protocol, policies, extraction (ADR 0025).
- Collector implementations, and collector-emitted states (health, service run state, source availability statuses). Only the ADR 0020 state ranking is modelled.
- Lag computation (its definition is open: draft C2.37), and the derivation "memory used = total − available" (Q24).
- Normalisation, escaping and size caps of untrusted text, and the `altered` / `truncated` flags (O14 is open).
- Contract versioning, and a JSON Schema validator in the build.
- Changes to `CLAUDE.md`, Accepted ADRs, drafts, the glossary or `deny.toml`. Any npm work.

## Risks

- **The schemas and the Rust types can drift apart.** No validator runs the fixtures against the schemas (Q2). Only the enum sets and `additionalProperties` are cross-checked (AC17), so structural drift in field names or required lists can go unseen.
- **Transitive crates.**
  - `serde` with `derive` brings proc-macro crates (`serde_derive`, `syn`, `quote`, `proc-macro2`, `unicode-ident`).
  - `serde_json` brings, among others, `itoa`, `ryu` and `memchr`.
  - The exact set depends on the resolved versions, and is UNVERIFIED.
  - Build scripts and procedural macros run inside the isolated build container.
  - Their licence expressions ("Apache-2.0 OR BSL-1.0", "Unlicense OR MIT", "(MIT OR Apache-2.0) AND Unicode-3.0") are general knowledge, UNVERIFIED. They should pass under the "one branch allowed" rule, and the audit decides.
- **`ac15` of `check-all.sh` fails on the string `fixture` in the root build log.** A test or a path named with that word would make AC3 fail. This spec therefore names its test data `core/tests/data/` and none of its tests contains the word. The Builder keeps to that.
- **No supported tool resolves `Cargo.lock`.** Resolving it needs the network, and no current supply-chain script does it (Q3). Until the next `fetch.sh`, a resolution made outside the fetch step's yanked check is unchecked.
- **Amending `check-all.sh` changes checks of an APPROVED spec** (Q1). The maintainer may prefer a separate decision.
- **Number round-trips.** f64 values can re-serialise in a different textual form (for example `123` becomes `123.0`), which breaks `Value` equality. Integer byte counts above 2^53 lose precision.
- **Strict unknown-field rejection** makes every later field addition a breaking change for older readers (Q6).
- **Wrapping every equipment string**, versions and identifier values included, makes collector output verbose and harder to produce from a shell executor (Q7).
- **Vocabulary is unchecked.** Wire words are unchecked against their standards (U2). UCUM code validity for `KiBy` and `/min{rpm}` is UNVERIFIED.
- **Names declared by modules can diverge.** Two modules may name the same thing differently (`smart.overall` and `disk.smart_state`). Cross-module views (ADR 0005 "common types") then need shared names. This spec fixes none: shared names are a written convention of the contract, kept as data and documentation, never as a Rust list. Where that convention lives is not decided (Q26).
- **The value types are a closed list** (Q25). A module that needs a type outside it cannot express its data until the contract adds one. The list is generic (it names no service), so adding a module never extends it; adding a *kind of value* does.
- **No input size caps.** A hostile collector can send very large documents. serde_json's default recursion limit (128) is the only depth bound.

## Open questions

- Q1 — The safeguards checks AC1, AC2, AC3 and AC15 in `check-all.sh` assume "no dependency, no code". How should they change?
  - (a) Amend them in place.
  - (b) Leave them, and accept a FAIL.
  - (c) Move them to a new spec.

  Default: (a). The amended checks require:
  Answer: (a). The amended checks require: (default applied automatically)
  - `ac1`: exactly one workspace member `portulan-core` that has a lib target (later specs add a binary and integration tests, which are other target kinds), whose direct dependencies are exactly `serde` and `serde_json`. The "only `//!` lines" condition is dropped.
  - `ac2`: `Cargo.lock` is tracked; it holds `portulan-core`; every other entry comes from crates.io with a checksum.
  - `ac3`: it adds a dependency line under the existing `[dependencies]` table instead of appending a new header.

  The labels printed by `check-all.sh` change accordingly. The APPROVED spec file itself is not edited. Justification: the need requires `check-all.sh` to pass, and ADR 0013 allows dependencies that have a reason.
- Q2 — Which crates are allowed, and how are the schemas produced?
  - (a) `serde` (with `derive`) and `serde_json` only; schemas written by hand.
  - (b) Add `schemars` to generate the schemas.
  - (c) Add a JSON Schema validator as a dev-dependency.

  Default: (a). It meets ADR 0013's "few dependencies, each one chosen deliberately". Options (b) and (c) bring larger dependency trees, which are UNVERIFIED.
  Answer: (a). It meets ADR 0013's "few dependencies, each one chosen deliberately". Options (b) and (c) bring larger dependency trees, which are UNVERIFIED. (default applied automatically)
- Q3 — How is `Cargo.lock` updated with new crates, given that `fetch.sh` vendors with `--locked`?
  - (a) Run cargo's lockfile resolution inside the existing supply-chain image, with network and no secrets mounted.
  - (b) Use the host's cargo.
  - (c) Add a `--update-lock` option to `fetch.sh`.

  Default: (a), through `bash tools/supply-chain/lock.sh`, which SPEC-rust-supply-chain-corrections delivers (its SC-AC37). `bash tools/supply-chain/fetch.sh` is then run, so the yanked check covers the result. This stays within ADR 0016's "network but no secrets".
  Answer: (a), through `bash tools/supply-chain/lock.sh`, which SPEC-rust-supply-chain-corrections delivers (its SC-AC37). `bash tools/supply-chain/fetch.sh` is then run, so the yanked check covers the result. This stays within ADR 0016's "network but no secrets". (default applied automatically)
- Q4 — Schema dialect and location. The ADRs are silent; draft C1.3 is open.

  Default: JSON Schema draft 2020-12, hand-written, in a root `schemas/` directory, one self-contained file: `collector-output.schema.json`. The state model is not published, because no document carries it yet.
  Answer: JSON Schema draft 2020-12, hand-written, in a root `schemas/` directory, one self-contained file: `collector-output.schema.json`. The state model is not published, because no document carries it yet. (default applied automatically)
- Q5 — Field and enum casing. The ADRs are silent; draft C1.4 is open.

  Default: `snake_case` for keys and enum values, consistent with ADR 0028's own `not_provided`.
  Answer: `snake_case` for keys and enum values, consistent with ADR 0028's own `not_provided`. (default applied automatically)
- Q6 — Unknown fields and duplicate keys. Draft C1.1 and C1.5 are open.
  - (a) Reject both.
  - (b) Ignore unknown fields.

  Default: (a). The output comes from untrusted collectors, and no deployed peer needs forward compatibility yet. Revisit when contract versioning is decided.
  Answer: (a). The output comes from untrusted collectors, and no deployed peer needs forward compatibility yet. Revisit when contract versioning is decided. (default applied automatically)
- Q7 — Envelope shape and coverage. ADR 0028 fixes only the `provenance` field.

  Default: `{"untrusted_text": "<string>", "provenance": {...}}`, the shape the draft recommends in §11 item 15 (b), whose `provenance` name ADR 0028 adopted. No `altered` / `truncated` yet, because O14 is open. It applies to every string that comes from equipment or an upstream source: names, identifier values, components, versions, channel, series names. This is the literal reading of "every string read from equipment, host names included".
  Answer: `{"untrusted_text": "<string>", "provenance": {...}}`, the shape the draft recommends in §11 item 15 (b), whose `provenance` name ADR 0028 adopted. No `altered` / `truncated` yet, because O14 is open. It applies to every string that comes from equipment or an upstream source: names, identifier values, components, versions, channel, series names. This is the literal reading of "every string read from equipment, host names included". (default applied automatically)
- Q8 — What goes inside `provenance`? The ADRs are silent; draft S17 is open.

  Default: `{"module": "<string>", "collection": "<string>"}`. Both are required, non-empty plain strings written by the module, not by the equipment. `collection` is the named collection of ADR 0017. The module identifier format stays unconstrained until the manifest spec.
  Answer: `{"module": "<string>", "collection": "<string>"}`. Both are required, non-empty plain strings written by the module, not by the equipment. `collection` is the named collection of ADR 0017. The module identifier format stays unconstrained until the manifest spec. (default applied automatically)
- Q9 — Collector output document shape. The ADRs are silent.

  Default: the top level has `module`, `collection`, `collected_at`, `entities` and `links`. Each entity has:
  Answer: the top level has `module`, `collection`, `collected_at`, `entities` and `links`. Each entity has: (default applied automatically)
  - `type`, `identifiers`, `coverage`;
  - an optional `name` and an optional document-local `key` (needed only by an entity a link refers to);
  - `measures`, `states`, `records`, `software`, `not_provided`.

  Measures, states, records and software items are nested in their entity. Only links need a reference, and they use the entity `key` (Q27). There is no per-measure timestamp.
- Q10 — Identifier schemes, and the identity of services and networks. ADR 0006 names five identifiers and gives their strength. It does not say the list is closed, and its schemes describe machines.

  Default: a scheme is a name in the measure-name segment grammar (`[a-z][a-z0-9_]*`). The five schemes of ADR 0006 are spelled `machine_id`, `serial_number`, `mac_address`, `ip_address` and `hostname`, and have the strength ADR 0006 gives them. Any other scheme that the module's manifest declares is accepted and is **weak**: it never merges on its own. Making a new scheme strong takes a decision of the maintainer, because a wrong strong identifier merges two different machines. Strength is never carried on the wire. `identifiers` may be empty for any type.
  Answer: a scheme is a name in the measure-name segment grammar (`[a-z][a-z0-9_]*`). The five schemes of ADR 0006 are spelled `machine_id`, `serial_number`, `mac_address`, `ip_address` and `hostname`, and have the strength ADR 0006 gives them. Any other scheme that the module's manifest declares is accepted and is **weak**: it never merges on its own. Making a new scheme strong takes a decision of the maintainer, because a wrong strong identifier merges two different machines. Strength is never carried on the wire. `identifiers` may be empty for any type. (default applied automatically)
- Q11 — Coverage semantics. ADR 0028 says the module declares the degree. The ADRs are silent on combining degrees and on networks.

  Default: `coverage` is required on every entity in collector output, ordered 1 to 4 as numbered in ADR 0006. Combining the degrees of several modules, and what a network's degree means (draft C2.54), stay out of scope.
  Answer: `coverage` is required on every entity in collector output, ordered 1 to 4 as numbered in ADR 0006. Combining the degrees of several modules, and what a network's degree means (draft C2.54), stay out of scope. (default applied automatically)
- Q12 — Measure-name grammar. ADR 0028 gives only the example `memory.used`.

  Default: one or more segments separated by dots. Each segment matches `[a-z][a-z0-9_]*`. This accepts `temperature` as in the draft's table.
  Answer: one or more segments separated by dots. Each segment matches `[a-z][a-z0-9_]*`. This accepts `temperature` as in the draft's table. (default applied automatically)
- Q13 — Closed unit list, and conversion. ADR 0028 says "closed list" and "the core converts".

  Default: the list is exactly `1`, `%`, `By`, `KiBy`, `MiBy`, `GiBy`, `By/s`, `s`, `min`, `h`, `d`, `Cel`, `mCel` and `/min{rpm}`. The canonical units are `By`, `By/s`, `s`, `Cel`, `%`, `1` and `/min{rpm}`. A pure conversion to the canonical unit is in scope. No voltage unit is listed, which follows ADR 0028's "millivolts are not provided". Extending the list is a contract change.
  Answer: the list is exactly `1`, `%`, `By`, `KiBy`, `MiBy`, `GiBy`, `By/s`, `s`, `min`, `h`, `d`, `Cel`, `mCel` and `/min{rpm}`. The canonical units are `By`, `By/s`, `s`, `Cel`, `%`, `1` and `/min{rpm}`. A pure conversion to the canonical unit is in scope. No voltage unit is listed, which follows ADR 0028's "millivolts are not provided". Extending the list is a contract change. (default applied automatically)
- Q14 — `not_provided` semantics. ADR 0028 says the field "is absent and listed".

  Default: each entity and each software item carries its own list of paths, relative to itself. The providable paths are:
  Answer: each entity and each software item carries its own list of paths, relative to itself. The providable paths are: (default applied automatically)
  - entity: `name`;
  - software item: `channel`, `series.name`, `series.maintenance`, `installed.version`, `installed.version_published`, `installed.installed_at`, `latest.version`, `latest.version_published`.

  A providable field must be either present or listed, never both and never neither. An entity may also list `measures.<measure name>` or `states.<state name>`, for a measure or a state the collector cannot provide for that entity (for example a millivolt sensor). That entry must not match a measure or a state that is present. A record field that is not provided for a row is absent from that row (decided, ADR 0038: "Absence means not provided"). It is not listed: the dataset's declaration already names every field, so the absent ones can be derived, and a row carries no list of its own. The declaration has no "required" marker. Whole records are not listed either: a dataset with no row for an entity is simply empty, and whether "empty" or "could not be read" is meant is carried by a state the module declares.
- Q15 — Software item details. ADR 0003 and ADR 0028 do not fix the representation.

  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `level` is one of `firmware_os`, `package`, `application`, `container_image`.
  - `channel` is one envelope, the channel as reported. The draft's `{vendor, stability}` object (§11 item 22) is left open.
  - `series` holds `name` and `maintenance`, with `maintenance` one of `maintained` and `end_of_life`. That is the binary of ADR 0003; the draft's `security_only` is not adopted.
  - `newer_series` is an optional list of untrusted names, shown as information per ADR 0028.
  - The three dates are ISO 8601 calendar dates with reduced precision allowed (draft C1.2 (a)).
  - Each date may carry an optional plain-string `label` written by the module, which serves ADR 0028's PBS "labelled as such".
- Q16 — Timestamp format. The ADRs are silent.

  Default: RFC 3339 in UTC with a `Z` suffix and optional fractional seconds, validated without a date crate (Q2).
  Answer: RFC 3339 in UTC with a `Z` suffix and optional fractional seconds, validated without a date crate (Q2). (default applied automatically)
- Q17 — State-model details that ADR 0020 does not settle.

  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - The wire values are `unreachable`, `alert`, `warning`, `stale`, `unknown`, `information`, `nothing_to_report` and `fine`.
  - In a tie between warning and stale, the worst-of function returns `warning`, because a stale source "is a warning".
  - An empty input returns "none".
  - "Needs attention" is exactly unreachable, alert, warning and stale, per ADR 0020.
- Q18 — Where does the drift-rule format go? An earlier version of this spec defined rule types here (operators, `all` / `any`, a dotted `subject`), without evaluation. Options:
  - (a) keep rule types here;
  - (b) move the rule format to the specification that evaluates the rules.

  Default: (b). The rule format cannot be fixed before three things are specified together: what a subject may point at (a measure, a state, a field of a record), what "all / at least one" (ADR 0027) ranges over when the subject is a record field, and how a value the user declared is named. Those belong with evaluation. No specification covers drift evaluation yet (`docs/open-questions.md`, O22); the first version needs one (ADR 0018). Only the severity words (AC14) stay here.
  Answer: (b). The rule format cannot be fixed before three things are specified together: what a subject may point at (a measure, a state, a field of a record), what "all / at least one" (ADR 0027) ranges over when the subject is a record field, and how a value the user declared is named. Those belong with evaluation. No specification covers drift evaluation yet (`docs/open-questions.md`, O22); the first version needs one (ADR 0018). Only the severity words (AC14) stay here. (default applied automatically)
- Q19 — Contract version field. The ADRs are silent; draft C6.1 is open.

  Default: no version field in either document for now. This is recorded as a risk of breaking change.
  Answer: no version field in either document for now. This is recorded as a risk of breaking change. (default applied automatically)
- Q20 — Guest sub-kind (VM or container) and entity `name`. The ADRs are silent on wire fields.

  Default: no guest sub-kind in this spec. An optional untrusted `name` on every entity, which services need for display (ADR 0020).
  Answer: no guest sub-kind in this spec. An optional untrusted `name` on every entity, which services need for display (ADR 0020). (default applied automatically)
- Q21 — Documentation and glossary.

  Default: update `README.md`, the `core/Cargo.toml` description and `docs/supply-chain.md` (AC21). Leave `docs/glossary.md` unchanged. Wire terms derive from ADR wording, and their standards check stays under U2. Each schema property's `description` cites its ADR.
  Answer: update `README.md`, the `core/Cargo.toml` description and `docs/supply-chain.md` (AC21). Leave `docs/glossary.md` unchanged. Wire terms derive from ADR wording, and their standards check stays under U2. Each schema property's `description` cites its ADR. (default applied automatically)
- Q22 — Fixture layout and round-trip semantics.

  Default: the layout of AC18. Equality is semantic, as `serde_json::Value`, not byte-for-byte, so that formatting is not constrained.
  Answer: the layout of AC18. Equality is semantic, as `serde_json::Value`, not byte-for-byte, so that formatting is not constrained. (default applied automatically)
- Q23 — Should this spec's criteria get their own lines in `check-all.sh`, for example `DM-AC<n>`?

  Default: no. They are verified through the `build.sh` log and the named tests. `check-all.sh` only has to keep passing (AC3).
  Answer: no. They are verified through the `build.sh` log and the named tests. `check-all.sh` only has to keep passing (AC3). (default applied automatically)
- Q24 — "Memory used = total − available" (ADR 0028). Does this spec derive it?

  Default: no. Measures are carried as emitted, and the derivation belongs to the collector or ingestion spec, which must apply ADR 0028's definition.
  Answer: no. Measures are carried as emitted, and the derivation belongs to the collector or ingestion spec, which must apply ADR 0028's definition. (default applied automatically)
- Q25 — Value types of states and record fields. The ADRs are silent.

  Default: exactly `boolean` (a JSON boolean), `word` (a string matching `[a-z][a-z0-9_]*`, written by the module, taken from the words its manifest declares for that state or field), `text` (an untrusted-text envelope, ADR 0028) and `timestamp` (the Q16 format). Record fields may also be `quantity` (a finite number with a unit from the closed list). A bare number is never a state: it is a measure. The list is generic and names no service.
  Answer: exactly `boolean` (a JSON boolean), `word` (a string matching `[a-z][a-z0-9_]*`, written by the module, taken from the words its manifest declares for that state or field), `text` (an untrusted-text envelope, ADR 0028) and `timestamp` (the Q16 format). Record fields may also be `quantity` (a finite number with a unit from the closed list). A bare number is never a state: it is a measure. The list is generic and names no service. (default applied automatically)
- Q26 — Shared names across modules (ADR 0005: "common types, defined by the contract, feed cross-module views"). Which measure, state, dataset and link names are common, and where are they written?

  Default: this spec fixes none in code. The names the first modules share (for example `memory.used`, whose meaning ADR 0028 fixes) are written in the contract documentation when the specification that needs them is drafted, and are flagged in `docs/glossary.md` per ADR 0010. The core treats a common name and a module's own name alike.
  Answer: this spec fixes none in code. The names the first modules share (for example `memory.used`, whose meaning ADR 0028 fixes) are written in the contract documentation when the specification that needs them is drafted, and are flagged in `docs/glossary.md` per ADR 0010. The core treats a common name and a module's own name alike. (default applied automatically)
- Q27 — Wire shape of states, records and links.

  Default: as AC15, AC24 and AC25 state. States and records are nested in their entity, like measures. Links sit at the top level of the document and refer to entities by a document-local `key`, which the module writes (it is not text from equipment, so it is not wrapped).
  Answer: as AC15, AC24 and AC25 state. States and records are nested in their entity, like measures. Links sit at the top level of the document and refer to entities by a document-local `key`, which the module writes (it is not text from equipment, so it is not wrapped). (default applied automatically)
- Q30 — Should every build check that no product or protocol name appears in the core?
  Answer: yes, a permanent guard in `check-all.sh` (AC26), decided by the maintainer on 11 December 2026 ("Oui, ajoute-le"), after he asked: "Et on est d'accord qu'il y a rien de spécifique dans le cœur ?".
