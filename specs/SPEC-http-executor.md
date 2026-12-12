# SPEC — HTTP collection executor next to the core (ADR 0023)
Status: DELIVERED
Blocking questions: Q1
Files scope: Cargo.toml, Cargo.lock, executors/http/**, docs/protocol/executor-http.md, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, docs/supply-chain.md, README.md
Depends on: SPEC-core-model-and-collector-output, SPEC-shell-executor
Priority: 4

## Context

- **ADR 0023 (Accepted)**: an "http" executor runs next to the core, with its own local policy, and performs HTTP API collections. The credential reaches it from the vault with each request. It is an implementation of the contract like any other (ADR 0011).
- **ADR 0017 (Accepted)**: the core sends only the name of a collection and its typed parameters, never a command, an argument list or a script. The executor's local policy maps each name to what it runs. A request naming a collection the policy does not know is refused. For this executor, "what it runs" is one HTTP request whose URL, method and extraction come from the policy.
- **ADR 0011 (Accepted)**: every executor must implement a minimal base level: run a described collection (run a command, read a file, extract a field) and apply the local policy. Higher levels are optional. The protocol is structured text and needs no SDK. When module-to-service traffic travels in clear, the product shows it; it neither hides nor forbids it. **ADR 0025 (Accepted)** clarifies this as a mandatory base (named collection, file read, simple extraction) plus independent capabilities, `http` among them. It sets **four minimal extractors on the executor** (whole output, line, field, key=value): "everything else is extracted by the core". What reaches a target is JSON. So a JSON-pointer extractor on the executor would contradict ADR 0025 (see Q4).
- **ADR 0024 (Accepted)**: API keys and tokens are allowed for API collection if the credential has a read-only role and expires when the product allows it. ADR 0034 amends its read-only role.
- **ADR 0029 (Accepted)**: "Portulan sends only GET requests" to OPNsense; a TLS fingerprint that changes is an alert. ADR 0034 amends the first sentence: a rule written for one product is expressed through the module's setting, not as a special case in the executor.
- **ADR 0034 (Accepted)** decides two things for this executor:
  - The credential header is generic: "The executor's policy describes the name of the authentication header and its prefix. The http executor knows no product." Scope 5 implements it.
  - "Accepted request methods are a setting of each module", with no product-specific exception.
- **ADR 0037 (Accepted)** settles that setting: "The module's manifest declares the request methods it uses", and "anything beyond GET is an explicit opt-in by the user, in the front end. Without that opt-in, only GET is accepted." The executor's local policy contains a method other than GET only after that opt-in. The opt-in and the generation of the policy are on the core side and outside this spec. The executor-side mechanism is unchanged: the method is a field of each policy capability, and the executor sends that method and no other (scope 4).
- **ADR 0036 (Accepted)** fixes the base wire profile: newline-delimited JSON, the message frame, the strict JSON profile, the 64 KiB request floor, `refused` and `error` as two answer types with their codes, the `hello` and `collected` bodies, the text rules and the deadlines. This spec implements it and proposes nothing in its place.
- **ADR 0038 (Accepted)**: "A destination that a module declares as internet access (for example endoflife.date, ADR 0035) is checked by ordinary validation against public root certificates. An appliance stays pinned by fingerprint (ADR 0029)." It adds that the root set is "one more dependency, to be weighed under the supply-chain rules", whose size "is not measured yet". Scope 6 gives each target one of the two trust modes (Q27 for where the roots come from).
- **ADR 0035 (Accepted)**: for an appliance read over HTTP, "the user creates the key on the appliance and pastes it into Portulan together with the TLS fingerprint". Nothing is pasted on the appliance. The pinned fingerprint of scope 6 is that pasted value, and the credential of scope 5 is that pasted key, sent from the vault with each request (ADR 0023).
- **ADR 0026 (Accepted)**: this executor reads Proxmox Backup Server with a read-only API token, and reads applications installed outside packages through their own API, one module each (ADR 0035 names the first three). Proxmox Backup Server and Proxmox VE send their token in an `Authorization` header that is neither Basic nor Bearer, and several applications take their key in a header of their own. The generic header of ADR 0034 covers them.
- **ADR 0008 (Accepted)**: the core asks and the target decides. The executor runs under a dedicated unprivileged account. Every action is logged twice, once in the core and once on the target, and the target log rotates.
- **ADR 0028 (Accepted)**: every string read from equipment is wrapped in an envelope with a `provenance` field. SPEC-core-model-and-collector-output and SPEC-module-runtime place that wrapping in the core. This executor returns plain values, which the protocol text marks as untrusted.
- **ADR 0013 / 0016 / 0021 (Accepted)**: few dependencies, each one chosen deliberately. Versions are pinned by hash in `Cargo.lock`. Only crates.io is allowed. The licence allow-list is in `deny.toml`. `unsafe_code = "deny"` is set at workspace level. The build runs offline in a `--network none` container, after an isolation probe. The audit refuses `[patch]`/`[replace]`. The fetch step blocks on yanked crates. The entry point is `bash tools/supply-chain/check-all.sh` (`docs/supply-chain.md`).
- **Proposed material, not decided**:
  - `docs/drafts/contract.md` held the first wire-profile proposals; ADR 0036 now decides that profile. Still only proposed there: C5.9 (a) sends the credential with each request, and C5.11 (a) pins the TLS certificate (ADR 0023, ADR 0029 and ADR 0035 cover both for appliances).
  - The policy shape of the shell-executor feasibility prototype (`prototypes/shell-executor/policy.example.json`; the prototype describes itself as throwaway and is git-ignored).
  - `docs/drafts/collectors-v1-targets.md` §2.8 lists PBS collections as GET path templates with typed parameters (`{node}`, `{store}`), some with fixed query strings and several requests per collection. §2.1 records that PBS tokens use `Authorization: PBSAPIToken=TOKENID:TOKENSECRET` (vendor documentation, not tested live). §5 item 3 records that OPNsense passes key and secret as HTTP Basic credentials; that was verified on the maintainer's firewall (OPNsense 26.7, 3 October 2026).
- **The one event stream the first modules read, as observed** (the executor stays product-agnostic; this is the evidence scope 7a and AC25 are sized on). `/api/diagnostics/cpu_usage/stream` of OPNsense, verified on the maintainer's firewall (OPNsense 26.7, 9 October 2026): it answers a GET carrying the Basic credential, sends about one event every second, each made of the line `event: message` and one `data:` line holding a JSON object, and does not end by itself. Read in the OPNsense source and documentation (`opnsense/core`, tag 26.7.3), not observed: the controller sets `Content-Type: text/event-stream` and `Cache-Control: no-cache` whatever the request carries, so no `Accept` header is needed; the first event is an average since boot, which is what `discard` is for; another stream of the same product (`/api/diagnostics/firewall/stream_log`) is closed by the server after about 60 seconds, which is the `closed` end. The script behind the stream prints one event per second (`iostat -w 1`), so one event after one discarded fits well inside `within_seconds` 5.
- **Repository state**:
  - The workspace (`Cargo.toml`) has one member, `core`, and `exclude = ["tools"]`. There is no `executors/` directory.
  - The base wire profile is ADR 0036. Its full text, the policy format and the numbered rules are in `docs/protocol/executor-base.md`, which SPEC-shell-executor writes. This spec depends on it and does not restate it (Q19). What the `http` capability adds goes into `docs/protocol/executor-http.md`.
  - **ADR 0032** lets a module script request further collections through the host. Nothing changes here: this executor still receives one `collect` request per collection.
  - `tools/supply-chain/check-all.sh` asserts exactly one workspace package with no dependency (functions `ac1` and `ac2`). It also fails AC15 if the root build log contains the string `fixture` (function `ac15`). Adding a crate breaks `ac1`/`ac2` unless the dependency spec has already changed them (Q17).

## Scope

1. A new workspace crate at `executors/http/`, package `portulan-executor-http` (Q18). It has a binary target, inherits `[workspace.package]` and `[lints] workspace = true`, and has `publish = false`.
2. **Wire profile**: the base profile of ADR 0036, as written in `docs/protocol/executor-base.md` (Q19), on stdin/stdout (Q22). The points below are recalled from it, and the ADR wins where they differ:
   - Framing is newline-delimited JSON. Requests are `hello` and `collect`; answers are `hello`, `collected`, `refused` and `error`. Every input line gets exactly one answer line. This executor emits a `hello` at session start and also answers an explicit `hello` request.
   - The strict JSON profile rejects duplicate keys, trailing data, `\u0000`, nesting deeper than 20, and keys outside `[A-Za-z0-9_-]`.
   - Requests over 64 KiB are refused with `protocol.too_large`, and the read stays bounded.
   - Unknown well-formed keys are ignored in messages and rejected in the policy.
   - The only request data an answer echoes is the `id`, restricted to `[A-Za-z0-9._:/-]{1,64}`.
3. **Local policy**:
   - One JSON file, read once at start.
   - It declares targets (Q6): name, `https://` base URL (or `http://` with `"in_clear": true`, Q8), a `tls` object giving the trust mode (scope 6, absent for an `in_clear` target) and an optional credential description (scope 5). A target with no `credential_header` is sent no credential.
   - It declares capabilities in the policy format of `docs/protocol/executor-base.md`, with one more step kind, `http_request`: the targets the capability allows, a `method`, a path template with typed parameters, an optional `query` list, limits and an extractor. Parameter types are those of the base: `integer`, and `string` with a pattern.
   - A `query` entry is a name with either a constant `value` or a `param` naming a declared parameter (for example `ns` taken from the parameter `ns`). The order of the list is the order sent.
   - It declares a `log` section.
   - A missing or invalid policy fails closed: `hello` still answers, and every `collect` gets an `error`.
4. **One HTTP request, with the policy's method** (ADR 0034):
   - `method` is a required field of each `http_request` step. Its value is one token of a closed list (Q23), written in upper case. A missing `method`, or a value outside the list, makes the policy invalid.
   - The executor sends exactly that method. The request cannot choose or change it (AC10).
   - Which methods a generated policy may contain comes from the module's manifest and the user's opt-in (ADR 0037) and is outside this spec. The executor contains no rule about any product and gives `GET` no special treatment.
   - No request body is sent, whatever the method (Q25). A method that normally carries a body is sent with `Content-Length: 0`.
   - The URL is the target's base URL, plus the policy path with validated, percent-encoded parameters in its declared slots, plus the query built from the `query` list. A parameter value is percent-encoded as a path segment or as a query component according to where it goes, so it cannot add a segment, a `?`, a `&`, a `=` or a `#`.
   - Redirects are not followed (Q14). Proxy environment variables are ignored. There is no response decompression.
5. **Credential with each request** (Q10), in a header the policy describes (ADR 0034):
   - The target's policy entry holds `credential_header`: the header `name`, an optional constant `prefix`, and a `form`.
   - Form `value` is the generic one: the request's credential supplies one secret value, and the header sent is the prefix followed by that value. A Bearer token (RFC 6750) is this form with name `Authorization` and prefix `Bearer `. A product's own token header is this form with its own name and prefix.
   - Form `basic` (RFC 7617) exists because that scheme encodes two parts: the credential supplies `user_id` and `password`, and the value sent after the prefix `Basic ` is their Base64 encoding. It is an IETF scheme, not product knowledge (Q24).
   - The request cannot set or change the name, the prefix or the form. A credential whose shape does not fit the target's form is refused.
   - The credential is held only for the duration of the request. It is never written to disk, logs, stdout or stderr, and, for an `https://` target, never sent before the certificate check of scope 6 succeeds. An `in_clear` target has no certificate check: its credential, when the policy gives it a `credential_header`, is sent in clear, and the answer shows it with `"in_clear": true` (Q8, maintainer's decision, 12 December 2026).
6. **TLS, with one of two trust modes per target** (ADR 0029, ADR 0038). Each target's `tls` object has a required `trust` field:
   - `"trust": "pin"`, with `"pin": "sha256:<64 lowercase hex>"`: the SHA-256 of the end-entity certificate (Q7). It is the fingerprint the user pasted into Portulan at enrolment (ADR 0035). A self-signed certificate is accepted when it matches. A mismatch aborts before any HTTP byte is sent and yields `error` `http.pin_mismatch` (Q13). This is the mode of every appliance.
   - `"trust": "public_roots"`, with no `pin`: ordinary validation of the certificate chain against the root set, of the validity dates, and of the host name of the base URL. A failure aborts before any HTTP byte is sent and yields `error` `http.tls_failed`. This is the mode of a destination that a module declares as internet access.
   - The root set is a file of PEM certificates whose path is the policy's top-level `public_roots_file` (Q27). It is read once at start. A policy that has a `public_roots` target and no readable, non-empty root file is invalid. Tests point it at a test CA.
   - Any other `trust` value, a `pin` with `public_roots`, or `pin` mode without a `pin`, makes the policy invalid. The request cannot choose or change the mode.
7. **Limits**: a response-size cap (Q11) and connect and total timeouts (Q12), set per capability within executor ceilings.
7a. **Bounded read of an event stream** (ADR 0025 "streams"; ADR 0040, the maintainer on 11 December 2026: "Ben un collecteur qui lit des flux, ça semble évident"; Q28). Some endpoints answer with a stream of server-sent events that never ends (the WHATWG HTML standard's `text/event-stream`; "event" and "data" are its terms). An `http_request` step may carry a `stream` object with exactly three integer members: `events` (1 to 64, how many events to return), `within_seconds` (1 to 30) and `discard` (0 to 8, how many leading events of the connection to drop, for a source whose first events are not current values). For such a step:
   - the request is sent as any other (same method, URL, credential, TLS and redirect rules); the executor adds no header of its own. A `stream` step is never read as an ordinary response, and an ordinary step never as a stream;
   - `connect_timeout_s` and `timeout_s` bound the time until the response status and headers are read. A deadline reached before then gives `timed_out: true` and no value, as for any request;
   - the executor recognises the stream at the headers, before reading any body: a `Content-Type` whose media type is `text/event-stream`. With any other media type, or none, it reads no body and answers `collected` with no item, the `http_status`, and `sample` `{"events":0,"discarded":0,"ended_by":"not_a_stream"}`;
   - from the end of the headers it reads the body as it arrives, whatever its framing (chunked, or until close), and parses it as that standard describes, for the part it uses: lines end with LF, CR LF or CR; an event ends at an empty line; the event's data is the values of its `data:` lines (one leading space dropped) joined by LF; lines starting with `:` and the fields `event`, `id` and `retry` are ignored; an event with no `data:` line is not an event. The base text rules apply to the data;
   - the first `discard` events are dropped. The read stops at the first of: `events` events kept, `within_seconds` elapsed since the end of the headers, the server ending the body, or the size cap. The executor then closes the connection;
   - the answer is `collected`, with one item per kept event (its data), in order, and `sample`: `{"events": <kept>, "discarded": <dropped>, "ended_by": "count" | "duration" | "closed" | "not_a_stream"}`. An unfinished last event is not returned. `truncated` and `timed_out` are `false`: a sample is what was asked for, it is marked as a sample, and it is never presented as a complete answer (ADR 0036). Fewer events than asked, or none, is a valid sample: an interruption shows as missing events, never as invented values;
   - when the bytes read reach `max_response_bytes` before any other bound, the answer has `truncated: true`, no item and no `sample`;
   - the extractor of a `stream` step must be `whole`; another extractor makes the policy invalid. So does a `stream` object with a missing, non-integer or out-of-range member, or an unknown member;
   - `hello` declares the capability `streams` beside `http` (ADR 0025: each capability is declared by the executor). A step without `stream` behaves exactly as before: an endless body still ends as `truncated` or `timed_out` (AC16, AC17);
   - each request opens its own connection and closes it. Nothing stays subscribed between two requests.
8. **Extraction**: the body goes through the four extractors of ADR 0025 (`whole`, `line`, `field`, `key_value`) with the base text rules. There is no JSON-pointer extractor (Q4). The `collected` answer also reports `http_status`, `truncated` and `timed_out`.
9. **Base steps** `read_file` and `run` (argv only), so that the executor meets the mandatory base of ADR 0011 and ADR 0025 (Q3).
10. **Audit log**: one JSON line per `collect` request, rotated per the policy `log` section.
11. **Tests** against an in-process mock HTTPS server on 127.0.0.1, run by `bash tools/supply-chain/build.sh` inside the `--network none` container. Test certificates are generic and committed (Q16).
12. `docs/protocol/executor-http.md`: what the `http` capability adds to the base protocol (the `http_request` step and its `method`, the `stream` object, the event parsing and the `sample` field of scope 7a, the `query` list, targets, the credential header and its two forms, the two trust modes, the `http.*` codes, `http_status`), with numbered rules. Each rule cites the Accepted ADR behind it (ADR 0023, 0029, 0034, 0035, 0037, 0038) or is marked as a choice of this specification that no ADR fixes.
13. `executors/http/README.md`: policy format with a generic example (RFC 5737 addresses), messages, credential header and credential shapes, the two trust modes, pin format with the command that computes it, the root file, limits, log, and the dependency table.
14. The minimum changes to `tools/supply-chain/check-all.sh` (Q17), `docs/supply-chain.md` ("What is where": the new crate) and `README.md` (one sentence) needed so that everything stays accurate and passes.

## Acceptance criteria

`<base>` stands for the commit this spec's branch starts from. "The build log" means the output of `bash tools/supply-chain/build.sh`. "Test `X` passes" means the build log contains a line `test X ... ok` for crate `portulan-executor-http`. "The mock" means the test's in-process HTTPS server, which records every accepted connection and every received request (method, target, headers). "0 connections" means it recorded no accepted TCP connection.

- [ ] AC1 — **Workspace crate.** The amended `ac1` of `check-all.sh`, which already reads `cargo metadata` in the container, asserts a package `portulan-executor-http` with manifest `executors/http/Cargo.toml` and a target of kind `bin`, and prints PASS. `executors/http/Cargo.toml` contains `[lints]` with `workspace = true`, takes `license` and `publish` from the workspace, and the root `Cargo.toml` lists `executors/http` in `members`.
- [ ] AC2 — **Supply chain.** `bash tools/supply-chain/fetch.sh` exits 0 and prints `yanked check: PASS`. Then `bash tools/supply-chain/check-all.sh` exits 0 (its own AC5 does the fetch on a fresh clone) and its last line is `check-all: PASS`. The root build log contains no occurrence of the string `fixture` (required by `ac15`).
- [ ] AC3 — **Dependencies justified.** `executors/http/README.md` has a section `## Dependencies` with one row per direct `[dependencies]` and `[dev-dependencies]` entry. Each row gives the crate name, the exact version found in `Cargo.lock`, the SPDX licence expression and a one-sentence reason. The section also states the total number of registry packages in `Cargo.lock`, and that number equals the output of `grep -c '^source = "registry+' Cargo.lock`. No dependency uses `git` or a `path` outside the workspace.
- [ ] AC4 — **Policy untouched.** `git diff --exit-code <base> -- deny.toml docs/adr CLAUDE.md core/` exits 0.
- [ ] AC5 — **No unsafe.** `grep -rnE 'unsafe|allow\(unsafe_code\)' executors/http/src` prints nothing.
- [ ] AC6 — **Hello.** Test `hello_declares_http_and_policy_digest` passes. It asserts that:
  - the first stdout line is a `hello` with `v` = `"0.1"` and `body.executor.name` = `"portulan-executor-http"`;
  - `body.capabilities` is exactly `["base", "http", "streams"]` (ADR 0025; the same key as the shell executor; `streams` for the bounded read of scope 7a, ADR 0040, as AC25 requires);
  - `body.policy.digest` equals `sha256:` followed by the SHA-256 of the policy file bytes.
- [ ] AC7 — **Strict framing.** Test `strict_profile_rejects_malformed` passes. Each of these lines gets a `refused` answer with code `protocol.malformed`, and the next valid request on the same session is still answered:
  - a duplicate key;
  - trailing data after the object;
  - two objects on one line;
  - a `\u0000` in a string;
  - nesting depth 21;
  - a key containing `.`;
  - invalid UTF-8.

  Test `oversized_request_refused` passes: a 10 MiB line gets `protocol.too_large` and the session keeps working.
- [ ] AC8 — **Fail closed on the policy.** Test `policy_fail_closed` passes. For each policy below, `hello` is still emitted, every `collect` gets an `error` of code `executor.policy_unavailable` or `executor.policy_invalid`, and the mock records 0 connections:
  - policy missing;
  - not JSON;
  - a duplicate key;
  - an unknown key;
  - an `http_request` step with no `method`;
  - a `method` outside the closed list (`TRACE`, `CONNECT`, `FETCH`, and `get` in lower case);
  - a `body` key in an `http_request` step;
  - a `query` entry with both `value` and `param`, or naming an undeclared parameter;
  - an `http://` base URL without `"in_clear": true`, or with a `tls` object (Q8);
  - a malformed pin;
  - a `tls` object with no `trust`, with a `trust` other than `pin` or `public_roots`, with `public_roots` and a `pin`, or with `pin` mode and no `pin`;
  - a `public_roots` target when `public_roots_file` is absent, unreadable, or holds no certificate;
  - an extractor kind outside the four;
  - a JSON-pointer extractor.
- [ ] AC9 — **Unknown collection, unknown target and unsupported requests.** Test `off_policy_requests_refused` passes:
  - an unknown collection name gets `policy.action_not_permitted`;
  - a target the capability does not allow gets `policy.action_not_permitted`;
  - a request of type `act` gets `protocol.unsupported_capability`;
  - `v` = `"9.9"` gets `protocol.unsupported_version`.

  The mock records 0 connections. No answer contains a sentinel string placed in the refused collection name.
- [ ] AC10 — **The policy's method and URL only.**
  - Test `request_cannot_override_url_method_headers` passes. A valid `collect` for a capability whose policy method is `GET`, whose body also carries the keys `url`, `method` (`POST`), `path`, `query`, `headers`, `body` and `base_url` (with other values), makes the mock record exactly one request. That request has method `GET` and the request target equal to the policy base path plus the path template and query. No header named in the request body is present, and the mock receives no body.
  - Test `method_comes_from_policy` passes. For each method of the closed list (Q23), a capability declaring it makes the mock record exactly one request with that method. For every method other than `GET` and `HEAD`, the request carries `Content-Length: 0`. No request carries a body.
- [ ] AC11 — **Typed path and query parameters.** Test `path_params_validated` passes:
  - a valid parameter appears percent-encoded in its declared slot;
  - each of these values gets `policy.param_invalid` with 0 connections: `../x`, `%2e%2e`, `a/b`, `a?b`, `a#b`, a value failing the policy pattern, 257 bytes, and a missing required parameter.

  Test `query_params_encoded` passes. With a policy `query` of `[{"name":"skipsmart","value":"1"},{"name":"ns","param":"ns"}]`:
  - the parameter value `a b&c=d#e` reaches the mock as the single query component `ns=a%20b%26c%3Dd%23e`, after `skipsmart=1`, and the mock sees exactly two query components;
  - a request that carries a parameter the capability does not declare gets `policy.param_invalid` with 0 connections.
- [ ] AC12 — **Credential header.**
  - Test `header_form_value` passes. With a target whose policy says `{"name": "Authorization", "prefix": "ExampleToken=", "form": "value"}`, the mock receives `Authorization: ExampleToken=<value>` exactly. With `{"name": "Authorization", "prefix": "Bearer ", "form": "value"}`, it receives `Authorization: Bearer <value>` exactly. With `{"name": "X-Api-Key", "form": "value"}`, it receives `X-Api-Key: <value>` and no `Authorization` header.
  - Test `header_form_basic` passes: with `{"name": "Authorization", "prefix": "Basic ", "form": "basic"}`, the mock receives `Authorization: Basic <base64 of user_id ":" password>` exactly (RFC 7617).
  - Test `credential_header_policy_checked` passes. A policy whose header name is not an RFC 9110 token, or is one of `Host`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Cookie` (any letter case), or whose `form` is neither `value` nor `basic`, or whose prefix contains a control character, is invalid (`executor.policy_invalid`, 0 connections).
  - Test `credential_shape_enforced` passes. Each of these gets `policy.param_invalid` with 0 connections: a credential whose shape does not fit the target's form, a missing credential when the target declares a `credential_header`, a `user_id` containing `:`, a credential containing a control character, and a credential that carries a `name`, `prefix` or `form` key.
  - `grep -rniE 'opnsense|proxmox|pbsapitoken|pveapitoken|lidarr|navidrome|slskd' executors/http/src` prints nothing (ADR 0034: the executor knows no product).
- [ ] AC13 — **Credential never stored or echoed.** Test `credential_never_persisted_or_echoed` passes. It runs, with a sentinel password and a sentinel token, one success, one refusal, one pin mismatch, one timeout and one over-size response. Afterwards neither sentinel (nor its Base64 form) appears in stdout, in stderr, in any log file, or in any file under the test's temporary directory.
- [ ] AC14 — **Pinning.**
  - Test `pin_match_accepts_self_signed` passes: a self-signed test certificate (no CA, subject not matching `127.0.0.1`) whose fingerprint is pinned gives `collected`.
  - Test `pin_mismatch_sends_nothing` passes: with another fingerprint pinned, the answer is `error` with code `http.pin_mismatch`, the mock records no HTTP request bytes and no `Authorization` header, and the audit log line has outcome `error` and code `http.pin_mismatch`.
- [ ] AC24 — **Public roots** (ADR 0038). The tests use a test CA, committed under `executors/http/tests/`, as the root file, and mock certificates whose SAN is the IP address `127.0.0.1`. No test reaches a public site. Every committed certificate that must be valid has a `notAfter` in 2125 or later, so that the tests do not start failing with time; the expired one has a `notAfter` in the past.
  - Test `public_roots_accepts_valid_chain` passes: a mock certificate issued by the test CA gives `collected`.
  - Test `public_roots_rejects_bad_certificates` passes. Each of these gives `error` with code `http.tls_failed`, the mock records no HTTP request bytes and no credential header, and the audit log line has outcome `error` and code `http.tls_failed`: a certificate issued by another CA; a self-signed certificate; an expired certificate; a certificate whose SAN is only `example.test`.
  - Test `pin_mode_ignores_roots` passes: a target in `pin` mode whose certificate is issued by the test CA and whose pin is another fingerprint gives `http.pin_mismatch`.
  - Test `trust_mode_comes_from_policy` passes: a `collect` whose body carries `tls`, `trust` or `pin` keys changes nothing in the two cases above.
  - Test `target_without_credential_header` passes: a `public_roots` target with no `credential_header` gives `collected` when the request carries no credential, and the mock receives no `Authorization` header; a request that carries a credential for it gets `policy.param_invalid` with 0 connections.
  - `grep -rniE 'endoflife' executors/http/src` prints nothing.
- [ ] AC15 — **No redirect, no proxy, no compression.**
  - Test `redirect_not_followed` passes: a `302` with `Location` pointing to a second mock gives `collected` with `http_status` 302, and the second mock records 0 connections.
  - Test `proxy_environment_ignored` passes: with `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` set to a second listener, that listener records 0 connections and the request reaches the target mock.
  - Test `no_compression_requested` passes: no received request carries an `Accept-Encoding` header listing `gzip`, `deflate` or `br`.
- [ ] AC16 — **Size cap.** Test `response_size_capped` passes for a `Content-Length` body over the cap, for an endless chunked body and for an endless body without length. Each one answers, within the total timeout, `collected` with `truncated: true` and no extracted value (Q11).
- [ ] AC17 — **Timeouts.** Test `slow_server_times_out` passes: a mock that accepts and never answers gives `collected` with `timed_out: true` within the policy total timeout plus 2 s. Test `slow_body_times_out` passes: a body sent at 1 byte per second is cut at the total timeout with `timed_out: true`.
- [ ] AC25 — **Bounded read of an event stream (scope 7a).** These tests pass against the in-process mock server, inside the `--network none` container. Unless stated, the mock answers with `Content-Type: text/event-stream`.
  - `stream_sample_ends_by_count`: the mock sends one event every 200 ms without end, as chunked data; with `events` 2, `within_seconds` 10 and `discard` 1 the answer arrives within 3 s, is `collected` with exactly the second and third events' data as items, `sample` `{"events":2,"discarded":1,"ended_by":"count"}`, `truncated` false, `timed_out` false and the `http_status` sent; the mock sees the connection closed;
  - `stream_sample_ends_by_duration`: the mock sends one event, then nothing; with `events` 2, `within_seconds` 2 and `discard` 0 the answer arrives within 4 s with one item and `ended_by` `"duration"`; with `discard` 1 it has no item, `events` 0 and `discarded` 1. A mock that sends headers and no event gives no item, `events` 0, `discarded` 0, and neither `truncated` nor `timed_out`;
  - `stream_sample_ends_by_close`: the mock sends two events and closes, with no `Content-Length`; with `events` 5 the answer has two items and `ended_by` `"closed"`;
  - `stream_events_are_parsed`: CR LF and lone LF endings; an event with two `data:` lines gives one item with the two values joined by LF; `data:x` and `data: x` both give `x`; a comment line (`: keep-alive`), `event:`, `id:` and `retry:` lines add nothing; an event with no `data:` line is not counted; an event whose empty line has not arrived when the read stops is not an item; invalid UTF-8 follows the base text rules;
  - `stream_recognised_at_the_headers`: a mock answering `application/json` with a body gives `collected` with no item and `ended_by` `"not_a_stream"`, and the test shows the executor returned without waiting for the body; `text/event-stream; charset=utf-8` is recognised;
  - `stream_respects_size_cap_and_header_deadline`: a single event longer than `max_response_bytes` gives `truncated: true`, no item and no `sample`; a mock that accepts and never sends headers gives `timed_out: true` within the total timeout plus 2 s;
  - `stream_policy_is_checked`: `events` 0 or 65, `within_seconds` 0 or 31, `discard` −1 or 9, a missing member, a string value, an unknown member, and an extractor other than `whole` each make the policy invalid (`executor.policy_invalid`, as AC8);
  - `stream_keeps_request_rules`: pinning, the credential header, the method and the no-redirect rule apply to a `stream` step as AC10, AC12, AC14 and AC15 show for a plain one, and a request body cannot add or change `stream`;
  - `hello_declares_streams`: `hello` lists `streams` among the capabilities;
  - a step without `stream` is unchanged: AC16 and AC17 still pass as written, and an event stream read by a plain step ends as `truncated` or `timed_out`.
- [ ] AC18 — **Extraction and text rules.**
  - Test `body_extractors` passes. With the body `{"a":1}` and no final newline, `whole` returns `{"a":1}\n` exactly. `line`, `field` and `key_value` return the expected values from a multi-line body. A body containing NUL and the invalid byte `0xFF` returns U+0001 and one U+FFFD respectively.
  - Test `non_success_status_reported` passes: a `404` gives `collected` with `http_status` 404 and the body extracted by the same rules.
- [ ] AC19 — **Base steps.**
  - Test `base_read_file_step` passes: a policy `read_file` capability returns the file's content through `line`.
  - Test `base_run_step_argv_only` passes: an argv containing `;`, `$(…)` and a backtick is run without a shell, and the output comes back literally. No file is created by the payload.
- [ ] AC20 — **Audit log.** Test `audit_log_lines_and_rotation` passes:
  - each `collect` (success, refusal, error) adds exactly one JSON line with `at` (RFC 3339 UTC), `id`, `capability`, `target`, `outcome`, `duration_ms`, plus `code` when refused or errored, and `method` and `http_status` when a request was sent;
  - with `max_bytes` 4096 and `keep` 2, after 500 requests no more than 3 log files exist (`keep` + 1, EB-66, like the shell executor; maintainer's decision, 12 December 2026) and none exceeds 4096 bytes.
- [ ] AC21 — **Test certificates generic.** The committed test certificates and keys live only under `executors/http/tests/`. Their subject and SAN contain only `example.test`, `127.0.0.1` or RFC 5737 addresses; the test CA is named `Portulan test CA` and is referenced by no file outside `executors/http/tests/`. `grep -rn 'tests/' executors/http/src` shows no reference to them from non-test code. They are generated by a documented `openssl` command (Q16), kept in a script under `executors/http/tests/`; no Rust certificate generator is committed.
- [ ] AC22 — **Documentation.** `executors/http/README.md` exists in English and has the sections `## Policy`, `## Messages`, `## Credentials`, `## Pinning` (with a command that prints the `sha256:` fingerprint of a certificate), `## Public roots` (which file, who maintains it, what happens when it is missing), `## Limits`, `## Audit log` and `## Dependencies`. Its examples use only RFC 5737 addresses or `example.test`. `docs/supply-chain.md` names `executors/http/` in "What is where".
- [ ] AC23 — **Protocol text.** `docs/protocol/executor-http.md` exists in English. It refers to `docs/protocol/executor-base.md` for everything the base defines and repeats none of its rules. Every rule in it has an ID `EH-<n>`, and either cites the Accepted ADR behind it or is marked as a choice of this specification that no ADR fixes. Every fenced `json` block in it parses under the strict profile (a test of this crate checks it).

## Out of scope

- A JSON-pointer or regular-expression extractor on the executor (ADR 0025 puts them on the core; Q4).
- Request bodies (Q25), cookies, HTTP/2, response decompression, and following redirects.
- The module's declared methods, the user's opt-in beyond GET in the front end, and how a policy is generated from them (ADR 0034, ADR 0037).
- Installing or updating the root certificates of the host (Q27).
- The core side: the vault, how the core launches the executor, the enrolment screen where the user pastes the key and the fingerprint (ADR 0035), generating or delivering the policy, showing pin mismatches as alerts, and the core-side log.
- Deployment: the dedicated OS account, its limits, packaging, and service units.
- Concrete collector modules (OPNsense, PBS, applications) and their policy entries.
- Policy signatures, `actions` and `scripts` capabilities, and concurrency (`executor.busy`). Of `streams`, only the bounded read of scope 7a is in scope: no subscription, no stream kept open between requests, no push to the core.
- Changes to `deny.toml`, `core/`, Accepted ADRs and `CLAUDE.md`.

## Risks

- **Pin verifier soundness.** A custom TLS verifier that compares the certificate fingerprint but skips verification of the handshake signature would accept anyone replaying the pinned certificate. No black-box test here proves the signature is checked. Review must confirm it.
- **Licences and dependency count of the TLS stack (UNVERIFIED).**
  - rustls's default crypto provider (aws-lc-rs) may bring an `OpenSSL`-style licence term and a C/CMake build. `ring` is believed to be `Apache-2.0 AND ISC`.
  - `webpki-roots` is believed to be `CDLA-Permissive-2.0`, which is not in the allow-list. A ureq feature set that pulls it in would fail the audit, and an exception is the maintainer's decision. Q27's default avoids it by reading a root file.
  - **Root set (ADR 0038), UNVERIFIED.** Whether the locked crates can parse a PEM root file and validate a chain and a host name with no further package (rustls with rustls-webpki and rustls-pki-types is the assumption) is not measured. The Builder measures the packages added for `public_roots`, states them under AC3, and stops and reports if any of them fails ADR 0016's rules (licence allow-list, crates.io only) instead of adding an exception.
  - The registry package count for ureq with rustls and ring is estimated at about 20 to 30 and is not measured. AC3 forces the real figures.
- **C build in the offline container.** `ring` compiles C and assembly in a build script. The pinned `rust` image provides `cc`, `gcc` and `ar` (ADR 0030). Whether the `ring` build needs anything else (an assembler front end, `perl`) is UNVERIFIED.
- **Loopback in `--network none`.** The tests assume `lo` is up and bindable in the build container (UNVERIFIED in this repository, though the probe already requires loopback-only).
- **Credential in memory.** "Never stored" here means not persisted or echoed. The secret still sits in process memory for the request's duration, and no zeroing crate is proposed. A core dump or swap could expose it.
- **Blast radius.** This executor holds, request by request, the credentials of every appliance it reads. A compromise of its account exposes whatever is sent while it is compromised. The executor can send any method of the closed list; only its policy bounds what it sends. For a key that can also write (the OPNsense "Lobby: Dashboard" privilege, ADR 0029 and ADR 0034), the policy is the guard on Portulan's side: it holds a method other than GET only after the user's opt-in (ADR 0037).
- **Parser differential.** A hand-written strict JSON parser (Q2) is new attack surface. A serde-based one would need extra code to reject duplicate keys (serde_json's behaviour on duplicates is UNVERIFIED for the locked version).
- **Hostile responses.** Bodies are untrusted (CLAUDE.md §6). Truncated JSON is useless to the core, so over-cap responses give no value at all (Q11).
- **`check-all.sh` drift.** Editing `ac1`/`ac2` changes checks of an APPROVED spec. A careless edit could weaken them (Q17).
- **A policy-described header widens what a policy can send.** A policy can put a secret in almost any request header. The policy is generated and lives next to the core, the name is checked against a deny-list, and the request cannot change it (AC12).
- **Methods without bodies.** With no request body (Q25), `PUT` and `PATCH` are of little use, and a read that needs a `POST` with a body cannot be expressed yet.
- **Codes beyond ADR 0036.** The `http.*` codes and `http_status` are not in ADR 0036; they are choices of this specification (Q13) and may be renamed when the `http` capability gets its own decision.
- **Root file freshness.** In `public_roots` mode the executor trusts whatever the root file holds. A stale or tampered file on the core host weakens that mode only; pinned appliances are unaffected.
- **A wider trust mode in a policy.** A policy that put an appliance in `public_roots` mode would drop its pin. The mode comes from the policy only (AC24), and generating it is the core's job: appliances `pin`, declared internet destinations `public_roots`.

## Open questions

- Q1 — **HTTP/TLS client crate.** Options:
  - (a) `ureq` 3.x, `default-features = false`, with only its rustls-with-ring TLS feature. No `webpki-roots`, no native certificates, no gzip, no JSON feature. `rustls` is a direct dependency for the custom verifier, at the version ureq uses. Licences believed permissive: ureq `MIT OR Apache-2.0`, rustls `Apache-2.0 OR ISC OR MIT`, ring `Apache-2.0 AND ISC`, rustls-webpki `ISC`, untrusted `ISC`, subtle `BSD-3-Clause`, all UNVERIFIED. About 20 to 30 registry packages, UNVERIFIED.
  - (b) `rustls` + `ring` with an in-crate minimal HTTP/1.1 client (status line, headers, Content-Length, chunked). About 10 packages, but an HTTP parser to write and maintain.
  - (c) `reqwest` blocking (tokio and hyper; well over 60 packages).

  **Blocking.** Option (a) cannot be built as written. Read on 10 December 2026 in the `Cargo.toml` of ureq's main branch: `rustls = ["rustls-no-provider", "_aws-lc-rs", "rustls-webpki-roots"]`. ureq has no rustls-with-ring feature; its `rustls` feature brings aws-lc-rs and `webpki-roots`. The only way without them is `rustls-no-provider`, which that file lists under "UNSTABLE FEATURES. Might be removed or changed in a minor version". Whether ureq lets a caller set a custom certificate verifier, which the pin of Q7 needs, is UNVERIFIED. ADR 0013 asks that each dependency be chosen deliberately, so the choice is the maintainer's:
  - (a') `ureq` with `default-features = false` and `rustls-no-provider` only, `rustls` direct with `ring`, the pin through whatever ureq exposes; an unstable feature;
  - (b) as above;
  - (c) as above.

  The criteria do not depend on the choice, except AC3's dependency table.
  Answer: (b) `rustls` + `ring` with an in-crate minimal HTTP/1.1 client, decided by the maintainer on 10 December 2026 ("rustls+ring, client maison"). No ureq, no reqwest. Replace the ureq assumptions in Risks and AC3 accordingly.
- Q2 — **JSON handling.** Options: (a) an in-crate strict parser and encoder with no JSON dependency; (b) `serde` + `serde_json` with a custom visitor that rejects duplicates.
  Default: (a). The strict profile needs custom rules in any case (key charset, depth, `\u0000`, duplicates), and (a) adds no packages. If the dependency spec already brought a JSON crate into `Cargo.lock`, reuse it only if it can enforce every AC7 rule.
  Answer: (a). The strict profile needs custom rules in any case (key charset, depth, `\u0000`, duplicates), and (a) adds no packages. If the dependency spec already brought a JSON crate into `Cargo.lock`, reuse it only if it can enforce every AC7 rule. (default applied automatically)
- Q3 — **Base steps on an HTTP executor.** ADR 0011 and ADR 0025 make the base mandatory for every executor. Options:
  - (a) implement `read_file` and `run` (argv only) as well;
  - (b) http only, which narrows ADR 0011 and ADR 0025 and needs a superseding ADR by the maintainer.

  Default: (a). An agent cannot narrow an Accepted ADR, and both steps need only the standard library.
  Answer: (a). An agent cannot narrow an Accepted ADR, and both steps need only the standard library. (default applied automatically)
- Q4 — **JSON-pointer extractor.** ADR 0025 says "everything else is extracted by the core". Options:
  - (a) none on the executor; the core applies JSON Pointer to the `whole` output;
  - (b) add one, after a maintainer decision superseding that line of ADR 0025.

  Default: (a).
  Answer: (a). (default applied automatically)
- Q5 — **Shape of the returned body.** Options:
  - (a) the body as a JSON string produced by the extractors, with the base text rules, not parsed by the executor;
  - (b) the body parsed and embedded as a JSON value.

  Default: (a). One parser fewer facing hostile data, extraction stays on the core (ADR 0025), and the bytes reach the core unchanged apart from the text rules.
  Answer: (a). One parser fewer facing hostile data, extraction stays on the core (ADR 0025), and the bytes reach the core unchanged apart from the text rules. (default applied automatically)
- Q6 — **Targets and how a request selects one.** The core sends only a name and typed parameters (ADR 0017), but one module collection may run against several appliances. Options:
  - (a) the policy declares named `targets` (base URL, `tls` trust mode, credential header); each capability lists the targets it allows; the request carries `body.target`, which must be one of them;
  - (b) one capability per (collection, appliance), with the target in the capability name.

  Default: (a). The path template with declared parameter slots and the `query` list give the shape the collector drafts need (`{node}`, `{store}`, `?skipsmart=1`, `?ns=` taken from a parameter).
  Answer: (a). The path template with declared parameter slots and the `query` list give the shape the collector drafts need (`{node}`, `{store}`, `?skipsmart=1`, `?ns=` taken from a parameter). (default applied automatically)
- Q7 — **Pin format and scope** (targets in `pin` mode). Options:
  - (a) SHA-256 of the end-entity certificate DER, `sha256:<hex>`; no CA chain, no host-name check, validity dates ignored when the pin matches;
  - (b) SHA-256 of the SubjectPublicKeyInfo, which survives certificate renewal with the same key;
  - (c) (a) plus a host-name check.

  Default: (a). It is what `openssl x509 -fingerprint -sha256` prints and what a user can paste at enrolment (ADR 0035). Appliances are usually self-signed and reached by IP address.
  Answer: (a). It is what `openssl x509 -fingerprint -sha256` prints and what a user can paste at enrolment (ADR 0035). Appliances are usually self-signed and reached by IP address. (default applied automatically)
- Q8 — **Plain `http://` targets.** ADR 0011 says traffic in clear is shown, not forbidden. Options:
  - (a) https only in this spec, with plain HTTP deferred to a later spec that reports `in_clear` per answer (contract C5.10);
  - (b) allow `http://` when the policy target says so explicitly, and report `in_clear: true`.

  Default: (a). It is a scope deferral, not a product rule. It is recorded so that the follow-up keeps ADR 0011's "show, not forbid".
  Answer: (b) `http://` is allowed when the policy target says so explicitly, and every answer for it reports `in_clear: true`, decided by the maintainer on 10 December 2026 ("Permis si la politique le dit"). This spec implements it. On 12 December 2026 the maintainer added that a credential is sent to an `in_clear` target when the policy gives that target a `credential_header` ("Envoyer si la politique le dit"); the answer shows it with `"in_clear": true` (ADR 0011: shown, not forbidden).
- Q9 — *(Answered by ADR 0034: the credential header is generic. The policy describes its name and prefix, and the executor knows no product. Scope 5 and AC12 implement it. An earlier version of this spec left such tokens out; that was an error.)*
  Answer: given by ADR 0034: the credential header is generic. The policy describes its name and prefix, and the executor knows no product. Scope 5 and AC12 implement it. An earlier version of this spec left such tokens out; that was an error.
- Q10 — **Credential field names.** Options:
  - (a) `body.credential` = `{"value":…}` for form `value`, or `{"user_id":…,"password":…}` (RFC 7617 terms) for form `basic`; each value at most 4096 bytes with no control characters;
  - (b) `key` / `secret` (the OPNsense wording).

  Default: (a). It follows CLAUDE.md §3: IETF terms before product terms.
  Answer: (a). It follows CLAUDE.md §3: IETF terms before product terms. (default applied automatically)
- Q11 — **Response size cap.** Options:
  - (a) `max_response_bytes` per capability, default 1 MiB, executor ceiling 16 MiB; over the cap the read stops, the answer has `truncated: true` and no value;
  - (b) as (a) but return the first bytes;
  - (c) the prototype's 64 KiB default.

  Default: (a). Partial JSON is useless to the core, and PBS snapshot lists can exceed 64 KiB (inference, UNVERIFIED).
  Answer: (a). Partial JSON is useless to the core, and PBS snapshot lists can exceed 64 KiB (inference, UNVERIFIED). (default applied automatically)
- Q12 — **Timeouts.**
  Default: `connect_timeout_s` 5 and `timeout_s` 30 per capability, executor ceiling 120 s. The total deadline covers the TLS handshake and the body. The core still enforces its own deadline (contract C5.34 (b), proposed).
  Answer: `connect_timeout_s` 5 and `timeout_s` 30 per capability, executor ceiling 120 s. The total deadline covers the TLS handshake and the body. The core still enforces its own deadline (contract C5.34 (b), proposed). (default applied automatically)
- Q13 — **New codes and fields.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `error` messages (not `refused`) with codes `http.pin_mismatch`, `http.connect_failed` and `http.tls_failed`, because the policy did not refuse anything and the executor could not apply it;
  - `collected` fields `http_status`, `truncated` and `timed_out`;
  - the `collected` field `sample` of scope 7a, present only for a `stream` step.

  ADR 0036 fixes `truncated`, `timed_out` and the difference between `refused` and `error`. The `http.*` codes and `http_status` are this specification's choices, named in the README as such.
- Q14 — **Redirects.** Options:
  - (a) never followed; the 3xx is reported with its status and body, and `Location` is not used;
  - (b) followed only within the same base URL.

  Default: (a). Following a redirect could send the credential off-policy.
  Answer: (a). Following a redirect could send the credential off-policy. (default applied automatically)
- Q15 — **What the log records.** Options:
  - (a) every `collect` (success, refusal, error) with its parameters, never the credential;
  - (b) refusals and errors only (contract C5.22 (a)).

  Default: (a). This executor runs on the core host, not on a small device, and (a) is the option that does not narrow ADR 0008's "logged twice".
  Answer: (a). This executor runs on the core host, not on a small device, and (a) is the option that does not narrow ADR 0008's "logged twice". (default applied automatically)
- Q16 — **Test certificates.** Options:
  - (a) committed certificate and key files (PEM, as the root file of scope 6 is) generated once by a documented `openssl` command, test-only;
  - (b) generated at test time with `rcgen` (more dev-dependencies).

  Default: (a). It adds no dependency.
  Answer: (a), decided by the maintainer on 12 December 2026: the committed certificates are generated by a documented `openssl` command, not by a Rust generator.
- Q17 — **`check-all.sh` with a second crate.** If, after the dependency spec, `ac1`/`ac2` still assert a single package, options:
  - (a) change only `ac1` and `ac2` to assert the exact member list (`core`, `executors/http`), keep every other assertion about `core`, and leave all other checks untouched;
  - (b) leave them failing and ask the maintainer.

  Default: (a). Changing any other function of `check-all.sh` is out of scope.
  Answer: (a). Changing any other function of `check-all.sh` is out of scope. (default applied automatically)
- Q18 — **Crate and binary name.**
  Default: package and binary `portulan-executor-http`, in `executors/http/`, following ADR 0016's `core/` + `portulan-core` pattern.
  Answer: package and binary `portulan-executor-http`, in `executors/http/`, following ADR 0016's `core/` + `portulan-core` pattern. (default applied automatically)
- Q19 — **Source of the base wire profile.** *(Answered by ADR 0036 for the profile itself.)* Its full text is `docs/protocol/executor-base.md`, written by SPEC-shell-executor, on which this spec depends. This crate implements that document. Its own tests cover the base rules (AC7 to AC11); no criterion runs the shell executor's bench against it. An earlier version of this spec restated the profile from the proposed contract draft, which would have given two texts for one protocol.
  Answer: given by ADR 0036 for the profile itself.
- Q20 — **Several requests per collection** (the PBS draft lists up to four requests for one collection).
  Default: one request per capability. A module that needs several declares several capabilities.
  Answer: one request per capability. A module that needs several declares several capabilities. (default applied automatically)
- Q21 — *(Answered by SPEC-core-model-and-collector-output and SPEC-module-runtime: the ADR 0028 envelope is applied in the core. This executor returns plain values.)*
  Answer: given by SPEC-core-model-and-collector-output and SPEC-module-runtime: the ADR 0028 envelope is applied in the core. This executor returns plain values.
- Q22 — **Transport between the core and this executor.**
  Default: newline-delimited JSON on stdin/stdout, as for any executor (ADR 0011: messages are independent of the transport). How the core starts the process and under which account is out of scope.
  Answer: newline-delimited JSON on stdin/stdout, as for any executor (ADR 0011: messages are independent of the transport). How the core starts the process and under which account is out of scope. (default applied automatically)
- Q23 — **The closed list of method tokens.** ADR 0034 makes accepted methods a setting of each module; the maintainer's words name "GET/POST/UPDATE etc.". `UPDATE` is not an HTTP method, and the maintainer never said what it stood for (ADR 0037 records this and leaves the list to this spec). This question is only about which tokens the executor accepts in a policy. Options:
  - (a) `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE` (RFC 9110, RFC 5789); never `CONNECT` or `TRACE`, which are not requests to a resource;
  - (b) `GET` and `POST` only, the list growing by a later spec.

  Default: (a). The setting is meant to be generic, and with (a) a change of a module's setting never needs a new executor build. The executor sends nothing its policy does not name, so the list is a ceiling, not a grant; a method other than GET enters a policy only after the user's opt-in (ADR 0037). This replaces the earlier proposal "GET only", which ADR 0034 overtakes.
  Answer: (a). The setting is meant to be generic, and with (a) a change of a module's setting never needs a new executor build. The executor sends nothing its policy does not name, so the list is a ceiling, not a grant; a method other than GET enters a policy only after the user's opt-in (ADR 0037). This replaces the earlier proposal "GET only", which ADR 0034 overtakes. (default applied automatically)
- Q24 — **Basic as a second form, or the generic form alone?** HTTP Basic needs the Base64 encoding of two parts. Options:
  - (a) two forms, `value` and `basic`; the executor does the RFC 7617 encoding;
  - (b) the `value` form alone; the core computes the Base64 text and sends it as the value.

  Default: (a). Basic is an IETF scheme, not product knowledge, so it does not go against ADR 0034. With (b) every module that uses Basic would repeat the encoding, and the check that `user_id` holds no `:` would leave the executor. Bearer needs no form of its own: it is `value` with a prefix.
  Answer: (a). Basic is an IETF scheme, not product knowledge, so it does not go against ADR 0034. With (b) every module that uses Basic would repeat the encoding, and the check that `user_id` holds no `:` would leave the executor. Bearer needs no form of its own: it is `value` with a prefix. (default applied automatically)
- Q25 — **Request bodies.** Some APIs answer a read only to a `POST` with a body (a search). Options:
  - (a) no body in this spec; a collection that needs one waits for a later spec;
  - (b) a constant body fixed in the policy;
  - (c) a body template with typed parameters.

  Default: (a). No reading listed in the collector drafts needs a body (UNVERIFIED for the three applications of ADR 0035, whose spec must check it). (b) and (c) add an injection surface that deserves its own acceptance criteria.
  Answer: (a). No reading listed in the collector drafts needs a body (UNVERIFIED for the three applications of ADR 0035, whose spec must check it). (b) and (c) add an injection surface that deserves its own acceptance criteria. (default applied automatically)
- Q26 — **Where the user reads the fingerprint to paste.** ADR 0035 says the user pastes the TLS fingerprint; it does not say how the user obtains it. This spec only documents, in the README, a command that prints the `sha256:` value for a certificate (AC22). Whether Portulan fetches the certificate and shows its fingerprint for confirmation is a question for SPEC-policy-generation-and-enrolment, not for this one.
  Default: this spec builds nothing for it beyond the README command of AC22.
  Answer: this spec builds nothing for it beyond the README command of AC22. (default applied automatically)
- Q27 — **Where the public roots come from.** ADR 0038, as amended on 10 December 2026 (« Celles du système »), decides the source: the certificate bundle installed on the core's host, read from a file. That is option (a). The options that were put to the maintainer:
  - (a) a PEM file on the core host, named by the policy's `public_roots_file` (typically the operating system's certificate bundle); no root data enters `Cargo.lock`, and tests replace the file by a test CA;
  - (b) the `webpki-roots` crate compiled in, with a test-only way to replace it; its licence is believed outside the allow-list (UNVERIFIED), so it needs the maintainer's exception;
  - (c) `rustls-native-certs`, which finds the system store itself (more packages, UNVERIFIED).

  Answer: (a), by ADR 0038's amendment. It adds no data dependency, it is replaceable in tests by construction, and the host's own updates keep it current. If (a) cannot be built from the locked crates within ADR 0016's rules, the Builder stops and reports.
  Answer: (a), decided by the maintainer on 10 December 2026 ("Celles du système"). Recorded in ADR 0038.
- Q28 — **Reading an endpoint that never ends its answer.**
  Answer: given by the maintainer on 11 December 2026, recorded in ADR 0040: "Ben un collecteur qui lit des flux, ça semble évident." The http executor reads event streams in this version. Scope 7a is how: the executor itself reads the stream, bounded by a number of events and a duration that the capability sets within the executor's ceilings, drops the leading events the capability declares, and answers `collected` with a `sample` object; the module's script receives the events. The ceilings (64 events, 30 s, 8 discarded) and the names `stream`, `events`, `within_seconds`, `discard`, `sample` and `ended_by` are this specification's choices.
- Q29 — **What of stream reading is left for later.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - No subscription shared by several readers, and no stream kept open between two requests: this executor answers one request per connection and keeps no state between requests (the base profile of ADR 0036; the credential comes with each request, ADR 0023). Each reading takes its own bounded sample.
  - No declaration that a stream replaces a polled collection while it runs: nothing is kept running, so there is nothing to replace. A module that samples a stream simply declares no polled collection for the same figure.
  - Only `text/event-stream`. Another streaming format takes a spec change.
