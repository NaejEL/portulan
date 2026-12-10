# 0036. Executor protocol: base wire profile

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0008, ADR 0011, ADR 0017, ADR 0025

Drafted by an agent on 10 December 2026 at the maintainer's request ("Oui, ADR d'abord"), from the shell executor specification, and put to him as one question that listed seven recommended choices in one sentence. He accepted them together ("Oui, tout"; the other answer offered was to see them one by one). The alternatives listed at the end of this record were not shown to him, and neither was the rest of the Decision below (the message frame, the code names, the fields of `hello` and `collected`, the finer text rules): it was accepted as part of the draft, not point by point.

## Context

ADR 0011 says the protocol is structured text with no mandatory SDK, that "the written specification is authoritative", and that a test bench examines an executor from the outside. ADR 0017 says the core sends only the name of a collection and its typed parameters. ADR 0025 says what reaches a target is JSON, names a mandatory base and independent capabilities, sets four extractors on the executor (whole output, line, field, key=value), and says "the text rules (line endings, invalid bytes) are written in the contract".

No Accepted ADR says what a message looks like on the wire: how messages are separated, which message types exist, which JSON is accepted, how a refusal differs from a failure, what a result reports, and how output that is not valid text is carried. A feasibility prototype of a shell-only executor implemented one answer to each of these and passed its own bench on five shell environments (that result is still listed as Unverified, U3). The two executor specifications build on that answer. The maintainer asked for an ADR before either is approved.

## Decision

1. **Framing.** One message is one JSON object on one line, ended by LF (newline-delimited JSON). The profile does not depend on the transport (ADR 0011).
2. **Message frame.** Every message is an object with exactly the keys `v` (contract version, `"0.1"`), `id`, `type`, `re` (the `id` of the request answered, or `null`) and `body`. An `id` matches `[A-Za-z0-9._:/-]{1,64}`. An answer echoes nothing of the request but its `id`.
3. **Message types of the base.** Requests: `hello`, `collect`. Answers: `hello`, `collected`, `refused`, `error`. Every input line gets exactly one answer line.
4. **Strict JSON profile.** An executor rejects, as `protocol.malformed`: duplicate keys, trailing data, more than one object on a line, `\u0000`, nesting deeper than 20, keys outside `[A-Za-z0-9_-]`, and invalid UTF-8. Unknown well-formed keys are ignored in a message and rejected in a policy.
5. **Size floor.** Every executor accepts a request of up to 64 KiB (65 536 bytes). A longer one gets `protocol.too_large`; the read stays bounded and the session goes on.
6. **Refusal and failure are different answers.**
   - `refused`: the executor understood and says no. Codes: `protocol.malformed`, `protocol.too_large`, `protocol.unsupported_version`, `protocol.unsupported_capability`, `policy.action_not_permitted`, `policy.param_invalid`.
   - `error`: the executor could not apply its policy. Codes: `executor.policy_unavailable`, `executor.policy_invalid`.
   - Messages attached to a code are constants: no request data appears in them.
   - A missing or invalid policy fails closed: `hello` is still answered, and every `collect` gets an `error`.
7. **`hello`.** Its body declares the executor (`name`, `version`, `implementation`), `contract_versions`, `capabilities` (the words of ADR 0025; `base` is always present), the policy `state` (`ok`, `missing`, `invalid`) and `digest`, and the platform.
8. **`collect` and its result.** The request names a collection and gives typed parameters (`integer`, or `string` with a pattern the policy declares). The `collected` body holds `items` (each a `value`, with a `path` for a file read), `exit_code`, `truncated`, `timed_out`, `started_at` and `duration_ms`. A cut or timed-out result is always marked; it is never presented as complete.
9. **Text rules** (ADR 0025).
   - Output is returned as JSON strings. Each invalid UTF-8 byte becomes one U+FFFD; NUL becomes U+0001.
   - Lines are split on LF only; a CR is kept.
   - The `whole` extractor returns text ending with exactly one LF; `line`, `field` and `key_value` return values without a LF.
   - Every returned string is untrusted text. The executor does not wrap it; the core does (ADR 0028).
10. **Deadlines.** The executor enforces a per-step deadline on the process it starts and reports `timed_out: true`. The core enforces its own deadline by closing the session.
11. **One text.** The rules live in `docs/protocol/executor-base.md`, numbered, each covered by the bench. A capability beyond the base adds its own document and repeats nothing.

## Consequences

- The shell executor and the http executor specifications cite this ADR.
- An executor can be written with a shell and awk: no JSON library is needed to produce or check the profile (subject to U3).
- The names `policy.state`, `executor.policy_unavailable`, `executor.policy_invalid`, `truncated`, `timed_out` and the limit names are Portulan terms (ADR 0010), to be flagged in `docs/glossary.md`.
- Changing any point after executors exist means changing the document, the bench and every executor together; the contract version `v` exists for that.

## The choices put to the maintainer

The question named seven choices, each given here first, and he accepted them together ("Oui, tout"). The alternative after "Not taken" is what the draft had set aside. It was not shown to him; it is kept here for the record.

- **Framing**: newline-delimited JSON, one object per line. Not taken: length-prefixed messages; one JSON document per session.
- **Strictness**: the strict profile of point 4. Not taken: lenient parsing.
- **Refusal and failure**: two answer types, `refused` and `error`. Not taken: one type with a code.
- **One request per session**: the profile allows a mode where one request gets one answer with no opening `hello`; the core can still ask for `hello`. Not taken: every session starts with `hello`.
- **Invalid bytes**: replaced (U+FFFD, and U+0001 for NUL). Not taken: raw bytes in Base64; refusing the collection.
- **Deadline on a target with no `timeout` tool**: the executor enforces it by its own means and the core closes the session as the backstop. Not taken: the executor declares it cannot; the core alone.
- **Size floor**: 64 KiB for a request, the same for every executor. Not taken: a size announced in `hello`.
