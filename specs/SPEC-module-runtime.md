# SPEC — Module runtime: manifest loader, declarative mappings, bounded JavaScript engine, module test runner

Status: DELIVERED
Blocking questions: none
Files scope: core/**, Cargo.toml, Cargo.lock, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, docs/modules.md, docs/supply-chain.md, README.md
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
- **ADR 0032 (Accepted, 10 December 2026).** Three decisions of the maintainer, not proposals of this spec:
  1. **A script may request collections, through the host.** "A host function lets the script request the collections that its own manifest declares. Each request still goes through the executor and its local policy (ADR 0017, ADR 0023)." Scope 6, Q7, Q8 and Q20 apply it.
  2. **"No language is imposed" (ADR 0011) holds for executors and for the part of a module that runs on a target.** On the core side, a module is a manifest plus JavaScript (ADR 0030).
  3. **On a name collision, the shipped module wins.** The third-party module is refused because the name is already taken. "This reserves a name; it is not an access privilege in the sense of ADR 0004" (Q4).
- **ADR 0034 and ADR 0037 (Accepted, 10 December 2026).** "Accepted request methods are a setting of each module", with no product-specific exception (ADR 0034). "The module's manifest declares the request methods it uses." "Anything beyond GET is an explicit opt-in by the user, in the front end. Without that opt-in, only GET is accepted." (ADR 0037). This spec does the manifest side: the manifest states the method of each `http` request, `touches` shows it, and the listing gives the methods that need the opt-in (Q5, Q22). Asking for the opt-in, storing it and generating the policy are out of scope.
- **ADR 0036 (Accepted, 10 December 2026).** An executor's `collected` result holds the extracted items, `exit_code`, `truncated` and `timed_out`. "A cut or timed-out result is always marked; it is never presented as complete." Q24 says what of this reaches a script.
- **ADR 0038 (Accepted, 10 December 2026).** A declared field absent from a record row means not provided.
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
   - It covers module identity, coverage degrees, `touches`, collections (capability, request, typed parameters, extractor, decoding, `returns`) and, for each collection, exactly one of a declarative `map`, a script function, or `request_only` (Q5).
   - `returns` is the collection's declaration in the sense of SPEC-core-model-and-collector-output scope 3d: measure names with units, state names with their type and words, datasets with their fields, link types, identifier schemes beyond the five of ADR 0006, and software levels. The loader checks these names for form only. It holds no list of known names.
   - A module that fails is refused with one code from a closed list. The other modules still load.
3. **Discovery and collisions.**
   - The loader takes two roots, shipped and third-party.
   - Each subdirectory gives one listing entry, loaded or refused, with its origin.
   - On a name collision, the shipped module wins and the third-party module is refused (ADR 0032, Q4).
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
6. **Host API given to scripts.** A closed list (Q8). Exactly one of its functions reaches outside the engine: `host.collect(name, parameters)` (ADR 0032).
   - It requests a collection that the same manifest declares. Any other name ends the call with `request_undeclared`.
   - The parameters are checked against that collection's typed declaration before anything is sent. A mismatch ends the call with `request_parameters_invalid`.
   - The runtime hands the request to a Rust interface, `CollectionRunner`, which the caller supplies (Q20). This spec runs no executor: production wires the interface to the executors and their policies (out of scope), and every test here uses an arranged implementation.
   - The answer, the executor's refusal or its error comes back to the script as data. The script decides what to do with it.
   - A call makes at most a fixed number of requests (Q10). The time spent waiting for an answer is not counted in the script's time limit.
   - The script of the requested collection, if it has one, does not run: `host.collect` returns the answer of the request, not a collector output.
7. **Output validation.**
   - The runtime adds `module`, `collection` and `collected_at` to what the script or mapping returns.
   - The document then goes through the strict collector-output deserialiser of SPEC-core-model-and-collector-output.
   - The runtime also checks it against the manifest, with the declaration check of SPEC-core-model-and-collector-output (scope 3d): whatever the script requested, every measure, state, word, dataset, field, link type and identifier scheme in the output is declared in the `returns` of the collection the function serves, units and types match, and coverage equals the declared degree. Provenance must equal the runtime's own module and collection.
   - Each call ends in one outcome from a closed list (Q7).
8. **Module test runner.**
   - A binary target `portulan` with the subcommand `portulan module test <module dir>`.
   - It runs `tests/*.test.js` offline, in the same engine with the same bounds, through the same loader and collection path as production.
   - The tests use a closed test API over `testdata/`. It arranges the answer of each requested collection, by name and parameters, and lists what the script requested (Q13).
   - No test reaches an executor or the network: a request with no arranged answer fails the test.
9. **Two repository tests, written once for every module.**
   - One fails if any module directory holds Rust code.
   - One runs the static checks that apply to every module (Q25) over every module directory of the repository: each immediate subdirectory of `modules/` when that directory exists, and the example module. A module added later is checked with no change to the test. The checks: the manifest loads; every declared collection has a recorded answer; every recorded answer states its origin and is generic; every string parameter pattern is anchored and refuses path traversal; the declared request methods are listed, and those beyond GET are marked as needing the opt-in.
   - What is specific to one module stays in that module's own JavaScript tests. For that, the test API gives read-only access to the loaded manifest (`t.manifest()`, Q13).
10. **Example module.** A tiny, generic one (`example_appliance`, a fictional appliance):
    - three collections: one declarative, one script-served, and one `request_only` that the script requests;
    - recorded answers and JavaScript tests;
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
  - `bash tools/supply-chain/fetch.sh` exits 0 and prints `yanked check: PASS` (`check-all.sh` repeats the fetch on a fresh clone in its own AC5).
- [ ] AC3 — **Supply-chain checks still pass.**
  - `bash tools/supply-chain/check-all.sh` exits 0, and its last line is `check-all: PASS`.
  - In `check-all.sh`, `git diff <base>` changes only the dependency set asserted by `ac1` (adding `rquickjs` and `yaml-rust2`) and that check's label.
- [ ] AC4 — **QuickJS is compiled offline in the container.**
  - `.cache/logs/build-root.log`, which `check-all.sh` writes after it has emptied the target volume, contains a `Compiling rquickjs-sys` line after the `isolation probe: PASS` line. (`<build-log>` of a second build shows no such line, because the target volume is kept between builds.)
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
    - a `words` entry whose target is not one of the words the state declares.
  - At run time, a raw value that has no entry in `words` is not a load refusal: the collection ends in the outcome `input_invalid`.
  - A `returns` unit outside the closed unit list of SPEC-core-model-and-collector-output gives `returns_invalid`. So does a value type outside that spec's Q25 list, and a name that does not follow its grammar.
- [ ] AC30 — **The loader knows no name.** Test `loader_holds_no_name_list` passes.
  - A module built by the test declares, in `returns`, a measure, a state with two words, a dataset with three fields, a link type and an identifier scheme whose names appear nowhere in `core/src/` (the test searches the source files for each of them).
  - The module is `loaded`, its collection runs on a recorded answer, and the outcome is `ok`.
  - The same module with one of those names removed from `returns` ends in `output_invalid`, and the detail names the undeclared name.
- [ ] AC32 — **Request methods are declared, not judged (ADR 0034).** Test `http_request_method_is_declared` passes.
  - An `http` request is `{method, path}`. A request with no `method` gives `manifest_invalid`.
  - An `http` request whose `{method, path}` pair is absent from `touches.http` gives `touches_incomplete`. The same path listed there with another method also gives `touches_incomplete`.
  - The listing entry of a loaded module gives, for each collection, its request kind and, for `http`, its method.
  - The loader holds no list of accepted methods: a module built by the test with a method word that appears nowhere in `core/src/` is `loaded`. Loading sends nothing. Whether a declared method is accepted is not the loader's matter (ADR 0034).
  - **Opt-in list (ADR 0037).** The listing entry of a loaded module has `opt_in_methods`: the distinct methods of `touches.http` other than `GET`, sorted. It is empty for a module whose requests are all `GET`, `read_file` or `run`. A module built by the test with `GET` and `POST` requests gives exactly `["POST"]`. In the runtime's own source files (not the HTTP server that SPEC-login-and-local-accounts later adds under `core/src/http/`), `grep -En '\b(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS)\b'` finds only `GET`, and only where this list is computed.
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
  - Each of these gives `collection_invalid`:
    - a collection with `map` whose name the script also exports;
    - a collection with `request_only: true` that also has `map` or `returns`, or whose name the script exports;
    - a collection whose `http` request has a `method` that does not match `[A-Z]{1,16}`.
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
  - `host.collect` is the only member that calls the `CollectionRunner`. A script that never calls it ends with zero requests recorded by the arranged runner.
- [ ] AC31 — **Requests through the host (ADR 0032).** Test `host_collect_requests_declared_collections` passes. It uses a module built by the test and an arranged `CollectionRunner` that records every request it receives.
  - **Declared only.** `host.collect("<name the manifest does not declare>", {})` ends the call in `request_undeclared`. The runner recorded no request. The outcome is the same when the script wraps the call in `try`/`catch` and returns a valid document.
  - **Parameters checked first.** Each of these ends the call in `request_parameters_invalid`, with no request recorded: a parameter the collection does not declare, a declared parameter that is missing, a string where an integer is declared, a number that is not a safe integer, a string that does not match the declared pattern, and a `parameters` argument that is not a plain object.
  - **What reaches the runner.** For a valid call, the runner receives exactly the collection name and the parameters, with their declared types. It receives nothing else from the script.
  - **Answers are data.** For an arranged answer, refusal and error, `host.collect` returns respectively `{outcome: "collected", text}` (plus `json` when the requested collection has `decode: json`), `{outcome: "refused", code}` and `{outcome: "failed", code}`. No exception is thrown, and the call can still end in `ok`.
  - **Answers are checked.** An arranged answer that is not strict JSON, for a collection with `decode: json`, comes back as `{outcome: "failed", code: "input_invalid"}`. An answer over the Q10 size cap comes back as `{outcome: "failed", code: "answer_too_large"}`. A refusal or error code that does not match `[a-z][a-z0-9_.]{0,63}` comes back as `{outcome: "failed", code: "answer_invalid"}`.
  - **No script of the requested collection runs.** Requesting a script-served collection returns its request's answer. A sentinel global that its function would set stays unset.
  - **Bounded count.** A script that calls `host.collect` in a loop ends in `request_limit_exceeded`. The runner recorded exactly the Q10 number of requests.
  - **Time.** With a runner that waits longer than the limit before answering, a script that then returns at once ends in `ok`. With the same runner, a script that then runs `while(true){}` ends in `script_timeout` within the waiting time plus the limit plus 1 s.
  - **A mapping never requests.** Running a collection served by `map` records no request.
  - **Outcomes.** Test `outcomes_are_the_closed_list` passes: the set of outcomes equals exactly the Q7 list.
- [ ] AC19 — **Script output validation.** Test `script_output_validated` passes. Each of these ends in `output_invalid`, and no partial output is returned:
  - a bare string where an envelope is expected;
  - an envelope whose provenance names another module or collection;
  - a measure not declared in `returns`, or with another unit;
  - a state, a word, a record's dataset or field, a link type or an identifier scheme not declared in `returns`;
  - a measure that only the `returns` of a collection the script requested declares;
  - an entity whose type has no declared coverage, or whose coverage differs from the declared one;
  - an extra key;
  - a value holding `undefined`, a function, `NaN`, `Infinity`, a BigInt or a cycle;
  - a returned Promise.

  A valid return ends in `ok`. Its document equals the expected JSON, with `module`, `collection` and `collected_at` set by the runtime.
- [ ] AC20 — **Invalid input never reaches the script.** Test `invalid_input_never_reaches_script` passes. For a collection with `decode: json`, input that is not JSON, or that has a duplicate key, ends in `input_invalid`. A sentinel global the script would set shows that the function was not called.
- [ ] AC21 — **The test subcommand passes on the example.** Test `module_test_subcommand_passes_example` passes.
  - It runs the built `portulan` binary as `portulan module test core/tests/modules/example_appliance` inside the build container, where `/src` is read-only and there is no network.
  - The binary exits 0.
  - It prints at least 5 `PASS ` lines, one per test, and the last line is `module test: PASS (<n> tests)`.
- [ ] AC22 — **The test subcommand reports failures.** Test `module_test_subcommand_reports_failures` passes. The subcommand exits non-zero in each of these cases:
  - a test module whose tests include a failing assertion, a throwing test and a looping test. Each gets a `FAIL ` line, and the looping one is reported as `script_timeout` within the per-test limit plus 1 s;
  - a refused module, for which it prints `REFUSED <code>`;
  - a module with no test, for which it prints `module test: FAIL (no tests)`.

  A test name containing ESC (U+001B) is printed with no C0 control character.
- [ ] AC23 — **Test API and recorded answers.** Test `module_test_api_is_closed` passes.
  - Inside a test file, `Object.keys(t)` equals the Q13 list.
  - The globals are those of AC17 plus `test`.
  - `t.collect` or `t.answer` with the recorded-answer name `../manifest.yaml`, `/etc/hostname`, `a/b` or a missing name fails that test with `testdata_name_invalid` or `testdata_missing`.
  - `t.answer` arranges the answer of a requested collection for given parameters: a recorded answer, a text, a JSON value, a refusal or an error. A script that requests that collection with those parameters receives it, as in AC31.
  - `t.answer` naming a collection the manifest does not declare, or parameters that do not match its declaration, fails that test with `answer_arrangement_invalid`.
  - A request for which the test arranged no answer fails that test with `answer_not_arranged`. The test runner holds no other `CollectionRunner`: the binary contains no path from `module test` to an executor (the test asserts that the subcommand succeeds with no network and no policy file).
  - `t.requests()` returns the requests made since the test began, in order, each as `{collection, parameters}`.
  - Arranged answers do not survive a test: the same request in the next test of the file fails with `answer_not_arranged`.
  - The module directory's listing and file digests are identical before and after a run.
- [ ] AC24 — **The test runner uses the production path.** Test `runner_uses_production_path` passes. For every collection of the example module that is not `request_only`, and each of its `testdata/` files, the Rust function that production uses returns the same outcome and the same document as `t.collect`. The Rust side is given a `CollectionRunner` arranged with the same answers as the test's `t.answer` calls, and records the same requests as `t.requests()`.
- [ ] AC25 — **No Rust in module directories.** Test `module_directories_hold_no_rust` passes.
  - It scans `modules/**` (when present) and `core/tests/modules/**` and finds no file matching Q16.
  - Run on a temporary directory holding `lib.rs`, the same scanning function reports that file.
- [ ] AC26 — **Example files are generic.** Test `module_examples_are_generic` passes. It applies to every file under `core/tests/modules/` the address and host-name rules of SPEC-core-model-and-collector-output AC19:
  - IPv4 addresses in RFC 5737 ranges;
  - IPv6 addresses in RFC 3849 ranges;
  - MAC addresses under `00:00:5e:00:53:`;
  - host names under `.example`, `.test` or `.invalid`, or the names `example.com`, `example.net` and `example.org` and names under them (RFC 2606, as SPEC-core-model-and-collector-output AC19 allows).

  The example's manifest `description` states that the appliance is fictional.
- [ ] AC33 — **Static checks, once for every module (Q25).** Test `every_module_passes_static_checks` passes. It calls the Rust function `static_check(<module dir>)` on every immediate subdirectory of `modules/` (when that directory exists) and on the example module, and each call returns no finding. The test names no module: `grep -n "example_appliance" core/tests/every_module_passes_static_checks.rs` finds only the one path of the example module. It prints, per module, one line `<module>: methods <sorted list>; opt-in <sorted list>`.
- [ ] AC39 — **The tests of every module run in the offline build.** Test `every_module_passes_its_tests` passes. It runs the built binary's `module test` on each immediate subdirectory of `modules/` (when that directory exists) and on the example module, with the child's output written to the test's own standard error, so that it reaches `<build-log>` even when the test passes. `<build-log>` then holds one line `PASS <module> <test name>` per JavaScript test and one line `module test: PASS <module> (<n> tests)` per module. The test names no module. The collector specifications rely on this: they add directories under `modules/` and nothing else. The line of AC33 is printed the same way.
- [ ] AC40 — **What a script receives (Q28).** Test `script_input_carries_parameters_and_items` passes, on a module built by the test with an arranged `CollectionRunner`.
  - `input.parameters` holds the checked parameter values of the collection the function serves, and `{}` when it declares none. `t.collect(collection, {…, parameters})` sets them in a test; values that do not match the declaration fail the test with `request_parameters_invalid`.
  - `input.items` and the `items` of a `host.collect` result are the executor's items, each `{value}` plus `path` when the executor gives one, in the executor's order. `input.text` is the `value` of the single item when there is exactly one, and absent otherwise; `json` likewise.
  - A recorded answer may hold `items` in place of `text` or `json`. An answer with zero items reaches the script as `items: []`; it is not a failure.
  - Every `value` and `path` is wrapped as untrusted text, like `text` (ADR 0028).
- [ ] AC34 — **Each static check is shown to fail.** Test `static_check_findings` passes. For each code below, a module built by the test in a temporary directory gives exactly that finding, and the example module with nothing changed gives none:
  - `module_not_loaded`: the manifest does not load (the finding carries the loader's refusal code);
  - `collection_without_recorded_answer`: a declared collection that no recorded answer names in `about.collection`;
  - `recorded_answer_unknown_collection`: a recorded answer whose `about.collection` is not a declared collection;
  - `recorded_answer_without_origin`: a recorded answer with no `about.source`, an empty one, or no boolean `about.synthesised`;
  - `recorded_answer_not_generic`: a file under `testdata/` that breaks a rule of AC26 (one case per rule);
  - `parameter_pattern_not_anchored`: a string parameter whose pattern does not start with `^` and end with `$`;
  - `parameter_pattern_allows_traversal`: a string parameter whose pattern matches any of `..`, `../x`, `a/../b`, `/etc/passwd`, the empty string, or a string holding LF, CR or NUL.
- [ ] AC35 — **The manifest is readable from a module's tests.** Test `test_api_gives_the_manifest` passes. `t.manifest()` returns the loaded manifest as plain JSON data, equal to what the loader holds for that module. Changing the returned object changes nothing for a later `t.collect`. It gives no access to any file and to no other module.
- [ ] AC36 — **Result flags (ADR 0036, Q24).** Test `result_flags_reach_the_script_as_decided` passes, with an arranged `CollectionRunner`:
  - `Answer::Collected` with `truncated: true` reaches the script as `{outcome: "failed", code: "answer_truncated"}`; with `timed_out: true`, as `{outcome: "failed", code: "answer_timed_out"}`. In neither case does the script receive `text`.
  - When the collection's own request is truncated or timed out, the script function is not called and the outcome is `answer_truncated` or `answer_timed_out`.
  - `exit_code` reaches the script as an integer, in `input.exit_code` and in the object `host.collect` returns, when the runner gives one; the key is absent otherwise. A non-zero exit code alone is not a failure.
- [ ] AC37 — **A credential that is not read-only is declared and shown (ADR 0038, Q26).** Test `credential_read_only_marker` passes. Each entry of `touches.credentials` has a `kind` (a string) and an optional boolean `read_only`, `true` when absent. A value that is not a boolean gives `manifest_invalid`. The listing entry of a loaded module gives, for each credential, its `kind` and its `read_only` value; a module built by the test with `read_only: false` is `loaded` and listed with `read_only: false`.
- [ ] AC38 — **Keys that later specifications read (Q27).** Test `manifest_keys_for_later_specs` passes, on modules built by the test.
  - **Credential header.** An entry of `touches.credentials` may carry `header`: `{name, prefix, form}`, with `prefix` optional. `form` other than `value` or `basic`, a `name` that is not an RFC 9110 field name, or an unknown key gives `manifest_invalid`. The listing gives the header of each credential.
  - **Internet destinations.** `touches.internet` is a list of `{name, base_url}`. A `base_url` that does not start with `https://`, a `name` outside the module-name grammar, or two entries with one name give `manifest_invalid`.
  - **Destination of a request.** An `http` request may carry `destination`. A value that names no entry of `touches.internet` gives `touches_incomplete`. The entry of `touches.http` for that request carries the same `destination`; without it the module is refused with `touches_incomplete`.
  - **Interval and staleness.** `60s`, `15min`, `6h` and `1d` load as `interval` and as `stale_after`. `0s`, `5s` (under the floor), `8d` (over the ceiling), `1.5h`, `60`, `60 s`, `1w` and `-1h` give `manifest_invalid`. `interval` on a `request_only` collection gives `collection_invalid`. The listing gives both values for each collection that declares them.
  - **Stream read.** An `http` request may carry `stream: {events, within_seconds, discard}`. All three are required integers: `events` from 1 to 64, `within_seconds` from 1 to 30, `discard` from 0 to 8. Anything else, an unknown member, `stream` on a `read_file` or `run` request, or `stream` with `decode: json` or an extractor other than `whole`, gives `collection_invalid`. The entry of `touches.http` for that request carries the same `stream`, or the module is refused with `touches_incomplete`. The listing shows it. A recorded answer or an arranged answer with `sample` reaches the script with `sample` and its items, and is not turned into `answer_truncated`.
  - **No effect here.** The loader sends nothing and schedules nothing: with an arranged `CollectionRunner` that records every request, loading these modules records none.
- [ ] AC27 — **The example covers both paths.** The example module meets all of these:
  - its manifest is `manifest.yaml`;
  - it has exactly three collections: one served by `map`, one served by its script, and one `request_only`;
  - the script-served collection requests the `request_only` one through `host.collect`, with one typed parameter taken from its own input;
  - the script-served collection computes `memory.used` as total − available (ADR 0028). When either input is absent, `memory.used` is listed in `not_provided`;
  - `testdata/` holds at least 3 recorded answers;
  - `tests/` holds at least 5 tests, including one per `not_provided` case and one where the requested collection is refused.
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
- Running executors and scheduling collections. Wiring `CollectionRunner` to the executors and their policies. Where the parameter values of a scheduled collection come from. Storing outputs, availability states, the API catalogue and SSE.
- Asking the user for the opt-in beyond GET, storing his answer, and writing the accepted methods into an executor's policy (ADR 0037). This spec only gives the data: the declared methods and `opt_in_methods`.
- Generating the enrolment command from `touches.installs` (Q23).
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
- **A script now causes requests (ADR 0032).**
  - A hostile third-party script can request any collection its manifest declares, up to the Q10 number per call. It cannot name anything else, and the target's policy still decides (ADR 0017). The user sees the declared requests in `touches` before activating (ADR 0004).
  - Parameter values may come from an earlier answer, which is untrusted text. They are checked against the declared type and pattern here, and again by the executor (ADR 0017). A loose pattern in a manifest weakens the first check only.
  - The script's own time is bounded. The total duration of a call is not: it also depends on the executors' timeouts, multiplied by the number of requests. No global budget is specified here.
- **`request_only` is a new manifest key proposed by this spec** (Q5). Without it, a collection that only feeds a script would need a function and a `returns` of its own.
- **This spec fixes the manifest format, which ADR 0022 leaves to "the contract".** The key set in Q2 to Q8 is a proposal. Strict unknown-key refusal makes every later change a breaking one, and `manifest_version` mitigates that only in part.
- **`ac15` of `check-all.sh` fails on any `fixture` string in the root build log.**
  - This spec avoids the word in its test names and paths, as SPEC-core-model-and-collector-output does.
- **Timing-based criteria (AC15, AC22) can be flaky in a loaded container.** The 1 s margin may need widening. That is the maintainer's call, not the Builder's.
- **Untrusted text in diagnostics.** Refusal details and test names come from third-party files. Only AC11 and AC22 bound them. Size caps on details are not specified.
- **Denial of service.** Many modules, each with a 32 MiB heap and a 2 s limit, can still load the core. There is no global budget.

## Open questions

- Q1 — *(Answered by ADR 0031: the core reads YAML with `yaml-rust2`.)*
  Answer: given by ADR 0031: the core reads YAML with `yaml-rust2`.
- Q2 — **Manifest file name, key set and refusal codes.** ADR 0022 leaves the format to the contract.

  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - **File.** `manifest.yaml` or `manifest.json` (both present gives `manifest_ambiguous`). Size cap 256 KiB.
  - **Top-level keys:**
    - `manifest_version` (integer, `1`);
    - `name`;
    - `version` (string, reported and never interpreted);
    - `description`;
    - `script` (optional, a plain file name ending in `.js`);
    - `coverage` (a map from entity type to coverage degree, using SPEC-core-model-and-collector-output's wire values);
    - `touches` (`files_read`, `commands_run`, `http`, `credentials`, `installs`, `internet`: see Q5, Q23 and Q27);
    - `collections`.
  - **Refusal codes:**
    - `manifest_missing`, `manifest_ambiguous`, `manifest_unreadable`, `manifest_invalid`;
    - `unsupported_manifest_version`;
    - `name_invalid`, `name_mismatch`, `name_collision`;
    - `coverage_invalid`, `collection_invalid`, `touches_incomplete`, `returns_invalid`, `mapping_invalid`;
    - `script_missing`, `script_does_not_compile`, `script_missing_function`.

  All in snake_case, following the core-model spec's casing.
- Q3 — **Module name and discovery.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - The name matches `[a-z][a-z0-9_]{0,47}`, has no double underscore, and equals the directory name.
  - The loader takes a shipped root and a third-party root. Each immediate subdirectory is one module. Entries whose name starts with `.` and plain files are skipped.
  - A manifest or script that is a symbolic link is refused (AC11).
  - The listing is sorted by origin (shipped first), then by name.
- Q4 — *(Answered by ADR 0032: the shipped module wins, and the third-party module is refused with `name_collision` because the name is already taken. This reserves a name; it is not a privilege in ADR 0004's sense. AC10 tests it.)*
  Answer: given by ADR 0032: the shipped module wins, and the third-party module is refused with `name_collision` because the name is already taken. This reserves a name; it is not a privilege in ADR 0004's sense. AC10 tests it.
- Q5 — **Collection description.**
  Default: each collection has these keys:
  Answer: each collection has these keys: (default applied automatically)
  - `name`, in the module-name grammar;
  - `capability`: `base` or `http` (ADR 0025);
  - `request`: exactly one of `read_file` (absolute path; it may contain `*`, which the loader does not interpret and which the policy generator turns into a glob, SPEC-policy-generation-and-enrolment Q27), `run` (argv array) or `http` (`{method, path}`: `method` matches `[A-Z]{1,16}`, the method token of RFC 9110 in upper case; `path` starts with `/`). The manifest states the method of every `http` request (ADR 0034). The loader checks its form only (Q22);
  - `extract`: one of `whole`, `line`, `field`, `key_value` (ADR 0025), with arguments checked for type only;
  - `decode`: `json` or `text`;
  - `interval` and `stale_after`, both optional (Q27);
  - `parameters`: a list of `{name, type}`, with `type` one of `integer` and `string` with a pattern (the two types SPEC-shell-executor and SPEC-http-executor validate). ADR 0017 makes typed parameters part of every collection request;
  - `returns`: `measures` (name and unit), `states` (name, type, and the words of a `word`), `datasets` (name and fields, each with a type and, for a `quantity`, a unit, and for a `word`, its words), `links` (types), `identifier_schemes` (those beyond ADR 0006's five) and `software` (levels);
  - exactly one of:
    - `map` (declarative, Q6);
    - service by the script function of the same name (Q7);
    - `request_only: true`. The collection produces no collector output of its own and has no `returns`. Its answer is available only to the module's script, through `host.collect` (ADR 0032).

  Further rules:
  - Each request must appear in `touches`, or the module is refused with `touches_incomplete`.
  - When a script requests a collection, the script gives the parameter values (Q20). When the core schedules a collection, its caller gives them; where they come from (for example the target's enrolment) is out of scope.
  - ADR 0022's wording is kept: the manifest declares the named collections and what each returns. A script function produces the output of the collection it is named after, and may request other declared collections to do so.
- Q6 — **Mapping forms.**
  Default: `map` accepts exactly these keys:
  Answer: `map` accepts exactly these keys: (default applied automatically)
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
- Q7 — **Script contract and outcomes.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - The script assigns `exports.<collection name> = function (host, input)`.
  - `input` is the answer of the collection's own request: `{text}` for `decode: text`, or `{text, json}` for `decode: json`, plus `exit_code` when the executor reports one (Q24).
  - The function may call `host.collect(name, parameters)` (ADR 0032, Q20). The call is synchronous and returns one of:
    - `{outcome: "collected", text}`, plus `json` when the requested collection has `decode: json`, plus `exit_code` when the executor reports one (Q24);
    - `{outcome: "refused", code}`, when the executor's policy refuses;
    - `{outcome: "failed", code}`, when the executor reports an error or the answer does not pass the runtime's checks (AC31).
  - `name` is a collection of the same manifest, whichever way it is served. `parameters` is a plain object from parameter name to value: an integer is a JavaScript number that is a safe integer, a string is a JavaScript string.
  - Three faults are not data. They end the call, and a `try`/`catch` in the script does not change the outcome: an undeclared name, parameters that do not match the declaration, and one request more than the Q10 bound.
  - The function returns `{entities: [...]}`, with `links` when it has some, synchronously. A Promise gives `output_invalid`.
  - Envelopes come from `host.untrusted`. Provenance that does not match is `output_invalid`. Text taken from a requested answer is wrapped the same way, with the provenance of the collection the function serves.
  - **Outcomes**, a closed list: `ok`, `input_invalid`, `output_invalid`, `script_failed`, `script_timeout`, `script_memory_exceeded`, `request_undeclared`, `request_parameters_invalid`, `request_limit_exceeded`, `answer_truncated`, `answer_timed_out` (the last two: Q24).
- Q8 — **Host API.**
  Default: exactly `untrusted(text)`, `collect(name, parameters)` (ADR 0032, Q7), `collected_at` (an RFC 3339 UTC string), `module` and `collection` (plain names), with `host` frozen. No logging function. A log channel can be added later by decision.
  Answer: exactly `untrusted(text)`, `collect(name, parameters)` (ADR 0032, Q7), `collected_at` (an RFC 3339 UTC string), `module` and `collection` (plain names), with `host` frozen. No logging function. A log channel can be added later by decision. (default applied automatically)
- Q9 — **Globals.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - The ECMAScript built-ins that QuickJS defines, minus `Math.random`.
  - `Date.now()` and an argument-less `new Date()` return `collected_at`.
  - `eval` and `Function` are kept, since they do no I/O.
  - No `std` or `os` module, no `print`, no `console`, no module loader.
  - The exact list is written in `docs/modules.md`.
- Q10 — **Bound values.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - 32 MiB heap per call;
  - 512 KiB stack;
  - 2 s per call and at load, counting the script's own time only: the time `host.collect` spends waiting for an answer is excluded;
  - at most 100 requests per call;
  - each requested answer at most 8 MiB;
  - 10 s per test in the runner;
  - size caps: manifest 256 KiB, script 1 MiB, each `testdata/` file 8 MiB.
- Q11 — **Isolation of the engine.** Options:
  - (a) in-process, as decision 1 says "embedded in the core";
  - (b) a child process of the same binary per call, with OS limits.

  Default: (a) for this spec. The vault-exposure risk is recorded, and (b) is left for the maintainer.
  Answer: (a) for this spec. The vault-exposure risk is recorded, and (b) is left for the maintainer. (default applied automatically)
- Q12 — **Binary and subcommand.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - A `[[bin]]` target `portulan` in `core/`, with argument parsing in the standard library (no new crate).
  - `portulan module test <dir>` prints one line per test, then a summary, and exits 0 only if at least one test ran and all passed.
- Q13 — **Test API.**
  Default: the global `test(name, fn)`, and `t` with exactly these members:
  Answer: the global `test(name, fn)`, and `t` with exactly these members: (default applied automatically)
  - `collect(collection, input)`, where `input` is `{testdata}`, `{text}` or `{json}` plus an optional `collected_at` and an optional `exit_code`. It is the answer of the collection's own request;
  - `answer(collection, parameters, answer)`, which arranges what `host.collect(collection, parameters)` returns during this test. `answer` is exactly one of `{testdata}`, `{text}`, `{json}`, `{refused: <code>}` or `{failed: <code>}`; the first three take an optional `exit_code`. Parameters are matched by deep equality;
  - `requests()`, the requests made since the test began, in order, each as `{collection, parameters}`;
  - `manifest()`, the loaded manifest of the module under test as plain JSON data, read-only (a copy). It lets a module's tests check what is specific to that module, for example that a declared command equals the line its enrolment installs. It reads no file;
  - `equal(got, want, message)`, with deep JSON equality;
  - `assert(condition, message)`;
  - `fail(message)`.

  `collect` returns `{outcome, output, error}`. `testdata` is a file name in the module's `testdata/` directory. A request with no arranged answer fails the test (`answer_not_arranged`): tests are fully offline.
- Q14 — **Recorded answer format in `testdata/`.**
  Default: JSON `{"about": {"collection": "<collection name>", "synthesised": <bool>, "source": "<text>"}, "text": "<raw>"}` or `{"about": …, "json": <value>}`, with an optional `exit_code`. `about.collection` names the declared collection whose request this file answers (AC33, AC34). A file under `testdata/` with no `about` key (an index, an expected document) is not a recorded answer. The runner gives `json` to the collection as its serialised text.
  Answer: JSON `{"about": {"collection": "<collection name>", "synthesised": <bool>, "source": "<text>"}, "text": "<raw>"}` or `{"about": …, "json": <value>}`, with an optional `exit_code`. `about.collection` names the declared collection whose request this file answers (AC33, AC34). A file under `testdata/` with no `about` key (an index, an expected document) is not a recorded answer. The runner gives `json` to the collection as its serialised text. (default applied automatically)
- Q15 — **Locations.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - the example module and the refusal modules live under `core/tests/modules/`. That avoids the string "fixture" (`ac15`) and keeps them out of any shipped root;
  - no `modules/` directory is created by this spec;
  - the author's guide is `docs/modules.md`.
- Q16 — **What "Rust code" means.**
  Default: any file whose name ends in `.rs` (any letter case), or is named `Cargo.toml` or `Cargo.lock`.
  Answer: any file whose name ends in `.rs` (any letter case), or is named `Cargo.toml` or `Cargo.lock`. (default applied automatically)
- Q17 — **The C build fails in the image.** The pinned image has `cc`, `gcc` and `ar` (ADR 0030), so this is not expected.
  Default: if it happens anyway, the Builder stops and reports. Changing the build image is a supply-chain decision for the maintainer (ADR 0016).
  Answer: if it happens anyway, the Builder stops and reports. Changing the build image is a supply-chain decision for the maintainer (ADR 0016). (default applied automatically)
- Q18 — **Lockfile update.**
  Default: the documented command of SPEC-core-model-and-collector-output Q3 (cargo resolution in the supply-chain image, with network and no secrets), then `fetch.sh`, so that the yanked check covers the new packages.
  Answer: the documented command of SPEC-core-model-and-collector-output Q3 (cargo resolution in the supply-chain image, with network and no secrets), then `fetch.sh`, so that the yanked check covers the new packages. (default applied automatically)
- Q19 — **Vocabulary.**
  Default: no change to `docs/glossary.md`. "Manifest", "collection", "coverage degree" and "provenance" come from the ADRs. "Host" and "JSON Pointer" are the common open-source or IETF terms. A Builder who needs a new Portulan term stops and reports.
  Answer: no change to `docs/glossary.md`. "Manifest", "collection", "coverage degree" and "provenance" come from the ADRs. "Host" and "JSON Pointer" are the common open-source or IETF terms. A Builder who needs a new Portulan term stops and reports. (default applied automatically)
- Q20 — **Does a script only transform, or may it also ask?** *(Answered by ADR 0032: "A script may request collections, through the host." O21 is closed.)* What this spec proposes on top of the decision:
  Answer: given by ADR 0032: "A script may request collections, through the host." O21 is closed.
  - **The function.** `host.collect(name, parameters)`, as Q7 describes. It is the only host function that reaches outside the engine.
  - **The Rust interface.** The runtime does not run executors. Its caller supplies an implementation of:

    ```rust
    pub trait CollectionRunner {
        fn run(&mut self, collection: &str, parameters: &Parameters) -> Answer;
    }
    pub enum Answer {
        Collected { text: String, exit_code: Option<i32>, truncated: bool, timed_out: bool },
        Refused { code: String },
        Failed { code: String },
    }
    ```

    `Parameters` holds the values already checked against the manifest. The runtime calls `run` only for a collection the module's manifest declares. Production wires this interface to the executors, so that every request goes "through the executor and its local policy" (ADR 0032); that wiring is out of scope. Tests and `portulan module test` use an arranged implementation.
  - **Relation between functions and collections.** Every collection keeps exactly one request. A script function serves the collection it is named after, receives the answer of that collection's own request, and may request others. A collection that only feeds a script is `request_only` (Q5). Requesting a collection never runs a script, so there is no recursion.
  - **What else of a result reaches the script:** see Q24.
- Q21 — **Shared names** (ADR 0005 "common types").
  Default: this spec fixes none, as SPEC-core-model-and-collector-output Q26 says. The loader treats a common name and a module's own name alike.
  Answer: this spec fixes none, as SPEC-core-model-and-collector-output Q26 says. The loader treats a common name and a module's own name alike. (default applied automatically)
- Q22 — **Request methods.** *(Answered by ADR 0037: "The module's manifest declares the request methods it uses." "Anything beyond GET is an explicit opt-in by the user, in the front end." Open question O24 is closed.)* What this spec does with it: the manifest declares the method of each `http` request; `touches.http` lists each `{method, path}` pair; the loader checks the method's form only; the listing gives the declared methods and `opt_in_methods`, the methods other than `GET` (AC32). The activation screen, the stored opt-in and the policy are other specs' work. The maintainer's first sentence said "GET/POST/UPDATE etc."; "UPDATE" is not an HTTP method and what it meant was not said. The closed list of methods is the http executor's (ADR 0037), not this spec's.
  Answer: given by ADR 0037: "The module's manifest declares the request methods it uses." "Anything beyond GET is an explicit opt-in by the user, in the front end." Open question O24 is closed.

- Q23 — **Where does a manifest declare what its enrolment installs on a target?** ADR 0004: "The manifest declares everything the module touches, and the user sees it before activating the module." ADR 0026 limits sudo "to exact commands". A sudo rule or an access-control file placed on the target had no key in `touches`. SPEC-executor-side-collectors raises it (its Q28).

  Default: `touches.installs`, a list of `{path, content}`. `path` is an absolute path on the target; `content` is the exact text the enrolment writes or appends there, a plain string of at most 4 KiB. The loader checks the types only. A `read_file` or `run` request is still declared in `files_read` or `commands_run`. Generating the enrolment command is out of scope.
  Answer: `touches.installs`, a list of `{path, content}`. `path` is an absolute path on the target; `content` is the exact text the enrolment writes or appends there, a plain string of at most 4 KiB. The loader checks the types only. A `read_file` or `run` request is still declared in `files_read` or `commands_run`. Generating the enrolment command is out of scope. (default applied automatically)
- Q24 — **What else of an executor's result reaches the script?** ADR 0036 fixes the result fields: `exit_code`, `truncated`, `timed_out`, `started_at`, `duration_ms`. No ADR says which of them a script sees.

  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `truncated` and `timed_out` never reach a script as a flag it could forget to read. The runtime turns such a result into a failure (`answer_truncated`, `answer_timed_out`), so a script never parses a cut answer as if it were whole (ADR 0036: "never presented as complete").
  - `exit_code` is passed as an integer when the executor reports one. Some commands return a meaningful non-zero code together with valid output, and only the module knows how to read it.
  - `started_at` and `duration_ms` are not passed.
- Q25 — **Where do the checks that apply to every module run?** The collector specifications need static checks that a module's JavaScript tests cannot do with a closed test API (listing files, reading the manifest). Options: (a) more test functions; (b) one repository test in `core/`, written once for every module; (c) drop the checks.

  Default: (b) for what applies to every module, since a third-party module deserves the same checks: the Rust function `static_check(<module dir>)`, the test `every_module_passes_static_checks` (AC33, AC34), and the same function behind `portulan module test`, which reports a finding as a failure. For what is specific to one module, the single addition `t.manifest()` (Q13, AC35). A check that needs anything else (the list of `testdata/` files, a second file of the module) is written against `static_check`, by a change to this spec, not in a module.
  Answer: (b) for what applies to every module, since a third-party module deserves the same checks: the Rust function `static_check(<module dir>)`, the test `every_module_passes_static_checks` (AC33, AC34), and the same function behind `portulan module test`, which reports a finding as a failure. For what is specific to one module, the single addition `t.manifest()` (Q13, AC35). A check that needs anything else (the list of `testdata/` files, a second file of the module) is written against `static_check`, by a change to this spec, not in a module. (default applied automatically)
- Q26 — **Marking a credential that is not read-only.** ADR 0038: an application that has no read-only key "is still delivered, with a visible warning". SPEC-application-modules needs the manifest to say so.
  Default: each entry of `touches.credentials` carries an optional boolean `read_only` (default `true`); the listing shows it (AC37). The loader judges nothing: showing the warning before activation is the front end's matter (out of scope, like the rest of `touches`).
  Answer: each entry of `touches.credentials` carries an optional boolean `read_only` (default `true`); the listing shows it (AC37). The loader judges nothing: showing the warning before activation is the front end's matter (out of scope, like the rest of `touches`). (default applied automatically)
- Q27 — **Manifest keys that later specifications read.** The loader refuses unknown keys (AC7), and the collector modules are built before the specifications that use these keys. They are therefore defined here, once. The loader checks their form and gives them no effect.

  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - **Credential header** (read by SPEC-policy-generation-and-enrolment, to write the http executor's policy). An entry of `touches.credentials` may carry `header`: `name` (an RFC 9110 field name), an optional `prefix` (a string placed before the value), and `form`, either `value` (the credential as it is) or `basic` (the Basic scheme of RFC 7617 over a key and a secret).
  - **Internet destinations** (ADR 0004: the manifest declares everything the module touches). `touches.internet` is a list of `{name, base_url}`; `name` is in the module-name grammar and `base_url` starts with `https://`. An `http` request, and its entry in `touches.http`, may carry `destination`, the name of one of them. A request without `destination` goes to the target.
  - **Interval** (read by SPEC-collection-scheduling-and-storage). A collection that is not `request_only` may carry `interval`: `<positive integer><unit>`, the unit one of `s`, `min`, `h` and `d` (from the closed UCUM list of SPEC-core-model-and-collector-output), no less than 10 s and no more than 7 d. The term follows open-source usage ("interval" in common monitoring tools, UNVERIFIED as the most common term). The floor follows the drafts ("so a router is not polled every second"); its value is this spec's proposal.
  - **Staleness** (read by SPEC-collection-scheduling-and-storage). A collection may carry `stale_after`, in the same grammar and bounds.
  - **Stream read** (read by SPEC-policy-generation-and-enrolment; run by SPEC-http-executor, its scope 7a; ADR 0040, the maintainer on 11 December 2026: "Ben un collecteur qui lit des flux, ça semble évident"). An `http` request may carry `stream: {events, within_seconds, discard}`. It declares that the endpoint is a server-sent event stream with no end: the executor reads it, drops the first `discard` events, returns at most `events` events within `within_seconds`, and answers with one item per event (its data) and a `sample` object (`events`, `discarded`, `ended_by`). `Answer::Collected` carries an optional `sample`; `input.sample`, and `sample` in what `host.collect` returns, are present exactly when the executor gave one, and recorded answers may hold it. The script receives the events as `items`; with `ended_by` `not_a_stream` or fewer events than asked it decides what is not provided. A sample is not a cut answer: only `truncated` and `timed_out` become failures (Q24). Such a collection has `decode: text` and the extractor `whole`, and its executor must declare the capability `streams` beside `http`. The key stays within the closed key set: it is the only addition, and the loader gives it no effect.
  - **The name on the wire.** Not a manifest key: when the core sends a collection to an executor, the name is `<module>/<collection>`. A script gives `host.collect` the bare name of a collection of its own manifest. The wiring that adds the module's name is out of scope here.
- Q28 — **What a script receives beyond one text.** ADR 0036 gives a `collected` result `items`, "each a `value`, with a `path` for a file read"; a glob gives several. The collector specifications need the paths (to tell one sensor file from another), several items, and the parameters of the collection a function serves (a function serving `disks {node}` must request `disks_zfs {node}`).
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `Answer::Collected` carries `items`, a list of `{value, path?}`, in place of one `text`.
  - `input.items`, and `items` in what `host.collect` returns; `input.text` and `json` only when there is exactly one item.
  - `input.parameters`, the checked values.
  - The same in recorded answers and in `t.collect` (AC40).
  - Not given: the address of the target. ADR 0040 settles it: "Address of the target: the core adds it to what a module reports." How the core does it is in SPEC-collection-scheduling-and-storage (its scope 13); the runtime passes the entity `key` through unchanged and gives scripts no address.
