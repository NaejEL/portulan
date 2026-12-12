# SPEC — Stream collections: a module declares the pushed streams it expects and decodes them itself; datasets of events; state kept between batches
Status: DELIVERED
Blocking questions: none
Files scope: core/**, schemas/**, docs/modules.md
Depends on: SPEC-module-runtime, SPEC-core-model-and-collector-output, SPEC-stream-receiver
Priority: 15

## Context

- **ADR 0041 (Accepted, 11 December 2026).** "The receiver is generic: a module declares the flows it expects, and the core names no protocol of a service." The first version also samples per-pair traffic volumes from the firewall's API.
- **ADR 0042 (Accepted, 11 December 2026).** "Receiving pushed flows is a module matter." "What is specific to a protocol or a product (syslog, NetFlow, OPNsense) lives in modules, not in the core." The maintainer: "Y A RIEN de spécifique dans le cœur". So neither the core nor the receiver decodes a message: the module's JavaScript receives each message as it came and decodes it.
- **ADR 0004.** A receiver of pushed streams is a kind of module; "the manifest declares everything the module touches, and the user sees it before activating the module"; shipped and third-party modules have the same format.
- **ADR 0022, ADR 0017.** The manifest declares the module's named collections and what each returns; the core sends only a collection name and typed parameters.
- **ADR 0030, ADR 0032.** A module is a manifest plus JavaScript run by the embedded engine, bounded in memory and time, with no access to the system; names are the module's, never a list fixed in the core.
- **ADR 0005.** "Every declared dataset can be queried."
- **ADR 0028, ADR 0038.** Untrusted text is wrapped; an absent record field means not provided.
- **What exists once the dependencies are built.**
  - SPEC-module-runtime: a collection has one `request` (`read_file`, `run` or `http`), a `capability`, an optional `interval` and `stale_after`, a `returns` declaration and either a `map`, a script function or `request_only`. A script function receives `input.items` (each `{value}`). Each call runs in a fresh engine state, within 32 MiB and 2 s. `Answer::Collected` carries `items` and an optional `sample`. Unknown manifest keys are refused.
  - SPEC-core-model-and-collector-output: a record is `{dataset, fields}` nested in an entity; the declaration check compares an output with what a collection declares.
  - SPEC-collection-scheduling-and-storage stores records as "the latest observation per entity × source × collection": each successful run replaces the previous rows. That does not suit things that happen (a logged packet, a flow record, one traffic sample), which must be kept, each with its own instant.
  - SPEC-stream-receiver: an executor that listens, checks senders, cuts messages by a declared framing (`datagram`, `lines`, `octet_counted`, `lines_or_octet_counted`) and returns each message undecoded, as `text` or as Base64 `data`, with `sender`, `transport`, `listener` and `received_at`.
- **Why state.** Each call of a script starts from nothing. Some protocols cannot be decoded one message at a time: a NetFlow version 9 data record is read with a template sent earlier, in another datagram (RFC 3954 §5). The receiver must stay ignorant of that (ADR 0042), so what must be remembered between batches is the module's, and the core keeps it without reading it (Q3).

## Scope

1. **A fourth request kind, `listen`** (Q1). In a collection, `request: {listen: {transports, framing, as, proposed_port}}`:
   - `transports` is a non-empty list of words and `framing` (optional) one word, each matching `[a-z][a-z0-9_]{0,31}`; `as` is `text` or `base64`. The loader checks the form of `transports` and `framing` only: the words an executor accepts are that executor's, and the core holds no list of transports, framings or protocols;
   - `proposed_port` is optional, an integer from 1024 to 65535: the port the module suggests, shown to the user as a proposal (ADR 0042; SPEC-stream-ingestion-and-event-storage);
   - such a collection has `capability: streams`, `decode: text`, `extract: whole`, no `parameters`, and is served by the script function of its name. A `map` or `request_only` with `listen` is refused (`collection_invalid`), and so is `capability: streams` with any other request kind;
   - it may carry `interval` and `stale_after`; `interval` is how often the core asks the receiver for what arrived.
2. **`touches.listens`.** A list of `{transports, framing, as}`. Every `listen` request must appear in it and every entry must be used by a request, or the module is refused with `touches_incomplete`. The listing of a loaded module gives `listens`, so that what a module makes the host listen for can be shown before activation (ADR 0004).
3. **Datasets of events** (Q2). In `returns.datasets`, a dataset may carry `event: {time, keep_for}`:
   - `time` names one of the dataset's fields, whose type must be `timestamp`; `keep_for` is optional, in the `interval` grammar, from `1h` to `400d`. Anything else is `returns_invalid`;
   - the declaration (SPEC-core-model-and-collector-output scope 3d) gains, per dataset, an optional event marker holding the time field's name and the keeping period. The declaration check refuses a record of an event dataset whose time field is absent, naming the dataset and the field. Nothing else in the output shape changes: an event is a record;
   - any collection may return an event dataset, whatever its request kind.

   This spec only declares and checks. Keeping events instead of replacing them, and deleting them after `keep_for`, are SPEC-stream-ingestion-and-event-storage's.
4. **What the script receives for a `listen` collection.**
   - `input.items`: one item per message the receiver returned, in order, each `{value}` whose `value` is the message as JSON text (SPEC-stream-receiver scope 6). The script parses it and decodes `text` or `data` itself; the runtime reads nothing in it. `input.text` and `input.json` are absent, even with one item;
   - `input.stream`: `{epoch, first, last}` copied from the executor's `stream` object. `Answer::Collected` gains the optional member `stream`, a JSON object the runtime passes through; recorded answers may hold it;
   - `input.state`: scope 5; `input.parameters` is an empty object;
   - the function returns an ordinary collector output. With no item it still runs.
5. **State kept between batches** (Q3), for `listen` collections only:
   - the function may return, beside `entities`, a member `state`: any JSON value whose serialised form is at most 256 KiB. The runtime removes it from the output before validation and hands it back to its caller with the outcome;
   - the caller gives the state of the previous successful call of the same source and collection as `input.state`, or `null` when there is none. The runtime does not read, check or change it. Keeping it is the caller's matter (SPEC-stream-ingestion-and-event-storage stores it with the cursor);
   - a returned `state` over the bound, or one that is not plain JSON data, ends the call with `output_invalid`; a function that returns no `state` leaves none (`null` next time);
   - a collection that is not `listen` and returns `state` gets `output_invalid`. State is for decoding a stream, not a general memory for modules.
6. **Outcomes.** Unchanged list. A message the script cannot decode is the script's matter: it skips the item or throws (`script_failed`). The runtime never drops an item on its own.
7. **Test runner and static checks.**
   - `t.collect(collection, input)` accepts, for a `listen` collection, a recorded answer or inline `{items: [...]}`, with an optional `stream` and an optional `state`; its result gains `state`, what the function returned. A test can thus replay two batches in order, giving the second the state of the first.
   - `static_check` (SPEC-module-runtime Q25) gains: every `listen` collection has at least one recorded answer; `touches.listens` matches the requests.
8. **Example module.** `core/tests/modules/example_receiver/`: a fictional appliance with:
   - one `listen` collection over `tcp` and `udp` (`framing: lines`, `as: text`, `proposed_port: 5514`) that reads lines of the invented form `<level> <text>` into records of an event dataset `example_event` (`time` a timestamp taken from `received_at`, `text` an untrusted text, `level` a word);
   - one `listen` collection over `udp` (`as: base64`) for an invented two-message format: a message starting with octet `0x01` defines a width (its second octet), and a message starting with `0x02` holds values of that width; the width is kept in `state`. It shows a module decoding Base64 and binary data in JavaScript and remembering something across batches;
   - one pulled `http` collection returning a second event dataset;
   - recorded answers and JavaScript tests; refusal modules for each new refusal case.
9. **Documentation.** A section "Pushed streams and events" in `docs/modules.md`: the `listen` request, `touches.listens`, `event` datasets, what the script receives, `state`, how to decode Base64 in a script (a short function, given in full), how to test, that every string taken from a message is untrusted text to be wrapped with `host.untrusted`, and the bounds a batch must fit in.

## Acceptance criteria

**Shared definitions** as in SPEC-module-runtime (`<base>`, `<build-log>`, "Test `X` passes").

- [ ] AC1 — **Offline build, audit and tests pass.** `bash tools/supply-chain/build.sh` exits 0 with `isolation probe: PASS` and `audit: PASS`; every `test result:` line reads `ok` with `0 failed` and `0 ignored`; `bash tools/supply-chain/check-all.sh` ends with `check-all: PASS`.
- [ ] AC2 — **Nothing is added to the supply chain.** `git diff <base> -- Cargo.lock core/Cargo.toml deny.toml tools/` is empty. `grep -rn 'unsafe' core/src` prints nothing.
- [ ] AC3 — **The core knows no protocol.** `grep -rniE 'syslog|netflow|ipfix|opnsense|filterlog' core/src` prints nothing.
- [ ] AC4 — **A `listen` collection loads.** Test `listen_collection_loads` passes: the example module is `loaded`; its listing gives each `listen` collection with `capability` `streams` and its request; `listens` gives one entry per request, transports sorted.
- [ ] AC5 — **The loader holds no transport or framing list.** Test `listen_words_are_form_checked_only` passes: a module built by the test with `transports: ["zzcarrier"]` and `framing: "zzcut"` loads; the two words appear nowhere in `core/src/` (the test searches the source files); `transports: ["Udp 4"]`, an empty `transports` and `as: "hex"` are refused with `collection_invalid`.
- [ ] AC6 — **Refusals.** Test `listen_refusals` passes. `collection_invalid`: `listen` with `map`; with `request_only`; with `capability: http`; with `parameters`; with `decode: json`; `capability: streams` on an `http` request; `proposed_port` 514 and 70000; an unknown key inside `listen`. `touches_incomplete`: a `listen` request absent from `touches.listens`; a `touches.listens` entry no request uses; a transport in the request missing from the entry. `script_missing_function`: no function of the collection's name.
- [ ] AC7 — **Event datasets are declared strictly.** Test `event_dataset_declaration` passes: `event: {time: "time"}` with `time` a `timestamp` field loads, with and without `keep_for: "7d"`; `returns_invalid` for a `time` naming no field, a `time` field of type `text`, `keep_for` `30min`, `keep_for` `401d`, and an unknown key inside `event`.
- [ ] AC8 — **The declaration check knows events.** Test `event_record_needs_its_time` passes: against a declaration with an event dataset, a record carrying the time field is accepted; a record without it is refused, and the refusal names the dataset and the field; a record of a dataset without `event` and without that field is still accepted (ADR 0038).
- [ ] AC9 — **The script receives raw messages.** Test `listen_input_shape` passes, through the example module's text collection: with three recorded items and `stream` `{epoch: "1-1", first: 4, last: 6}`, the function sees `input.items.length` 3, each `value` a string that parses to an object with `text`, `sender` and `received_at`, `input.stream.first` 4, `input.state` null, `input.text` and `input.json` undefined and `input.parameters` empty; the output holds three records of `example_event`, each with a wrapped `text` whose provenance is the module and collection.
- [ ] AC10 — **State goes round.** Test `listen_state_round_trip` passes, through the example module's binary collection: a first batch holding a width message returns `state` holding the width and no record; a second batch holding a values message, given that state, returns the decoded records; the same second batch given `state: null` returns no record and the outcome is `ok`. The `state` member is absent from the validated output.
- [ ] AC11 — **State is bounded and confined.** Test `listen_state_bounds` passes: a returned `state` of 300 KiB gives `output_invalid`; a `state` returned by the example module's `http` collection gives `output_invalid`; a function returning no `state` leaves `null`.
- [ ] AC12 — **An empty batch still runs.** Test `listen_empty_batch` passes: with no item the outcome is `ok` and the output holds the entity with no record.
- [ ] AC13 — **An undecodable message is the script's matter.** Test `listen_undecodable_item` passes: with the item value `not json`, the example script skips it and returns the other records with outcome `ok`; a second example function that does not guard throws, and the outcome is `script_failed`.
- [ ] AC14 — **A batch at the receiver's ceiling fits the bounds.** Test `full_batch_within_bounds` passes: the example module's binary collection, given 500 items of 1 400 octets each in Base64, ends with outcome `ok` under the unchanged bounds of SPEC-module-runtime (32 MiB, 2 s). If it ends with `script_timeout` or `script_memory_exceeded`, the Builder stops and reports the measured time and size; the bounds are not raised here.
- [ ] AC15 — **A pulled collection may return events.** Test `pulled_event_dataset` passes: the example module's `http` collection returns two records of its event dataset from one recorded answer, outcome `ok`.
- [ ] AC16 — **The example module's own tests pass.** Test `example_receiver_module_tests_pass` passes: `portulan module test core/tests/modules/example_receiver` exits 0 with at least five tests, one of which replays two batches with `state`.
- [ ] AC17 — **Static checks.** Test `every_module_passes_static_checks` still passes and now covers `example_receiver`; test `static_check_stream_findings` passes: a `listen` collection with no recorded answer is reported.
- [ ] AC18 — **Schema.** If `schemas/` holds a manifest schema, it accepts the example manifests and holds no enumeration of transport or framing words; `schemas/collector-output.schema.json` is unchanged (`git diff <base>` empty for it).
- [ ] AC19 — **Documentation.** `docs/modules.md` has a section `Pushed streams and events` containing `listen`, `touches.listens`, `event`, `keep_for`, `input.stream`, `input.state`, `Base64` and `host.untrusted`, and a complete example manifest of a `listen` collection that the loader accepts (test `documented_listen_example_loads` extracts the fenced block marked `manifest: example_receiver_doc` and loads it).

## Out of scope

- Running the receiver, draining it, storing events and state, deleting events after `keep_for`, gaps, and the user's confirmation of listening: SPEC-stream-ingestion-and-event-storage.
- The executor: SPEC-stream-receiver. Any real module, and any decoder of a real protocol: SPEC-opnsense-pushed-flows-and-traffic.
- A host function that decodes Base64, a regular-expression mapping form, or any decoding help in the core. The module decodes in JavaScript (ADR 0042).
- Sharing a decoder between modules. No module names another (ADR 0004); two modules reading the same protocol each carry their decoder.
- Querying events through the API, and widgets.

## Risks

- **Decoding in JavaScript is bounded by the engine's limits.** A batch is at most 500 messages and 4 MiB (SPEC-stream-receiver). Base64 decoding and binary reads of that size in QuickJS within 2 s and 32 MiB are expected to fit and are UNVERIFIED until AC14 runs. If they do not fit, the remedy is a smaller batch in the receiver's policy, not a decoder outside the module.
- **Every protocol decoder is written per module, by its author**, hostile input included. A decoding fault ends one batch (`script_failed`), which the ingestion spec records as a gap; it cannot leave the engine's bounds.
- **State is opaque and can be lost.** A batch whose call fails keeps the previous state. A module must decode correctly from `null` (after a first start, or when its own format changes).
- **State is not a channel between modules or sources.** It is kept per source and collection.
- **The manifest key set grows** (`listen`, `touches.listens`, `event`). A module using them does not load in a core built before this spec.
- **Until SPEC-stream-ingestion-and-event-storage is built**, an event dataset is stored like any other (latest only) and nothing keeps a state.

## Open questions

- Q1 — **How does a module declare a pushed stream?** Options: (a) a request kind `listen` on a collection, so that a stream is a named collection like any other (ADR 0017, ADR 0022), served by a script function; (b) a separate top-level manifest key with its own function contract.
  Default: (a). It reuses the collection name on the wire, `touches`, `interval`, `stale_after`, `returns`, the test API and the policy generator's shape.
  Answer: (a). It reuses the collection name on the wire, `touches`, `interval`, `stale_after`, `returns`, the test API and the policy generator's shape. (default applied automatically)
- Q2 — **How does a module say that records are events to keep?** Options: (a) `event: {time, keep_for}` on a dataset declaration; (b) a top-level `nature` per collection; (c) events as measures with a component.
  Default: (a). The instant belongs to each record, and one collection may return both current facts and events. "Event" follows RFC 5424's use ("event message") and common open-source usage; it is listed in `docs/modules.md` as a term proposed under ADR 0010.
  Answer: (a). The instant belongs to each record, and one collection may return both current facts and events. "Event" follows RFC 5424's use ("event message") and common open-source usage; it is listed in `docs/modules.md` as a term proposed under ADR 0010. (default applied automatically)
- Q3 — **Where is what a decoder must remember between two batches?** ADR 0042 keeps the receiver and the core ignorant of every protocol, and a script call starts from nothing. Options:
  - (a) the function returns an opaque `state`, the core stores it with the stream's cursor and gives it back at the next call;
  - (b) the receiver keeps, per capability, the messages a module asked it to keep, and gives them again with every batch. The receiver stays ignorant, but the module must say which messages, by a rule on their bytes;
  - (c) no memory: a module decodes only what one batch holds, and drops data whose template is in another batch.

  Default: (a). It asks nothing of the receiver and nothing protocol-shaped of the core. With (c), a NetFlow version 9 exporter that sends its templates every ten minutes would be read for a few seconds in every ten minutes.
  Answer: (a). It asks nothing of the receiver and nothing protocol-shaped of the core. With (c), a NetFlow version 9 exporter that sends its templates every ten minutes would be read for a few seconds in every ten minutes. (default applied automatically)
- Q4 — **Value types.** A port number or a counter in a record is a `quantity` with unit `1`; an address is `text` (untrusted, wrapped). No `integer` or `address` type is added.
  Default: as stated. Adding a value type is a contract change (SPEC-core-model-and-collector-output Q25).
  Answer: as stated. Adding a value type is a contract change (SPEC-core-model-and-collector-output Q25). (default applied automatically)
- Q5 — **Bounds.**
  Default: `keep_for` from `1h` to `400d`; `state` at most 256 KiB; `proposed_port` from 1024 to 65535. Proposals of this spec.
  Answer: `keep_for` from `1h` to `400d`; `state` at most 256 KiB; `proposed_port` from 1024 to 65535. Proposals of this spec. (default applied automatically)
- Q6 — **Vocabulary.**
  Default: no change to `docs/glossary.md`; "listen", "pushed stream" (ADR 0004's words), "event" and "state" are listed in `docs/modules.md` as proposed.
  Answer: no change to `docs/glossary.md`; "listen", "pushed stream" (ADR 0004's words), "event" and "state" are listed in `docs/modules.md` as proposed. (default applied automatically)
