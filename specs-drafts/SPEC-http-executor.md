# SPEC — HTTP collection executor next to the core (ADR 0023)
Status: PROPOSED
Blocking questions: none
Files scope: Cargo.toml, Cargo.lock, executors/http/**, docs/protocol/executor-http.md, tools/supply-chain/check-all.sh, docs/supply-chain.md, README.md
Depends on: SPEC-core-model-and-collector-output, SPEC-shell-executor
Priority: 4

## Context

- **ADR 0023 (Accepted)**: an "http" executor runs next to the core, with its own local policy, and performs HTTP API collections. The credential reaches it from the vault with each request. It is an implementation of the contract like any other (ADR 0011).
- **ADR 0017 (Accepted)**: the core sends only the name of a collection and its typed parameters, never a command, an argument list or a script. The executor's local policy maps each name to what it runs. A request naming a collection the policy does not know is refused. For this executor, "what it runs" is one HTTP request whose URL, method and extraction come from the policy.
- **ADR 0011 (Accepted)**: every executor must implement a minimal base level: run a described collection (run a command, read a file, extract a field) and apply the local policy. Higher levels are optional. The protocol is structured text and needs no SDK. When module-to-service traffic travels in clear, the product shows it; it neither hides nor forbids it. **ADR 0025 (Accepted)** clarifies this as a mandatory base (named collection, file read, simple extraction) plus independent capabilities, `http` among them. It sets **four minimal extractors on the executor** (whole output, line, field, key=value): "everything else is extracted by the core". What reaches a target is JSON. So a JSON-pointer extractor on the executor would contradict ADR 0025 (see Q4).
- **ADR 0024 (Accepted)**: API keys and tokens are allowed for API collection if the credential has a read-only role and expires when the product allows it.
- **ADR 0029 (Accepted)**: Portulan sends only GET requests to OPNsense. At enrolment the TLS fingerprint is printed and copied into the interface, and a fingerprint that changes is an alert. No ADR says "GET only" for other products. This spec proposes it for every request (Q23); the maintainer was not asked.
- **ADR 0026 (Accepted)**: this executor reads Proxmox Backup Server with a read-only API token, and reads applications installed outside packages through their own API, one module each. Proxmox Backup Server and Proxmox VE send their token in an `Authorization` header that is neither Basic nor Bearer, and several applications take their key in a header of their own. An executor that offers only Basic and Bearer cannot read them, so the authentication schemes of scope 5 include a header scheme that the policy describes (Q9).
- **ADR 0008 (Accepted)**: the core asks and the target decides. The executor runs under a dedicated unprivileged account. Every action is logged twice, once in the core and once on the target, and the target log rotates.
- **ADR 0028 (Accepted)**: every string read from equipment is wrapped in an envelope with a `provenance` field. SPEC-core-model-and-collector-output and SPEC-module-runtime place that wrapping in the core. This executor returns plain values, which the protocol text marks as untrusted.
- **ADR 0013 / 0016 / 0021 (Accepted)**: few dependencies, each one chosen deliberately. Versions are pinned by hash in `Cargo.lock`. Only crates.io is allowed. The licence allow-list is in `deny.toml`. `unsafe_code = "deny"` is set at workspace level. The build runs offline in a `--network none` container, after an isolation probe. The audit refuses `[patch]`/`[replace]`. The fetch step blocks on yanked crates. The entry point is `bash tools/supply-chain/check-all.sh` (`docs/supply-chain.md`).
- **Proposed material, not decided**:
  - `docs/drafts/contract.md` §5.1–§5.7 and §11 items 2, 7, 8 and 9 hold the wire-profile proposals: newline-delimited JSON, 64 KiB request cap, strict JSON profile, `error` type with `executor.policy_unavailable` / `executor.policy_invalid`, `truncated` / `timed_out`, pinning at enrolment. C5.9 (a) sends the credential with each request. C5.11 (a) pins the TLS certificate.
  - The shell-executor feasibility prototype (`prototypes/shell-executor/README.md`, which describes itself as throwaway and git-ignored) implemented that profile and its text rules: `whole` ends with a newline, NUL becomes U+0001, and each invalid UTF-8 byte becomes one U+FFFD. Its policy shape is in `prototypes/shell-executor/policy.example.json`.
  - `docs/drafts/collectors-v1-targets.md` §2.8 lists PBS collections as GET path templates with typed parameters (`{node}`, `{store}`), some with fixed query strings and several requests per collection. §2.1 records that PBS tokens use `Authorization: PBSAPIToken=TOKENID:TOKENSECRET` (vendor documentation, not tested live). §5 item 3 records that OPNsense passes key and secret as HTTP Basic credentials.
- **Repository state**:
  - The workspace (`Cargo.toml`) has one member, `core`, and `exclude = ["tools"]`. There is no `executors/` directory.
  - The base wire profile, the policy format and the text rules are those of `docs/protocol/executor-base.md`, which SPEC-shell-executor writes. This spec depends on it and does not restate it (Q19). What the `http` capability adds goes into `docs/protocol/executor-http.md`.
  - **SPEC-module-runtime Q20** (may a module script ask for further collections?) changes nothing here: either way this executor receives one `collect` request per collection.
  - `tools/supply-chain/check-all.sh` asserts exactly one workspace package with no dependency (functions `ac1` and `ac2`). It also fails AC15 if the root build log contains the string `fixture` (function `ac15`). Adding a crate breaks `ac1`/`ac2` unless the dependency spec has already changed them (Q17).

## Scope

1. A new workspace crate at `executors/http/`, package `portulan-executor-http` (Q18). It has a binary target, inherits `[workspace.package]` and `[lints] workspace = true`, and has `publish = false`.
2. **Wire profile**: the base profile of `docs/protocol/executor-base.md` (Q19), on stdin/stdout (Q22). The points below are recalled from it, and that document wins where they differ:
   - Framing is newline-delimited JSON: `hello` at session start, then `collect` requests, answered by `collected`, `refused` or `error`.
   - The strict JSON profile rejects duplicate keys, trailing data, `\u0000`, nesting deeper than 20, and keys outside `[A-Za-z0-9_-]`.
   - Requests over 64 KiB are refused with `protocol.too_large`, and the read stays bounded.
   - Unknown well-formed keys are ignored in messages and rejected in the policy.
   - The only request data an answer echoes is the `id`, restricted to `[A-Za-z0-9._:/-]{1,64}`.
3. **Local policy**:
   - One JSON file, read once at start.
   - It declares targets (Q6): name, `https://` base URL, pinned certificate fingerprint and authentication scheme.
   - It declares capabilities in the policy format of `docs/protocol/executor-base.md`, with one more step kind, `http_get`: the targets the capability allows, a GET path template with typed parameters and an optional fixed query, limits and an extractor. Parameter types are those of the base: `integer`, and `string` with a pattern.
   - It declares a `log` section.
   - A missing or invalid policy fails closed: `hello` still answers, and every `collect` gets an `error`.
4. **HTTP GET only**:
   - The method is fixed and is not a policy field. Any `method` key in the policy makes it invalid.
   - The URL is the target's base URL plus the policy path, with validated, percent-encoded parameters in declared slots only.
   - Redirects are not followed (Q14). Proxy environment variables are ignored. There is no response decompression.
5. **Credential with each request** (Q10). Three schemes: HTTP Basic (RFC 7617), Bearer (RFC 6750), and `header` (Q9). For `header`, the target's policy entry fixes the header name and an optional constant prefix, and the credential supplies only the secret value appended to the prefix. The scheme must match the target's policy entry. The credential is held only for the duration of the request. It is never written to disk, logs, stdout or stderr, and never sent before the pin check succeeds.
6. **TLS with a pinned certificate** (Q7): SHA-256 of the end-entity certificate, in the form `sha256:<64 lowercase hex>`. A self-signed certificate is accepted when it matches. A mismatch aborts before any HTTP byte is sent and yields `error` `http.pin_mismatch` (Q13).
7. **Limits**: a response-size cap (Q11) and connect and total timeouts (Q12), set per capability within executor ceilings.
8. **Extraction**: the body goes through the four extractors of ADR 0025 (`whole`, `line`, `field`, `key_value`) with the base text rules. There is no JSON-pointer extractor (Q4). The `collected` answer also reports `http_status`, `truncated` and `timed_out`.
9. **Base steps** `read_file` and `run` (argv only), so that the executor meets the mandatory base of ADR 0011 and ADR 0025 (Q3).
10. **Audit log**: one JSON line per `collect` request, rotated per the policy `log` section.
11. **Tests** against an in-process mock HTTPS server on 127.0.0.1, run by `bash tools/supply-chain/build.sh` inside the `--network none` container. Test certificates are generic and committed (Q16).
12. `docs/protocol/executor-http.md`: what the `http` capability adds to the base protocol (the `http_get` step, targets, the three credential shapes, pinning, the `http.*` codes, `http_status`), with numbered rules, each marked as proposed by this specification and pending an ADR.
13. `executors/http/README.md`: policy format with a generic example (RFC 5737 addresses), messages, credential shapes, pin format with the command that computes it, limits, log, and the dependency table.
14. The minimum changes to `tools/supply-chain/check-all.sh` (Q17), `docs/supply-chain.md` ("What is where": the new crate) and `README.md` (one sentence) needed so that everything stays accurate and passes.

## Acceptance criteria

`<base>` stands for the commit this spec's branch starts from. "The build log" means the output of `bash tools/supply-chain/build.sh`. "Test `X` passes" means the build log contains a line `test X ... ok` for crate `portulan-executor-http`. "The mock" means the test's in-process HTTPS server, which records every accepted connection and every received request (method, target, headers). "0 connections" means it recorded no accepted TCP connection.

- [ ] AC1 — **Workspace crate.** `cargo metadata --offline --no-deps --format-version 1` (run through `tools/supply-chain` like `check-all.sh` does) lists a package `portulan-executor-http` with manifest `executors/http/Cargo.toml` and a target of kind `bin`. `executors/http/Cargo.toml` contains `[lints]` with `workspace = true`, takes `license` and `publish` from the workspace, and the root `Cargo.toml` lists `executors/http` in `members`.
- [ ] AC2 — **Supply chain.** On a fresh clone of the branch, `bash tools/supply-chain/fetch.sh` exits 0 and prints `yanked check: PASS`. Then `bash tools/supply-chain/check-all.sh` exits 0 and its last line is `check-all: PASS`. The root build log contains no occurrence of the string `fixture` (required by `ac15`).
- [ ] AC3 — **Dependencies justified.** `executors/http/README.md` has a section `## Dependencies` with one row per direct `[dependencies]` and `[dev-dependencies]` entry. Each row gives the crate name, the exact version found in `Cargo.lock`, the SPDX licence expression and a one-sentence reason. The section also states the total number of registry packages in `Cargo.lock`, and that number equals the output of `grep -c '^source = "registry+' Cargo.lock`. No dependency uses `git` or a `path` outside the workspace.
- [ ] AC4 — **Policy untouched.** `git diff --exit-code <base> -- deny.toml docs/adr CLAUDE.md core/` exits 0.
- [ ] AC5 — **No unsafe.** `grep -rnE 'unsafe|allow\(unsafe_code\)' executors/http/src` prints nothing.
- [ ] AC6 — **Hello.** Test `hello_declares_http_and_policy_digest` passes. It asserts that:
  - the first stdout line is a `hello` with `v` = `"0.1"` and `body.executor.name` = `"portulan-executor-http"`;
  - `body.capabilities` is exactly `["base", "http"]` (ADR 0025; the same key as the shell executor);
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
  - a `method` key in a capability;
  - an `http://` base URL;
  - a malformed pin;
  - an extractor kind outside the four;
  - a JSON-pointer extractor.
- [ ] AC9 — **Unknown collection, unknown target and unsupported requests.** Test `off_policy_requests_refused` passes:
  - an unknown collection name gets `policy.action_not_permitted`;
  - a target the capability does not allow gets `policy.action_not_permitted`;
  - a request of type `act` gets `protocol.unsupported_capability`;
  - `v` = `"9.9"` gets `protocol.unsupported_version`.

  The mock records 0 connections. No answer contains a sentinel string placed in the refused collection name.
- [ ] AC10 — **GET to the policy URL only.** Test `request_cannot_override_url_method_headers` passes. A valid `collect` whose body also carries the keys `url`, `method`, `path`, `headers` and `base_url` (with other values) makes the mock record exactly one request. That request has method `GET` and the request target equal to the policy base path plus the path template and fixed query. No header named in the request body is present.
- [ ] AC11 — **Typed path parameters.** Test `path_params_validated` passes:
  - a valid parameter appears percent-encoded in its declared slot;
  - each of these values gets `policy.param_invalid` with 0 connections: `../x`, `%2e%2e`, `a/b`, `a?b`, `a#b`, a value failing the policy pattern, 257 bytes, and a missing required parameter.
- [ ] AC12 — **Authentication.**
  - Test `basic_auth_header` passes: the mock receives `Authorization: Basic <base64 of user_id ":" password>` exactly (RFC 7617).
  - Test `bearer_auth_header` passes: the mock receives `Authorization: Bearer <token>` exactly.
  - Test `header_auth_scheme` passes. With a target whose policy says `{"scheme": "header", "name": "Authorization", "prefix": "ExampleToken="}`, the mock receives `Authorization: ExampleToken=<value>` exactly. With `{"scheme": "header", "name": "X-Api-Key"}`, it receives `X-Api-Key: <value>` and no `Authorization` header. A policy whose header name is not an RFC 9110 token, or is one of `Host`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Cookie` (any letter case), is invalid (`executor.policy_invalid`, 0 connections). The request cannot set or change the name or the prefix.
  - Test `credential_scheme_enforced` passes. Each of these gets `policy.param_invalid` with 0 connections: a credential whose scheme differs from the target's, a missing credential when the target requires one, a Basic `user_id` containing `:`, and a credential (of any of the three schemes) containing a control character.
- [ ] AC13 — **Credential never stored or echoed.** Test `credential_never_persisted_or_echoed` passes. It runs, with a sentinel password and a sentinel token, one success, one refusal, one pin mismatch, one timeout and one over-size response. Afterwards neither sentinel (nor its Base64 form) appears in stdout, in stderr, in any log file, or in any file under the test's temporary directory.
- [ ] AC14 — **Pinning.**
  - Test `pin_match_accepts_self_signed` passes: a self-signed test certificate (no CA, subject not matching `127.0.0.1`) whose fingerprint is pinned gives `collected`.
  - Test `pin_mismatch_sends_nothing` passes: with another fingerprint pinned, the answer is `error` with code `http.pin_mismatch`, the mock records no HTTP request bytes and no `Authorization` header, and the audit log line has outcome `pin_mismatch`.
- [ ] AC15 — **No redirect, no proxy, no compression.**
  - Test `redirect_not_followed` passes: a `302` with `Location` pointing to a second mock gives `collected` with `http_status` 302, and the second mock records 0 connections.
  - Test `proxy_environment_ignored` passes: with `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` set to a second listener, that listener records 0 connections and the request reaches the target mock.
  - Test `no_compression_requested` passes: no received request carries an `Accept-Encoding` header listing `gzip`, `deflate` or `br`.
- [ ] AC16 — **Size cap.** Test `response_size_capped` passes for a `Content-Length` body over the cap, for an endless chunked body and for an endless body without length. Each one answers, within the total timeout, `collected` with `truncated: true` and no extracted value (Q11).
- [ ] AC17 — **Timeouts.** Test `slow_server_times_out` passes: a mock that accepts and never answers gives `collected` with `timed_out: true` within the policy total timeout plus 2 s. Test `slow_body_times_out` passes: a body sent at 1 byte per second is cut at the total timeout with `timed_out: true`.
- [ ] AC18 — **Extraction and text rules.**
  - Test `body_extractors` passes. With the body `{"a":1}` and no final newline, `whole` returns `{"a":1}\n` exactly. `line`, `field` and `key_value` return the expected values from a multi-line body. A body containing NUL and the invalid byte `0xFF` returns U+0001 and one U+FFFD respectively.
  - Test `non_success_status_reported` passes: a `404` gives `collected` with `http_status` 404 and the body extracted by the same rules.
- [ ] AC19 — **Base steps.**
  - Test `base_read_file_step` passes: a policy `read_file` capability returns the file's content through `line`.
  - Test `base_run_step_argv_only` passes: an argv containing `;`, `$(…)` and a backtick is run without a shell, and the output comes back literally. No file is created by the payload.
- [ ] AC20 — **Audit log.** Test `audit_log_lines_and_rotation` passes:
  - each `collect` (success, refusal, error) adds exactly one JSON line with `at` (RFC 3339 UTC), `id`, `capability`, `target`, `outcome`, `duration_ms`, plus `code` when refused or errored and `http_status` when one was received;
  - with `max_bytes` 4096 and `keep` 2, after 500 requests no more than 2 log files exist and none exceeds 4096 bytes.
- [ ] AC21 — **Test certificates generic.** The committed test certificates and keys live only under `executors/http/tests/`. Their subject and SAN contain only `example.test`, `127.0.0.1` or RFC 5737 addresses. `grep -rn 'tests/' executors/http/src` shows no reference to them from non-test code.
- [ ] AC22 — **Documentation.** `executors/http/README.md` exists in English and has the sections `## Policy`, `## Messages`, `## Credentials`, `## Pinning` (with a command that prints the `sha256:` fingerprint of a certificate), `## Limits`, `## Audit log` and `## Dependencies`. Its examples use only RFC 5737 addresses or `example.test`. `docs/supply-chain.md` names `executors/http/` in "What is where".
- [ ] AC23 — **Protocol text.** `docs/protocol/executor-http.md` exists in English. It refers to `docs/protocol/executor-base.md` for everything the base defines and repeats none of its rules. Every rule in it has an ID `EH-<n>` and is marked as proposed by this specification and pending an ADR. Every fenced `json` block in it parses under the strict profile (a test of this crate checks it).

## Out of scope

- A JSON-pointer or regular-expression extractor on the executor (ADR 0025 puts them on the core; Q4).
- Any HTTP method other than GET, request bodies, cookies, HTTP/2, response decompression, and following redirects.
- Plain `http://` targets (Q8).
- The core side: the vault, how the core launches the executor, enrolment, generating or delivering the policy, showing pin mismatches as alerts, and the core-side log.
- Deployment: the dedicated OS account, its limits, packaging, and service units.
- Concrete collector modules (OPNsense, PBS, applications) and their policy entries.
- Policy signatures, `actions`, `scripts` and `streams` capabilities, and concurrency (`executor.busy`).
- Changes to `deny.toml`, `core/`, Accepted ADRs and `CLAUDE.md`.

## Risks

- **Pin verifier soundness.** A custom TLS verifier that compares the certificate fingerprint but skips verification of the handshake signature would accept anyone replaying the pinned certificate. No black-box test here proves the signature is checked. Review must confirm it.
- **Licences and dependency count of the TLS stack (UNVERIFIED).**
  - rustls's default crypto provider (aws-lc-rs) may bring an `OpenSSL`-style licence term and a C/CMake build. `ring` is believed to be `Apache-2.0 AND ISC`.
  - `webpki-roots` is believed to be `CDLA-Permissive-2.0`, which is not in the allow-list. A ureq feature set that pulls it in would fail the audit, and an exception is the maintainer's decision.
  - The registry package count for ureq with rustls and ring is estimated at about 20 to 30 and is not measured. AC3 forces the real figures.
- **C build in the offline container.** `ring` compiles C and assembly in a build script. The pinned `rust` image provides `cc`, `gcc` and `ar` (ADR 0030). Whether the `ring` build needs anything else (an assembler front end, `perl`) is UNVERIFIED.
- **Loopback in `--network none`.** The tests assume `lo` is up and bindable in the build container (UNVERIFIED in this repository, though the probe already requires loopback-only).
- **Credential in memory.** "Never stored" here means not persisted or echoed. The secret still sits in process memory for the request's duration, and no zeroing crate is proposed. A core dump or swap could expose it.
- **Blast radius.** This executor holds, request by request, the credentials of every appliance it reads. A compromise of its account exposes whatever is sent while it is compromised. ADR 0024's read-only roles bound the damage, but the OPNsense "Lobby: Dashboard" key can still write dashboard widgets (`collectors-v1-targets.md` §5 item 4). GET-only on Portulan's side is the only guard against that.
- **Parser differential.** A hand-written strict JSON parser (Q2) is new attack surface. A serde-based one would need extra code to reject duplicate keys (serde_json's behaviour on duplicates is UNVERIFIED for the locked version).
- **Hostile responses.** Bodies are untrusted (CLAUDE.md §6). Truncated JSON is useless to the core, so over-cap responses give no value at all (Q11).
- **`check-all.sh` drift.** Editing `ac1`/`ac2` changes checks of an APPROVED spec. A careless edit could weaken them (Q17).
- **A header scheme widens what a policy can send.** With `header`, a policy can put a secret in almost any request header. The policy is generated and lives next to the core, the name is checked against a deny-list, and the request cannot change it (AC12). The alternative, one scheme per product in the executor, would put product knowledge in an executor and need a new build for each new product (Q9).
- **Profile not decided.** The wire profile restated here is PROPOSED in `contract.md`. A later decision may change codes or field names (`error`, `http.*`, `truncated`, `timed_out`).

## Open questions

- Q1 — **HTTP/TLS client crate.** Options:
  - (a) `ureq` 3.x, `default-features = false`, with only its rustls-with-ring TLS feature. No `webpki-roots`, no native certificates, no gzip, no JSON feature. `rustls` is a direct dependency for the custom verifier, at the version ureq uses. Licences believed permissive: ureq `MIT OR Apache-2.0`, rustls `Apache-2.0 OR ISC OR MIT`, ring `Apache-2.0 AND ISC`, rustls-webpki `ISC`, untrusted `ISC`, subtle `BSD-3-Clause`, all UNVERIFIED. About 20 to 30 registry packages, UNVERIFIED.
  - (b) `rustls` + `ring` with an in-crate minimal HTTP/1.1 GET client (status line, headers, Content-Length, chunked). About 10 packages, but an HTTP parser to write and maintain.
  - (c) `reqwest` blocking (tokio and hyper; well over 60 packages).

  Default: (a). It is the smallest maintained client that supports a custom rustls verifier without an async runtime. If its feature set forces `webpki-roots` or aws-lc-rs, the Builder stops and reports instead of adding a `deny.toml` exception.
- Q2 — **JSON handling.** Options: (a) an in-crate strict parser and encoder with no JSON dependency; (b) `serde` + `serde_json` with a custom visitor that rejects duplicates.
  Default: (a). The strict profile needs custom rules in any case (key charset, depth, `\u0000`, duplicates), and (a) adds no packages. If the dependency spec already brought a JSON crate into `Cargo.lock`, reuse it only if it can enforce every AC7 rule.
- Q3 — **Base steps on an HTTP executor.** ADR 0011 and ADR 0025 make the base mandatory for every executor. Options:
  - (a) implement `read_file` and `run` (argv only) as well;
  - (b) http only, which narrows ADR 0011 and ADR 0025 and needs a superseding ADR by the maintainer.

  Default: (a). An agent cannot narrow an Accepted ADR, and both steps need only the standard library.
- Q4 — **JSON-pointer extractor.** ADR 0025 says "everything else is extracted by the core". Options:
  - (a) none on the executor; the core applies JSON Pointer to the `whole` output;
  - (b) add one, after a maintainer decision superseding that line of ADR 0025.

  Default: (a).
- Q5 — **Shape of the returned body.** Options:
  - (a) the body as a JSON string produced by the extractors, with the base text rules, not parsed by the executor;
  - (b) the body parsed and embedded as a JSON value.

  Default: (a). One parser fewer facing hostile data, extraction stays on the core (ADR 0025), and the bytes reach the core unchanged apart from the text rules.
- Q6 — **Targets and how a request selects one.** The core sends only a name and typed parameters (ADR 0017), but one module collection may run against several appliances. Options:
  - (a) the policy declares named `targets` (base URL, pin, auth scheme); each capability lists the targets it allows; the request carries `body.target`, which must be one of them;
  - (b) one capability per (collection, appliance), with the target in the capability name.

  Default: (a). The path template allows a fixed query string and declared parameter slots, which is the shape the PBS draft needs (`?skipsmart=1`, `{node}`, `{store}`).
- Q7 — **Pin format and scope.** Options:
  - (a) SHA-256 of the end-entity certificate DER, `sha256:<hex>`; no CA chain, no host-name check, validity dates ignored when the pin matches;
  - (b) SHA-256 of the SubjectPublicKeyInfo, which survives certificate renewal with the same key;
  - (c) (a) plus a host-name check.

  Default: (a). It is what `openssl x509 -fingerprint -sha256` prints and what a user can copy at enrolment (ADR 0029). Appliances are usually self-signed and reached by IP address.
- Q8 — **Plain `http://` targets.** ADR 0011 says traffic in clear is shown, not forbidden. Options:
  - (a) https only in this spec, with plain HTTP deferred to a later spec that reports `in_clear` per answer (contract C5.10);
  - (b) allow `http://` when the policy target says so explicitly, and report `in_clear: true`.

  Default: (a). It is a scope deferral, not a product rule. It is recorded so that the follow-up keeps ADR 0011's "show, not forbid".
- Q9 — **Tokens that are neither Basic nor Bearer.** Proxmox Backup Server sends `Authorization: PBSAPIToken=ID:SECRET` (collectors-v1-targets §2.1, vendor documentation, not tested live). Proxmox VE has a scheme of the same kind, and several applications take a key in their own header. PBS is a first-version target of this executor (ADR 0026), so leaving this out would make the executor unable to serve it. Options:
  - (a) one scheme per product, built into the executor;
  - (b) a generic `header` scheme: the policy fixes the header name and a constant prefix, the credential supplies the value;
  - (c) nothing in this spec.

  Default: (b). Option (a) puts product knowledge into an executor and needs a new build for every product, which is what ADR 0004 exists to avoid. Option (c) contradicts ADR 0026. The restrictions of AC12 bound (b). An earlier version of this spec chose (c); that was an error.
- Q10 — **Credential field names.** Options:
  - (a) `body.credential` = `{"scheme":"basic","user_id":…,"password":…}` (RFC 7617 terms), `{"scheme":"bearer","token":…}` (RFC 6750) or `{"scheme":"header","value":…}` (Q9), each value at most 4096 bytes with no control characters;
  - (b) `key` / `secret` (the OPNsense wording).

  Default: (a). It follows CLAUDE.md §3: IETF terms before product terms.
- Q11 — **Response size cap.** Options:
  - (a) `max_response_bytes` per capability, default 1 MiB, executor ceiling 16 MiB; over the cap the read stops, the answer has `truncated: true` and no value;
  - (b) as (a) but return the first bytes;
  - (c) the prototype's 64 KiB default.

  Default: (a). Partial JSON is useless to the core, and PBS snapshot lists can exceed 64 KiB (inference, UNVERIFIED).
- Q12 — **Timeouts.** Default: `connect_timeout_s` 5 and `timeout_s` 30 per capability, executor ceiling 120 s. The total deadline covers the TLS handshake and the body. The core still enforces its own deadline (contract C5.34 (b), proposed).
- Q13 — **New codes and fields.** Default:
  - `error` messages (not `refused`) with codes `http.pin_mismatch`, `http.connect_failed` and `http.tls_failed`, because the policy did not refuse anything and the executor could not apply it;
  - `collected` fields `http_status`, `truncated` and `timed_out`.

  All are proposals for the contract, named in the README as such.
- Q14 — **Redirects.** Options:
  - (a) never followed; the 3xx is reported with its status and body, and `Location` is not used;
  - (b) followed only within the same base URL.

  Default: (a). Following a redirect could send the credential off-policy.
- Q15 — **What the log records.** Options:
  - (a) every `collect` (success, refusal, error) with its parameters, never the credential;
  - (b) refusals and errors only (contract C5.22 (a)).

  Default: (a). This executor runs on the core host, not on a small device, and (a) is the option that does not narrow ADR 0008's "logged twice".
- Q16 — **Test certificates.** Options:
  - (a) committed DER certificate and key files generated once by a documented `openssl` command, test-only;
  - (b) generated at test time with `rcgen` (more dev-dependencies).

  Default: (a). It adds no dependency.
- Q17 — **`check-all.sh` with a second crate.** If, after the dependency spec, `ac1`/`ac2` still assert a single package, options:
  - (a) change only `ac1` and `ac2` to assert the exact member list (`core`, `executors/http`), keep every other assertion about `core`, and leave all other checks untouched;
  - (b) leave them failing and ask the maintainer.

  Default: (a). Changing any other function of `check-all.sh` is out of scope.
- Q18 — **Crate and binary name.** Default: package and binary `portulan-executor-http`, in `executors/http/`, following ADR 0016's `core/` + `portulan-core` pattern.
- Q19 — **Source of the base wire profile.** Default: `docs/protocol/executor-base.md`, written by SPEC-shell-executor, on which this spec depends. This crate implements that document and passes the cases of its bench that do not depend on a shell. An earlier version of this spec restated the profile from the proposed contract draft, which would have given two texts for one protocol.
- Q20 — **Several requests per collection** (the PBS draft lists up to four GETs for one collection). Default: one GET per capability. A module that needs several declares several capabilities.
- Q21 — *(Answered by SPEC-core-model-and-collector-output and SPEC-module-runtime: the ADR 0028 envelope is applied in the core. This executor returns plain values.)*
- Q22 — **Transport between the core and this executor.** Default: newline-delimited JSON on stdin/stdout, as for any executor (ADR 0011: messages are independent of the transport). How the core starts the process and under which account is out of scope.
- Q23 — **GET only, for every product?** ADR 0029 decides it for OPNsense, and ADR 0024 requires a read-only role. No ADR extends "GET only" to other products, and some APIs answer a read only to a POST (a search with a body). Options:
  - (a) GET only in this executor; a read that needs another method waits for a decision;
  - (b) the policy may also declare POST for a request it marks as a read.

  Default: (a). It is the narrower reading, and none of the first-version readings listed in the collector drafts needs another method. It is a proposal of this spec, not a decision of the maintainer.
