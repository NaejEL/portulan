# Executor protocol: the `streams` capability of the stream receiver

## 1. Status and sources

- Status: written by the specification `SPEC-stream-receiver`. It describes what listening for pushed messages adds to the base protocol. The base wire profile (framing, strict JSON profile, size, message frame, codes of the base, text rules, extractors, deadlines, policy format, fail closed, logging) is `docs/protocol/executor-base.md`. This document refers to it and repeats none of its rules (ADR 0036 point 11). A rule `EB-n` is a rule of that document.
- The reference implementation is `executors/stream/` (crate `portulan-executor-stream`). It has no registry dependency.
- Accepted ADRs it rests on:
  - ADR 0004: receivers of pushed streams are a kind of module.
  - ADR 0008, ADR 0028 and the rules of `CLAUDE.md` on untrusted input: everything a sender puts in a message is untrusted.
  - ADR 0011 and ADR 0025: stream listening is an optional capability beside the mandatory base; the capability words are declared by the executor.
  - ADR 0016, ADR 0021: crates.io only, `unsafe` denied, offline build.
  - ADR 0017: the core sends the name of a collection and typed parameters; the local policy maps the name to what is done.
  - ADR 0023: an executor next to the core has its own local policy.
  - ADR 0036: the base wire profile.
  - ADR 0041: the first version receives pushed flows from the firewall; only the firewall's own address is accepted as a sender; the receiver is generic.
  - ADR 0042: receiving pushed flows is a module matter; the listener runs outside the core, in a separate process with its own policy and no access to the vault or the database; what is specific to a protocol lives in modules.
- Rules are numbered `ES-<n>`. Each cites the Accepted ADR or the RFC behind it, or is marked "choice of this specification": such a rule binds nobody until the maintainer accepts it.

## 2. Terms

Each term is taken, in the order of ADR 0010, from a standard, then open-source usage, and only as a last resort is a Portulan term. Neither word `sender` nor `receiver` is new here: they are the "transport sender" and the "transport receiver" of RFC 5424 section 3.

| Term | Meaning | Source |
|---|---|---|
| Datagram | One UDP message. | IETF RFC 768 |
| Octet counting, non-transparent framing | Two general ways to cut a byte stream into messages: a decimal length, one space and that many octets; or a terminator. They are used here as rules about bytes, not as knowledge of any protocol. | IETF RFC 6587 section 3.4 |
| Base64 | The encoding with padding. | IETF RFC 4648 section 4 |
| Transport sender, transport receiver | The party that sends messages and the party that receives them. | IETF RFC 5424 section 3 |
| Source address | The address a datagram or a connection comes from. | IETF RFC 791, RFC 8200 |
| Listener, buffer, `epoch`, the framing words (`datagram`, `lines`, `octet_counted`, `lines_or_octet_counted`), the counter names | Portulan terms proposed under ADR 0010. | Portulan terms |

## 3. What `hello` declares

- **ES-1** `hello` lists `"base"` and `"streams"` in `capabilities`, in that order (ADR 0025). The http executor also declares `streams` for its bounded read of an event stream; what each executor does with the word is told by the step kinds its policy accepts (`listen` here, `http_request` with `stream` there). A collection goes to the launcher of its request kind, not to whichever executor declares the word (choice of this specification, `SPEC-stream-receiver` Q2).
- **ES-2** The process is long-lived. It opens its listeners when it starts, before it writes its opening `hello`, and keeps them until its input closes (ADR 0042; the order is a choice of this specification). It holds no credential and has no access to the vault or the database. The stream-receiving part reads no file; the policy is read once at start, and the base steps `read_file` and `run` do what the base profile says (ES-9). It opens no socket that the policy does not name and makes no outbound connection of any kind (ADR 0042, ADR 0041).

## 4. What the executor does not do

- **ES-3** The executor reads nothing inside a message. The stream-receiving part decodes no header and no record, compiles no regular expression, reads no file, selects and filters nothing by content, and holds no name of a protocol, a product or a program. It listens, checks the sender, cuts the bytes into messages by the framing words, buffers them and hands them over as they came (ADR 0042; the decoding is a module's script). The base steps (ES-9) are separate: they compile the patterns of string parameters and read the file that the policy names, as the base profile says, and never touch a message.
- **ES-4** What the receiver gets travels in clear on the network, and the answers carry it as plain values, which are untrusted text. The core and the module wrap what they keep (ADR 0011, ADR 0028).

## 5. The policy

The base format of EB-57 applies (`policy_version`, `generated_at`, `posture`, `limits`, `log`, `capabilities`). This capability adds two top-level lists and one step kind. An unknown key at any level, a value of another type or a duplicate key makes the whole policy invalid, and the executor then fails closed with no socket open (EB-59, EB-60; ADR 0036 point 4).

```json
{
  "policy_version": "0.1",
  "limits": { "max_buffer_messages": 50000, "max_items": 500 },
  "log": { "path": "/var/log/portulan/executor-stream.log", "max_bytes": 65536, "keep": 2 },
  "listeners": [
    { "name": "push-udp", "transport": "udp", "bind": "192.0.2.10", "port": 5514, "framing": "datagram" },
    { "name": "push-tcp", "transport": "tcp", "bind": "192.0.2.10", "port": 5515, "framing": "lines_or_octet_counted" }
  ],
  "senders": [
    { "name": "gateway-a", "addresses": ["192.0.2.1", "2001:db8::1"] }
  ],
  "capabilities": [
    { "name": "example_push/messages", "kind": "collect",
      "steps": [ { "listen": { "listeners": ["push-udp", "push-tcp"], "senders": ["gateway-a"], "as": "text" } } ] }
  ]
}
```

- **ES-5** `listeners` is a list of `{name, transport, bind, port, framing}`. `name` matches `[A-Za-z0-9._-]{1,64}` and is unique. `transport` is `udp` or `tcp`. `bind` is an IPv4 or IPv6 literal, with no brackets, no scope and no port. `port` is an integer from 1 to 65535. Two listeners with the same `transport`, `bind` and `port` make the policy invalid (ADR 0041; the details are a choice of this specification).
- **ES-6** `framing` says how messages are cut: `datagram` (required for `udp`, refused for `tcp`), or for `tcp` one of `lines`, `octet_counted`, `lines_or_octet_counted` (ES-13 to ES-17; the words are a choice of this specification, Q6).
- **ES-7** `senders` is a list of `{name, addresses}`. `name` matches `[A-Za-z0-9._-]{1,64}` and is unique; it is the target name that a request carries (ES-23). `addresses` holds at least one IPv4 or IPv6 literal. An IPv4-mapped IPv6 literal is stored in its IPv4 form. An address held by two entries makes the policy invalid, so that a message always belongs to one entry (ADR 0041; the last rule is a choice of this specification).
- **ES-8** A capability whose step is `listen` has `kind` `collect`, exactly this one step, no extractor and no `params`: `{"listen": {"listeners": [<names>], "senders": [<names>], "as": "text" | "base64"}}`. Each list has at least one name, every name must exist in the policy, and `as` is `text` or `base64`. Anything else makes the policy invalid (ADR 0017, ADR 0025; choice of this specification for the shape).
- **ES-9** The capabilities with the steps `read_file` and `run` and the four extractors are those of the base (ADR 0011, ADR 0025). They do not use `listeners`, `senders` or `body.target`, and their answers have no `stream` object.
- **ES-10** The `limits` object holds the base keys `max_output_bytes` and `timeout_s` and these keys, each bounded by an executor ceiling that is also its default (choice of this specification, Q5; none of the values is measured on Portulan):

| Key | Meaning | Ceiling and default |
|---|---|---|
| `max_message_bytes` | The longest TCP message, in octets. A longer one closes its connection. | 65 536 |
| `max_connections` | Simultaneous TCP connections for each listener. | 16 |
| `idle_timeout_s` | Seconds of silence after which a connection is closed. | 600 |
| `max_buffer_messages` | Messages in each buffer. | 50 000 |
| `max_buffer_bytes` | Octets in each buffer. | 33 554 432 (32 MiB) |
| `max_items` | Items in one answer. | 500 |
| `max_answer_bytes` | Octets of item values in one answer, as written (ES-24). | 4 194 304 (4 MiB) |

  One UDP datagram is at most 65 535 octets: it is the limit of UDP.

## 6. The sender check

- **ES-11** A datagram or a TCP connection whose source address, with IPv4-mapped IPv6 addresses unmapped, is in no `senders` entry is dropped before anything is read from it; nothing of it is kept (ADR 0041). A message belongs to the sender entry that holds its address.
- **ES-12** The check is a source-address check. It does not authenticate the sender: syslog over UDP and flow export carry no sender authentication, and a forged source address on the same segment passes the check (ADR 0041). Refusals are counted for each source address for the first 256 distinct addresses, and in one overflow counter beyond (choice of this specification).

## 7. Framing

- **ES-13** `datagram`: one UDP datagram is one message, whatever it holds, an empty one included (RFC 768).
- **ES-14** `lines`: on a TCP connection a message ends at LF; the LF and one CR before it are dropped; an empty line is not a message (RFC 6587 section 3.4.2, non-transparent framing, with LF as the terminator).
- **ES-15** `octet_counted`: a message is a decimal length of 1 to 7 digits, the first from 1 to 9, one space, then that many octets (RFC 6587 section 3.4.1). Anything else, including a length above `max_message_bytes` or a byte other than a digit after the length, closes the connection. A bad shape is counted `framing_error`, a length above the limit `frame_too_large`.
- **ES-16** `lines_or_octet_counted`: each connection is read as `octet_counted` when its first octet is a digit from 1 to 9, and as `lines` otherwise (RFC 6587 section 3.4).
- **ES-17** What a connection held when it closed, or when it was closed for silence, without ending a message is dropped and counted `incomplete_message`. A line longer than `max_message_bytes` closes the connection and is counted `frame_too_large`.

## 8. Messages and buffers

- **ES-18** Each `listen` capability has one buffer for each sender entry it allows. A message received on one of the capability's listeners from one of that entry's addresses is appended with the next sequence number of that buffer, which starts at 1. A message that finds the buffer full (`max_buffer_messages` or `max_buffer_bytes`) is dropped without taking a number, and `buffer_full` is counted.
- **ES-19** Sequence numbers are scoped by an `epoch`: a string that the process makes once at start from the start time in nanoseconds and the process id, matching `[0-9]{1,20}-[0-9]{1,10}`. A restarted receiver never reuses a pair. Nothing is kept across a restart (choice of this specification).
- **ES-20** A message is one JSON object, carried as the text of an item `value`:
  - with `"as": "text"`: `{"text", "listener", "transport", "sender", "received_at"}`, `text` being the octets under the base text rules: each byte that is not part of a valid UTF-8 sequence becomes U+FFFD and a NUL becomes U+0001 (EB-46, EB-47; ADR 0036 point 9);
  - with `"as": "base64"`: `{"data", "listener", "transport", "sender", "received_at"}`, `data` being the octets in Base64 with padding (RFC 4648 section 4), unchanged;
  - `listener` is the listener name, `transport` is `udp` or `tcp`, `sender` is the source address as text, `received_at` is the receiver's clock as RFC 3339 in UTC with milliseconds.

## 9. `collect` on a `listen` capability

```json
{"v":"0.1","id":"c-1","type":"collect","body":{"collection":"example_push/messages","target":"gateway-a","params":{"epoch":"","after":"0"}}}
```

- **ES-21** A `collect` never waits for messages. Nothing in the request can change what is listened to, who may send or how messages are cut (ADR 0017).
- **ES-22** The messages reach the core by `collect`: the core asks and the receiver answers with what it buffered, so that ADR 0036 keeps its rule that every request gets exactly one answer (`SPEC-stream-receiver` Q4).
- **ES-23** `body.target` is one of the capability's sender names. `body.params` has exactly two members: `epoch`, a string that is empty (none known) or matches the pattern of ES-19, and `after`, an integer from 0. Like every parameter, `after` travels as a JSON string, and an integer is 1 to 9 ASCII digits, leading zeros allowed; a JSON number gets `policy.param_invalid` (EB-30, EB-32). An unknown or missing target, a missing or ill-typed parameter, any other parameter and a `params` that is not an object get `refused` / `policy.param_invalid` (EB-32). A capability that the policy does not hold gets `refused` / `policy.action_not_permitted` (EB-29). The charset of `body.target` is that of the sender names (ES-7).
- **ES-24** When `epoch` equals the process's epoch, the messages numbered up to `after` are freed. In every case the items are the messages after that point, in order, at most `max_items` and at most `max_answer_bytes` of item values, each value counted as it is written in the answer, as a JSON string with its escapes. The first message of an answer is returned even when it alone is above `max_answer_bytes`, so that it cannot block its buffer (open points 2 and 3, section 13). When `epoch` differs, nothing is freed and the items start at the buffer's oldest message.
- **ES-25** The answer is a `collected` with the base members of EB-49 and one more, `stream`. `exit_code` is `null`, `truncated` and `timed_out` are `false`: a batch is what was asked for and `more` says that the rest is waiting. Each item has a `value`, which is one message as JSON text.
- **ES-26** The `stream` object is always present: `{"epoch", "first", "last", "more", "listening", "since", "counters", "refused_senders"}`.
  - `first` and `last` are the sequence numbers of the first and the last item, both 0 with no item; `more` is true when messages remain; `listening` is false when one of the capability's listeners is not open; `since` is when the process started listening, as RFC 3339 with milliseconds.
  - `counters` are cumulative since `since`: for this capability and sender, `received` (the messages that arrived for this buffer, those dropped for a full buffer included) and `buffer_full`; for the capability's listeners together, `refused_sender`, `frame_too_large`, `framing_error`, `incomplete_message` and `connections_refused`.
  - `refused_senders` is a list of at most 16 `{address, count}`, the refused source addresses with the highest counts first.
- **ES-27** A capability one of whose listeners is not open, because it could not be opened or has failed, gets `error` / `streams.not_listening`. The other capabilities are served. Opening, failing and closing a listener are logged (ES-30).
- **ES-28** The order of the checks is the base order (EB-27), then the capability, the target, the parameters, and then the listeners (choice of this specification).

## 10. Codes

The table of EB-9 is closed at the base level. This capability adds one code, of type `error`:

| Code | Type | When |
|---|---|---|
| `streams.not_listening` | error | ES-27 |

No answer echoes request data beyond the `id` (EB-9).

## 11. Logging

- **ES-29** Each request answered appends one JSON line (EB-64), an explicit `hello` included and the opening `hello` excluded. For a `collect` the line has `at`, `id`, `capability`, `target`, `outcome`, `items` and, for a refusal or an error, `code`. Parameter values are not logged (EB-65).
- **ES-30** A line `{at, event, listener}` is appended when a listener opens (`listener_open`), fails (`listener_failed`) or closes (`listener_closed`). Rotation follows EB-66.
- **ES-31** No message content is ever logged, in text or in Base64 (ADR 0008, ADR 0028).

## 12. Security properties

- Each listener is a port open on the host. The sender check narrows who is read; it does not stop a forged source address on the same segment, and a flood from an accepted or forged address fills the buffers of that sender only (ADR 0041).
- Messages are lost in three ways that the receiver cannot repair: a datagram lost before it arrives (invisible), a full buffer (counted) and a receiver that is not running (visible as a new `epoch`).
- Every message a declared sender sends to a listener is buffered and handed over, wanted or not.
- The process never connects out and never sends: its sockets only receive (ES-2).

## 13. Open points for the maintainer

These behaviours are neither settled by `SPEC-stream-receiver` nor by the base profile. They are kept conservative in the implementation and bind nobody until the maintainer settles them.

1. **Width of `after`.** The base profile bounds an integer parameter at 9 digits (EB-30). A sequence number of a busy buffer can pass 999 999 999, after which the core cannot acknowledge it. Whether the bound should be wider for this parameter is the maintainer's decision; the implementation applies the base bound.
2. **How `max_answer_bytes` is counted.** The implementation counts each item value as it is written in the answer (a JSON string, with its escapes), so that the bound holds on the answer itself. The spec says "octets" of the answer without saying whether before or after escaping.
3. **A first message above `max_answer_bytes`.** The implementation returns it alone, so that it cannot block its buffer. The spec says "at most `max_answer_bytes`" and does not say what happens to a message that exceeds it by itself (possible only if the policy sets `max_answer_bytes` below the written size of one message). The alternatives, such as dropping it and counting it or refusing the policy, are not chosen.
