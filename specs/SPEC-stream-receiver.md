# SPEC — Stream receiver: an executor next to the core that listens for pushed messages and hands them, undecoded, to modules (ADR 0041, ADR 0042)
Status: PROPOSED
Blocking questions: none
Files scope: Cargo.toml, Cargo.lock, executors/stream/**, docs/protocol/executor-streams.md, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, docs/supply-chain.md, README.md
Depends on: SPEC-shell-executor, SPEC-http-executor
Priority: 14

## Context

- **ADR 0041 (Accepted, 11 December 2026).** The first version receives NetFlow and syslog pushed by the firewall. "The user switches the exports on himself, in OPNsense's own pages, and Portulan writes nothing to the firewall; only the firewall's own address is accepted as a sender. The receiver is generic: a module declares the flows it expects, and the core names no protocol of a service." "Listening on a port is new exposure for the core's host. Syslog over UDP and NetFlow carry no sender authentication; accepting only the firewall's address limits but does not remove spoofing on the same segment."
- **ADR 0042 (Accepted, 11 December 2026).** "Receiving pushed flows is a module matter." The maintainer: "C'est évidemment un module Y A RIEN de spécifique dans le cœur". "The listener runs outside the core, in a separate process with its own policy and no access to the vault or the database; what is specific to a protocol or a product (syslog, NetFlow, OPNsense) lives in modules, not in the core." Consequence: "The pushed-flows specifications move protocol decoding out of any generic component into modules."
  - This executor is such a generic component. It therefore decodes nothing: no syslog header, no NetFlow template. It listens, checks the sender, cuts the byte stream into messages, buffers them and hands them over as they came. Decoding is the module's JavaScript (SPEC-stream-collections, SPEC-opnsense-pushed-flows-and-traffic).
- **ADR 0004.** "Receivers of pushed streams (syslog, NetFlow, SNMP traps, MQTT)" are a kind of module.
- **ADR 0011 and ADR 0025.** Stream listening is an optional capability of an executor, beside a mandatory base. The capability words are `scripts`, `actions`, `streams`, `http`, "each declared by the executor".
- **ADR 0017.** The core sends only the name of a collection and its typed parameters; the executor's local policy maps each name to what it does.
- **ADR 0023.** An executor next to the core has its own local policy.
- **ADR 0036.** The base wire profile: newline-delimited JSON, the message frame, the strict JSON profile, `hello` / `collect` / `collected` / `refused` / `error`, "every input line gets exactly one answer line", the text rules, and "a capability beyond the base adds its own document and repeats nothing".
- **ADR 0008, ADR 0028, CLAUDE.md §6.** Everything a sender puts in a message is untrusted. This executor returns it as plain values, which the protocol text marks as untrusted; the core and the module wrap what they keep.
- **ADR 0011.** Traffic between a service and what reads it is a separate matter from the contract: the product shows "this exchange travels in clear on the network". What this executor receives travels in clear.
- **ADR 0013, ADR 0016, ADR 0021.** Few dependencies, pinned by hash, crates.io only, `unsafe_code = "deny"`, offline build in a `--network none` container.
- **ADR 0010.** Vocabulary: "transport sender" and "transport receiver" (RFC 5424 §3); "octet counting" and "non-transparent framing" (RFC 6587 §3.4), used here as two general ways to cut a byte stream into messages, not as knowledge of syslog; "datagram" (RFC 768).
- **Repository state.** After SPEC-http-executor the workspace has `core/` and `executors/http/`, and `docs/protocol/executor-base.md` holds the base profile and the policy format. SPEC-http-executor's executor declares the capability `streams` for its bounded read of an event stream (ADR 0040). There is no `executors/stream/`.

## Scope

1. **A new workspace crate** at `executors/stream/`, package and binary `portulan-executor-stream`. It inherits `[workspace.package]` and `[lints] workspace = true`, has `publish = false`, and has **no registry dependency**: sockets, threads and time come from the standard library; the strict JSON reader and writer and the Base64 encoder (RFC 4648 §4) are in the crate (Q3).
2. **Wire profile.** The base profile of ADR 0036 as `docs/protocol/executor-base.md` writes it, on stdin and stdout. The process is long-lived: it opens its listeners when it starts and keeps them until stdin closes or it is signalled. It emits a `hello` at start and answers an explicit `hello`. `hello` declares the capabilities `base` and `streams` (Q2). The process holds no credential, reads no file but its policy, and has no access to the vault or the database (ADR 0042).
3. **Local policy.** One JSON file, read once at start; missing or invalid fails closed (`hello` answers, every `collect` gets an `error`). Beside the base keys it holds:
   - `listeners`: a list of `{name, transport, bind, port, framing}`. `transport` is `udp` or `tcp`; `bind` is an IPv4 or IPv6 literal; `port` is 1 to 65535. `framing` says how messages are cut: `datagram` (required for `udp`, refused for `tcp`), or for `tcp` one of `lines`, `octet_counted`, `lines_or_octet_counted` (scope 5). Two listeners with the same `transport`, `bind` and `port` make the policy invalid;
   - `senders`: a list of `{name, addresses}`, each address an IPv4 or IPv6 literal, at least one. A sender name is the target name a request carries;
   - capabilities in the base format with one more step kind, `listen`: `{"listen": {"listeners": [<names>], "senders": [<names>], "as": "text" | "base64"}}`. A `listen` capability has exactly this one step, no extractor and no `params` of its own;
   - `limits` (scope 8) and `log`.

   Unknown keys make the policy invalid (ADR 0036 point 4). The process opens no socket that the policy does not name, and makes no outbound connection of any kind.
4. **Sender check.** A datagram or a TCP connection whose source address (IPv4-mapped IPv6 addresses unmapped) is in no `senders` entry is dropped before anything is read from it; nothing of it is kept. Refusals are counted, per source address for the first 256 distinct addresses and in one overflow counter beyond. An accepted message belongs to the sender entry holding its address. The check is a source-address check: it does not authenticate (ADR 0041), and the protocol document says so.
5. **Framing, and nothing more.**
   - `datagram`: one UDP datagram is one message, whatever it holds, an empty one included.
   - `lines`: on a TCP connection, a message ends at LF; the LF and one CR before it are dropped; an empty line is not a message.
   - `octet_counted`: a message is a decimal length of 1 to 7 digits, one space, then that many octets (RFC 6587 §3.4.1). Anything else closes the connection (`framing_error`).
   - `lines_or_octet_counted`: each connection is read as `octet_counted` when its first octet is a digit 1 to 9, and as `lines` otherwise (RFC 6587 §3.4).
   - What a connection held when it closed without ending a message is dropped (`incomplete_message`).

   The executor reads nothing inside a message: it knows no message format, compiles no regular expression, and holds no name of a protocol, a product or a program.
6. **Messages and buffers.** Each `listen` capability has one buffer per sender entry it allows. A message received on one of the capability's listeners from one of that entry's addresses is appended with the next sequence number of that buffer, starting at 1. A full buffer drops the incoming message and counts `buffer_full`. Sequence numbers are scoped by an `epoch`: a string the process makes once at start (start time in nanoseconds and process id, matching `[0-9]{1,20}-[0-9]{1,10}`), so a restarted receiver never reuses a pair. A message is the JSON object:
   - with `"as": "text"`: `{"text", "listener", "transport", "sender", "received_at"}`, `text` being the message's octets under the base text rules (each invalid UTF-8 byte becomes U+FFFD, NUL becomes U+0001);
   - with `"as": "base64"`: `{"data", "listener", "transport", "sender", "received_at"}`, `data` being the octets in Base64 with padding (RFC 4648 §4), unchanged;
   - `sender` is the source address as text; `received_at` is the receiver's clock, RFC 3339 UTC with milliseconds.
7. **`collect` on a `listen` capability** (ADR 0017: a name and typed parameters). The request carries `body.target`, one of the capability's sender names, and exactly two parameters: `epoch` (string, the pattern above, or the empty string for "none known") and `after` (integer ≥ 0). The answer is `collected`:
   - when `epoch` equals the process's epoch, messages numbered up to `after` are freed, and `items` holds the following messages in order, at most `max_items` and at most `max_answer_bytes`, each item's `value` being one message as JSON text;
   - when it differs, nothing is freed and `items` starts at the buffer's oldest message;
   - a `stream` object is always present: `{"epoch", "first", "last", "more", "listening", "since", "counters": {…}, "refused_senders": […]}`. `first` and `last` are the sequence numbers of the first and last item (both 0 with no item); `more` says messages remain; `listening` is false when one of the capability's listeners could not be opened or has failed; `since` is when the process started listening; `counters` are cumulative since `since`, for this capability and sender (`received`, `buffer_full`) and for its listeners (`refused_sender`, `frame_too_large`, `framing_error`, `incomplete_message`, `connections_refused`); `refused_senders` lists at most 16 refused source addresses with their counts, highest first;
   - `exit_code` is `null`, `truncated` and `timed_out` are `false`: a batch is what was asked for, and `more` says the rest is waiting;
   - an unknown `target`, a missing or ill-typed parameter, or any other parameter, is `refused` with `policy.param_invalid`; a capability the policy does not hold is `refused` with `policy.action_not_permitted`; a capability one of whose listeners is not open gets `error` `streams.not_listening`.

   A `collect` never waits for messages. Nothing in the request can change what is listened to, who may send, or how messages are cut.
8. **Limits**, set by the policy within executor ceilings (Q5): one UDP datagram 65 535 octets; one TCP message 64 KiB, a longer one closes its connection (`frame_too_large`); 16 TCP connections per listener (`connections_refused` beyond), closed after 10 minutes of silence; 50 000 messages or 32 MiB per buffer; `max_items` 500 and `max_answer_bytes` 4 MiB per answer.
9. **Base steps** `read_file` and `run` (argv only) with the four extractors, so that the executor meets the mandatory base of ADR 0011 and ADR 0025, exactly as SPEC-http-executor does (its scope 9).
10. **Audit log**: one JSON line per `collect` (`at`, `id`, `capability`, `target`, `outcome`, `items`, `code` when refused or errored), and one line when a listener opens, fails or closes; rotated per the policy `log` section. No message content is ever logged.
11. **Tests** on 127.0.0.1 and `::1`, run by `bash tools/supply-chain/build.sh` in the `--network none` container, in `executors/stream/tests/`. Senders are told apart by binding the test's sending socket to distinct loopback addresses (`127.0.0.1`, `127.0.0.2`).
12. **`docs/protocol/executor-streams.md`**: what listening adds to the base protocol, as numbered rules: the `listeners` and `senders` policy sections, the four framings, the `listen` step and `as`, the two message shapes, the `epoch` and `after` parameters, the `stream` object, the counters, the limits, the code `streams.not_listening`, and the statement that the executor reads nothing inside a message. Each rule cites the ADR or RFC behind it or is marked as a choice of this specification.
13. **`executors/stream/README.md`**: policy format with a generic example (RFC 5737 and RFC 3849 addresses), what is exposed (each listener is an open port on the host), that the sender check is not authentication, that what is received travels in clear, the limits, and a statement that the crate has no registry dependency.
14. The minimum changes to `tools/supply-chain/check-all.sh`, `docs/supply-chain.md` ("What is where") and `README.md` (one sentence) so that everything stays accurate and passes.

## Acceptance criteria

**Shared definitions** as in SPEC-http-executor: `<base>`, `<build-log>`, "Test `X` passes".

- [ ] AC1 — **Offline build, audit and tests pass.** `bash tools/supply-chain/build.sh` exits 0; `<build-log>` contains `isolation probe: PASS` and `audit: PASS`; every `test result:` line reads `ok` with `0 failed` and `0 ignored`; `bash tools/supply-chain/check-all.sh` ends with `check-all: PASS`.
- [ ] AC2 — **No dependency, no unsafe.** `executors/stream/Cargo.toml` has no `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]` entry. `git diff <base> -- Cargo.lock` adds exactly one `[[package]]`, `portulan-executor-stream`, with no `source` line. `git diff <base> -- deny.toml` is empty. `grep -rn 'unsafe' executors/stream/src` and `grep -rn '#!\[allow' executors/stream/` print nothing.
- [ ] AC3 — **The executor knows no protocol.** `grep -rniE 'syslog|netflow|ipfix|opnsense|filterlog|rfc *5424|rfc *3164|rfc *3954|template' executors/stream/src` prints nothing. Test `message_content_is_never_read` passes: for each framing, a message of 256 octets holding every byte value (LF excepted for `lines`) is returned with `as: base64` byte for byte.
- [ ] AC4 — **Base profile.** Test `base_profile_rules` passes: `hello` lists exactly `base` and `streams`; a malformed line, a duplicate key, a request over 64 KiB and an unsupported version get the base refusals; every input line gets exactly one answer line; with no policy file, `hello` reports `state: "missing"` and a `collect` gets `error` `executor.policy_unavailable`.
- [ ] AC5 — **Policy is read strictly.** Test `policy_read_strictly` passes. Each of these makes the policy invalid: an unknown key at any level; a `transport` or `framing` outside the lists; `udp` with a framing other than `datagram`; `tcp` with `datagram`; a `bind` that is not an IP literal; port 0; two listeners on one transport, address and port; an empty `addresses`; a `listen` step naming an unknown listener or sender; a `listen` capability with a second step or with `params`; an `as` other than `text` or `base64`.
- [ ] AC6 — **Only the policy opens sockets.** Test `only_policy_listeners_are_open` passes: with a policy of two listeners, exactly those two sockets accept; a connection to any other loopback port is refused; with an empty `listeners`, none is open.
- [ ] AC7 — **Only declared senders are accepted.** Test `undeclared_sender_is_refused` passes, over UDP and over TCP: a message from `127.0.0.2`, not in `senders`, appears in no buffer; `refused_sender` is 1 and `refused_senders` names `127.0.0.2`; a message from `127.0.0.1` is accepted; an IPv4-mapped IPv6 source is matched against its IPv4 form; 300 distinct refused addresses (arranged through the crate's internal check function) leave 256 counted individually and the rest in the overflow counter.
- [ ] AC8 — **Datagrams.** Test `datagram_framing` passes: three datagrams, one of them empty and one of 1 400 octets, give three messages in order with `transport` `udp`; the octets `0x00 0x09 0xff` are returned as `data` `AAn/` with `as: base64`, and as U+0001, U+0009, U+FFFD with `as: text`.
- [ ] AC9 — **Stream framings.** Test `tcp_framings` passes: on a `lines` listener, `one\ntwo\r\n\nthree` then a close gives `one` and `two`, and counts `incomplete_message` once; on an `octet_counted` listener, `3 one5 two\n2` gives `one` and `two\n2`, and `x` closes the connection with `framing_error`; on a `lines_or_octet_counted` listener, a connection starting `3 one` is read by count and one starting `<1>a\n` by line; a message over 64 KiB closes its connection and counts `frame_too_large`; a seventeenth simultaneous connection is closed and counted `connections_refused`.
- [ ] AC10 — **One buffer per capability and sender.** Test `buffers_are_per_capability_and_sender` passes: with two capabilities on one listener and two sender entries, a message from the first sender is numbered 1 in each capability's buffer for that sender and appears in neither buffer of the second.
- [ ] AC11 — **Drain and acknowledgement.** Test `collect_drains_and_acknowledges` passes: after 3 messages, `collect` with `epoch` `""` and `after` 0 returns 3 items numbered 1 to 3 and the epoch; the same request again returns the same 3 items; `after` 2 with that epoch returns item 3 alone; `after` 3 returns no item with `first` and `last` 0; with `max_items` 2 the first answer has `more: true`; with `max_answer_bytes` below two messages' size, one item is returned with `more: true`. With a wrong epoch, `after` is ignored and the answer starts at the oldest message.
- [ ] AC12 — **A restart is visible.** Test `restart_changes_epoch` passes: two runs of the binary give two different epochs, and both match the documented pattern.
- [ ] AC13 — **Buffers are bounded.** Test `buffer_overflow_is_counted` passes: with a 10-message buffer and 15 messages, `collect` returns messages 1 to 10 and `counters.buffer_full` is 5; after acknowledging them, 5 further messages are numbered 11 to 15.
- [ ] AC14 — **A listener that cannot open.** Test `listener_failure_is_reported` passes: with a listener on a port the test already holds, `hello` still answers, a `collect` on a capability using it gets `error` `streams.not_listening`, and a capability on another listener works.
- [ ] AC15 — **Refusals.** Test `collect_refusals` passes: an undeclared capability gives `policy.action_not_permitted`; an unknown `target`, a missing `after`, a negative `after`, an `epoch` outside the pattern and an extra parameter give `policy.param_invalid`. No answer echoes request data beyond the `id`.
- [ ] AC16 — **Items are strict JSON.** Test `item_values_are_strict_json` passes: every item `value` parses as one JSON object under the strict profile, with exactly the members of scope 6.
- [ ] AC17 — **Nothing is sent, nothing is leaked.** Test `receiver_is_inbound_only` passes: `grep -rnE 'TcpStream::connect|\.connect\(|send_to\(' executors/stream/src` prints nothing; the audit log of a session holding a message with the sentinel `SENTINEL-7f3a` contains no such string, in text or in Base64.
- [ ] AC18 — **Base steps.** Test `base_steps_work` passes: a `read_file` capability and a `run` capability give the same answers as the base document's examples.
- [ ] AC19 — **Documents.** `docs/protocol/executor-streams.md` exists with numbered rules; it contains the strings `not authenticate`, `in clear`, `RFC 6587`, `RFC 4648`, `epoch`, `streams.not_listening` and a sentence saying the executor reads nothing inside a message. `executors/stream/README.md` contains a policy example whose every address is in `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24` or `2001:db8::/32`.

## Out of scope

- **Decoding any message**: syslog headers, NetFlow or IPFIX templates, anything else. It is the module's (ADR 0042).
- Who writes the policy, the user's confirmation of listening, the accepted sender addresses, storage, gaps and availability: SPEC-stream-ingestion-and-event-storage.
- The manifest side and what a module's script receives: SPEC-stream-collections. Any module: SPEC-opnsense-pushed-flows-and-traffic.
- TLS on a listener; MQTT or any transport where the receiver must connect out (ADR 0004 lists MQTT; ADR 0041 decides syslog and NetFlow only).
- Selecting or filtering messages by their content.
- Reading the operating system's receive-queue drops.
- Changes to `executors/http/`, `core/`, `deny.toml`, the Dockerfile, ADRs or `CLAUDE.md`.

## Risks

- **New exposure.** Each listener is a port open on the core's host, reachable by whatever the host's network lets through. The sender check narrows who is read; it does not stop a forged source address on the same segment (ADR 0041), and a flood from an accepted or forged address fills the buffers of that sender only.
- **Messages are lost in three ways the receiver cannot repair**: a datagram lost before it arrives (invisible), a full buffer (counted), and a receiver that is not running (visible as a new epoch). Nothing is persisted across a restart.
- **No filtering before the module.** Every message a declared sender sends to a listener is buffered and handed over, wanted or not. A sender that pushes everything costs buffer space and script time for messages the module then drops.
- **Base64 grows a message by a third**, and each message is JSON text inside a JSON answer. The 4 MiB answer bound, not the 500 items, limits a batch of large datagrams.
- **The strict JSON code is written a second time** (SPEC-http-executor has its own). Two parsers of one profile can drift.
- **`streams` names two things** (Q2).
- **AC3's search forbids the word `template`** in the source, to keep template handling out; a Builder who needs the word for something unrelated must rename it.

## Open questions

- Q1 — **Is the listener a separate executor process next to the core?** Options were: (a) a separate process started by the core, with its own policy, holding no credential and no access to the vault or the database, drained through `collect`; (b) the same under a dedicated account of its own; (c) listeners inside the core process.
  Answer: (a), given by the maintainer on 11 December 2026 and recorded in ADR 0042: "Tu me fais peur à proposer le cœur !!!! C'est évidemment un module Y A RIEN de spécifique dans le cœur". The listener runs outside the core, in a separate process with its own policy and no access to the vault or the database. His answer also moves everything specific to a protocol out of this executor: it decodes nothing and hands raw messages to the module (scopes 5 and 6, AC3).
- Q2 — **The word `streams`.** ADR 0025 lists `streams` as a capability, and ADR 0041 names it for this listener. SPEC-http-executor's executor already declares `streams` for its bounded read of an event stream (its scope 7a, ADR 0040). Options: (a) both executors declare `streams`, and what each can do is told by the step kinds its policy accepts (`listen` here, `http_request` with `stream` there); (b) a second word for one of them, which ADR 0025's list does not hold.
  Default: (a). It changes nothing in SPEC-http-executor, SPEC-module-runtime or SPEC-collection-scheduling-and-storage as they stand. A `listen` collection is never sent to the http executor and a `stream` read never to this one, because a collection goes to the launcher of its request kind (SPEC-stream-ingestion-and-event-storage scope 4), not to whichever executor declares the word.
- Q3 — **JSON and Base64.** Options: (a) in-crate; (b) a workspace crate shared with the http executor; (c) registry crates.
  Default: (a). (b) would change `executors/http/**`, outside this spec's files; (c) adds registry packages to a process that needs none.
- Q4 — **How messages reach the core.** ADR 0036 gives every request exactly one answer. Options: (a) the core asks, by `collect`, and the receiver answers with what it buffered since the acknowledged sequence number; (b) a new unsolicited message type, by a change to ADR 0036.
  Default: (a). It keeps ADR 0017 and ADR 0036 unchanged. Messages wait at most one drain interval.
- Q5 — **Limit values.**
  Default: those of scope 8. They are proposals sized for a home or small-office firewall; none is measured on Portulan.
- Q6 — **Framing words.** The receiver must cut a TCP byte stream into messages without knowing the protocol.
  Default: the four words of scope 5, which a module's manifest chooses. `lines_or_octet_counted` exists because a sender may use either on the same port; it is still a rule about bytes, not about a protocol.
- Q7 — **Vocabulary.**
  Default: no change to `docs/glossary.md`. `epoch`, `listener`, `buffer`, the framing words and the counter names are listed in `docs/protocol/executor-streams.md` as Portulan terms proposed under ADR 0010; "sender" and "receiver" are RFC 5424 §3's "transport sender" and "transport receiver".
