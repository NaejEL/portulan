# 0036. Executor protocol: base wire profile

- Status: Proposed
- Decided by: nobody yet
- Drafted by: an agent, 10 December 2026, at the maintainer's request ("ADR first"), from `specs-drafts/SPEC-shell-executor.md`
- Would complement: ADR 0008, ADR 0011, ADR 0017, ADR 0025

**Nothing in this document is decided.** It binds nobody until the maintainer settles it. The section "Proposed decision" is a draft; the section "Questions for the maintainer" lists the choices that are his.

## Context

ADR 0011 says the protocol is structured text with no mandatory SDK, that "the written specification is authoritative", and that a test bench examines an executor from the outside. ADR 0017 says the core sends only the name of a collection and its typed parameters. ADR 0025 says what reaches a target is JSON, names a mandatory base and independent capabilities, sets four extractors on the executor (whole output, line, field, key=value), and says "the text rules (line endings, invalid bytes) are written in the contract".

No Accepted ADR says what a message looks like on the wire: how messages are separated, which message types exist, which JSON is accepted, how a refusal differs from a failure, what a result reports, and how output that is not valid text is carried. A feasibility prototype of a shell-only executor implemented one answer to each of these and passed its own bench on five shell environments (that result is still listed as Unverified, U3). The two executor specifications build on that answer. The maintainer asked for an ADR before either is approved.

## Proposed decision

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

- The shell executor and the http executor specifications can cite this ADR in place of "proposed by this specification".
- An executor can be written with a shell and awk: no JSON library is needed to produce or check the profile (subject to U3).
- The names `policy.state`, `executor.policy_unavailable`, `executor.policy_invalid`, `truncated`, `timed_out` and the limit names are Portulan terms (ADR 0010) and would be flagged in `docs/glossary.md`.
- Changing any point after executors exist means changing the document, the bench and every executor together; the contract version `v` exists for that.

## Questions for the maintainer

Each has a recommendation. None is answered.

- **P1 — Framing.** (a) newline-delimited JSON, one object per line; (b) length-prefixed messages; (c) one JSON document per session. Recommendation: (a). It is the only one a shell can read and write with `read` and `printf`, and the prototype did it.
- **P2 — Strictness.** (a) the strict profile of point 4, where a malformed line is refused; (b) lenient parsing (last duplicate key wins, unknown escapes tolerated). Recommendation: (a). Two parsers that disagree on a lenient input are a way around the policy check; the cost is a hand-written check in each executor.
- **P3 — Refusal and failure.** (a) two answer types, `refused` and `error`, as in point 6; (b) one type with a code. Recommendation: (a). The interface must tell "the target said no" (ADR 0008) from "the target is broken", and the type makes that impossible to miss.
- **P4 — One request per session.** Small devices may run the executor once per connection (an SSH forced command). (a) the profile allows a mode where one request gets one answer and no opening `hello`; (b) every session starts with `hello`. Recommendation: (a), since the opening `hello` costs a process start on a router and the core can still ask for `hello` explicitly.
- **P5 — Invalid bytes.** (a) replace them (U+FFFD, and U+0001 for NUL) and return text; (b) return the raw bytes encoded (Base64) for the core to decode; (c) refuse the collection. Recommendation: (a). It keeps the executor trivial and the answer readable; the price is that binary output cannot be recovered exactly, which no first-version collection needs (to be checked against the collector specifications).
- **P6 — Deadline when the target has no `timeout` tool.** (a) the executor enforces the deadline by its own means and the core closes the session as the backstop (point 10); (b) the executor declares in `hello` that it cannot enforce one; (c) only the core enforces. Recommendation: (a). One of the first targets has no such tool.
- **P7 — Size floor.** (a) 64 KiB for a request, the same for every executor; (b) a size announced in `hello`. Recommendation: (a) for the first version: a request carries only a name and parameters, and a fixed floor needs no negotiation.
