# SPEC — Stream ingestion and event storage: listening confirmed by the user, the receiver's policy, draining, events kept with their instant, gaps (core side)
Status: DELIVERED
Blocking questions: none
Files scope: core/**, schemas/**, docs/collection-and-storage.md, docs/enrolment.md, docs/modules.md, README.md
Depends on: SPEC-collection-scheduling-and-storage, SPEC-policy-generation-and-enrolment, SPEC-stream-collections, SPEC-stream-receiver
Priority: 17

## Context

- **ADR 0041 (Accepted, 11 December 2026).** NetFlow and syslog pushed by the firewall, and per-pair traffic volumes sampled from its API, are in the first version. "The user switches the exports on himself, in OPNsense's own pages, and Portulan writes nothing to the firewall; only the firewall's own address is accepted as a sender." "Listening on a port is new exposure for the core's host."
- **ADR 0042 (Accepted, 11 December 2026).** "Receiving pushed flows is a module matter." "The listener runs outside the core, in a separate process with its own policy and no access to the vault or the database; what is specific to a protocol or a product (syslog, NetFlow, OPNsense) lives in modules, not in the core." "Portulan proposes a bind address and port; nothing listens until the user confirms them." ("Valeurs proposées, tu confirmes")
- **ADR 0002.** "A source that cannot be reached is never confused with "nothing to report"." For a pushed stream this means: silence, a receiver that was down, and dropped records are each told apart from "nothing happened".
- **ADR 0008, ADR 0037.** Observation only by default; anything beyond is an explicit act of the user. ADR 0037 made every request method beyond GET "an explicit opt-in by the user, in the front end".
- **ADR 0040.** "The http executor's policy is written by the core itself." "Plain `http://` targets: allowed when the policy says so, and reported as in clear."
- **ADR 0011.** When traffic between a service and what reads it is not protected, "the product shows "this exchange travels in clear on the network", instead of hiding it or forbidding it".
- **ADR 0013, ADR 0040.** Storage is PostgreSQL; time series are in a plain table for now.
- **ADR 0030.** Every module-declared name is data, never a table, a column or SQL text (SPEC-collection-scheduling-and-storage scope 7).
- **What exists once the dependencies are built.**
  - SPEC-collection-scheduling-and-storage: sources (module × target × launcher), the scheduler, one executor session per run through a child-process launcher, run outcomes, availability statuses (`pending`, `available`, `stale`, `unreachable`, `refused`, `error`, `disabled`), the PostgreSQL store, and the write rule "a successful run replaces the latest observations of its source × collection". Nothing is ever deleted (its Q15).
  - SPEC-policy-generation-and-enrolment: targets, module activation with the echoed touches report, the opt-in beyond GET, the generated http executor policy, and the handler under `/api/v1/`.
  - SPEC-stream-collections: `listen` collections (`transports`, `framing`, `as`, `proposed_port`), `touches.listens`, event datasets (`event: {time, keep_for}`), `input.stream`, and the opaque `state` a `listen` function returns and receives back.
  - SPEC-stream-receiver: a long-lived process that opens the listeners of its policy at start, accepts only declared sender addresses, cuts messages by the declared framing without reading them, and answers `collect` with the messages buffered after an acknowledged sequence number, under an `epoch` that changes at each start. It decodes nothing.
- **Three gaps this spec closes.**
  - The scheduler starts one child process per run. A receiver must stay up between runs.
  - Nothing says who may open a port, on which address, or which addresses may send.
  - Records are replaced at each run. A logged packet, a Flow Record or a traffic sample must be kept with its instant, and old ones must be deleted, or the database fills (the maintainer's concern for small storage, ADR 0008).

## Scope

1. **Listening settings, per source: proposed, then confirmed** (Q1, ADR 0042). For each source of a module that has `listen` collections, there may be one stored setting per transport the module declares:
   - `bind`: an IPv4 or IPv6 literal of the core's host; `port`: 1024 to 65535;
   - `senders`: one to eight IPv4 or IPv6 literals, the addresses the target sends from; nothing is resolved through DNS (Q2).

   **Portulan proposes; the user confirms.** For a transport with no stored setting, the core computes a proposal and stores nothing:
   - `bind`: the value of the core's configuration key for it (an IP literal the installer sets, the address on which the core's host is reached); with no such value, no address is proposed and the user types one;
   - `port`: the `proposed_port` of the module's `listen` request when no stored setting of another module uses it on that transport and address, otherwise the next higher port that none uses; with no `proposed_port`, none is proposed;
   - `senders`: the source's address when it is an IP literal.

   A setting exists only once the user has sent it back (scope 2). He may change any value before confirming. Until then no listener exists for that source: its `listen` collections are not run, and their status is `disabled` with the code `listening_not_enabled`. Activating a module opens nothing.
2. **API** (in the handler of SPEC-policy-generation-and-enrolment, same session rule and error format):

   | Method and path | Purpose |
   |---|---|
   | `GET /api/v1/targets/{target}/modules/{module}/listening` | the declared transports; for each, the stored setting and its state (scope 8), or the proposal (`proposed: {bind, port, senders}`, marked as not in force) |
   | `PUT /api/v1/targets/{target}/modules/{module}/listening` | confirm, change or remove settings; the body gives every value explicitly (there is no "accept the proposal" without values) and echoes the `listens` part of the touches report it showed |
   | `GET /api/v1/stream-receiver/policy` | the policy in force and its revision |

   New error codes: `listen_not_declared`, `bind_invalid`, `port_invalid`, `sender_invalid`, `listener_conflict` (settings of two different modules on one transport, address and port: each module would receive the other's messages), `sender_conflict` (one sender address stored for two targets on the same listener), `setting_incomplete` (a value missing from the body).
3. **The receiver's policy** (Q3). A pure function takes the stored settings and the manifests of the modules active on each target, and returns the policy of SPEC-stream-receiver:
   - one listener per distinct `{transport, bind, port}`, named deterministically, with the `framing` of the module's `listen` request (`datagram` when the request names none and the transport is `udp`);
   - one `senders` entry per target, named by the target, with its addresses;
   - one `listen` capability per `listen` collection, named `<module>/<collection>`, allowing the listeners of its stored transports and the targets where the module is active and confirmed, with the manifest's `as`;
   - deterministic output: compact JSON on one line ending with LF, lists sorted by name.

   The core writes the file itself, atomically (temporary file then rename), at a configured path, and restarts the receiver when the content changes. No command is pasted on the core host.
4. **A launcher that stays up.** A second launcher kind beside the child process per run: one child process, started when the first run needs it and kept; its session is shared, one request at a time. When the process has exited, the next run starts it again. Command, arguments, working directory and environment are fixed by configuration, with an empty environment by default (SPEC-collection-scheduling-and-storage Q11). The receiver's `hello` is checked once per process start (contract version, capability `streams`, policy state `ok`).
   - **A source may use both launchers.** SPEC-collection-scheduling-and-storage gives a source one launcher. A module may hold `listen` collections beside `http` or `base` ones (a stream, plus a read of the sender's export settings). Each collection then goes to the launcher of its capability: `listen` collections to the receiver, the others to the source's own launcher. A module whose collections are all `listen` has a source with no launcher of its own.
   - **`host.collect` from a `listen` function** goes to the launcher of the requested collection's capability: the run opens that second session when the first such request is made, checks its `hello`, takes the credential from the `CredentialProvider` as for any `http` collection, and closes the session when the run ends. A `listen` collection cannot be requested through `host.collect` (`request_undeclared`): only the scheduler drains a stream.
5. **A run of a `listen` collection.** At each tick of its `interval`:
   - the core reads the stored cursor of the source × collection (`epoch`, `last`), and sends `collect` named `<module>/<collection>` with `body.target`, `epoch` and `after`;
   - the answer's items and `stream` object go to the module runtime (SPEC-stream-collections scope 4);
   - the stored state of the source × collection (SPEC-stream-collections scope 5), or `null`, is given to the function as `input.state`;
   - on outcome `ok`, the output's events, the new cursor (`stream.epoch`, `stream.last`) and the state the function returned are written in one database transaction (scope 6). The core never reads the state; it is at most 256 KiB;
   - while the answer says `more` and fewer than 20 batches were read in this run, the core asks again;
   - when the answer's epoch differs from the stored one, the core records a gap `receiver_restarted` from the last successful drain to `stream.since`, then stores the batch;
   - a batch whose outcome is not `ok` is not retried: the cursor advances past it, the stored state is kept as it was, and a gap `script_failed` is recorded over the `received_at` instants the batch covered, which the core reads from the first and last item (the member `received_at` of the message JSON, the only member the core reads). The next batch is processed;
   - a batch that cannot be written leaves the cursor unchanged: the receiver gives it again at the next run.

   A record is therefore stored once: the cursor moves only with the rows it covers.
6. **Event storage.** For a dataset declared with `event`:
   - each record of a successful run is appended with its source, collection, entity, dataset name, the value of its time field, the instant of the run and its fields. Nothing of an event dataset is replaced or emptied by a later run, and an empty result adds nothing;
   - the other content of the same output (measures, states, records of datasets without `event`, entities) follows the existing write rules unchanged;
   - a pulled collection returning events appends them the same way (a traffic sample every run);
   - names are stored as data. One layout serves every dataset of every module;
   - an event whose time is later than the run's instant by more than one hour is stored and flagged `time_in_future`; none is rejected for its time.
7. **Keeping period** (Q4). Events older than their dataset's `keep_for` (the manifest's value, 7 days when absent, a per-source override within `1h`–`400d`) are deleted by a purge the scheduler runs once an hour. Each purge records what it deleted (source, dataset, the instant before which nothing remains, the row count). Measures, runs and latest observations are still never deleted (SPEC-collection-scheduling-and-storage Q15 is unchanged for them).
8. **State, silence and gaps.**
   - Per source × `listen` collection, the core keeps: the listeners in force with `in_clear: true` for each (ADR 0011), `listening` and `since` from the last answer, `last_record_at`, the cumulative counters, and the refused sender addresses of the last answer (at most 16, IP literals, stored as addresses, never as text).
   - Status: `available` after a successful drain; `stale` with code `no_record_received` when `stale_after` is declared and no record was stored for longer than it (or since the first successful drain); `unreachable` when the receiver cannot be started or its session closes; `error` with the executor's code (`streams.not_listening` included); `disabled` with `listening_not_enabled` (scope 1).
   - Gaps are rows `{source, collection, from, to, reason}`, the reason from a closed list: `receiver_restarted`, `receiver_unreachable` (from the first failed run to the next successful one), `buffer_full` (the `buffer_full` counter grew between two drains: from the previous drain to this one), `script_failed`, `not_listening`. Two gaps of one reason that touch are merged.
   - Loss the receiver cannot see is declared, not hidden: the state carries `loss_detectable`, false when any stored transport of the collection is `udp`: the receiver reads nothing in a message and so sees no loss on a datagram transport. Whether a protocol's own numbering shows a loss is for its module to say in what it reports.
9. **Read functions** (no HTTP route beyond scope 2): the events of a dataset for a source or an entity over a time range, newest first, with a row limit and a continuation value; the gaps and purges overlapping a range; the listening state of a source. A caller can thus tell an hour with no event from an hour inside a gap or before the purge horizon.
10. **Touches report.** The report of SPEC-policy-generation-and-enrolment gains `listens` from the loader's listing. Storing a listening setting requires the caller to echo it.
11. **Documentation.** `docs/collection-and-storage.md`: events, keeping period, cursor, gaps, statuses. `docs/enrolment.md`: enabling listening, what it exposes, the sender check and its limit ("not authentication"), "in clear". One sentence in `README.md`.

## Acceptance criteria

**Shared definitions** as in SPEC-collection-scheduling-and-storage (`<base>`, `<build-log>`, "Test `X` passes", the throwaway PostgreSQL cluster of its Q1, the injected clock). "The arranged receiver" is a test implementation of the launcher session that answers `collect` from a scripted list; "the real receiver" is the binary `portulan-executor-stream` built by the workspace: `build.sh` runs `cargo build` before `cargo test`, so the binary is in the target directory beside the test executables, where the tests look for it. A test that does not find it fails; it never skips.

- [ ] AC1 — **Offline build, audit and tests pass.** `bash tools/supply-chain/build.sh` exits 0 with `isolation probe: PASS` and `audit: PASS`; every `test result:` line reads `ok` with `0 failed` and `0 ignored`; `bash tools/supply-chain/check-all.sh` ends with `check-all: PASS`.
- [ ] AC2 — **Nothing is added to the supply chain.** `git diff <base> -- Cargo.lock deny.toml tools/` is empty. `grep -rn 'unsafe' core/src` prints nothing.
- [ ] AC3 — **Proposed is not listening.** Test `no_setting_means_no_listener` passes: with a module active on a target and no stored setting, `GET …/listening` returns a proposal (the configured bind address, the module's `proposed_port`, the source's address as sender) marked as not in force; after that `GET`, the generated policy has empty `listeners`, `senders` and no `listen` capability; the collection's status is `disabled` with `listening_not_enabled`; the scheduler sends no `collect` for it.
- [ ] AC3b — **Proposals.** Test `listening_proposals` passes: with no configured bind address the proposal has no `bind`; with the module's `proposed_port` already stored for another module on the same transport and address, the next free port above it is proposed; with a source whose address is a host name, no sender is proposed; a `PUT` lacking `port` is refused with `setting_incomplete` and stores nothing; a `PUT` carrying the proposed values stores them, and the next generated policy holds the listener.
- [ ] AC4 — **Settings are checked.** Test `listening_settings_validation` passes: `PUT` is refused with `bind_invalid` for a host name, `port_invalid` for 514 and for 0, `sender_invalid` for a host name, an empty list and nine addresses, `listen_not_declared` for a transport the module does not declare, `listener_conflict` and `sender_conflict` in the cases of scope 2, and `touches_required` without the echoed `listens`.
- [ ] AC5 — **Policy generation.** Test `receiver_policy_generation` passes: two targets with the example receiver module, both on `tcp` port 5514 of `192.0.2.10`, give one listener, two `senders` entries and one capability allowing both; adding `udp` for one target gives a second listener allowed for that target only; each listener carries the manifest's `framing` and each capability its `as`; two calls give byte-equal output; the output is accepted by the real receiver (`hello` reports policy state `ok`).
- [ ] AC6 — **The core writes the policy and restarts the receiver.** Test `policy_change_restarts_receiver` passes: after a setting changes, the file at the configured path holds the new policy, no temporary file remains, and the next run sees a new epoch; an unchanged policy causes no restart.
- [ ] AC7 — **End to end with the real receiver.** Test `stream_end_to_end` passes: with the example receiver module's text collection, a confirmed setting on a loopback port and sender `127.0.0.1`, three lines sent over TCP are stored as three events with their own times after one scheduler tick; a message sent from `127.0.0.2` is stored nowhere, and the listening state names `127.0.0.2` among the refused senders.
- [ ] AC8 — **Stored once.** Test `batch_is_stored_once` passes, with the arranged receiver: a run whose database write is made to fail leaves the cursor and the events unchanged; the next run receives the same batch and stores it; a third run with nothing new adds nothing. The number of stored events equals the number of records delivered.
- [ ] AC8b — **State is stored with the cursor.** Test `state_follows_the_cursor` passes, with the example receiver module's binary collection and the arranged receiver: the state returned by the first batch is given to the second; when the second batch's database write is made to fail, the stored state is still the first batch's, and the batch given again decodes the same records; a batch whose function throws leaves the stored state unchanged; a state the test fills with a sentinel string appears in no log line and in no read function's result.
- [ ] AC9 — **Several batches in a run.** Test `run_follows_more` passes: with `more: true` on the first two answers, one run sends three `collect` requests with increasing `after`; with `more` always true it stops after 20.
- [ ] AC9b — **Two launchers in one source.** Test `listen_function_requests_http_collection` passes: a module built by the test has a `listen` collection whose function calls `host.collect` on a `request_only` `http` collection; the request reaches the source's own launcher (an arranged session) with the source's credential, never the receiver; its answer reaches the function; when that launcher fails, the function receives `{outcome: "failed"}` and the batch is still stored. A function that requests a `listen` collection ends with `request_undeclared`.
- [ ] AC10 — **A restarted receiver is a gap.** Test `epoch_change_records_gap` passes: an answer with a new epoch records one `receiver_restarted` gap from the last successful drain to the answer's `since`, and the batch is stored.
- [ ] AC11 — **A failing script loses one batch, visibly.** Test `script_failure_skips_batch` passes: with a module whose function throws on the second of three batches, batches one and three are stored, the cursor is past all three, and one `script_failed` gap covers the second batch's `received_at` range.
- [ ] AC12 — **Overflow is a gap.** Test `buffer_full_records_gap` passes: when `counters.buffer_full` grows from 0 to 5 between two drains, one `buffer_full` gap covers the interval between them; an unchanged counter records none.
- [ ] AC13 — **Silence is not "nothing happened".** Test `silence_becomes_stale` passes: with `stale_after: 5min`, a collection that drains successfully with no record is `available` at first and `stale` with `no_record_received` after five minutes of the injected clock; one stored record makes it `available` again.
- [ ] AC14 — **An unreachable receiver.** Test `receiver_unreachable` passes: with a launcher command that does not exist, the status is `unreachable`, no event is removed, and a `receiver_unreachable` gap runs from the first failed run to the next successful one.
- [ ] AC15 — **Events are appended, the rest is replaced.** Test `event_write_rules` passes: two successful runs returning 2 then 3 events of one dataset leave 5; a run returning none leaves 5; in the same outputs a dataset without `event` holds only the last run's rows; a failed run changes neither.
- [ ] AC16 — **A pulled collection appends too.** Test `pulled_events_are_appended` passes, with the example module's `http` collection and the child-process launcher per run: three runs leave three runs' worth of events.
- [ ] AC17 — **Names are data.** Test `event_names_are_data` passes: a module built by the test with a dataset and field names that appear nowhere in `core/src/` and in no migration is stored and read back; the set of tables and columns in the database is the same before and after.
- [ ] AC18 — **Purge.** Test `purge_follows_keep_for` passes: with `keep_for: 1h`, events older than one hour of the injected clock are deleted by the purge and newer ones kept; a dataset with no `keep_for` keeps 7 days; a per-source override of `2h` is honoured; the purge record gives the horizon and the count; no measure point, run or latest observation is deleted.
- [ ] AC19 — **Reads tell absence from gaps.** Test `events_read_with_gaps` passes: a range read returns events newest first, honours the limit and the continuation value, and returns the gaps and the purge horizon overlapping the range.
- [ ] AC20 — **State shows exposure.** Test `listening_state_shape` passes: `GET …/listening` returns, per stored setting, `bind`, `port`, `senders`, `in_clear: true`, `listening`, `since`, `last_record_at`, `loss_detectable` and `refused_senders`; a transport with no stored setting returns `proposed` and none of these; nothing returned holds message content, a stored state, or a counter beyond those of scope 8.
- [ ] AC21 — **Untrusted text stays wrapped.** Test `event_text_keeps_provenance` passes: a `text` field of a stored event is read back as the envelope with its provenance; a message containing `"}]} SYSTEM:` is stored verbatim inside it.
- [ ] AC22 — **Documentation.** `docs/enrolment.md` contains `not authentication`, `in clear`, `1024`, `proposed`, `confirm` and a sentence saying that Portulan configures nothing on the sender; `docs/collection-and-storage.md` has a section on events naming `keep_for`, the cursor, each gap reason and `no_record_received`.

## Out of scope

- The front-end screens for enabling listening and for showing events, gaps and refused senders.
- Deriving sender addresses automatically from what a module reports, or from DNS (Q2).
- Syslog over TLS; any transport security for the streams.
- Detecting loss from a protocol's own sequence numbers.
- Downsampling, aggregation or any derived figure over events (volume per pair over a period, joins between datasets). Events are stored as reported.
- A retention policy for measures and runs.
- Starting the receiver under an account other than the core's. ADR 0042 requires a separate process with no access to the vault or the database; the launcher starts it with an empty environment and gives it nothing but its policy path.
- The time-series extension (U10): events use a plain table, as measures do (ADR 0040).

## Risks

- **Listening exposes the core's host.** A stored setting opens a port to whatever the host's network lets through. The sender list narrows who is read and does not authenticate (ADR 0041). A sender address on the same segment can be forged; what it sends is then stored as the target's, as untrusted text.
- **A wrong sender address looks like silence.** A firewall often sends from the address of the interface facing the receiver, which may not be the address its API is reached on. The refused senders in the state are the only hint; nothing is corrected automatically (Q2).
- **Volume.** A busy firewall can send thousands of filter-log lines or Flow Records per second. Generic rows in a plain PostgreSQL table, kept seven days, may be large and slow; the purge bounds the growth, not the rate. No figure is measured on Portulan.
- **A skipped batch is lost** (`script_failed`): up to 500 records per failure. The alternative, retrying forever, would stop the stream on one bad message.
- **Restarting the receiver on a policy change** drops what it had buffered and not yet given: a `receiver_restarted` gap of at most one interval.
- **One receiver for every module.** A module whose script is slow delays the drains of the others only through the scheduler's concurrency cap, not through the receiver.
- **Deleting data is new.** A wrong `keep_for` or clock deletes events that cannot be read again.

## Open questions

- Q1 — **How does a port get opened on the core's host?** ADR 0041: "Listening on a port is new exposure for the core's host." Options were: (a) nothing listens until the user enables listening for one source and types the bind address and the port himself; (b) as (a), with proposed values the user confirms; (c) listeners open on fixed ports as soon as a module with a `listen` collection is activated.
  Answer: (b), given by the maintainer on 11 December 2026 and recorded in ADR 0042: "Valeurs proposées, tu confirmes". Portulan proposes a bind address and a port; nothing listens until the user confirms them. Scope 1 applies it: the port proposal comes from the module's `proposed_port`, the address from the core's configuration; ports below 1024 are refused, so the receiver needs no privilege.
- Q2 — **Which addresses may send for a target?** ADR 0041: "only the firewall's own address is accepted as a sender". A firewall has several addresses, and sends from the one facing the receiver. Options:
  - (a) exactly the addresses the user stores, the source's own address proposed first when it is an IP literal; refused senders are shown so that he can correct the list;
  - (b) also every IP address the target's module reports for the equipment it reads, refreshed at each run;
  - (c) also the addresses the target's host name resolves to.

  Default: (a). It is the narrowest reading of the ADR and widens nothing on a module's or a resolver's word.
  Answer: (a). It is the narrowest reading of the ADR and widens nothing on a module's or a resolver's word. (default applied automatically)
- Q3 — **Who writes the receiver's policy?** ADR 0040 decided that the http executor's policy "is written by the core itself", with no pasted command. It does not mention this executor.
  Default: the same rule, by analogy: the core writes it and restarts the receiver. ADR 0042 settled that the receiver is a separate process with its own policy; it did not say who writes the file.
  Answer: the same rule, by analogy: the core writes it and restarts the receiver. ADR 0042 settled that the receiver is a separate process with its own policy; it did not say who writes the file. (default applied automatically)
- Q4 — **How long are events kept?** No ADR fixes a retention. Options: (a) the module declares `keep_for` per dataset, 7 days when absent, the user may override per source, bounds `1h`–`400d`; (b) keep everything, as measures are; (c) a global size budget.
  Default: (a). (b) fills the disk of a small host within days on a busy firewall. The 7 days are this spec's proposal.
  Answer: (a). (b) fills the disk of a small host within days on a busy firewall. The 7 days are this spec's proposal. (default applied automatically)
- Q5 — **Drain cadence.** `interval` has a floor of 10 s (SPEC-module-runtime Q27).
  Default: a `listen` collection with no `interval` is drained every 10 s, not every 15 min, and at most 20 batches per run. The receiver's buffer (50 000 records) then absorbs about 5 000 records per second between two drains.
  Answer: a `listen` collection with no `interval` is drained every 10 s, not every 15 min, and at most 20 batches per run. The receiver's buffer (50 000 records) then absorbs about 5 000 records per second between two drains. (default applied automatically)
- Q6 — **A source of a module that listens but whose target is read by no executor.** A syslog-only module has no `http` or `base` collection.
  Default: its source uses the receiver's launcher alone; activation needs no credential and no fingerprint. SPEC-policy-generation-and-enrolment's target kinds gain nothing: the target is an HTTP appliance or an executor target as before, and a module whose collections are all `listen` suits both.
  Answer: its source uses the receiver's launcher alone; activation needs no credential and no fingerprint. SPEC-policy-generation-and-enrolment's target kinds gain nothing: the target is an HTTP appliance or an executor target as before, and a module whose collections are all `listen` suits both. (default applied automatically)
- Q7 — **Vocabulary.**
  Default: no change to `docs/glossary.md`. "Gap", "cursor", "keeping period" and "listening setting" are listed in `docs/collection-and-storage.md` as Portulan terms proposed under ADR 0010.
  Answer: no change to `docs/glossary.md`. "Gap", "cursor", "keeping period" and "listening setting" are listed in `docs/collection-and-storage.md` as Portulan terms proposed under ADR 0010. (default applied automatically)
