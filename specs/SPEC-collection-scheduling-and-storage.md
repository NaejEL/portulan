# SPEC — Collection scheduling, source availability and storage in the core
Status: DELIVERED
Blocking questions: none
Files scope: core/**, schemas/**, Cargo.toml, Cargo.lock, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, tools/supply-chain/Dockerfile, tools/supply-chain/container/run.sh, docs/modules.md, docs/collection-and-storage.md, docs/supply-chain.md, README.md
Depends on: SPEC-core-model-and-collector-output, SPEC-module-runtime, SPEC-shell-executor, SPEC-http-executor, SPEC-rust-supply-chain-corrections
Priority: 9

## Context

- **Accepted decisions this spec builds on. None is contradicted here.**
  - **ADR 0002.** "A source that cannot be reached is never confused with 'nothing to report'." "Each data source needs an explicit availability state, distinct from an empty result." The core holds "the module registry, with each module's availability state". The core contains no code specific to any service.
  - **ADR 0004, ADR 0005, ADR 0022, ADR 0030.** A module is added "without recompiling". The names of what a module reports "are declared by the module's manifest … never a list fixed in the core". A closed list in the core is acceptable "only where an ADR closes it (entity types, coverage degrees, UCUM units, drift-rule operators)". Modules "are activated and deactivated" (ADR 0002).
  - **ADR 0006 and ADR 0019. Merging.** "Merging: two modules see the same entity." Merging and linking are "automatic, based on identifiers the modules supply … The user only corrects them." "A strong identifier is enough on its own to merge. Weak identifiers merge only when there is no ambiguity." Strong: machine identifier, serial number. Weak: MAC address, IP address, host name. Every entity has one of four coverage degrees.
  - **ADR 0013. Storage.** "Storage: PostgreSQL. Time series are stored in the same PostgreSQL, through a time-series extension (e.g. TimescaleDB), not in a separate database." "The extension is not chosen yet" (open as U10 in `docs/open-questions.md`). The storage engine is therefore settled: PostgreSQL. This spec does not reopen it.
  - **ADR 0014.** The first usable version contains "a time-series database". **ADR 0012.** Dashboards can show "time-series graphs".
  - **ADR 0017, ADR 0023, ADR 0032, ADR 0036. Executors.** The core sends only a collection name and typed parameters. HTTP API collection runs in an http executor next to the core, and "the credential reaches it from the vault with each request". A module script may request the collections its manifest declares, through the host. Wire profile: newline-delimited JSON, `hello` / `collect`, `collected` / `refused` / `error` as distinct answers, and "the core enforces its own deadline by closing the session". A cut or timed-out result "is never presented as complete".
  - **ADR 0011.** "The core shows which executor runs on each target." SSH is the reference transport, and the host key fingerprint is pinned at enrolment.
  - **ADR 0020.** "A service on an unreachable host shows its last known state, frozen, with its age." "A stale source (it answers, but its data is old) is a warning, and still counts as answering." Worst-state order: unreachable > alert > warning = stale > unknown > information > nothing to report > fine. "Unreachable and stale both count in 'needs attention'." The maintainer's example of a stale source (10 December 2026): "elle répond mais ses données sont vieilles, ex. 26 h", answered "Avertissement, répond".
  - **ADR 0029.** "A fingerprint that changes is an alert."
  - **ADR 0028 and ADR 0038.** Every string from equipment travels in an envelope with `provenance`. "The core converts units." A value that is not provided is absent and listed in `not_provided`. A field absent from a record row means not provided. ADR 0003: "Not provided" is a normal state.
  - **ADR 0013, ADR 0016, ADR 0021, ADR 0039. Supply chain.** Few dependencies, each with a reason. Versions are pinned by hash in `Cargo.lock`, and crates.io is the only source. Licences follow the `deny.toml` allow-list. The offline build runs in a `--network none` container after an isolation probe. `unsafe_code = "deny"`. Moving to a new image digest is "a deliberate act by the maintainer".
  - **ADR 0008, ADR 0009, CLAUDE.md §6.** Text read from equipment is untrusted.
- **The specs this one builds on, and what they leave to it:**
  - SPEC-core-model-and-collector-output defines the collector output document: entities with type, identifiers, coverage, measures, states, records, software items, `not_provided`, and links. It also defines the unit conversion, the ADR 0020 state ranking and `needs_attention`. Its Out of scope lists "Database", "Merging and linking algorithms, aggregation of coverage across modules, core-assigned entity ids", "Storing or querying states and records", and "source availability statuses".
  - SPEC-module-runtime defines the manifest loader (with a closed key set), the `CollectionRunner` trait, the outcome list and `host.collect`. Its Out of scope lists "Running executors and scheduling collections. Wiring `CollectionRunner` to the executors and their policies. Where the parameter values of a scheduled collection come from. Storing outputs, availability states". Its manifest defines the optional collection keys `interval` and `stale_after` and checks their form and bounds (its Q27 and AC38); it gives them no effect. This spec gives them their effect.
  - SPEC-shell-executor (`executors/shell/executor.sh`, stream mode on stdin/stdout) and SPEC-http-executor (binary `portulan-executor-http`, stdin/stdout, `error` codes `http.connect_failed`, `http.pin_mismatch`, `http.tls_failed`, field `http_status`, credential in `body.credential` per its Q10) are the executors this spec drives.
- **Conflicts and gaps found by reading the specs:**
  - SPEC-api-collectors-opnsense-pve-pbs (its Q16) and SPEC-executor-side-collectors (its Q29) put the collection intervals in the manifests (60 s, 5 min, 15 min, 1 h, 6 h). The collector specs are built before this spec. They write them with the `interval` key that SPEC-module-runtime defines (Q9, Q24).
  - **The name on the wire.** The `collection` member of a `collect` request is `<module>/<collection>`: the module's name, a slash, and the collection's name in the manifest. SPEC-policy-generation-and-enrolment names the policy's capabilities the same way (its Q7), because two modules on one target may declare the same collection name. A script's `host.collect(name, …)` gives the bare name of a collection of its own manifest, and the wiring of `CollectionRunner` adds the module's name.
  - SPEC-module-runtime's `Answer::Collected` carries no `http_status`. A 401 or 500 from an appliance would reach a script as ordinary text (Q6).
  - No spec covers SSH transport to a remote executor or the vault. SPEC-policy-generation-and-enrolment proposes targets, enrolment and the generated policies, behind a store of its own, and nothing yet turns one of its targets into a source of this spec. SPEC-login-and-local-accounts proposes the core's binary and HTTP server, and does not start the scheduler. This spec defines interfaces and uses only local child processes (Q11, Q13, Q22). The joins are listed under Risks.
  - No PostgreSQL server exists in the build image (`tools/supply-chain/Dockerfile`: the `rust` image plus clippy and cargo-deny). Every storage criterion needs one, offline (Q1).
- **Ownership of shared files** (sequential edits, through `Depends on`):
  - `core/**` belongs to SPEC-core-model-and-collector-output first, then SPEC-module-runtime. This spec amends their code only where its Scope says: the optional `data_time` field and the wiring of `CollectionRunner`. It does not change the manifest loader.
  - `schemas/**` belongs to SPEC-core-model-and-collector-output. This spec only adds the optional `data_time` field (Q8).
  - `docs/modules.md` belongs to SPEC-module-runtime. This spec only adds what the scheduler does with `interval` and `stale_after`, and the section on `data_time`.
  - `tools/supply-chain/**` belongs to the supply-chain specs; SPEC-rust-supply-chain-corrections is the last of them. In `check-all.sh`, this spec changes only the dependency set that `ac1` asserts, as SPEC-core-model-and-collector-output, SPEC-module-runtime and SPEC-http-executor each did before it. `Dockerfile` and `container/run.sh` change only as the maintainer's answer to Q1 requires.
  - `Cargo.toml`, `Cargo.lock`, `docs/supply-chain.md` (dependency table) and `README.md` (one sentence each) are shared by every Rust spec.
- **`ac15` of `check-all.sh` fails if the root build log contains the string `fixture`.** Test names and test paths of this spec avoid that word.

## Scope

1. **Sources.** A source is one activated module reading one target through one executor launcher (Q4). A source holds:
   - the module name;
   - a target name, a plain string written by the user;
   - the target's address, optional: the host name or IP literal the launcher reaches and, for a target read over HTTP, its base URL (scope 13);
   - a launcher (scope 6);
   - parameter values for the module's collections (Q12);
   - an optional per-collection interval override (Q9);
   - an enabled flag.

   Creating and enabling sources is done through a Rust API. Routes and screens are out of scope.
2. **Interval** (Q9). The scheduler reads the optional `interval` and `stale_after` keys of each collection, as SPEC-module-runtime's loader accepted them. This spec adds the default for a collection that declares no `interval`, and a per-source override with the same bounds. It does not change the loader or its tests.
3. **Scheduler** (Q10). For every enabled source of a loaded, activated module, it runs each collection that is not `request_only`, at its interval. It runs against an injected clock and has a real-clock driver. Its rules:
   - no overlap per source × collection;
   - a missed tick is not queued;
   - a global concurrency cap;
   - no backoff.
4. **One run.** A run of a source × collection does the following:
   - opens one executor session through the launcher;
   - checks `hello` (contract version, required capability, policy state). A collection whose `http` request carries `stream` (SPEC-module-runtime Q27) requires the capability `streams` beside `http`; the `sample` an executor returns is passed to the runtime unchanged;
   - sends `collect` with the name `<module>/<collection>`, the typed parameters and, for the `http` capability, the credential taken from a `CredentialProvider` (Q13);
   - wires `CollectionRunner` to that same session for `host.collect`;
   - enforces the core deadline;
   - hands the answer to the module runtime;
   - ends in one run outcome from a closed list, with an optional code (Q6).
5. **Availability.** This covers:
   - a per source × collection status and a derived per-source status, both from a closed list (Q5);
   - `last_attempt`, `last_success` and the last code;
   - stale detection from a module-reported data time (Q8);
   - the mapping of statuses onto the ADR 0020 display states (Q7);
   - the module-level availability that ADR 0002's registry holds (Q5).
6. **Launchers** (Q11). A launcher is an interface that opens a byte-stream session to an executor. This spec implements one kind: a local child process (command, arguments, environment and working directory are fixed by the source's configuration, never by module content), speaking on its stdin and stdout. It covers the http executor next to the core (ADR 0023) and, in tests, the shell executor run locally.
7. **Storage in PostgreSQL** (ADR 0013), through a store opened from a connection string:
   - versioned SQL migrations, applied at open;
   - sources, runs (history), availability (current), and executor identity from `hello` (ADR 0011);
   - core-assigned entity ids, entity type, per-source coverage, and identifiers with their source;
   - measures as a time series in canonical units (ADR 0028 conversion);
   - states, records, software items, links and `not_provided`: the latest observation per entity × source × collection, with `observed_at` (Q14);
   - untrusted text stored verbatim with its provenance;
   - every module-declared name stored as data, never as a table, a column or SQL text.
8. **Write rules.**
   - A successful run replaces the latest observations of its source × collection, so an empty result empties them ("nothing to report").
   - A failed run changes only availability and the run history. It never removes or replaces data ("last known state, frozen, with its age").
   - Entities a successful run no longer reports are marked absent, not deleted (Q21).
9. **Merging** (ADR 0006, ADR 0019):
   - strong identifiers merge alone;
   - weak identifiers merge only without ambiguity (Q16);
   - entities of different types never merge;
   - the same entity is recognised across runs (Q18);
   - user corrections `same_as` and `not_same_as` are stored and win (Q19);
   - the coverage of a merged entity is combined (Q20);
   - links are resolved from document-local keys to core entity ids.
10. **Read functions** used by the tests and by later specs (no HTTP route):
    - the current view of an entity: per source, the latest values with `observed_at`, the `not_provided` paths and the availability with its age;
    - a measure series over a time range;
    - the availability of a source, a source × collection and a module.
11. **Supply-chain upkeep.**
    - add the PostgreSQL client crate (Q3) with the documented lockfile command;
    - amend the dependency set that `check-all.sh` `ac1` asserts;
    - add a row to the dependency table in `docs/supply-chain.md`;
    - make a PostgreSQL server available to the offline tests as Q1's answer says.
13. **The target's address (ADR 0040: "Address of the target: the core adds it to what a module reports").** A script does not know the address of its target (SPEC-module-runtime Q28), so the core adds it when it stores a document, by a convention on two document-local keys that the collector specs follow (Q25):
    - an `equipment` entity whose key is `target` is the equipment the source reads. When the source has an address, the core adds one identifier to it: scheme `ip_address` when the address parses as an IPv4 or IPv6 literal, otherwise `hostname`. It is a weak identifier like any other, and it is recorded as added by the core for that source;
    - the `equipment` entities keyed `target` of one source are one entity, whichever collection reported them and even when a document carries no identifier. Merging with other sources then follows scope 9;
    - a `service` entity whose key is `target_admin` is the service served at the address the source reads. The `service` entities keyed `target_admin` of one source are one entity. When the source has a base URL, the core stores it as that entity's discovered administration address (ADR 0020), readable in the current view; an address the user declares wins, and declaring one is out of scope here;
    - the two keys have no effect on an entity of another type, and the core reads no other key. A source with no address adds nothing.
12. **Documentation.**
    - `docs/collection-and-storage.md`;
    - the `data_time` section of `docs/modules.md`, and what the scheduler does with `interval` and `stale_after`;
    - one sentence in `README.md`.

## Acceptance criteria

**Shared definitions** (as in SPEC-core-model-and-collector-output and SPEC-module-runtime).
- `<base>` is the commit this spec's branch starts from.
- `<build-log>` is the combined output of `bash tools/supply-chain/build.sh`, run at the repository root after a successful `bash tools/supply-chain/fetch.sh`.
- "Test `X` passes" means `<build-log>` contains a line matching `^test (.*::)?X \.\.\. ok$`.
- "The test server" is the PostgreSQL server that Q1's answer makes available inside the `--network none` build container.
- "The virtual clock" is the clock injected into the scheduler by a test.
- "A fake executor" is a test program that speaks the ADR 0036 profile on stdin/stdout, answers from a script that the test arranges, and records every line it receives.

- [ ] AC1 — **Offline build, audit and tests pass.**
  - `bash tools/supply-chain/build.sh` exits 0.
  - `<build-log>` contains `isolation probe: PASS` and `audit: PASS`, and clippy with `-D warnings` passes.
  - Every `test result:` line reads `ok`, with `0 failed` and `0 ignored`.
  - `grep -rn '#\[ignore' core/` prints nothing.
  - Test `storage_server_is_real` passes. It opens the store on the test server, and `SELECT version()` starts with `PostgreSQL`.
- [ ] AC2 — **A missing server fails loudly.** Test `missing_server_fails_loudly` passes.
  - Opening the store on a Unix socket path where nothing listens returns an error.
  - The shared storage-test helper panics in that case. The test calls it inside `catch_unwind` and asserts the panic.
  - No storage test can pass without a server.
- [ ] AC3 — **Dependencies are minimal and pinned.**
  - `[dependencies]` of `core/Cargo.toml` equals its set at `<base>` plus exactly the crate of Q3's answer.
  - No `[build-dependencies]` is added. Any `[dev-dependencies]` entry is named, with its reason, in the dependency table.
  - Every `[[package]]` that `Cargo.lock` gains relative to `<base>` has `source = "registry+https://github.com/rust-lang/crates.io-index"` and a `checksum` line. They are listed by name in `docs/supply-chain.md`.
  - If they number more than Q3's threshold, the Builder stops and reports instead of committing the lockfile.
  - `git diff <base> -- deny.toml` is empty.
  - On a fresh clone, `bash tools/supply-chain/fetch.sh` exits 0 and prints `yanked check: PASS`.
- [ ] AC4 — **Supply-chain checks still pass.**
  - `bash tools/supply-chain/check-all.sh` exits 0, and every `AC<n>` and `PY-AC<n>` line reads PASS.
  - In `check-all.sh`, `git diff <base>` changes only the dependency set that `ac1` asserts and that check's label.
  - `git diff <base> -- tools/supply-chain/Dockerfile tools/supply-chain/container/run.sh` contains only what Q1's recorded answer requires, and `docs/supply-chain.md` documents it.
- [ ] AC5 — **Migrations.** Test `migrations_apply_once` passes.
  - Migrations are SQL files under `core/migrations/`, applied in file-name order when the store opens on an empty database.
  - A second open applies none.
  - A database whose recorded schema version is higher than the highest the binary knows is refused with `schema_too_new`, and its tables are unchanged.
- [ ] AC6 — **Storage knows no name.** Test `storage_needs_no_schema_change_for_new_names` passes.
  - The test stores a collector output whose module name, measure, state (with two words), dataset with three fields, link type and identifier scheme appear nowhere in `core/src/` or `core/migrations/` (the test searches both trees).
  - It reads every one of them back through the read functions.
  - The count of rows in `information_schema.tables` and `information_schema.columns` for the store's schema is the same before and after the write.
- [ ] AC7 — **Untrusted text is stored verbatim, never as SQL.** Test `untrusted_text_stored_verbatim` passes.
  - An entity name, an identifier value, a `text` state and a record `text` field are each `'); DROP TABLE x; --` followed by U+202E, U+200B and U+0001.
  - Each one round-trips byte for byte, with its `provenance` unchanged.
  - The table counts of AC6 are unchanged.
- [ ] AC8 — **Measures are a time series in canonical units** (ADR 0013, ADR 0028). Test `measures_are_a_time_series_in_canonical_units` passes. Three successful runs of one source × collection, at virtual times T1 < T2 < T3, emit `temperature` with component `cpu0`, in this order:
  - `47500 mCel`;
  - `48 Cel`;
  - absent, with `measures.temperature` in `not_provided`.

  Then:
  - the series of the entity for `temperature` / `cpu0` over [T1, T3] is exactly `[(T1, 47.5, Cel), (T2, 48, Cel)]`;
  - the series over [T2, T3] is `[(T2, 48, Cel)]`;
  - a series with component `cpu1` is empty;
  - after T3, the current view lists `measures.temperature` as not provided for that source, and does not show 48 as current.
- [ ] AC9 — **Latest observations per source.** Test `current_view_holds_latest_per_source` passes.
  - Two sources report the same merged entity with different values of the same state name. The current view gives both values, each with its source, collection and `observed_at`.
  - After a second successful run of one source, that source's states, records, software items, links and `not_provided` equal those of its latest document. The other source's are unchanged.
- [ ] AC10 — **Unreachable is never "nothing to report"** (ADR 0002, ADR 0020). Test `empty_result_is_not_unreachable` passes.
  - Scenario A runs three times:
    - a run with 2 rows of a dataset gives status `available` and 2 rows;
    - a successful run with 0 rows gives `available` and 0 rows;
    - a launcher failure gives `unreachable` and still 0 rows. `last_success` is the time of the second run, and `last_attempt` is the time of the third.
  - Scenario B runs twice:
    - a run with 2 rows gives `available`;
    - a run whose executor never answers before the core deadline gives `unreachable`. The 2 rows remain, with their `observed_at` still the first run's time, and `last_success` is the first run's time.
  - In both scenarios, the read function tells the two cases apart: "source answered, empty" and "source unreachable, last known data of age N".
- [ ] AC11 — **Run outcomes map to availability.** Test `run_outcome_maps_to_availability` passes. A fake executor or launcher produces each row of Q6's table once, and the test asserts the recorded outcome, code and source × collection status for each row. Among them:
  - a launcher whose command does not exist gives `launch_failed` / `unreachable`;
  - a session closed before the answer gives `session_closed` / `unreachable`;
  - no answer before the core deadline gives `core_deadline` / `unreachable`, and the child process is no longer running afterwards;
  - `error` `http.connect_failed` gives `unreachable`;
  - `error` `http.pin_mismatch` gives `refused`, and its display state is `alert` (ADR 0029);
  - `refused` `policy.action_not_permitted` gives `refused`;
  - `error` `executor.policy_unavailable` gives `error`;
  - `collected` with `http_status` 401 gives `refused`, and with 500 gives `error`. In both cases the module's script is not called (a sentinel shows it);
  - a module-runtime outcome `output_invalid`, `answer_truncated` or `script_timeout` gives `error` with that outcome as code;
  - an answer line that breaks the ADR 0036 frame (wrong `re`, wrong `v`, not JSON) gives `answer_invalid` / `error`;
  - an executor code that does not match `[a-z][a-z0-9_.]{0,63}` gives `answer_invalid`, and the bad code is not stored.

  In every failing row, data stored by an earlier successful run is unchanged.
- [ ] AC12 — **Closed lists.** Tests `availability_statuses_are_the_closed_list` and `run_outcomes_are_the_closed_list` pass. The sets equal exactly the lists of Q5 and Q6.
- [ ] AC13 — **Stale** (ADR 0020). Test `stale_source_answers_but_data_old` passes. A collection declares `stale_after: 24h`, and its output carries `data_time`:
  - `data_time` 26 h before `collected_at` gives status `stale`, "answering" true, display state `stale`, and `needs_attention` true (core-model function);
  - `data_time` 1 h before gives `available`;
  - a collection with no `stale_after`, or output with no `data_time`, is never `stale`;
  - a `data_time` later than `collected_at` gives `error` with code `data_time_in_future`. Stale is never derived from a failed run.
- [ ] AC14 — **Display states** (Q7). Test `availability_display_state` passes. For each status of Q5, the display state equals Q7's table, using the core-model state type. `unreachable` maps to `unreachable`, and `stale` to `stale`.
- [ ] AC15 — **Source and module availability** (Q5). Test `source_and_module_availability_are_derived` passes. It covers every rule of Q5's derivation, including:
  - all collections `available` gives `available`;
  - one `unreachable` and one `available` gives `degraded`;
  - all `unreachable` gives `unreachable`;
  - a disabled source gives `disabled`;
  - a module's availability is the worst of its sources by ADR 0020's order, together with its listing state (loaded or refused).
- [ ] AC16 — **Interval.** Test `scheduler_runs_each_collection_at_its_interval` passes. With the virtual clock and a fake executor that answers at once:
  - collection A (`interval: 60s`) and collection B (`interval: 15min`) of one source, started at T0 and driven to T0 + 30 min, run exactly 31 and 3 times;
  - the runs start at T0 + k × interval, and none drifts by the run's duration.
- [ ] AC17 — **No overlap, no queue.** Test `scheduler_never_overlaps_a_collection` passes. A fake executor takes 150 virtual seconds to answer a 60 s collection.
  - At no instant are two runs of that source × collection in flight.
  - The ticks that fell during a run are not run later: over T0 to T0 + 10 min, the runs start at T0, T0 + 180 s, T0 + 360 s and T0 + 540 s.
  - Another source × collection runs on time meanwhile.
- [ ] AC18 — **Concurrency cap.** Test `scheduler_respects_concurrency_cap` passes. With the cap of Q10 = N and N + 3 collections due at the same instant, at most N sessions are open at once, and all N + 3 runs complete.
- [ ] AC19 — **What runs.** Test `scheduler_selects_runnable_collections` passes.
  - A `request_only` collection is never scheduled.
  - A disabled source opens no session, its status is `disabled`, and its stored data is unchanged.
  - A module refused by the loader, or deactivated, opens no session.
  - A collection whose declared parameters the source does not supply opens no session and records `parameters_missing` / `error`.
  - Re-enabling the source schedules it again from the current instant.
- [ ] AC20 — **Interval: default and override.** Test `collection_interval_default_and_override` passes.
  - A collection whose manifest declares `interval: 60s` is scheduled every 60 s.
  - A collection with no `interval` gets Q9's default.
  - A per-source override within the bounds replaces the manifest value for that source only.
  - A per-source override under the floor or over the ceiling of SPEC-module-runtime's Q27, or not in its grammar, is refused by the source API with `interval_invalid`, and the manifest value stays in force.
  - `git diff <base>` changes no test of SPEC-module-runtime.
- [ ] AC21 — **The `hello` check, and which executor runs** (ADR 0011, ADR 0036). Test `executor_hello_is_checked` passes.
  - A `hello` without `0.1` in `contract_versions` gives `executor_unsuitable` with code `contract_version`.
  - An `http` collection on an executor whose `capabilities` lacks `http` gives `executor_unsuitable` with code `capability_missing`.
  - Policy `state` `missing` or `invalid` gives `executor_unsuitable` with code `policy_state`.
  - In each of these cases no `collect` is sent.
  - After a valid `hello`, the store holds, for that source, the executor `name`, `version`, `implementation` and policy `digest` from the `hello` body, and the read function returns them.
- [ ] AC22 — **The core sends only a name and typed parameters** (ADR 0017). Test `core_sends_only_name_and_parameters` passes. The fake executor records every `collect` body.
  - For a `base` collection, the body's keys are exactly those the base profile defines for the collection name and parameters, the name is `<module>/<collection>`, and the parameter values have their declared types (an integer as a JSON integer).
  - For an `http` collection, the same keys plus `credential`.
  - No body contains a command, an argument list, a path or script text taken from the manifest.
- [ ] AC23 — **Script requests share the run's session** (ADR 0032). Test `script_requests_reuse_the_run_session` passes.
  - A test module's script calls `host.collect` twice.
  - The fake executor sees exactly one session: `hello` (when Q10 asks for one), then three `collect` requests in order, each named `<module>/<collection>`.
  - The run ends `ok`.
- [ ] AC24 — **A credential is never stored or logged** (ADR 0023). Test `credential_never_persisted` passes.
  - A `CredentialProvider` arranged by the test returns a sentinel string.
  - The fake executor receives it in `body.credential`.
  - After one successful run, one `refused` run and one `core_deadline` run, no row of any table in the store's schema contains the sentinel. The test casts every row of every table to text.
  - The core's captured log output and every stored code do not contain it either.
- [ ] AC25 — **End to end with the real shell executor.** Test `end_to_end_shell_executor` passes.
  - Under the virtual clock, a test module whose `base` collection reads a file under `/tmp` is run through `executors/shell/executor.sh`, launched as a local child process with a test policy.
  - Two runs, with the file's value changed between them, give a series of 2 points.
  - With the policy file removed, the next run gives `executor_unsuitable` (`policy_state`) or `executor_error` (`executor.policy_unavailable`), and the 2 points remain.
  - With the launcher command renamed to a missing path, the next run gives `unreachable`.
- [ ] AC26 — **End to end with the real http executor.** Test `end_to_end_http_executor_unreachable` passes.
  - A source runs `portulan-executor-http` as a local child process, with a policy whose target is `https://127.0.0.1:<a port nothing listens on>`.
  - The run gives `executor_error` with code `http.connect_failed`, and status `unreachable`.
  - Data that the test stored earlier for that source × collection is unchanged.
- [ ] AC27 — **A strong identifier merges alone** (ADR 0006). Test `merge_strong_identifier_alone` passes.
  - Two sources of two different modules report an `equipment` with the same `machine_id` and otherwise disjoint identifiers. The store holds one entity carrying both sources' identifiers.
  - The same holds for `serial_number`.
- [ ] AC28 — **Weak identifiers merge only without ambiguity** (Q16). Test `merge_weak_only_without_ambiguity` passes.
  - An `ip_address` carried by exactly one existing `equipment` with no conflicting strong identifier merges.
  - A `hostname` carried by two existing entities of the type does not merge: a new entity is created.
  - A weak match whose existing entity has a `machine_id` different from the incoming one does not merge.
  - A scheme outside ADR 0006's five (for example `vm_uuid`) behaves as weak.
  - An `equipment` and a `guest` with the same `machine_id` are never merged.
- [ ] AC29 — **The same entity across runs.** Test `same_entity_across_runs` passes.
  - The same document stored twice creates no new entity, and the entity ids are equal.
  - An entity with no identifier is recognised across runs as Q18 says, and the test covers each of Q18's cases.
- [ ] AC30 — **Corrections win** (Q19). Test `user_corrections_win` passes.
  - After `not_same_as(A, B)`, a document that would merge A and B by a strong identifier leaves them apart.
  - After `same_as(C, D)`, C and D read as one entity, even with no shared identifier.
  - Corrections persist across store reopen.
- [ ] AC31 — **Coverage of a merged entity** (ADR 0019, Q20). Test `coverage_of_merged_entity` passes.
  - Each source's declared degree is stored.
  - The entity's degree is the one Q20's rule gives for `declared` plus `module_in_read`, and for `seen_from_outside` plus `module_with_roles`.
- [ ] AC32 — **Links resolve to core entities.** Test `links_resolve_to_core_entities` passes.
  - A document's link between document-local keys is stored between core entity ids, including when one end was merged with another source's entity.
  - A later successful run without that link removes it from that source's current links.
- [ ] AC33 — **Absent entities** (Q21). Test `entity_absent_from_latest_run` passes. An entity reported in run 1 and not in a successful run 2 of the same source × collection:
  - is still stored;
  - is marked absent for that source since run 2;
  - keeps its run-1 observations, readable with their `observed_at`.

  An entity a failed run does not report is not marked absent.
- [ ] AC34 — **Real-clock driver.** Test `real_clock_driver_runs_and_stops` passes. The driver, started on the real clock with one source, runs its first run within 2 s and stops within 2 s of being asked. No session or child process remains afterwards.
- [ ] AC35 — **No unsafe, no lint bypass.**
  - `grep -rn 'unsafe' core/src` prints nothing.
  - `grep -rn '#!\[allow' core/` prints nothing.
  - `[workspace.lints]` in `Cargo.toml` is unchanged from `<base>`.
- [ ] AC36 — **Generic test data.** The rules of SPEC-core-model-and-collector-output AC19 (RFC 5737 and RFC 3849 addresses, RFC 7042 MACs, reserved host names) hold for every file this spec adds under `core/tests/`, checked by the existing genericity test or by an extension of it.
- [ ] AC37 — **Documentation.**
  - `docs/collection-and-storage.md` exists, in English, with the sections `## Sources`, `## Intervals`, `## Runs and outcomes`, `## Availability`, `## Stale data`, `## Storage`, `## History`, `## Merging` and `## Running the storage tests`.
  - Test `docs_list_every_status` passes. Every availability status, run outcome and the core's own codes appear in that document, and no other such code does.
  - `docs/modules.md` says what the scheduler does with `interval` and `stale_after`, documents `data_time`, and SPEC-module-runtime's `docs_list_every_code` still passes.
  - `docs/supply-chain.md` has the new dependency row (crate, version, licence, reason, resolved package list) and the test-server setup of Q1.
  - `README.md` has one sentence saying that `core/` schedules collections and stores their results in PostgreSQL.
- [ ] AC39 — **The core adds the target's address (ADR 0040, Q25).** Test `target_address_is_added_by_the_core` passes, with documents built by the test:
  - a source whose address is `192.0.2.10` stores a document with an `equipment` keyed `target` and no identifier: the stored entity carries the identifier `ip_address` `192.0.2.10`; with the address `nas-1.example.org` it carries `hostname` `nas-1.example.org`; with an RFC 3849 literal, `ip_address`;
  - two collections of that source each report an `equipment` keyed `target`, one with a `machine_id` and one with no identifier: the store holds one entity with both collections' observations;
  - an `equipment` keyed `node-b` in the same document gets no added identifier;
  - a `service` keyed `target_admin`, with a source whose base URL is `https://192.0.2.10:8007`, has that URL as its discovered administration address in the current view; a `service` with another key has none; a source with no base URL sets none;
  - a `guest` keyed `target` gets nothing;
  - a source with no address stores the same documents unchanged, and its `target` entities of two collections are still one entity;
  - the string `target` appears in `core/src` only as this convention's two key names, never as a module, product or dataset name.
- [ ] AC38 — **Decisions untouched.** `git diff <base> --stat` shows no change to any of these:
  - `CLAUDE.md` and `LICENSE`;
  - `docs/adr/**`, `docs/drafts/**`, `docs/open-questions.md` and `docs/glossary.md`;
  - `deny.toml`;
  - `specs/**`;
  - `modules/**` and `executors/**`.

## Out of scope

- The HTTP API, the catalogue route, structured queries (ADR 0005), server-sent events, the MCP and the front end.
- SSH transport to remote executors (in no spec yet). Host-key pinning, enrolment, policy generation and delivery (ADR 0011, ADR 0025, ADR 0029; SPEC-policy-generation-and-enrolment). Only local child-process launchers are built here (Q11).
- The vault and credential storage (ADR 0002). Only the `CredentialProvider` interface is in scope (Q13).
- The process that hosts the core, its configuration file and the interface login (Q22; SPEC-login-and-local-accounts).
- Drift-rule evaluation and findings (SPEC-drift-evaluation), building that spec's snapshot from this store, notifications, lag computation, and declared (user) values other than merge corrections.
- The time-series extension itself (Q2), retention and downsampling (Q15), and change history of states, records and software items (Q14).
- Roles, network placement, ports, VLANs, deduced entities, and network-scoped IP identifiers.
- Automatic un-merging when identifiers change.
- Any change to collector modules under `modules/**`, to the executors, to ADRs, to `docs/open-questions.md` or to `docs/glossary.md`.

## Risks

- **The test server changes the build image** (Q1). Whatever way the server enters the container adds software outside crates.io to the supply chain (distribution packages or a second pinned image). The lockfile does not pin it, and `cargo-deny` does not audit it.
- **PostgreSQL client dependency size is UNVERIFIED** (Q3). A client of the PostgreSQL wire protocol needs SCRAM-SHA-256 authentication, and the common crates build on an async runtime. The package count may be several times larger than QuickJS's 10.
- **ADR 0013 asks for a time-series extension.** Storing series in a plain table until U10 is settled (Q2 (a)) does less than ADR 0013 decides. That is why Q2 is blocking: only the maintainer can accept it, or settle U10 first.
- **Nothing joins this spec to its neighbours yet.** No spec starts the scheduler in the core's binary, creates a source from an enrolled target (SPEC-policy-generation-and-enrolment), reaches a remote executor over SSH, implements the `CredentialProvider` with a vault, or builds the snapshot that SPEC-drift-evaluation evaluates. Until those exist, this spec is proven by its tests only.
- **Merging is ADR-literal and irreversible without a correction.**
  - A cloned `/etc/machine-id` (VM templates) or a placeholder serial number merges two machines (contract draft C2.4, C2.5).
  - A strong identifier that matches two existing entities merges them (Q17).
  - Only a user correction undoes a merge, and no screen exists yet to make one.
- **Weak merges depend on arrival order.** "Exactly one existing entity carries it" (Q16) can give different results when sources report in a different order.
- **Unbounded growth** (Q15). Health collections at 60 s with several measures per entity, plus one run row per run, grow the database without limit. A small host can fill its disk.
- **Session cost.** One session per run (Q10), with SSH later, means one SSH connection per run. That may load small devices at 60 s intervals.
- **Real executors in core tests.** AC25 and AC26 rely on the shell executor's tools (`sh`, `awk`, …) being present in the build image, and on the http executor binary being built before `cargo test` runs (`container/run.sh` runs `cargo build --workspace` first). Both are UNVERIFIED for the pinned image.
- **Timing criteria** (AC34) can be flaky in a loaded container. Widening their margins is the maintainer's call, not the Builder's.
- **Vocabulary.** "Source", "run", "interval", "availability status" and "stale" are not in `docs/glossary.md`, and their standards are unchecked (U2).

## Open questions

- Q1 — **How does a PostgreSQL server reach the offline tests?** (Blocking.) Every storage criterion needs a server inside the `--network none` container. Options:
  - (a) install the PostgreSQL server packages of the base image's distribution in `tools/supply-chain/Dockerfile`, at image build time (which already uses the network for cargo-deny). The tests then start a throwaway cluster in `/tmp` (tmpfs) on a Unix socket, as the container's non-root user;
  - (b) a second container from the official `postgres` image pinned by digest, sharing only the build container's loopback (`--network container:<id>`), started by `container/run.sh` or `build.sh`;
  - (c) no server: storage behind a trait with an in-memory implementation, and the PostgreSQL implementation untested offline.

  Default if the maintainer accepts it: (a). It adds no container and no network. The package version is the distribution's (UNVERIFIED: which PostgreSQL major version the pinned `rust` image's distribution ships), and the image digest stays the same. Why this is blocking: every option either changes the pinned build image and its supply chain, which ADR 0016 and SPEC-module-runtime Q17 reserve to the maintainer ("the Builder stops and reports, and does not edit the Dockerfile"), or leaves storage untested offline, against this spec's own acceptance rule.
  Answer: (a) the distribution's PostgreSQL server packages installed in the build image; throwaway cluster in /tmp on a Unix socket, decided by the maintainer on 10 December 2026 ("Paquet distrib + table simple").
- Q2 — **Time-series extension** (ADR 0013, U10). Options:
  - (a) no extension in this spec: series in a plain PostgreSQL table indexed by entity, name, component and time, in the same database, laid out so that the extension can take it over later;
  - (b) wait for U10 and adopt the extension now.

  **Blocking.** ADR 0013 decides "through a time-series extension", and names none. (a) does less than the ADR; (b) needs U10 settled (the extension's licence against AGPL-3.0, and where its packages come from: the TimescaleDB packages come from a source outside the distribution, UNVERIFIED). Only the maintainer can choose. The criteria below are written for (a): no criterion needs an extension.
  Answer: (a) series in a plain PostgreSQL table for now, accepted explicitly as a temporary departure from ADR 0013 until U10 is settled, decided by the maintainer on 10 December 2026 ("Paquet distrib + table simple").
- Q3 — **PostgreSQL client crate and concurrency model.** Options:
  - (a) `postgres` (the synchronous client, built on `tokio-postgres`), with scheduler concurrency on standard-library threads and no async runtime exposed in the core;
  - (b) `tokio-postgres` with `tokio` used directly;
  - (c) `sqlx`.

  Default: (a). Its package count is UNVERIFIED. The Builder measures it in the pinned image, lists every package in `docs/supply-chain.md`, and stops and reports if it adds more than 60 packages or needs a `deny.toml` exception. The threshold is this spec's proposal, not a decision. Only Unix-socket and plain loopback connections are tested. TLS to a remote PostgreSQL waits for its own decision.
  Answer: (a). Its package count is UNVERIFIED. The Builder measures it in the pinned image, lists every package in `docs/supply-chain.md`, and stops and reports if it adds more than 60 packages or needs a `deny.toml` exception. The threshold is this spec's proposal, not a decision. Only Unix-socket and plain loopback connections are tested. TLS to a remote PostgreSQL waits for its own decision. The Builder measured 70 added packages (about 25 of them Windows, wasm or macOS stubs never built on Linux), over the 60 proposed; the maintainer accepted `postgres` with these 70 packages on 12 December 2026 ("Accepter les 70"), so the stop rule does not apply to this measured set. Any package beyond it still stops the cycle.
- Q4 — **What is a source, and at what granularity is availability kept?** (contract draft C2.34).
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - a source is one module × one target, with one launcher;
  - availability is kept per source × collection, and derived per source and per module (Q5);
  - one unreachable target never marks another source unavailable.
- Q5 — **Availability statuses and their derivation** (contract draft C2.35).
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - per source × collection: `pending` (never run), `available`, `stale`, `unreachable`, `refused`, `error` and `disabled`;
  - per source: `disabled` if the source is disabled; `pending` if every collection is pending; `available` if every collection that has run is `available`; `stale` if the worst among them is `stale`; `unreachable` if every collection that has run is `unreachable`; otherwise `degraded`;
  - per module (ADR 0002's registry): its listing state (`loaded` or `refused`, from SPEC-module-runtime), its activation (`active` or `inactive`), and the worst of its sources' display states by ADR 0020's order.
- Q6 — **Run outcomes, and their mapping to statuses.** The outcomes are a closed list.
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `ok` → `available` (or `stale`, Q8);
  - `launch_failed`, `session_closed`, `core_deadline` → `unreachable`;
  - `executor_error` with code `http.connect_failed` → `unreachable`;
  - `executor_error` with code `http.pin_mismatch` or `http.tls_failed` → `refused`;
  - `executor_refused` (any code) → `refused`;
  - `executor_error` with any other code → `error`;
  - `executor_unsuitable` (codes `contract_version`, `capability_missing`, `policy_state`) → `error`;
  - `http_status_not_success`: a `collected` answer with `http_status` outside 200–299. 401 and 403 → `refused`; any other status → `error`. The answer never reaches the script, because SPEC-module-runtime's `Answer` carries no status;
  - `answer_invalid` → `error`;
  - `parameters_missing` → `error`;
  - `module_outcome`, with the SPEC-module-runtime outcome as its code (any outcome other than `ok`) → `error`.

  Codes are stored only if they match `[a-z][a-z0-9_.]{0,63}`. No free text from an answer is stored.
- Q7 — **Mapping statuses onto ADR 0020's display states** (contract draft C2.52; only unreachable, stale and pin mismatch are settled by ADRs).
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `unreachable` → unreachable;
  - `stale` → stale;
  - `refused` from `http.pin_mismatch` → alert (ADR 0029);
  - any other `refused`, `error` and `degraded` → warning;
  - `pending` → unknown;
  - `available` and `disabled` → no state of their own.
- Q8 — **How does the core know data is old while the source answers?** ADR 0020 defines stale but not how it is detected; the collector output has no data time. Options:
  - (a) an optional top-level `data_time` (RFC 3339 UTC) in the collector output, set by the script, plus an optional `stale_after` duration per collection in the manifest. The source × collection is `stale` when `collected_at − data_time > stale_after`;
  - (b) the manifest names one of its `timestamp` states as the data time, which gives one age per entity;
  - (c) no stale detection yet.

  Default: (a). It is one optional field and one optional key, names nothing from any service, and needs no per-entity rule. `schemas/collector-output.schema.json` gains the optional field. Without either, a collection is never stale. The age of the last successful read of a source that stops answering is a different thing: it is shown with `unreachable`, never as `stale`.
  Answer: (a). It is one optional field and one optional key, names nothing from any service, and needs no per-entity rule. `schemas/collector-output.schema.json` gains the optional field. Without either, a collection is never stale. The age of the last successful read of a source that stops answering is a different thing: it is shown with `unreachable`, never as `stale`. (default applied automatically)
- Q9 — **Interval.** The key, its grammar and its bounds (10 s to 7 d) are those of SPEC-module-runtime's Q27.
  Default: 15 min for a collection that declares no `interval` (the drafts' inventory cadence), and a per source × collection override, stored, with the same grammar and bounds and no screen.
  Answer: 15 min for a collection that declares no `interval` (the drafts' inventory cadence), and a per source × collection override, stored, with the same grammar and bounds and no screen. (default applied automatically)
- Q10 — **Scheduling rules.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - the first run happens when the source is enabled, then at T0 + k × interval;
  - at most one run in flight per source × collection, and a tick that falls during a run is dropped, not queued;
  - no retry and no backoff: the next tick is the retry;
  - a global cap of 8 concurrent sessions;
  - one session per run, which starts with `hello` and is also used for the script's `host.collect` requests;
  - a core deadline of 60 s per `collect` answer and 300 s per run, enforced by closing the session and ending the child process (ADR 0036 §10);
  - `collected_at` is the core's clock at the moment the answer to the collection's own request arrives.
- Q11 — **Launchers.**
  Default: only a local child-process launcher in this spec, with command, arguments, working directory and environment fixed by the source's configuration and an empty environment by default. SSH launchers, with host-key pinning (ADR 0011, ADR 0029), belong to the enrolment specification. Until then, only executors on the core's host are reachable in production: the http executor (ADR 0023) and a local shell executor.
  Answer: only a local child-process launcher in this spec, with command, arguments, working directory and environment fixed by the source's configuration and an empty environment by default. SSH launchers, with host-key pinning (ADR 0011, ADR 0029), belong to the enrolment specification. Until then, only executors on the core's host are reachable in production: the http executor (ADR 0023) and a local shell executor. (default applied automatically)
- Q12 — **Parameters of scheduled collections** (left open by SPEC-module-runtime).
  Default: each source stores values by parameter name, checked against the collection's typed declaration when they are saved (`parameters_invalid`) and again before each run. Missing values give `parameters_missing` (AC19). Where they come from at enrolment (for example the PBS `{node}`) is the enrolment specification's matter.
  Answer: each source stores values by parameter name, checked against the collection's typed declaration when they are saved (`parameters_invalid`) and again before each run. Missing values give `parameters_missing` (AC19). Where they come from at enrolment (for example the PBS `{node}`) is the enrolment specification's matter. (default applied automatically)
- Q13 — **Credentials.**
  Default: a `CredentialProvider` interface that returns the credential of a source for one request, in the shape of SPEC-http-executor Q10 (a). It is called only for `http` collections, its value is held for the duration of the request, and it is never stored, logged or included in a code (AC24). The vault implementation is out of scope, and tests use an arranged provider.
  Answer: a `CredentialProvider` interface that returns the credential of a source for one request, in the shape of SPEC-http-executor Q10 (a). It is called only for `http` collections, its value is held for the duration of the request, and it is never stored, logged or included in a code (AC24). The vault implementation is out of scope, and tests use an arranged provider. (default applied automatically)
- Q14 — **How much history?** The ADRs require series for measures (ADR 0012, ADR 0013, ADR 0014) and the last known state with its age (ADR 0020). None requires the change history of states, records or software items (contract draft C2.12 suggests keeping it). Options:
  - (a) measures as full series, everything else latest only, with `observed_at`, plus the history of runs;
  - (b) also keep every change of states, records and software items, with validity times.

  Default: (a), the least the ADRs require. (b) can be added without changing the write rules.
  Answer: (a), the least the ADRs require. (b) can be added without changing the write rules. (default applied automatically)
- Q15 — **Retention.**
  Default: nothing is deleted in this spec, neither series nor runs. A retention and downsampling policy is a later decision, recorded under Risks.
  Answer: nothing is deleted in this spec, neither series nor runs. A retention and downsampling policy is a later decision, recorded under Risks. (default applied automatically)
- Q16 — **What "no ambiguity" means for weak identifiers** (contract draft C2.6).
  Default: draft option (a), the one that follows ADR 0006 as written. An incoming entity merges on a weak identifier only if both hold:
  Answer: draft option (a), the one that follows ADR 0006 as written. An incoming entity merges on a weak identifier only if both hold: (default applied automatically)
  - exactly one existing entity of the same type carries that scheme and value;
  - no strong identifier of the same scheme conflicts between them.

  Every scheme outside ADR 0006's two strong ones is weak (SPEC-core-model-and-collector-output Q10).
- Q17 — **A strong identifier that matches two existing entities.** Options:
  - (a) merge them, since "a strong identifier is enough on its own to merge";
  - (b) refuse and flag a conflict for the user. This narrows ADR 0006 and would need a superseding ADR.

  Default: (a), with the risk recorded.
  Answer: (a), with the risk recorded. (default applied automatically)
- Q18 — **Recognising an entity across runs, including entities with no identifier.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - an entity with identifiers is matched through merging (Q16, Q17), so the same identifiers give the same entity;
  - an entity with no identifier is matched within its own source × collection by type and document `key`, otherwise by type and the exact name text;
  - an entity with no identifier, no key and no name gets a new entity on each run, and the previous such entities of that source × collection are marked absent (Q21).
- Q19 — **User corrections** ("the user only corrects them", ADR 0006).
  Default: in scope at the store level only. `same_as` and `not_same_as` between two entity ids are stored and win over automatic merging (contract draft §2.2). Making them through a screen or route is out of scope.
  Answer: in scope at the store level only. `same_as` and `not_same_as` between two entity ids are stored and win over automatic merging (contract draft §2.2). Making them through a screen or route is out of scope. (default applied automatically)
- Q20 — **Coverage of a merged entity** (left out of scope by SPEC-core-model-and-collector-output Q11).
  Default: each source's declared degree is kept, and the entity's degree is the highest of them in the order declared < seen from outside < module in read < module with roles.
  Answer: each source's declared degree is kept, and the entity's degree is the highest of them in the order declared < seen from outside < module in read < module with roles. (default applied automatically)
- Q21 — **An entity a successful run no longer reports.**
  Default: it stays stored, marked absent for that source since that run, with its last observations readable. It is never deleted automatically. A failed run marks nothing absent.
  Answer: it stays stored, marked absent for that source since that run, with its last observations readable. It is never deleted automatically. A failed run marks nothing absent. (default applied automatically)
- Q22 — **The hosting process.**
  Default: no `serve` subcommand and no configuration file in this spec. The scheduler is a library component with a real-clock driver (AC34). SPEC-login-and-local-accounts proposes the core's binary; starting the scheduler in it is in no spec yet.
  Answer: no `serve` subcommand and no configuration file in this spec. The scheduler is a library component with a real-clock driver (AC34). SPEC-login-and-local-accounts proposes the core's binary; starting the scheduler in it is in no spec yet. (default applied automatically)
- Q23 — **Vocabulary.**
  Default: no change to `docs/glossary.md` (decision files are untouched, AC38). The new terms are listed in `docs/collection-and-storage.md` as proposed, with their candidate source, for the maintainer to settle under ADR 0010.
  Answer: no change to `docs/glossary.md` (decision files are untouched, AC38). The new terms are listed in `docs/collection-and-storage.md` as proposed, with their candidate source, for the maintainer to settle under ADR 0010. (default applied automatically)
- Q25 — **How does the core add the target's address** (ADR 0040), given that the output contract has no field for it and no name is fixed in the core (ADR 0030)?
  Default: the convention of scope 13: the document-local keys `target` (an `equipment`) and `target_admin` (a `service`). A key is written by the module and is not a reported name, so no measure, state or dataset name enters the core. The alternative, a host function giving the address to scripts, was the option the maintainer did not take ("Le cœur l'ajoute"). The two keys are listed in `docs/collection-and-storage.md` and `docs/modules.md` as Portulan terms.
  Answer: the convention of scope 13: the document-local keys `target` (an `equipment`) and `target_admin` (a `service`). A key is written by the module and is not a reported name, so no measure, state or dataset name enters the core. The alternative, a host function giving the address to scripts, was the option the maintainer did not take ("Le cœur l'ajoute"). The two keys are listed in `docs/collection-and-storage.md` and `docs/modules.md` as Portulan terms. (default applied automatically)
- Q24 — **Intervals of modules built before this spec.**
  Answer: SPEC-module-runtime defines the `interval` key (its Q27), so the collector modules built before this spec already declare their intervals. This spec touches no file under `modules/**`.
