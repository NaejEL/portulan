# SPEC — Module runtime: manifest loader, declarative mappings, bounded JavaScript engine, module test runner

Status: PROPOSED
Blocking questions: Q20
Files scope: core/**, Cargo.toml, Cargo.lock, tools/supply-chain/check-all.sh, docs/modules.md, docs/supply-chain.md, README.md
Depends on: SPEC-core-model-and-collector-output
Priority: 5

## Context

- **Accepted ADRs this spec builds on. None of them is contradicted here.**
  - **ADR 0004.** "A third party can add one from outside the repository, **without recompiling**." Shipped and third-party modules "have **the same format**". "The manifest declares everything the module touches, and the user sees it before activating the module." "No module ever names another module." Consequence: "Shipped modules get no privilege that third-party modules lack."
  - **ADR 0022.** The manifest "declares at least the module's named collections and what each returns". "The manifest format is to be specified in the contract."
  - **ADR 0017.** The core sends only a collection name and its typed parameters. The executor's local policy maps that name to what runs.
  - **ADR 0023.** HTTP API collection runs in an "http" executor next to the core.
  - **ADR 0025.**
    - Manifests can be written by hand in YAML or in JSON. "What reaches a target is JSON."
    - The executor has four extractors (whole output, line, field, key=value). "Everything else is extracted by the core."
  - **ADR 0028.**
    - Untrusted strings are wrapped in an envelope with a `provenance` field.
    - Measure names are dotted and units come from a closed UCUM list.
    - A value the collector does not provide is absent and listed in `not_provided`.
    - "Memory used = total − available."
    - "Each module declares the degree it brings to each entity."
  - **ADR 0019.** Every entity has a coverage degree.
  - **ADR 0027.** Drift rules use "a fixed set of operators … There is no query language."
  - **ADR 0002.** The core knows no service. The core holds the vault.
  - **ADR 0008, ADR 0009 and CLAUDE.md §6.** Text from equipment is untrusted. A third-party module is untrusted too.
  - **ADR 0013, ADR 0016 and ADR 0021.** Supply chain:
    - few dependencies, each one chosen deliberately;
    - every package pinned by hash in `Cargo.lock`;
    - crates.io is the only source;
    - the licence allow-list is in `deny.toml`;
    - the offline build runs through `tools/supply-chain/build.sh` after `fetch.sh`;
    - `unsafe_code = "deny"`;
    - the fetch step blocks on a yanked crate.
  - **ADR 0005.** The manifest declares entities, measures and states, links, and actions. "Every declared dataset can be queried." Common types feed cross-module views; a module's own types feed its own widgets.
- **ADR 0030 and ADR 0031 (Accepted, 10 December 2026).** They are the maintainer's decisions, not this spec's proposals.
  1. **Module model (ADR 0030).** A declarative manifest covers the simple cases. A JavaScript script covers the rest, and an engine embedded in the core runs it. Module tests are written in JavaScript. Shipped modules are written exactly like third-party ones, with no Rust per module.
  2. **Engine (ADR 0030).** QuickJS. This spec uses the crate `rquickjs` with `default-features = false`.
     - Measured in the pinned rust image, it resolves to 10 external packages: rquickjs, rquickjs-core, rquickjs-sys, cc, find-msvc-tools, shlex, hashbrown, foldhash, equivalent and allocator-api2.
     - Their licences are MIT, Apache-2.0 and Zlib, all in `deny.toml`'s allow-list.
     - The build script of rquickjs-sys compiles the QuickJS C source with `cc`.
     - Boa was rejected (135 packages).
  3. **Bounds on the engine (ADR 0030).** A memory limit, a maximum time per script, and no access to the system. This spec reads "no access to the system" as: no file system, no network, no environment, no clock beyond what the host passes, and no host function that is not explicitly listed.
  4. **The core stays agnostic (ADR 0030).** The names of what a module reports are declared by its manifest and are never a list fixed in the core. The loader therefore checks names for *form* only, and checks a module's output against that module's own declaration (scope 7).
  5. **YAML (ADR 0031).** The core reads YAML manifests with the crate `yaml-rust2`, event by event, and refuses anchors, tags and multiple documents before the content is handled like JSON.
- **Not decided: whether a script only transforms, or may also ask.** An earlier version of this spec listed "a script receives the collected raw data and returns data; it never performs I/O" among the maintainer's decisions. He was never asked that. It is open question O21 in `docs/open-questions.md`, and Q20 here, and it is blocking: see Q20 for what each answer changes.
- **`docs/drafts/contract.md` §3 is PROPOSED material.** Its example manifests (`collections`, `touches`, `maps_to`) and questions C3.1–C3.14 are cited only as the origin of some defaults. Its C3.10 default ("the core never loads module code into its own process") is overtaken by decision 1 above.
- **Repository state, from reading it.**
  - `core/` is the library crate `portulan-core`. Once SPEC-core-model-and-collector-output is built, it holds the collector-output types with strict serde deserialisation, and its direct dependencies are `serde` and `serde_json`.
  - There is no binary target, no `modules/` directory and no `docs/modules.md`.
  - The build container runs `cargo clippy -D warnings`, `cargo build` and `cargo test`. It has `--network none`, `/src` read-only, `/tmp` tmpfs and `PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin` (`tools/supply-chain/lib.sh`).
  - Its base image is `rust@sha256:df62ac79…` (`tools/supply-chain/Dockerfile`). The Dockerfile installs no C compiler itself; the pinned base image provides `cc`, `gcc` and `ar` (checked in the image on 10 December 2026, recorded in ADR 0030).
  - `tools/supply-chain/check-all.sh` has these checks:
    - `ac1` asserts the direct dependencies of `portulan-core`. The core-model spec amends it to exactly `serde` and `serde_json`.
    - `ac15` fails if the root build log contains the string `fixture`.
    - `ac3` appends a dependency to `core/Cargo.toml`.
  - Adding `rquickjs` therefore requires amending `ac1` again.

## Scope

1. **Module directory.** A module is one directory:
   - a manifest, `manifest.yaml` or `manifest.json` (exactly one);
   - optionally, one JavaScript script named by the manifest;
   - `testdata/`, holding recorded raw answers;
   - `tests/*.test.js`.
2. **Manifest loader.**
   - It reads YAML or JSON strictly and validates the closed key set (Q2).
   - It covers module identity, coverage degrees, `touches`, collections (capability, request, typed parameters, extractor, decoding, `returns`) and, for each collection, either a declarative `map` or a script function.
   - `returns` is the collection's declaration in the sense of SPEC-core-model-and-collector-output scope 3d: measure names with units, state names with their type and words, datasets with their fields, link types, identifier schemes beyond the five of ADR 0006, and software levels. The loader checks these names for form only. It holds no list of known names.
   - A module that fails is refused with one code from a closed list. The other modules still load.
3. **Discovery and collisions.**
   - The loader takes two roots, shipped and third-party.
   - Each subdirectory gives one listing entry, loaded or refused, with its origin.
   - On a name collision, the shipped module wins (Q4).
4. **Declarative mapping forms.**
   - A closed set: measures, states, identifiers, name and software fields read by JSON Pointer (RFC 6901) from the decoded answer, plus constants.
   - No expressions, iteration, conditions or templates.
   - The set stays fixed: a closed key set is enforced by the loader and asserted by a test. Adding a form takes a spec change.
5. **Script loading in rquickjs**, with the bounds of decision 3:
   - memory limit, stack limit, and a time limit per call and at load;
   - a fresh engine state for each call;
   - globals reduced to a documented list;
   - no module loader;
   - `Date` returns the instant the host passes.
6. **Host API given to scripts.** A closed list (Q8).
7. **Output validation.**
   - The runtime adds `module`, `collection` and `collected_at` to what the script or mapping returns.
   - The document then goes through the strict collector-output deserialiser of SPEC-core-model-and-collector-output.
   - The runtime also checks it against the manifest, with the declaration check of SPEC-core-model-and-collector-output (scope 3d): every measure, state, word, dataset, field, link type and identifier scheme in the output is declared in `returns`, units and types match, and coverage equals the declared degree. Provenance must equal the runtime's own module and collection.
   - Each call ends in one outcome from a closed list.
8. **Module test runner.**
   - A binary target `portulan` with the subcommand `portulan module test <module dir>`.
   - It runs `tests/*.test.js` offline, in the same engine with the same bounds, through the same loader and collection path as production.
   - The tests use a closed test API over `testdata/`.
9. **A repository test** that fails if any module directory holds Rust code.
10. **Example module.** A tiny, generic one (`example_appliance`, a fictional appliance):
    - two collections, one declarative and one script-served;
    - fixtures and JavaScript tests;
    - refusal modules, one or more per refusal code.
11. **Supply-chain upkeep.**
    - add `rquickjs` to `Cargo.lock` with the documented lockfile command;
    - amend the dependency assertion of `check-all.sh` `ac1`;
    - add a row to the dependency table in `docs/supply-chain.md`;
    - add `yaml-rust2` the same way (ADR 0031), recording the exact list of packages it resolves to;
    - state that the build image needs a C compiler;
    - prove that the C build runs offline in the container.
12. **Documentation.**
    - `docs/modules.md`, the module author's guide;
    - one sentence in `README.md`.

## Acceptance criteria

**Shared definitions** (as in SPEC-core-model-and-collector-output).
- `<base>` is the commit this spec's branch starts from.
- `<build-log>` is the combined output of `bash tools/supply-chain/build.sh`, run at the repository root after a successful `bash tools/supply-chain/fetch.sh`.
- "Test `X` passes" means `<build-log>` contains a line matching `^test (.*::)?X \.\.\. ok$`.
- "The example module" is `core/tests/modules/example_appliance/` (Q15).
- "The limit" means the per-call time limit of Q10.

- [ ] AC1 — **Offline build, audit and tests pass.**
  - `bash tools/supply-chain/build.sh` exits 0.
  - `<build-log>` contains `isolation probe: PASS` and `audit: PASS`, and clippy with `-D warnings` passes.
  - Every `test result:` line reads `ok`, with `0 failed` and `0 ignored`.
  - `grep -rn '#\[ignore' core/` prints nothing.
- [ ] AC2 — **Dependencies are minimal and pinned.**
  - `[dependencies]` in `core/Cargo.toml` holds exactly `serde`, `serde_json`, `rquickjs` and `yaml-rust2` (ADR 0031).
  - `rquickjs` is declared with `default-features = false`. Any feature it enables is named, with its reason, in the dependency table (AC25).
  - No `[build-dependencies]` is added.
  - Every `[[package]]` that `Cargo.lock` gains relative to `<base>` is one of these:
    - one of the 10 packages named in decision 2;
    - a package that `yaml-rust2` resolves to, listed by name in the dependency table of `docs/supply-chain.md`. ADR 0031 records the measurement: about 12 packages beyond `serde`. If the resolved list is longer than 15 packages, the Builder stops and reports instead of committing the lockfile.
  - Each added package has `source = "registry+https://github.com/rust-lang/crates.io-index"` and a `checksum` line.
  - `git diff <base> -- deny.toml` is empty.
  - On a fresh clone of the branch, `bash tools/supply-chain/fetch.sh` exits 0 and prints `yanked check: PASS`.
- [ ] AC3 — **Supply-chain checks still pass.**
  - `bash tools/supply-chain/check-all.sh` exits 0, and every `AC<n>` and `PY-AC<n>` line reads PASS.
  - In `check-all.sh`, `git diff <base>` changes only the dependency set asserted by `ac1` (adding `rquickjs` and `yaml-rust2`) and that check's label.
- [ ] AC4 — **QuickJS is compiled offline in the container.**
  - `<build-log>` contains a `Compiling rquickjs-sys` line after the `isolation probe: PASS` line.
  - `<build-log>` contains no `Downloading` or `Updating` line.
  - If the C build fails in the container for any reason, the Builder stops and reports, and does not edit the Dockerfile (Q17).
- [ ] AC5 — **No unsafe, no lint bypass.**
  - `grep -rn 'unsafe' core/src` prints nothing.
  - `grep -rn '#!\[allow' core/` prints nothing.
  - `[workspace.lints]` in `Cargo.toml` is unchanged from `<base>`.
  - If rquickjs's bounds cannot be set without `unsafe`, the Builder stops and reports (ADR 0016: case by case, decided by the maintainer).
- [ ] AC6 — **YAML and JSON give the same manifest.** Test `yaml_and_json_manifests_are_equivalent` passes.
  - The example module's `manifest.yaml` and a committed JSON translation of it (under `core/tests/modules/`) load into equal in-memory manifests.
  - In YAML, the scalar `no` given as a `description` loads as the string `"no"`.
- [ ] AC7 — **The manifest is read strictly.** Test `manifest_read_strictly` passes. Each of these is refused with `manifest_invalid`:
  - an unknown key, at the top level and inside a collection and a map;
  - a duplicate key, in JSON and in YAML;
  - a missing required key;
  - a value of the wrong type;
  - data after the JSON value;
  - YAML containing an anchor and alias, a tag (`!!str`), a merge key (`<<`), or two documents.

  A manifest that is not UTF-8 is refused with `manifest_unreadable`.
- [ ] AC8 — **Refusal codes form a closed list.**
  - Test `refusal_codes_are_the_closed_list` passes. It asserts that the set of codes equals exactly the Q2 list.
  - Test `each_refusal_code_is_produced` passes. It asserts that every code in that list is produced by at least one module, either committed under `core/tests/modules/refused/` or built by the test in a temporary directory, and that the listing entry for that module carries that code.
- [ ] AC9 — **A refused module does not stop the others.** Test `refused_module_does_not_stop_others` passes.
  - Load a third-party root holding the example module and every module under `core/tests/modules/refused/`.
  - The loader returns without panicking.
  - The example module is `loaded`.
  - Each refused module is `refused` with its expected code.
  - Two loads of the same roots return identical listings.
- [ ] AC10 — **The shipped module wins a collision.** Test `shipped_module_wins_name_collision` passes.
  - With a module of the same name in the shipped root and in the third-party root, the shipped one is `loaded` and the third-party one is `refused` with `name_collision`.
  - The same third-party module, alone, is `loaded`.
- [ ] AC11 — **Module files are plain.** Test `module_files_must_be_plain` passes.
  - A manifest that is a symbolic link gives `manifest_unreadable`.
  - A script that is a symbolic link gives `script_missing`.
  - A `script` value containing `/`, `\` or `..` gives `manifest_invalid`.
  - A manifest over the Q10 size cap gives `manifest_unreadable`, and a script over its cap gives `script_missing`.
  - No refusal detail contains a sentinel string written in the file a symbolic link points to.
- [ ] AC12 — **The mapping forms are a fixed set.** Test `mapping_forms_are_closed` passes.
  - At each level of `map`, the set of accepted keys equals the list in Q6.
  - Each of these gives `mapping_invalid`:
    - a map using `expr`, `sum`, `if`, `for_each`, `template` or `function`;
    - a JSON Pointer without a leading `/`;
    - a pointer containing `~2`;
    - a mapped measure or state that the collection's `returns` does not declare;
    - a mapped state whose raw value is not one of the words the manifest maps.
  - A `returns` unit outside the closed unit list of SPEC-core-model-and-collector-output gives `returns_invalid`. So does a value type outside that spec's Q25 list, and a name that does not follow its grammar.
- [ ] AC30 — **The loader knows no name.** Test `loader_holds_no_name_list` passes.
  - A module built by the test declares, in `returns`, a measure, a state with two words, a dataset with three fields, a link type and an identifier scheme whose names appear nowhere in `core/src/` (the test searches the source files for each of them).
  - The module is `loaded`, its collection runs on a recorded answer, and the outcome is `ok`.
  - The same module with one of those names removed from `returns` ends in `output_invalid`, and the detail names the undeclared name.
- [ ] AC13 — **What a mapping produces.** Test `mapping_produces_collector_output` passes. It runs the example module's declarative collection on its recorded answers and asserts the following:
  - the output passes the strict collector-output deserialiser;
  - every wrapped string is an envelope with `provenance` `{"module": "example_appliance", "collection": "<name>"}`;
  - `coverage` equals the manifest's declared degree;
  - a pointer that resolves to nothing gives the measure absent and `measures.<name>` listed in `not_provided`;
  - a pointer that resolves to a non-number for a measure gives outcome `input_invalid`.
- [ ] AC14 — **Script loading.** Test `script_loading_refusals` passes.
  - A syntax error gives `script_does_not_compile`.
  - A top-level `throw` gives `script_does_not_compile`.
  - A top-level `while(true){}` gives `script_does_not_compile` within the limit plus 1 s.
  - A script-served collection with no exported function of its name gives `script_missing_function`.
  - A script-served collection in a manifest with no `script` key gives `script_missing`.
  - A collection with both `map` and a script function, or with neither, gives `collection_invalid`.
- [ ] AC15 — **Bounds.** Test `script_bounds_hold` passes.
  - A call running `while(true){}` ends in `script_timeout` within the limit plus 1 s.
  - A call that grows an array without end ends in `script_memory_exceeded`.
  - Unbounded recursion ends in `script_failed`.
  - `/(a+)+$/.test("a".repeat(40)+"b")` ends in `script_timeout` within the limit plus 1 s.
  - After each of these, a valid call on the same module ends in `ok`.
- [ ] AC16 — **No state survives a call.** Test `script_state_does_not_persist` passes. A global that call 1 sets is `undefined` in call 2.
- [ ] AC17 — **Globals.** Test `script_globals_are_the_documented_list` passes.
  - `Object.getOwnPropertyNames(globalThis)` inside a script equals the list in the "Globals" section of `docs/modules.md`.
  - `typeof` each of `require`, `print`, `console`, `std`, `os`, `fetch`, `setTimeout`, `XMLHttpRequest` and `Math.random` is `"undefined"`.
  - A static `import` gives `script_does_not_compile`. A dynamic `import("x")` never loads anything, and the call ends in `script_failed`.
  - With `collected_at` = `2026-12-10T08:30:00Z`, `Date.now()` and `new Date().getTime()` return that instant in epoch milliseconds.
- [ ] AC18 — **Host API.** Test `host_api_is_the_closed_list` passes.
  - `Object.keys(host)` equals exactly the Q8 list.
  - `host` is frozen.
  - `host.untrusted("x")` returns `{"untrusted_text": "x", "provenance": {"module": <module>, "collection": <collection>}}`. The shape follows SPEC-core-model-and-collector-output.
- [ ] AC19 — **Script output validation.** Test `script_output_validated` passes. Each of these ends in `output_invalid`, and no partial output is returned:
  - a bare string where an envelope is expected;
  - an envelope whose provenance names another module or collection;
  - a measure not declared in `returns`, or with another unit;
  - a state, a word, a record's dataset or field, a link type or an identifier scheme not declared in `returns`;
  - an entity whose type has no declared coverage, or whose coverage differs from the declared one;
  - an extra key;
  - a value holding `undefined`, a function, `NaN`, `Infinity`, a BigInt or a cycle;
  - a returned Promise.

  A valid return ends in `ok`. Its document equals the expected JSON, with `module`, `collection` and `collected_at` set by the runtime.
- [ ] AC20 — **Invalid input never reaches the script.** Test `invalid_input_never_reaches_script` passes. For a collection with `decode: json`, input that is not JSON, or that has a duplicate key, ends in `input_invalid`. A sentinel global the script would set shows that the function was not called.
- [ ] AC21 — **The test subcommand passes on the example.** Test `module_test_subcommand_passes_example` passes.
  - It runs the built `portulan` binary as `portulan module test core/tests/modules/example_appliance` inside the build container, where `/src` is read-only and there is no network.
  - The binary exits 0.
  - It prints at least 4 `PASS ` lines, one per test, and the last line is `module test: PASS (<n> tests)`.
- [ ] AC22 — **The test subcommand reports failures.** Test `module_test_subcommand_reports_failures` passes. The subcommand exits non-zero in each of these cases:
  - a test module whose tests include a failing assertion, a throwing test and a looping test. Each gets a `FAIL ` line, and the looping one is reported as `script_timeout` within the per-test limit plus 1 s;
  - a refused module, for which it prints `REFUSED <code>`;
  - a module with no test, for which it prints `module test: FAIL (no tests)`.

  A test name containing ESC (U+001B) is printed with no C0 control character.
- [ ] AC23 — **Test API and fixtures.** Test `module_test_api_is_closed` passes.
  - Inside a test file, `Object.keys(t)` equals the Q13 list.
  - The globals are those of AC17 plus `test`.
  - `t.collect` with fixture name `../manifest.yaml`, `/etc/hostname`, `a/b` or a missing name fails that test with `fixture_name_invalid` or `fixture_missing`.
  - The module directory's listing and file digests are identical before and after a run.
- [ ] AC24 — **The test runner uses the production path.** Test `runner_uses_production_path` passes. For every collection of the example module and each of its `testdata/` files, the Rust function that production uses returns the same outcome and the same document as `t.collect`.
- [ ] AC25 — **No Rust in module directories.** Test `module_directories_hold_no_rust` passes.
  - It scans `modules/**` (when present) and `core/tests/modules/**` and finds no file matching Q16.
  - Run on a temporary directory holding `lib.rs`, the same scanning function reports that file.
- [ ] AC26 — **Example files are generic.** Test `module_examples_are_generic` passes. It applies to every file under `core/tests/modules/` the address and host-name rules of SPEC-core-model-and-collector-output AC19:
  - IPv4 addresses in RFC 5737 ranges;
  - IPv6 addresses in RFC 3849 ranges;
  - MAC addresses under `00:00:5e:00:53:`;
  - host names under `.example`, `.test` or `.invalid`.

  The example's manifest `description` states that the appliance is fictional.
- [ ] AC27 — **The example covers both paths.** The example module meets all of these:
  - its manifest is `manifest.yaml`;
  - it has exactly two collections, one served by `map` and one served by its script;
  - the script-served collection computes `memory.used` as total − available (ADR 0028). When either input is absent, `memory.used` is listed in `not_provided`;
  - `testdata/` holds at least 3 recorded answers;
  - `tests/` holds at least 4 tests, including one per `not_provided` case.
- [ ] AC28 — **Documentation.**
  - `docs/modules.md` exists, in English, with the sections `## Directory`, `## Manifest`, `## Collections`, `## Mapping forms`, `## Script`, `## Host API`, `## Globals`, `## Bounds`, `## Outcomes`, `## Refusals` and `## Testing a module`.
  - Test `docs_list_every_code` passes. It asserts that every refusal code, outcome and mapping-form key appears in `docs/modules.md`, and that no other code appears there.
  - `docs/supply-chain.md` has a row for `rquickjs` and a row for `yaml-rust2` in its dependency table, with version, licence and reason. It also states that rquickjs-sys compiles C in the build container, so the image must provide a C compiler.
  - `README.md` has one sentence saying that `core/` holds the module runtime.
- [ ] AC29 — **Decisions untouched.** `git diff <base> --stat` shows no change to any of these:
  - `CLAUDE.md` and `LICENSE`;
  - `docs/adr/**`, `docs/drafts/**`, `docs/open-questions.md` and `docs/glossary.md`;
  - `deny.toml`;
  - `tools/supply-chain/Dockerfile`;
  - `specs/SPEC-rust-supply-chain-*.md`.

## Out of scope

- How a module arrives (repository link, URL, archive), pinning by hash, signatures, automatic update, and showing `touches` to the user before activation (ADR 0004).
- Generating the target's policy from the manifest, delivering it, and converting YAML to JSON for targets (ADR 0017, ADR 0025).
- Running executors and scheduling collections. Storing outputs, availability states, the API catalogue and SSE.
- These manifest parts of ADR 0005: actions, roles, and how declared datasets are stored and queried. States, datasets and links are declared in `returns` and checked here.
- Widgets, front-end parts, locales and settings.
- Mappings over arrays (one entity per row), unit conversion inside mappings, and the decoding of `line` / `field` / `key_value` executor output (Q6).
- Running scripts in a separate process (Q11), hot reload, several scripts per module, and imports between scripts.
- Any real product module, any npm or front-end work, and changes to `deny.toml`, the Dockerfile, ADRs or `CLAUDE.md`.

## Risks

- **QuickJS is C and runs inside the core process, which holds the vault (ADR 0002).**
  - A memory-safety bug in QuickJS, reached by a hostile third-party script, could escape the JavaScript sandbox and read credentials.
  - The bounds of decision 3 confine scripts as written. They do not confine the engine's own bugs (Q11).
- **The interrupt handler may not cover every built-in.**
  - Whether long regular-expression backtracking, `Array.prototype.sort` or `JSON.parse` on large input poll the interrupt is UNVERIFIED for the bundled QuickJS.
  - AC15's regex case may fail. That would be a finding, not a reason to weaken the criterion.
- **Building rquickjs-sys in the offline container is UNVERIFIED on several points:**
  - whether the build script needs other host tools (for example `patch`);
  - whether bindings are pre-generated for `x86_64-unknown-linux-gnu` without the `bindgen` feature;
  - which QuickJS variant rquickjs bundles (QuickJS or quickjs-ng).
- **`unsafe` may be needed.** Whether rquickjs exposes the memory limit, the stack limit and the interrupt handler through safe functions is UNVERIFIED. If not, AC5 stops the work for a maintainer decision.
- **YAML is large and error-prone.** A YAML 1.1 reading turns `no`, `yes` and `on` into booleans, and anchors allow alias expansion bombs. Whether `yaml-rust2`'s event interface reports anchors, tags, merge keys, duplicate keys and document boundaries precisely enough for AC6 and AC7 is UNVERIFIED. If it does not, the Builder stops and reports.
- **The shipped-module collision rule sits uneasily with ADR 0004's "no privilege".** See Q4.
- **This spec fixes the manifest format, which ADR 0022 leaves to "the contract".** The key set in Q2 to Q8 is a proposal. Strict unknown-key refusal makes every later change a breaking one, and `manifest_version` mitigates that only in part.
- **`ac15` of `check-all.sh` fails on any `fixture` string in the root build log.**
  - This spec avoids the word in its test names and paths, as SPEC-core-model-and-collector-output does.
- **Timing-based criteria (AC15, AC22) can be flaky in a loaded container.** The 1 s margin may need widening. That is the maintainer's call, not the Builder's.
- **Untrusted text in diagnostics.** Refusal details and test names come from third-party files. Only AC11 and AC22 bound them. Size caps on details are not specified.
- **Denial of service.** Many modules, each with a 32 MiB heap and a 2 s limit, can still load the core. There is no global budget.

## Open questions

- Q1 — *(Answered by ADR 0031: the core reads YAML with `yaml-rust2`.)*
- Q2 — **Manifest file name, key set and refusal codes.** ADR 0022 leaves the format to the contract.

  Default:
  - **File.** `manifest.yaml` or `manifest.json` (both present gives `manifest_ambiguous`). Size cap 256 KiB.
  - **Top-level keys:**
    - `manifest_version` (integer, `1`);
    - `name`;
    - `version` (string, reported and never interpreted);
    - `description`;
    - `script` (optional, a plain file name ending in `.js`);
    - `coverage` (a map from entity type to coverage degree, using SPEC-core-model-and-collector-output's wire values);
    - `touches` (`files_read`, `commands_run`, `http_get`, `credentials`);
    - `collections`.
  - **Refusal codes:**
    - `manifest_missing`, `manifest_ambiguous`, `manifest_unreadable`, `manifest_invalid`;
    - `unsupported_manifest_version`;
    - `name_invalid`, `name_mismatch`, `name_collision`;
    - `coverage_invalid`, `collection_invalid`, `touches_incomplete`, `returns_invalid`, `mapping_invalid`;
    - `script_missing`, `script_does_not_compile`, `script_missing_function`.

  All in snake_case, following the core-model spec's casing.
- Q3 — **Module name and discovery.** Default:
  - The name matches `[a-z][a-z0-9_]{0,47}`, has no double underscore, and equals the directory name.
  - The loader takes a shipped root and a third-party root. Each immediate subdirectory is one module. Entries whose name starts with `.` and plain files are skipped.
  - A manifest or script that is a symbolic link is refused (AC11).
  - The listing is sorted by origin (shipped first), then by name.
- Q4 — **Collision rule.** The need says "shipped module wins". ADR 0004 says "Shipped modules get no privilege that third-party modules lack". Options:
  - (a) the shipped module wins, and the third-party module is refused with `name_collision`;
  - (b) both are refused;
  - (c) neither is refused, and identity becomes the digest (draft C3.2), which belongs to the installation spec.

  Default: (a), as the need states. It is recorded here so that the maintainer can confirm it is not a privilege in ADR 0004's sense.
- Q5 — **Collection description.** Default: each collection has these keys:
  - `name`, in the module-name grammar;
  - `capability`: `base` or `http` (ADR 0025);
  - `request`: exactly one of `read_file` (absolute path), `run` (argv array) or `http_get` (path starting with `/`);
  - `extract`: one of `whole`, `line`, `field`, `key_value` (ADR 0025), with arguments checked for type only;
  - `decode`: `json` or `text`;
  - `parameters`: a list of `{name, type}`, with `type` one of `integer` and `string` with a pattern (the two types SPEC-shell-executor and SPEC-http-executor validate). ADR 0017 makes typed parameters part of every collection request;
  - `returns`: `measures` (name and unit), `states` (name, type, and the words of a `word`), `datasets` (name and fields, each with a type and, for a `quantity`, a unit), `links` (types), `identifier_schemes` (those beyond ADR 0006's five) and `software` (levels);
  - either `map`, or service by the script function of the same name.

  Further rules:
  - Each request must appear in `touches`, or the module is refused with `touches_incomplete`.
  - Where the value of a parameter comes from when a collection runs (the enrolment of the target, or an earlier answer) depends on Q20.
- Q6 — **Mapping forms.** Default: `map` accepts exactly these keys:
  - `entity_type`;
  - `name`: `{from}`;
  - `identifiers`: a list of `{scheme, from}`;
  - `measures`: a list of `{name, from, unit}`;
  - `states`: a list of `{name, type, from}`, plus `words` (a map from raw value to declared word) when the type is `word`;
  - `software`: a list of `{level, name: {from} | {value}, installed_version: {from}, latest_version: {from}}`.

  Rules:
  - `from` is an RFC 6901 JSON Pointer (IETF vocabulary) into the decoded answer. `value` is a constant string.
  - A mapping produces exactly one entity.
  - Absent values are listed in `not_provided`. A wrong JSON type gives `input_invalid`.
  - Mapping requires `decode: json`. Arrays (and therefore records and links), arithmetic and text decoding go to the script.
  - Adding a form takes a spec change. This is how the set stays fixed and never becomes a query language (ADR 0027).
- Q7 — **Script contract.** Default:
  - The script assigns `exports.<collection name> = function (host, input)`.
  - `input` is `{text}` for `decode: text`, or `{text, json}` for `decode: json`.
  - The function returns `{entities: [...]}`, synchronously. A Promise gives `output_invalid`.
  - Envelopes come from `host.untrusted`. Provenance that does not match is `output_invalid`.
- Q8 — **Host API.** Default: exactly `untrusted(text)`, `collected_at` (an RFC 3339 UTC string), `module` and `collection` (plain names), with `host` frozen. No logging function. A log channel can be added later by decision.
- Q9 — **Globals.** Default:
  - The ECMAScript built-ins that QuickJS defines, minus `Math.random`.
  - `Date.now()` and an argument-less `new Date()` return `collected_at`.
  - `eval` and `Function` are kept, since they do no I/O.
  - No `std` or `os` module, no `print`, no `console`, no module loader.
  - The exact list is written in `docs/modules.md`.
- Q10 — **Bound values.** Default:
  - 32 MiB heap per call;
  - 512 KiB stack;
  - 2 s per call and at load;
  - 10 s per test in the runner;
  - size caps: manifest 256 KiB, script 1 MiB, each `testdata/` file 8 MiB.
- Q11 — **Isolation of the engine.** Options:
  - (a) in-process, as decision 1 says "embedded in the core";
  - (b) a child process of the same binary per call, with OS limits.

  Default: (a) for this spec. The vault-exposure risk is recorded, and (b) is left for the maintainer.
- Q12 — **Binary and subcommand.** Default:
  - A `[[bin]]` target `portulan` in `core/`, with argument parsing in the standard library (no new crate).
  - `portulan module test <dir>` prints one line per test, then a summary, and exits 0 only if at least one test ran and all passed.
- Q13 — **Test API.** Default: the global `test(name, fn)`, and `t` with exactly these members:
  - `collect(collection, input)`, where `input` is `{fixture}`, `{text}` or `{json}` plus an optional `collected_at`;
  - `equal(got, want, message)`, with deep JSON equality;
  - `assert(condition, message)`;
  - `fail(message)`.

  `collect` returns `{outcome, output, error}`.
- Q14 — **Recorded answer format in `testdata/`.** Default: JSON `{"about": {"synthesised": <bool>, "source": "<text>"}, "text": "<raw>"}` or `{"about": …, "json": <value>}`. The runner gives `json` to the collection as its serialised text.
- Q15 — **Locations.** Default:
  - the example module and the refusal modules live under `core/tests/modules/`. That avoids the string "fixture" (`ac15`) and keeps them out of any shipped root;
  - no `modules/` directory is created by this spec;
  - the author's guide is `docs/modules.md`.
- Q16 — **What "Rust code" means.** Default: any file whose name ends in `.rs` (any letter case), or is named `Cargo.toml` or `Cargo.lock`.
- Q17 — **The C build fails in the image.** The pinned image has `cc`, `gcc` and `ar` (ADR 0030), so this is not expected. Default if it happens anyway: the Builder stops and reports. Changing the build image is a supply-chain decision for the maintainer (ADR 0016).
- Q18 — **Lockfile update.** Default: the documented command of SPEC-core-model-and-collector-output Q3 (cargo resolution in the supply-chain image, with network and no secrets), then `fetch.sh`, so that the yanked check covers the new packages.
- Q19 — **Vocabulary.** Default: no change to `docs/glossary.md`. "Manifest", "collection", "coverage degree" and "provenance" come from the ADRs. "Host", "fixture" and "JSON Pointer" are the common open-source or IETF terms. A Builder who needs a new Portulan term stops and reports.
- Q20 — **BLOCKING. Does a script only transform, or may it also ask?** (`docs/open-questions.md`, O21.) ADR 0030 says the script is "bounded" with "no access to the system". It does not say whether the script may ask the core to run further collections. The question decides the manifest and the host API, and the two collector specifications cannot be built before it is answered: several of their readings need a value that only an earlier answer gives (the nodes of a cluster, then the status of each node; the datastores, then the groups of each).
  - (a) **Transform only.** A script receives the result of one collection and returns data. Then something else must run "for each value of that answer, run this other collection": either the manifest describes that iteration and the core performs it, or a specification of the core's scheduler does. The manifest stops being "no expressions, no iteration" (scope 4).
  - (b) **The script may ask.** The host API gains one function, for example `host.collect(name, parameters)`, which runs a collection that the same manifest declares, with typed parameters, through the executor and its local policy (ADR 0017, ADR 0023), and returns the result or the refusal. A script still has no other access: it can name only what its manifest declares, the target's policy still decides, and every request is visible in `touches`. The time limit must then count only the script's own time, and the test API gains a way to arrange the answer of each collection.

  Recommendation: (b). It keeps the manifest free of iteration, and it is the smaller mechanism. No default is applied: this spec is written for (a) with one request per collection, which is enough for the example module but not for the first real modules. The sections that change under (b) are scope 6 and 7, AC18, AC19, AC23, Q7, Q8 and Q13.
- Q21 — **Shared names** (ADR 0005 "common types"). Default: this spec fixes none, as SPEC-core-model-and-collector-output Q26 says. The loader treats a common name and a module's own name alike.
