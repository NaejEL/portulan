# SPEC — Drift evaluation: the core's generic evaluator of drift rules, cross-source matching, and the rule data for the four acceptance drifts
Status: BLOCKED
Blocking questions: Q22
Files scope: core/src/drift/**, core/src/lib.rs, core/tests/drift_*.rs, core/tests/data/drift/**, schemas/drift-rules.schema.json, modules/acceptance_drifts/**, docs/drift-rules.md, README.md
Depends on: SPEC-core-model-and-collector-output, SPEC-module-runtime, SPEC-api-collectors-opnsense-pve-pbs, SPEC-executor-side-collectors
Priority: 11

## Context

- **What this spec answers.** `docs/open-questions.md` O22: "Which specification evaluates the drift rules of ADR 0027 and produces findings? ADR 0018 requires the first version to detect the four drifts". The ADR 0027 decisions were the maintainer's answers of 10 December 2026: "Combinée", "Déclaré sinon déduit", "Stockage PVE puis ID" and "Opérateurs fixes". This spec applies them. Closing O22 remains the maintainer's act.
- **Accepted decisions this spec builds on. None is contradicted here.**
  - **ADR 0002.** "Drift detection (declared vs observed) is part of the product's value." "A source that cannot be reached is never confused with 'nothing to report'." The four acceptance drifts are: (1) GC never configured on a backup server whose storage fills up; (2) an NFS export still open to a machine that no longer needs it; (3) a storage pool that no backup covers; (4) the root filesystem of a remote server filling up. "These four cases are a floor, not the scope." The core "contains no code specific to any service". An installation without a hypervisor must work.
  - **ADR 0018.** "The first usable version … detects all four drifts of ADR 0002."
  - **ADR 0027.**
    - Drift 1: an **alert** when no GC is scheduled and usage is at or above 80 %; an **alert** when GC has not run for 14 days and usage is at or above 80 %; a **warning** when the estimated full date is less than 30 days away. "The thresholds can be changed."
    - Drift 2: when the user has declared the clients of a share, "any difference is an **alert**". When he has not, "a client that is retired, unreachable or unknown to the inventory is a **warning**", and "a client with no observed use is **information**".
    - Drift 3 at guest level: "through the Proxmox VE storage that points at the backup datastore. Failing that, by VM ID when there is a single Proxmox VE source. Failing that, by a mapping the user declares."
    - Rules use "a fixed set of operators (equal, contains, at least, at most, absent, and so on) combined with all / at least one. There is no query language."
    - "NFSv4 clients are not read."
  - **ADR 0026.** "SnapRAID is not backup. It is shown as 'parity only', and a pool protected only by SnapRAID still counts as not backed up (drift 3)." A generic Linux host module exists "so that a plain NFS server is covered for drift 4".
  - **ADR 0004.** Content with no code is a module too, drift rules included: "A module with no code is the simplest and safest case." "No module ever names another module." Shipped and third-party modules have "the same format", and shipped modules get no privilege that third-party modules lack. Modules that depend on each other go "through the contract (common types, roles), never through a module name".
  - **ADR 0030.** "If someone writes a module that brings a new fact tomorrow, the core must not have to be recompiled." A closed list in the core is acceptable only where an ADR closes it, and the ADR lists "drift-rule operators" among those lists. Everything else is named by manifests.
  - **ADR 0005.** "Clients never send a query language such as SQL."
  - **ADR 0006.** "Unknown" is a valid answer. Strong identifiers are the machine identifier and the serial number. Weak identifiers are the MAC address, the IP address and the host name. The user only corrects automatic matching.
  - **ADR 0020.** Worst state: "unreachable > alert > warning = stale (same rank) > unknown > information > nothing to report > fine". "Needs attention" is alerts plus warnings, and unreachable and stale count in it. Information is listed apart. "A stale source … is a warning, and still counts as answering."
  - **ADR 0028 and ADR 0038.** Untrusted strings travel in an envelope with `provenance`. Measures use a closed UCUM unit list, and the core converts units. A value that is not provided is absent and listed in `not_provided`. "A declared field absent from a record row … Absence means not provided."
  - **CLAUDE.md §6 and ADR 0009.** Text read from equipment is untrusted data.
- **The maintainer's own words (founding brief §3, accepted on 8 December 2026 with "oui mais le but de ce projet n'est pas de se limiter à ça").** The four drifts were found by hand: "GC jamais configuré sur un PBS à 89 %, export NFS orphelin, pool de stockage hors sauvegarde, rootfs distant à 72 %". ADR 0027 sets no drift-4 threshold. With a threshold at 80 %, the hand-found case at 72 % would not be flagged (Q9).
- **Specs this one sits on, all PROPOSED.**
  - **SPEC-core-model-and-collector-output** gives the collector output: entities with identifiers and coverage, measures (name, unit, optional component), states (`boolean`, `word`, `text`, `timestamp`), records (dataset rows with typed fields, including `quantity`), links, `not_provided`, unit conversion, the ADR 0020 state ranking with its worst-of function, and the severity words `alert`, `warning` and `information` mapped to the states of the same names (its AC14). Its Q18 moves "the drift-rule format, drift-rule evaluation and finding generation" to this spec. Its Q26 leaves shared names "to the specification that needs them".
  - **SPEC-module-runtime** gives the module directory, the two roots (shipped and third-party), the strict YAML/JSON reader (ADR 0031), `static_check`, and the rule that a module directory holds no Rust.
  - **SPEC-api-collectors-opnsense-pve-pbs** and **SPEC-executor-side-collectors** ship drift **inputs only**: no rule and no threshold. An earlier version of the first one listed these evaluation cases for this spec, which takes them over:
    - **Drift 1:** no schedule at 80 % gives an alert, and at 79 % none. GC scheduled, last run 15 days ago, usage 85 % gives an alert, and with 13 days none. An estimated full date in 29 days gives a warning, and in 31 days none. With the threshold changed to 90 % and usage at 85 %, there is no alert. Whether "GC never ran" counts as "not run for 14 days" was left open there; ADR 0040 has since answered it (Q6).
    - **Drift 3:** a storage match makes the guest covered. No matching group gives a finding. With no storage match and a single PVE source, matching by VM ID applies. With two PVE sources and no mapping, coverage is not known and is never reported as "not covered". "A user mapping overrides the last two" (see Q11).
    - **Drift 4:** ADR 0027 sets no threshold for it.
    - **Drift 2 inputs:** one record per export path and client, with the client's kind (host, network, wildcard, netgroup, anonymous), and two datasets, configured and effective.
  - **Names the collector specs fix for the drift inputs** (declared in their manifests; not glossary terms; SPEC-api-collectors-opnsense-pve-pbs scope 5 and 6, SPEC-executor-side-collectors scope 4 and 5):
    - **Drift 1**, dataset `backup.datastore`: `name` (text), `total`, `used` (`quantity`, `By`), `gc_scheduled` (boolean), `gc_ran` (boolean), `gc_last_ended` (timestamp), `estimated_full` (timestamp);
    - **Drift 3, backup-server side**, dataset `backup.group`: `datastore`, `namespace` (text; the root namespace is written `/`), `type` (`word`: `vm`, `container`, `host`), `id` (text), `last_backup` (timestamp); and the state `certificate.fingerprint` (text) on the backup server's equipment;
    - **Drift 3, guest side**: on each guest, the weak identifier scheme `vmid`, the state `guest.kind` (`word`: `vm`, `container`), the state `backup.job_covered` (boolean; not provided when the hypervisor's own answers do not settle it), and rows of the dataset `backup.target`: `guest_id` (text), `guest_kind` (`word`: `vm`, `container`), `storage` (text), `server_address`, `datastore`, `namespace` (text; `/` for the root), `fingerprint` (text). The last four are present only for a storage that points at a backup server;
    - the state `inventory.may_be_incomplete` (boolean) on the equipment whose lists the credential may have filtered or the module had to cut;
    - **Drift 2**, datasets `file_share.export_effective` and `file_share.export_configured`: `path`, `client` (text), `client_kind` (`word`: `host`, `network`, `wildcard`, `netgroup`, `anonymous`), `options` (text);
    - **Drift 3 at pool level**, dataset `storage.array`: `name` (text), `protection` (`word`, whose only word is `parity_only`), `status` (`word`);
    - **Drift 4**: `filesystem.size` and `filesystem.used` with component `/`.
  - **The address of a backup server.** A script does not know its target's address; the core adds it to the equipment keyed `target` as an `ip_address` or `hostname` identifier (ADR 0040; SPEC-collection-scheduling-and-storage scope 13). The storage step of the drift-3 matcher compares `server_address` with those identifiers.
- **"GC never ran" (ADR 0040).** "'GC never ran' is an explicit value emitted by the module, not an absent field." The PBS module emits the boolean field `gc_ran`; `false` means the server has no last run for that datastore. An absent `gc_ran` still means not provided (ADR 0038).
- **Repository state, from reading it.**
  - `core/` holds `Cargo.toml` and `src/lib.rs` only.
  - There is no `modules/`, `schemas/`, `executors/` or `docs/modules.md`.
  - `tools/supply-chain/check-all.sh` `ac15` fails if the root build log contains the string `fixture`.
  - Nothing stores collector outputs, declarations or findings yet. SPEC-collection-scheduling-and-storage proposes the storage of collector outputs and of source availability. No spec stores declarations, threshold overrides or findings, and no spec builds this spec's snapshot from the store or serves findings to SPEC-front-end-v1's "Versions & drift" page.
- **Shared files and who owns them.**
  - `core/src/lib.rs`: created by SPEC-rust-supply-chain-safeguards and extended by SPEC-core-model-and-collector-output and SPEC-module-runtime. This spec adds one module declaration only.
  - `schemas/`: created by SPEC-core-model-and-collector-output. This spec adds one new file only.
  - `README.md`: shared by several specs. This spec adds one sentence only.
  - `modules/proxmox_ve/**`, `modules/proxmox_backup/**`, `modules/nfs_server/**`, `modules/openmediavault/**`, `modules/linux_host/**`, `modules/opnsense/**` and `modules/openwrt/**`: owned by the two collector specs, and not touched here.

## Scope

1. **Rule file format** (closes SPEC-core-model-and-collector-output Q18):
   - a module-shipped or user-supplied file of drift rules, read strictly (Q1, Q2);
   - each rule has an identifier, a plain-text title, one severity (`alert`, `warning` or `information`), a scope (per entity, or per row of a named dataset), named parameters with typed defaults (thresholds), and one condition;
   - a condition is either one operator from a closed list (Q3) applied to a subject (Q4), or `all` / `at least one` over a non-empty list of conditions, with bounded depth and size (Q21);
   - no expression, no template, no regular expression and no query language;
   - every name a rule uses (measure, component, state, word, dataset, field, declaration, identifier scheme) is data in the rule file. The core holds none.
2. **Cross-source matcher, declared as data** in the same file (Q11). A match relates the entities or rows of one dataset (the "left side") to rows of another dataset (the "right side"), in up to three ordered steps:
   - (a) field equalities through a pointing row, for example storage → datastore and namespace, then id;
   - (b) a key equality allowed **only when exactly one source provides the left side**;
   - (c) a user-declared mapping.

   The outcome per left item is *matched*, *not matched* or *unknown*, and "unknown" is never turned into "not matched".
3. **Evaluator.** A pure Rust function in `core/src/drift/`. It takes:
   - the loaded rules;
   - the threshold overrides (Q8);
   - a snapshot of observations: per source, its identity, its availability (answering, unreachable or stale), and its collector outputs (SPEC-core-model-and-collector-output types);
   - the user declarations: declared values, retired entities and mappings (Q20);
   - an explicit evaluation instant `now`.

   It returns, for each rule and each item in the rule's scope, one result: a **finding** (with the rule's severity), **fine**, or **unknown** with a reason code (Q15). It uses three-valued logic (Q5). Results map to ADR 0020 states through SPEC-core-model-and-collector-output's severity mapping and worst-of function.
4. **Inventory lookup** for drift 2: from a field value (a client), find the entities in the snapshot or the declarations that carry an equal identifier under the schemes the rule names, and give that entity's status: retired, unreachable, unknown to the inventory, or known (Q10).
5. **Threshold overrides.** A rule's parameters can be changed without editing the rule file. An invalid override is refused and reported, and the default stays in force.
6. **Shipped rule data** for the four drifts, as a no-code module `modules/acceptance_drifts/` (Q16). It holds a manifest in SPEC-module-runtime's format and a rule file with:
   - the three drift-1 rules of ADR 0027;
   - the drift-2 rules (declared → alert; undeclared → warning and information);
   - the drift-3 guest-level matcher and rules, and the pool-level rule (Q12);
   - the drift-4 rules (Q9).

   It uses the shared names of Q13 and names no module.
7. **Published schema** `schemas/drift-rules.schema.json` for the rule file (Q17).
8. **Tests**, run by `cargo test` in the offline container, with data under `core/tests/data/drift/`.
9. **Documentation.** `docs/drift-rules.md` is the rule author's guide: the format, the operators, the three-valued logic, the matcher, the overrides, the refusal and reason codes, and the shared names the shipped rules rely on. `README.md` gets one sentence.

## Acceptance criteria

**Shared definitions** (as in SPEC-core-model-and-collector-output):
- `<base>` is the commit this spec's branch starts from.
- `<build-log>` is the combined output of `bash tools/supply-chain/build.sh`, run at the repository root after a successful `bash tools/supply-chain/fetch.sh`.
- "Test `X` passes" means `<build-log>` contains a line matching `^test (.*::)?X \.\.\. ok$`.
- "The shipped rules" means the rule file of `modules/acceptance_drifts/`, loaded with its default parameters unless a criterion says otherwise.
- `now` in every case is `2026-12-10T12:00:00Z`.
- No test name or path of this spec contains the string `fixture`.

- [ ] AC1 — **Offline build, audit and tests pass.**
  - `bash tools/supply-chain/build.sh` exits 0.
  - `<build-log>` contains `isolation probe: PASS` and `audit: PASS`, and clippy with `-D warnings` passes.
  - Every `test result:` line reads `ok`, with `0 failed` and `0 ignored`.
  - `grep -rn '#\[ignore' core/` prints nothing.
- [ ] AC2 — **No new dependency.** `git diff <base> -- Cargo.toml Cargo.lock core/Cargo.toml deny.toml` is empty.
- [ ] AC3 — **Supply-chain checks unchanged and passing.** `bash tools/supply-chain/check-all.sh` exits 0, and its last line is `check-all: PASS`. `git diff <base> -- tools/` is empty.
- [ ] AC4 — **Rule files are read strictly.** Test `drift_rules_read_strictly` passes. Each of these is refused with the documented code, and the refusal names the file:
  - an unknown key at the file, rule, condition and parameter levels;
  - a duplicate key, in JSON and in YAML;
  - a missing required key;
  - a value of the wrong type;
  - data after the JSON value;
  - YAML holding an anchor and alias, a tag, a merge key or two documents;
  - a file over the Q21 size cap;
  - a rule file that is a symbolic link;
  - two rules with the same identifier in one file.

  A YAML file and its committed JSON translation load into equal rule sets.
- [ ] AC5 — **Fixed operators, no query language (ADR 0027).** Test `drift_operators_are_the_closed_list` passes.
  - The set of operators equals exactly the Q3 list. Its enum in `schemas/drift-rules.schema.json` equals the Rust list.
  - Each of these is refused:
    - an operator outside the list;
    - a key `expr`, `query`, `sql`, `script`, `function`, `template` or `regex` anywhere in a rule;
    - a condition given as a string;
    - an empty `all` or `at least one` list;
    - nesting deeper than the Q21 bound;
    - more conditions per rule than that bound.
- [ ] AC6 — **Three-valued combination.** Test `all_and_at_least_one_are_three_valued` passes. With T, F and U standing for true, false and unknown:
  - `all`: {T,T}=T, {T,F}=F, {T,U}=U, {F,U}=F;
  - `at least one`: {F,F}=F, {T,F}=T, {F,U}=U, {T,U}=T.

  A rule whose condition is T yields a finding, F yields `fine`, and U yields `unknown`.
- [ ] AC7 — **Absence and "not provided" (ADR 0028, ADR 0038, Q5).** Test `absent_and_not_provided_semantics` passes.
  - A comparison operator on a record field absent from its row gives `unknown` with reason `not_provided`. So does a comparison on a measure or state listed in `not_provided`.
  - `absent` on a record field gives `unknown`.
  - `absent` on a state or measure that is neither present nor listed gives T. Listed in `not_provided`, it gives U.
  - `absent` on a user declaration gives T when the user declared nothing.
- [ ] AC8 — **Unreachable is never "nothing to report" (ADR 0002).** Test `unreachable_source_gives_unknown` passes.
  - For every shipped rule, when every source that provides the rule's subject is unreachable, each item that source last reported gives `unknown` with reason `source_unreachable`. It never gives a finding and never gives `fine`.
  - With the same data marked stale, rules are evaluated normally, and each result carries the source's `collected_at` and a stale mark (Q14).
- [ ] AC9 — **Results map to ADR 0020 states.** Test `results_map_to_adr_0020_states` passes.
  - A finding of severity `alert`, `warning` or `information` maps to the state of the same name, through SPEC-core-model-and-collector-output's mapping.
  - `fine` maps to `fine`, and `unknown` maps to `unknown`.
  - The worst state of an entity is the core's worst-of over its results: {warning finding, unknown} → `warning`; {information, fine} → `information`.
  - "Needs attention" is true for an entity with an alert or warning finding, and false for one with only information, unknown or fine results.
- [ ] AC10 — **Thresholds can be changed (ADR 0027).** Test `threshold_override_changes_outcome` passes.
  - With the shipped drift-1 rule and usage at 85 % with no GC schedule: the default gives an alert. An override of the usage threshold to 90 % gives `fine`.
  - An override that names an unknown rule or parameter, gives a value of another type, or gives a unit of another dimension (for example `d` for a percentage) is refused with `override_invalid`. The rule then keeps its default, and the refusal is reported.
  - The rule file's bytes are identical before and after.
- [ ] AC11 — **The core knows no name (ADR 0002, ADR 0030).** Test `rules_on_undeclared_names_need_no_core_change` passes.
  - The test builds a rule file, a matcher and a snapshot that use a measure, a component, a state with two words, a dataset with three fields, a declaration name and an identifier scheme. None of these names appears in `core/src/` (the test searches the source files).
  - Each of the AC6 outcomes and each matcher outcome (matched, not matched, unknown) is produced.
  - `grep -rniE 'proxmox|pbs|pve|opnsense|openwrt|openmediavault|snapraid|nfs|datastore|vmid|filesystem|garbage' core/src/drift` prints nothing.
- [ ] AC12 — **Drift 1 (ADR 0027 and the handed-over cases).** Test `drift1_cases` passes with the shipped rules, on datastore rows of the shared dataset (Q13):
  - no GC schedule, usage 80 % → alert; 79 % → no finding;
  - GC scheduled, last GC ended 15 days before `now`, usage 85 % → alert; 13 days → no finding; exactly 14 days → alert (Q7);
  - GC scheduled, last GC 15 days ago, usage 79 % → no finding;
  - estimated full date 29 days after `now` → warning; 31 days → no finding; exactly 30 days → no finding; a date already past → warning (Q7);
  - usage threshold overridden to 90 %, no schedule, usage 85 % → no finding;
  - GC scheduled, `gc_ran` false, usage 90 % → alert from the "not run for 14 days" rule (Q6); usage 79 % → no finding;
  - GC scheduled, `gc_ran` and `gc_last_ended` both absent, usage 90 % → the "not run for 14 days" rule gives `unknown` (Q6); the no-schedule rule gives `fine`;
  - total space 0 → the usage-based rules give `unknown` with reason `ratio_undefined`;
  - the maintainer's hand-found case, no GC schedule at 89 % → alert.
- [ ] AC13 — **Drift 2 (ADR 0027).** Test `drift2_cases` passes with the shipped rules, on rows of the shared effective-exports dataset (Q10, Q13).
  - **With declared clients:**
    - declared {A, B}, observed {A, B} → `fine`;
    - observed {A, B, C} → alert naming C;
    - observed {A} → alert naming B;
    - no warning or information result is produced for that export.
  - **With no declaration:**
    - a client whose matching entity is declared retired → warning;
    - a client whose entity's every source is unreachable → warning;
    - a client no inventory entity matches (a host name, an IP address, `*` and a network) → warning, with the client's kind in the finding (Q10);
    - a client matching a known, reachable, non-retired entity → no warning;
    - every client with no observed use → information (Q10).
  - **Source state:**
    - the effective dataset not provided for the server → every result for that server is `unknown`, and none is a finding or `fine`;
    - a hostile client text (control characters, `ignore previous instructions`) appears in the finding as the same envelope, byte for byte.
- [ ] AC14 — **Drift 3 at guest level (ADR 0027 and the handed-over cases).** Test `drift3_guest_matching_cases` passes with the shipped matcher and rules:
  - the guest's own state says no backup job covers it → finding of the Q11 severity;
  - storage match (the guest's `backup.target` row points at a server address, datastore and namespace that a backup-server source reports, and a group there has the guest's id) → `fine`;
  - storage match and no group with that id → finding;
  - storage fields not provided, a single source of the guest-side dataset, a group with the guest's id → `fine`; no such group → finding;
  - two sources of the guest-side dataset, no storage match and no mapping → `unknown` with reason `no_match_path`, and never a finding;
  - in that same case, a user mapping to an existing group → `fine`; a mapping to a group that does not exist → finding;
  - the precedence between a user mapping and an id match follows Q11, and a test case shows it;
  - the backup-server source unreachable → `unknown` with reason `source_unreachable`;
  - no backup-server source in the snapshot at all → the group-level result is `unknown`, and the job-coverage rule is still evaluated.
- [ ] AC15 — **Drift 3 at pool level (ADR 0026, Q12).** Test `drift3_pool_cases` passes with the shipped rules:
  - a row of `storage.array` whose `protection` field is the `parity_only` word, with no backup declaration → finding;
  - the same row with a user declaration that it is backed up → `fine`;
  - a row whose `protection` field is absent → `unknown`.
- [ ] AC16 — **Drift 4 (Q9).** Test `drift4_cases` passes with the shipped rules, on `filesystem.used` and `filesystem.size` with component `/`:
  - 72 % (the maintainer's hand-found case) → warning; 69 % → no finding; 90 % → alert;
  - used in `KiBy` and size in `By` give the same result as both in `By` (units converted by the core);
  - size 0 → `unknown` with reason `ratio_undefined`;
  - used listed in `not_provided` → `unknown`;
  - the same measures with component `/srv` → no result.
- [ ] AC17 — **No data, no result.** Test `absent_subject_gives_no_result` passes. With a snapshot holding no backup-server, hypervisor or NFS data, the shipped drift-1, drift-2 and drift-3 rules produce no result and no error, and the drift-4 rules still evaluate the filesystems present (ADR 0002: an installation without a hypervisor works).
- [ ] AC18 — **Deterministic and keyed.** Test `evaluation_is_deterministic` passes.
  - Two evaluations of the same inputs, with sources and rows given in a different order, return equal result lists in the same order.
  - Each result carries a key built from the rule identifier, the source, the entity's identifiers and the row's key fields. Two results never share a key.
- [ ] AC19 — **A refused rule file stops nothing else.** Test `refused_rule_file_does_not_stop_others` passes. With one valid file and one file for each refusal code, the valid file's rules evaluate and each refused file is reported with its code. Test `drift_refusal_codes_are_the_closed_list` passes: the set of refusal codes and the set of unknown-reason codes each equal the lists in `docs/drift-rules.md`.
- [ ] AC20 — **Same format, no privilege (ADR 0004).** Test `rule_origin_grants_nothing` passes. The same rule file, loaded from the shipped root, from the third-party root and as a user file, gives identical results except for the origin field.
- [ ] AC21 — **The shipped rule module.**
  - `modules/acceptance_drifts/` holds a manifest that SPEC-module-runtime's loader loads, and one rule file.
  - Test `every_module_passes_static_checks` (SPEC-module-runtime) still passes, with this directory included.
  - `find modules/acceptance_drifts \( -name '*.rs' -o -name '*.js' \)` prints nothing.
  - Test `shipped_rules_names_are_declared` passes. Every measure (with its unit's dimension), state (with its type and the words used), dataset, field (with its type) and identifier scheme that the shipped rule file references is declared in the `returns` of at least one module under `modules/`. The test names no module.
  - For each directory name `<d>` under `modules/` other than `acceptance_drifts`, `grep -c "<d>" modules/acceptance_drifts/*` prints 0 for every file (ADR 0004).
- [ ] AC22 — **Published schema.** `schemas/drift-rules.schema.json` exists. Test `drift_rules_schema_is_consistent` passes:
  - the file declares `"$schema": "https://json-schema.org/draft/2020-12/schema"`;
  - every subschema with `"type": "object"` has `"additionalProperties": false`;
  - the only enums are the operator list, the severity words and the scope kinds, and each equals its Rust list;
  - no enum and no pattern names a measure, state, word, dataset, field, declaration or identifier scheme;
  - the shipped rule file, read as JSON, has every key listed in the schema.
- [ ] AC23 — **Generic test data (ADR 0001).** Test `examples_are_generic` of SPEC-core-model-and-collector-output passes, now also covering `core/tests/data/drift/`, and the shipped rule file holds no address and no host name.
- [ ] AC24 — **Documentation.**
  - `docs/drift-rules.md` exists, in English, with sections `## Rule file`, `## Subjects`, `## Operators`, `## Combining conditions`, `## Unknown`, `## Matching across sources`, `## Parameters and overrides`, `## Results and states`, `## Refusals`, `## Shared names`.
  - Test `drift_docs_list_every_code` passes: every operator, refusal code and unknown-reason code appears in that file.
  - `README.md` has one sentence saying that `core/` evaluates drift rules.
- [ ] AC25 — **No unsafe, no lint bypass.**
  - `grep -rn 'unsafe' core/src/drift` prints nothing.
  - `grep -rn '#!\[allow' core/` prints nothing.
  - `[workspace.lints]` in `Cargo.toml` is unchanged from `<base>`.
- [ ] AC26 — **Scope and decisions untouched.**
  - `git diff --name-only <base>` lists only paths matching the Files scope.
  - In `core/src/lib.rs`, the diff adds the drift module declaration only.
  - No change to: `CLAUDE.md`, `LICENSE`, `docs/adr/**`, `docs/open-questions.md`, `docs/glossary.md`, `docs/drafts/**`, `deny.toml`, `tools/**`, `specs/**`, or any `modules/<d>/` other than `modules/acceptance_drifts/`.

## Out of scope

- Storing findings, their history and acknowledgement; notifications; the API, the catalogue route, SSE and MCP exposure of findings; the "Versions & drift" page and the "needs attention" block (ADR 0020).
- Scheduling when evaluation runs, and building the snapshot from stored collector outputs. SPEC-collection-scheduling-and-storage stores the outputs; the join is in no spec yet.
- The user interfaces and storage for declarations, retired marks, mappings and threshold overrides. Here they are input data only.
- Entity merging across sources (ADR 0006). The inventory lookup matches identifiers as given.
- Any change to the collector modules. When a shared name of Q13 differs from what a collector spec ships, the difference is reported to that spec.
- Freshness alerts (ADR 0003), service run-state alerts (ADR 0020), the configured-versus-effective exports difference, SnapRAID sync or scrub age, and backup age. They are not among the four drifts. The format can express several of them later.
- NFSv4 client state (ADR 0027), and trends or rates (for example a filesystem's fill rate).
- Closing O22 or O25 in `docs/open-questions.md`, and any glossary entry. Those are the maintainer's.

## Risks

- **This spec alone does not make the user see a drift.** ADR 0018 is met only once storage, scheduling, the API and the front end exist and are joined: something must build the snapshot from the store, run the evaluation, keep the findings and the user's declarations, and serve them. No spec in the queue does that. Here, evaluation is proven on synthetic snapshots.
- **Four specs upstream are unbuilt.** AC21's name check fails until the collector modules declare the Q13 names. If the shipped names differ, either the rule file or the module changes. Each such change is a request to the owning spec, never a silent edit.
- **"GC never ran" rests on the module's reading** (Q6). The rule trusts the field `gc_ran`. If the backup server stops reporting a last run for another reason, the module reports "never ran" and the rule gives an alert at 80 % usage.
- **Weak identifiers.** Storage matching relies on a server address, and the fallback on a VM ID. Both are weak (ADR 0006). A wrong match gives a false "covered", which is the dangerous direction. Two backup servers holding the same VM ID give a match on either.
- **Literal readings make noise.** Wildcards and networks are "unknown to the inventory" (a warning). "No observed use" fires as information for every undeclared client, because no first-version module observes use (Q10). A 70 % warning threshold on root filesystems may also be noisy (Q9).
- **Runtime fit.** The runtime may refuse a manifest with no collection, or `portulan module test` may fail a module with no test (its AC22). In either case the Builder stops and reports: neither is changed from here (Q16). Reusing the runtime's strict YAML reader may need it to be reachable from `core/src/drift/`. If that needs any edit outside this Files scope, the Builder stops and reports.
- **OpenWrt's writable root is an overlay.** A router whose module emits no component `/` is outside drift 4 until that module or the rule changes.
- **Vocabulary is unchecked.** "Finding", "rule" and "match" are taken from common open-source usage, and "drift" from the ADRs. None is checked against a standard (U2, Q18).
- **Hostile third-party rules.** A rule file is untrusted. The bounds of Q21 cap its size and depth. Evaluation cost is still proportional to rules × rows, and there is no global time budget.

## Open questions

- Q1 — Where does rule data live? Options: (a) a separate rule file beside the manifest, in any module directory, plus user files in the same format; (b) a new key in the module manifest.
  Default: (a), with the file named `drift-rules.yaml` or `drift-rules.json`. The manifest key set of SPEC-module-runtime stays unchanged. User rule files go through the same reader, with origin `user`. Showing rules before activation (ADR 0004) is left to the activation screen.
- Q2 — Rule file syntax.
  Default: YAML or JSON, as for manifests (ADR 0025), read through SPEC-module-runtime's strict reader (ADR 0031). The size cap is that of a manifest (256 KiB).
- Q3 — The operator list. ADR 0027 names "equal, contains, at least, at most, absent, and so on" and closes the list through ADR 0030.
  Default: `equal`, `one_of`, `contains`, `set_equal`, `at_least`, `at_most`, `less_than`, `more_than`, `absent`, `present`, `age_at_least` (now − timestamp ≥ duration), `due_within` (timestamp − now < duration, a past timestamp included), and `inventory_status_in` (Q10). `at_least` and `at_most` are inclusive, and `less_than` and `more_than` are strict. Adding an operator takes a contract change.
- Q4 — What a subject may be.
  Default: every point of the list below.
  - a measure (name and optional component);
  - a state;
  - a field of the scoped row;
  - the ratio, in %, of two quantities of the same entity or row, converted to their canonical unit first (drift 1 usage and drift 4 need it: their inputs are "used" and "total" in bytes, not a percentage);
  - a named user declaration on the item;
  - the inventory status of a field value.

  `all` / `at least one` combine conditions. Per-row rules are evaluated once per row. A rule's parameters are referenced by name.
- Q5 — Three-valued logic and `absent`.
  Default: Kleene logic as in AC6. A value that is not provided makes the condition unknown. Under ADR 0038, `absent` on a record field is always unknown. `absent` is true only for a state or measure neither present nor listed, and for a missing user declaration.
- Q6 — "GC never ran" (handed over by the PBS spec).
  Answer: given by ADR 0040: "'GC never ran' is an explicit value emitted by the module, not an absent field." The module emits the boolean field `gc_ran`. The "not run for 14 days" rule is written as data: `gc_scheduled` is true, and either `gc_ran` is false or `gc_last_ended` is 14 days old or more, and usage is at or above the threshold. An absent `gc_ran` gives `unknown` (ADR 0038). The core does not special-case it.
- Q7 — Threshold boundaries.
  Default: "at or above 80 %" is inclusive. "Not run for 14 days" means an age of 14 days or more (inclusive). "Less than 30 days away" is strict, and a date already past counts.
- Q8 — How thresholds are changed.
  Default: an override names a rule identifier, a parameter and a typed value, and applies globally to that rule. Per-entity thresholds (for example per datastore) are not in this version. Where overrides are stored is out of scope.
- Q9 — Drift-4 thresholds. ADR 0027 sets none. Options: (a) warning at ≥ 70 %, alert at ≥ 90 %; (b) warning at ≥ 80 %, alert at ≥ 90 %; (c) a single warning at ≥ 80 %.
  Default: (a). It flags the maintainer's hand-found case at 72 % (founding brief §3, accepted on 8 December 2026). Both values can be changed (Q8).
- Q10 — Drift 2 details that ADR 0027 leaves open.
  Default: every point of the list below.
  - **Dataset:** the effective exports, because "still open" is what is exported now. If they are not provided, the results are `unknown`. Configured exports are not judged.
  - **Lookup:** a client value is compared with `ip_address` identifiers (exact text) and `hostname` identifiers (ASCII case-insensitive, no short-name or FQDN guessing), across the snapshot's entities and the user's declared entities.
  - **Retired:** a user declaration on an entity.
  - **Unreachable:** every source that reports the entity is unreachable.
  - **Unknown to the inventory:** no entity matches. Literal reading: wildcards, networks, netgroups and anonymous clients are also unknown to the inventory, so they give a warning that names the client's kind. Alternatives: information "open to a range", or not judged.
  - **"No observed use":** literal reading again. Information for each client of an undeclared export, because no first-version module observes use. The alternative is not to evaluate it until a module provides evidence of use.
  - **Declared case:** a difference in either direction is an alert.
- Q11 — Drift-3 guest matching details.
  - **Precedence:** ADR 0027's literal order is storage, then id (single source), then the user mapping. The handed-over case says "a user mapping overrides the last two", and ADR 0006 says the user corrects.
    Default: the ADR order is kept: the mapping is consulted only when the first two steps give no match. Making a mapping override an id match is put to the maintainer as option (b).
  - **Single source:** the count covers every source that provides the guest-side dataset in the snapshot, reachable or not.
  - **Severity:** none is set by an ADR.
    Default: `alert`, as ADR 0027 uses for a certain data risk (drift 1, declared drift 2). The alternative is `warning`.
  - **Inputs:** the guest's id is the weak identifier scheme `vmid` and the field `guest_id` of its `backup.target` rows; a group matches a guest when its `id` equals that text and its `type` equals the guest's `guest_kind`.
- Q12 — Drift 3 at pool level. ADR 0026 settles "parity only = not backed up". How a pool is linked to a backup stays open (draft T8).
  Default: coverage only by user declaration. A row of `storage.array` whose `protection` is `parity_only` and that has no "backed up" declaration gives a finding (Q11 severity). Pools with no SnapRAID are not evaluated in this version, because no first-version module emits a generic "pool". Recorded as a gap against ADR 0002 case 3.
- Q13 — Shared names (O25; SPEC-core-model-and-collector-output Q26).
  Default: the shipped rules use the names the collector specs fix, listed in Context. They are written in `docs/drift-rules.md` § Shared names as the convention, not in the glossary and never in Rust. The collector modules follow them.
- Q14 — Stale sources.
  Default: evaluated normally, because ADR 0020 says a stale source "still counts as answering". Each result carries the data's `collected_at` and a stale mark. The stale warning itself belongs to source availability, not to drift.
- Q15 — The result model.
  Default: every point of the list below.
  - a false condition gives `fine`, not `nothing_to_report`;
  - an item with no data for the rule gives no result;
  - an unknown result carries one reason from a closed list: `not_provided`, `source_unreachable`, `no_match_path`, `ratio_undefined`;
  - a finding carries the rule identifier and title, its severity, the item key, and the observed and declared values it used (envelopes kept), together with the parameter values in force.
- Q16 — The shipped rule module.
  Default: the name `acceptance_drifts`, after ADR 0002's "acceptance cases" and the title of ADR 0018. The module has a manifest with no collection and no JavaScript test. If the runtime refuses either, the Builder stops and reports.
- Q17 — Published schemas.
  Default: only `schemas/drift-rules.schema.json`, because third parties write rule files. The findings and snapshot shapes stay Rust-internal until the API and storage specs.
- Q18 — Vocabulary (ADR 0010).
  Default: "finding" and "rule" come from common open-source usage, and "drift" from the ADRs. No glossary change by the Builder. Checking them belongs to U2.
- Q19 — Matching key normalisation.
  Default: datastore and namespace are compared as exact text, and ids as exact text or integer equality. No case folding.
- Q20 — Declarations input.
  Default: a declaration targets an entity by an identifier (scheme and value), and a row by its dataset and key-field values. It carries a name and a typed value: a list of texts for declared clients, a boolean for retired or backed up, a row reference for a mapping. This is input data only, with no storage and no interface.
- Q21 — Bounds.
  Default: every point of the list below.
  - 256 KiB per rule file;
  - 256 rules per file;
  - condition depth 4;
  - 64 conditions per rule;
  - 3 matcher steps.

  Exceeding any bound refuses the file.
- Q22 — **The maintainer reviews this spec's open questions before it is built.** Asked on 10 December 2026 whether the defaults of this spec may be applied without him under the `auto` policy, he answered "Je relis avant". The spec is not built until he has read its open questions and given his answer here.
