# Collection, availability and storage

The core runs the collections that modules declare, keeps the availability of every source, and stores what comes back in PostgreSQL (ADR 0013). This page says what a source is, how a run goes, which words describe how it ended, and how the results are stored and merged. It follows SPEC-collection-scheduling-and-storage. There is no route and no screen for any of it yet: it is a Rust API.

## Sources

A source is one active module reading one target through one executor launcher. A source holds:

- the module name;
- a target name, a plain string that the user writes. It matches `[A-Za-z0-9._-]{1,64}`, the form that the `http` executor gives the targets of its policy (EH-2). Creating a source with any other name is refused with `target_invalid`;
- the target's address, optional: the host name or IP literal that the launcher reaches and, for a target read over HTTP, its base URL;
- a launcher: a local child process, with its command, arguments, environment and working directory fixed by the source's configuration and never by module content. The environment is empty unless the configuration lists variables;
- parameter values for the collections, checked against the module's typed declaration when they are saved (`parameters_invalid`) and again before each run;
- an optional interval per collection;
- an enabled flag.

Availability is kept per source and collection. One unreachable target never marks another source unavailable.

### The target's address

A script does not know the address of its target, so the core adds it (ADR 0040), through two document-local entity keys. They are Portulan terms, proposed: a key is written by the module and is not a reported name, so no measure, state or dataset name enters the core.

- `target`: an `equipment` entity with this key is the equipment the source reads. When the source has an address, the core adds one identifier to it, `ip_address` when the address parses as an IPv4 or IPv6 literal and `hostname` otherwise. It is a weak identifier like any other, recorded as added by the core. The `target` entities of one source are one entity, whichever collection reported them and even when a document carries no identifier.
- `target_admin`: a `service` entity with this key is the service served at the address the source reads. When the source has a base URL, the core stores it as the service's discovered administration address.

The keys have no effect on an entity of another type, and the core reads no other key. A source with no address adds nothing.

## Intervals

The scheduler reads the optional `interval` and `stale_after` keys of each collection (see [`modules.md`](modules.md)). A collection that declares no `interval` runs every 15 minutes. A source may override the interval of one collection, with the same grammar and bounds, 10 s to 7 d. An override outside them is refused with `interval_invalid`, and the value in force stays.

The scheduler:

- runs every collection that is not `request_only`, for each enabled source of an active module that the loader accepted. The first run happens when the source is enabled, then at T0 + k × interval, so a run does not drift by its own duration;
- never runs a source and collection twice at once. A tick that falls during a run is dropped, not queued;
- keeps at most 8 sessions open at once;
- never retries and never backs off: the next tick is the retry;
- runs against an injected clock. A real-clock driver ticks until it is stopped, and closes every session and child process when it stops.

## Runs and outcomes

A run of a source and collection:

1. opens one executor session through the launcher;
2. reads the `hello` that the executor writes first (ADR 0036) and checks the contract version, the capability the collection needs (`http`, and `streams` for a stream read) and the policy state. The identity it states, name, version, implementation and policy digest, is stored for the source (ADR 0011);
3. sends `collect` with the name `<module>/<collection>` and the typed parameters. For the `http` capability it adds the target's name in the body member `target`, as the `http` executor requires (EH-2), and, for this request only, the credential that a `CredentialProvider` returns (ADR 0023). It sends nothing from the manifest: no command, path or script text (ADR 0017);
4. enforces the core's deadline: 60 s for an answer and 300 s for the run, by closing the session and ending the child process;
5. hands the answer to the module runtime, with the same session for the script's `host.collect` requests (ADR 0032);
6. ends in one outcome from a closed list, with an optional code. A code is stored only if it matches `[a-z][a-z0-9_.]{0,63}`. No free text from an answer is stored.

The credential is held for the duration of the request. It is never stored, logged or put in a code.

Open point, pending the maintainer's decision: the core sends an integer parameter as a JSON integer, as the specification's AC22 states, while the executor wire profile (EB-30, EB-32) states integers as digit strings. The code sends JSON integers until the maintainer settles which rule holds.

### Run outcomes

- `ok`: `available`, or `stale` when the data is old.
- `launch_failed`: the session could not be opened. `unreachable`.
- `session_closed`: the executor closed the session before answering. `unreachable`.
- `core_deadline`: no answer before the core's deadline. `unreachable`.
- `executor_error`: an `error` answer. Its code `http.connect_failed` gives `unreachable`; `http.pin_mismatch` and `http.tls_failed` give `refused`; any other code gives `error`.
- `executor_refused`: a `refused` answer, whatever its code. `refused`.
- `executor_unsuitable`: the `hello` does not suit the collection. The codes are `contract_version`, `capability_missing` and `policy_state`. `error`.
- `http_status_not_success`: a `collected` answer whose `http_status` is outside 200 to 299. 401 and 403 give `refused`; any other status gives `error`. The answer never reaches the script.
- `answer_invalid`: a line that breaks the frame of ADR 0036, or a code outside the grammar. `error`.
- `parameters_missing`: the source does not supply the declared parameters. No session is opened. `error`.
- `module_outcome`: the module runtime ended in an outcome other than `ok`, which is the code. `error`.

### Core codes

The codes that the core writes itself, beside the codes of an executor's answers and the outcomes of the module runtime:

- `contract_version`: the `hello` does not list the contract version `0.1`.
- `capability_missing`: the executor lacks a capability that the collection needs.
- `policy_state`: the executor's policy is `missing` or `invalid`.
- `data_time_in_future`: the output's `data_time` is later than the instant the answer arrived.
- `interval_invalid`: an interval override outside the grammar or the bounds.
- `parameters_invalid`: a parameter value that the collection's declaration refuses.
- `schema_too_new`: the database was written by a newer core.
- `listening_not_enabled`: a collection that listens has no listening setting that the user confirmed, so it does not run. Its status is `disabled`.
- `no_record_received`: a collection that listens declares `stale_after` and no record was stored for longer than it. Its status is `stale`.
- `storage_failed`: the database refused the write of a batch. The run ends in `module_outcome`, the cursor stays where it was, and the receiver gives the batch again.

## Availability

### Statuses

The status of one source and collection:

- `pending`: it never ran. Display state: unknown.
- `available`: the last run succeeded. No state of its own.
- `stale`: the source answers, but its data is old (see below). Display state: stale.
- `unreachable`: the target could not be reached. Display state: unreachable.
- `refused`: the executor or the target refused. Display state: warning, and alert for `http.pin_mismatch` (ADR 0029).
- `error`: any other failure. Display state: warning.
- `disabled`: the source is disabled; its stored data is unchanged. No state of its own.

### Source statuses

The status of a source is derived from the collections that have run:

- `disabled`: the source is disabled.
- `pending`: every collection is pending.
- `available`: every collection that has run is `available`.
- `stale`: the worst of them is `stale`.
- `unreachable`: every collection that has run is `unreachable`.
- `degraded`: any other mix. Display state: warning.

The availability of a module is its listing state (`loaded` or `refused`), its activation (`active` or `inactive`) and the worst display state of its sources, by the order of ADR 0020.

For each source and collection the store keeps `last_attempt`, `last_success`, the last outcome and its code. A source that cannot be reached shows its last known data with its age, the time since `last_success`: it is never "nothing to report". A successful run with no row empties the rows, and its status is `available`.

## Stale data

A source can answer with old data. The module reports, when it knows it, a top-level `data_time` in its output, and the collection declares `stale_after` in its manifest. A run is `stale` when the instant the answer arrived minus `data_time` is more than `stale_after`. A collection with no `stale_after`, or an output with no `data_time`, is never stale. A `data_time` later than the instant the answer arrived ends the run in `error`, with the code `data_time_in_future`. Staleness is never derived from a failed run: the age of the last successful read of a source that stops answering is shown with `unreachable`.

## Storage

The store is opened from a PostgreSQL connection string and applies versioned SQL migrations (`core/migrations/`, in file-name order) when it opens. A second open applies none. A database whose recorded version is higher than the highest this core knows is refused with `schema_too_new`, and its tables are left as they are. Tables live in one schema, named by the caller.

It holds:

- sources, their parameters, their interval overrides and the executor identity from the last valid `hello` of the source's own executor (the identity that the stream receiver declares is kept apart, in the stream state of each collection that listens);
- the history of runs and the current availability;
- entities, with an id that the core assigns, their type, the degree of coverage each source declared and their identifiers with the source that reported them;
- measures as a time series in canonical units (ADR 0028), in a plain table indexed by entity, name, component and time. This is a temporary departure from ADR 0013, accepted by the maintainer on 10 December 2026 until the choice of a time-series extension is settled;
- states, records, software items, links and `not_provided`: the latest observation of each entity, source and collection, with `observed_at`.

Every name that a module declares, a measure, a state, a word, a dataset, a field, a link type or an identifier scheme, is a value in a row. It is never a table, a column or SQL text. Untrusted text is stored verbatim with its provenance and is never put into SQL text.

A successful run replaces the latest observations of its source and collection. A failed run changes only the availability and the history: it never removes or replaces data. An entity that a successful run no longer reports stays stored, marked absent for that source since that run, with its last observations readable. Nothing is deleted automatically, except the events that are older than their keeping period (see "Events and pushed streams").

## History

Measures are kept in full. States, records and software items keep only their latest value, with `observed_at`. The history of runs is kept. No retention or downsampling is applied: that is a later decision.

## Merging

- A strong identifier (`machine_id`, `serial_number`) merges two entities of the same type on its own.
- A weak identifier merges only if exactly one existing entity of the type carries that scheme and value, and no strong identifier of the incoming entity conflicts with it. Every scheme beyond the two strong ones is weak.
- Entities of different types never merge.
- A strong identifier that matches two existing entities merges them. This is a recorded risk.
- An entity with identifiers is recognised across runs through merging. An entity with none is matched within its own source and collection by type and document key, otherwise by type and the exact name text. An entity with no identifier, no key and no name is new on each run, and the previous such entities of that source and collection are marked absent.
- A user's correction, `same_as` or `not_same_as` between two entity ids, is stored, persists and wins over automatic merging. There is no route or screen for it yet.
- Each source's declared degree of coverage is kept. The degree of the entity is the highest of them, in the order declared, seen from outside, module in read, module with roles.
- Links are resolved from document-local keys to core entity ids. A later successful run without a link removes it from the source's current links.

## Events and pushed streams

A dataset that a module declares with `event: {time, keep_for}` holds events: each record has its own instant, which is the value of its `time` field. A device may also push its messages to the host of the core, to a receiver that holds them until the core reads them (ADR 0041, ADR 0042). The rules of listening are in [`enrolment.md`](enrolment.md), "Listening for pushed streams".

### Events

- Each record of an event dataset is appended with its source, collection, entity, dataset name, the value of its `time` field, the instant of the run and its fields. A later run replaces and empties nothing of it, and a run that returns no event adds none. This holds for a collection that listens and for a pulled collection that returns events, such as a sample of traffic.
- The other content of the same output, measures, states, records of datasets with no `event`, and entities, follows the rules of "Storage" unchanged.
- Dataset and field names are values in rows. One layout serves every dataset of every module. An untrusted text keeps its provenance inside the stored fields.
- An event whose time is later than the instant of the run by more than one hour is stored and flagged `time_in_future`. None is refused for its time.
- **Keeping period.** Events older than the `keep_for` of their dataset are deleted by a purge that the scheduler runs once an hour. `keep_for` is the manifest's value, 7 days when the manifest gives none, and the user may override it for one source from 1 hour to 400 days (`keep_for_invalid` otherwise). Each purge that deleted rows records the source, the dataset, the instant before which nothing remains, and the number of rows. Measures, runs and the latest observations are never deleted.

### The cursor and a batch

For each source and collection that listens the core stores a cursor: the `epoch` of the receiver and the number of the last message it stored, the `last`. At each run it asks the receiver for what follows the cursor, hands the items and the `stream` object to the module's function, and writes the rows of the batch, the new cursor and the state that the function returned in one database transaction. A record is therefore stored once: the cursor moves only with the rows it covers. A batch that cannot be written leaves the cursor as it was, and the receiver gives it again at the next run (`storage_failed`). While the receiver says `more`, the core asks again, up to 20 batches in one run. The state that the function keeps between batches is opaque to the core, at most 256 KiB, and is never returned by any read function. A batch whose outcome is not `ok` is not retried: the cursor moves past it and the state is kept as it was.

### Gaps

A gap is a stretch of time, for one source and collection, in which records may be missing. It has a reason from a closed list. Two gaps of one reason that touch are merged.

- `receiver_restarted`: the `epoch` of the answer differs from the stored one. What the receiver held, and what came while it was down, is lost. The gap runs from the last successful drain to the instant the new receiver process began to listen (the `since` of the answer's `stream` object): what it received since then is in the batch.
- `receiver_unreachable`: the receiver could not be started or its session closed. The gap runs from the first failed run to the next successful one.
- `buffer_full`: the `buffer_full` counter of the receiver grew between two drains. The gap runs from the previous drain to this one.
- `script_failed`: the function failed on a batch, which was skipped. The gap covers the `received_at` instants of its first and last item.
- `not_listening`: nothing was listening for the collection. Either the user removed the setting, and the gap runs from the last drain to the instant the core noticed; or the receiver said so, with an answer `listening: false` or the error `streams.not_listening`, and the gap runs from the first such answer to the next answer that is listening. While it lasts, the gap ends at the latest answer, so that a read sees it.

Loss that the receiver cannot see is declared, not hidden: the state of a collection carries `loss_detectable`, false when any stored transport of the collection is `udp`.

### Silence and status

A collection that listens is `available` after a successful drain. It is `stale` with the code `no_record_received` when it declares `stale_after` and no record was stored for longer than that, counted from the last stored record or from the first successful drain, whichever is later. It is `unreachable` when the receiver cannot be started or its session closes, `error` with the code of the receiver (`streams.not_listening` included), and `disabled` with `listening_not_enabled` until the user has confirmed a setting. The interval of a collection that listens is 10 seconds when neither the manifest nor the source gives one.

### What is read back

There is no route beyond those of `enrolment.md`. The store gives: the events of a dataset for a source or an entity over a time range, newest first, with a row limit and a continuation value; the gaps and the purges that overlap a range; and the listening state of a source (the listeners in force, always `in_clear`, `listening` and `since` from the last answer, `last_record_at`, `loss_detectable`, and at most 16 refused sender addresses). A caller can thus tell an hour with no event from an hour inside a gap or before the purge horizon. No read function returns a message, or the state of a function.

## Running the storage tests

The storage tests need a PostgreSQL server. `bash tools/supply-chain/build.sh` runs them in the offline build container. The image installs the distribution's PostgreSQL server and `libnss-wrapper` (see [`supply-chain.md`](supply-chain.md), "The test server"). The test program starts a throwaway cluster in `/tmp` on a Unix socket, as the container's non-root user, and removes it when it ends. No test passes without a server: one that cannot reach it fails.

Outside the container, install a PostgreSQL server (the programs `initdb` and `postgres` must be under `/usr/lib/postgresql/<major>/bin`) and run `cargo test -p portulan-core --test storage`.

## Proposed terms

These words are new. They are proposed, with the source they would come from, for the maintainer to settle under ADR 0010. `docs/glossary.md` is unchanged.

| Term | Meaning here | Candidate source |
|---|---|---|
| source | one module reading one target through one launcher | the most common usage in open-source monitoring tools |
| launcher | what opens a byte-stream session to an executor | Portulan term |
| session | one open connection to an executor | RFC 4254 (SSH connection) |
| run | one execution of a collection for a source | the most common usage in open-source schedulers |
| run outcome | how a run ended | Portulan term |
| `target`, `target_admin` | the two document keys through which the core adds the target's address | Portulan terms |
| `data_time` | when the data itself was produced | the most common usage in open-source monitoring tools |
| absent | an entity that a successful run no longer reports | Portulan term |
| gap | a stretch of time in which records of a source and collection may be missing, with its reason | Portulan term |
| cursor | the epoch and the number of the last message of a receiver that the core stored | Portulan term |
| keeping period | how long an event is kept before the purge deletes it (`keep_for`) | Portulan term |
| listening setting | what the user confirmed for one transport of a module on a target: bind address, port and sender addresses | Portulan term |
