# Executor protocol: the `http` capability

## 1. Status and sources

- Status: written by the specification `SPEC-http-executor`. It describes what the `http` capability adds to the base protocol. The base wire profile (framing, strict JSON profile, size, message frame, codes of the base, text rules, extractors, deadlines, policy format, fail closed) is `docs/protocol/executor-base.md`. This document refers to it and repeats none of its rules. A rule `EB-n` is a rule of that document.
- The reference implementation is `executors/http/` (crate `portulan-executor-http`).
- Accepted ADRs it rests on:
  - ADR 0008: the core asks and the target decides; the executor logs every request.
  - ADR 0011: every executor implements the mandatory base; traffic in clear is shown, not hidden or forbidden.
  - ADR 0017: the core sends the name of a collection and typed parameters, never a command; the policy maps the name to what is run; an unknown name is refused.
  - ADR 0023: the `http` executor runs next to the core, with its own local policy; the credential reaches it from the vault with each request.
  - ADR 0025: mandatory base, then independent capabilities declared by the executor (`http`, `streams`); four extractors on the executor.
  - ADR 0029: an appliance is pinned by its TLS fingerprint; a fingerprint that changes is an alert.
  - ADR 0034: the credential header is generic (name and prefix come from the policy); accepted methods are a setting of the module, with no product-specific exception.
  - ADR 0035: the user pastes the key and the TLS fingerprint at enrolment.
  - ADR 0036: the base wire profile.
  - ADR 0037: a method other than `GET` enters a policy only after the user's opt-in.
  - ADR 0038: a destination that a module declares as internet access is validated against public roots; the roots come from the host.
  - ADR 0040: the executor reads event streams in a bounded way.
- Rules are numbered `EH-<n>`. Each cites the Accepted ADR behind it or is marked "choice of this specification": such a rule binds nobody until the maintainer accepts it.

## 2. Terms

| Term | Meaning | Source |
|---|---|---|
| Request target, method, header, status code | As in HTTP semantics. | IETF RFC 9110, RFC 9112 |
| Percent-encoding, unreserved characters | As in URI syntax. | IETF RFC 3986 |
| Basic authentication, `user-id`, `password` | As in the Basic scheme. | IETF RFC 7617 |
| Bearer token | As in the Bearer scheme. | IETF RFC 6750 |
| Server-sent events, event, `data` field, `text/event-stream` | As in the HTML Living Standard. | WHATWG HTML |
| Target | A named appliance or service that the policy describes: base URL, trust mode, credential header. | Portulan term |
| Pin | The SHA-256 of the end-entity certificate of a target, as `sha256:` and 64 lower-case hexadecimal digits. | Portulan term (the value is what `openssl x509 -fingerprint -sha256` prints, in this notation) |
| Sample | The bounded read of an event stream. | Portulan term |

## 3. What `hello` declares

- **EH-1** `hello` lists `"base"`, `"http"` and `"streams"` in `capabilities`, in that order. A capability is declared by the executor (ADR 0025).

```json
{"v":"0.1","id":"e-0001","type":"hello","re":null,"body":{"executor":{"name":"portulan-executor-http","version":"0.0.0","implementation":"rust"},"contract_versions":["0.1"],"capabilities":["base","http","streams"],"posture":null,"policy":{"state":"ok","digest":"sha256:0000000000000000000000000000000000000000000000000000000000000000"},"platform":{"os":"linux","arch":"x86_64"}}}
```

## 4. The request

A `collect` request for an `http_request` capability names the target in `body.target`. It carries the typed parameters of the base (`body.params`, EB-30 to EB-33) and, when the target describes a credential header, `body.credential`.

```json
{"v":"0.1","id":"c-1","type":"collect","body":{"collection":"example_http/node_status","target":"appliance-a","params":{"node":"node-01"},"credential":{"value":"EXAMPLE-SECRET"}}}
```

- **EH-2** `body.target` is a string that matches `[A-Za-z0-9._-]{1,64}`. A missing or ill-formed one gets `protocol.malformed`; one that is not a target of the capability gets `policy.action_not_permitted` (ADR 0017: a name the policy does not allow is refused; the charset and the codes for these two cases are a choice of this specification).
- **EH-3** Every other member of the body is ignored, whatever its name: `url`, `method`, `path`, `query`, `headers`, `body`, `tls`, `trust`, `pin`, `stream` and `base_url` change nothing (ADR 0017, ADR 0034, ADR 0029). The order of the checks is the base order (EB-27), then the target, the parameters and the credential (choice of this specification).
- **EH-4** A parameter that goes into a path slot is also refused when it is `.` or `..` or contains `/`, `\`, `?`, `#` or `%`, whatever its pattern allows, so that it cannot add a segment or an encoded dot segment (ADR 0017; the exact set is a choice of this specification).

## 5. The policy

```json
{
  "policy_version": "0.1",
  "posture": "observation_only",
  "public_roots_file": "/etc/ssl/certs/ca-certificates.crt",
  "log": { "path": "/var/log/portulan/executor-http.log", "max_bytes": 65536, "keep": 2 },
  "targets": [
    {
      "name": "appliance-a",
      "base_url": "https://192.0.2.10:8443/api",
      "tls": { "trust": "pin", "pin": "sha256:0000000000000000000000000000000000000000000000000000000000000000" },
      "credential_header": { "name": "Authorization", "prefix": "Basic ", "form": "basic" }
    },
    {
      "name": "internet-a",
      "base_url": "https://example.test",
      "tls": { "trust": "public_roots" }
    }
  ],
  "capabilities": [
    {
      "name": "example_http/node_status",
      "kind": "collect",
      "targets": ["appliance-a"],
      "params": [ { "name": "node", "type": "string", "pattern": "[a-z0-9-]{1,32}" } ],
      "steps": [
        { "http_request": { "method": "GET", "path": "/nodes/{node}/status", "query": [ { "name": "skipsmart", "value": "1" } ], "max_response_bytes": 1048576, "connect_timeout_s": 5, "timeout_s": 30 } },
        { "extract": { "kind": "whole" } }
      ]
    },
    {
      "name": "example_http/cpu_sample",
      "kind": "collect",
      "targets": ["appliance-a"],
      "steps": [
        { "http_request": { "method": "GET", "path": "/diagnostics/cpu/stream", "stream": { "events": 1, "within_seconds": 5, "discard": 1 } } }
      ]
    }
  ]
}
```

- **EH-5** The policy keys of the base apply (EB-57, EB-58, EB-62, EB-63); this capability adds the top-level keys `public_roots_file` and `targets`. Any other key, a value of the wrong type or out of its bounds, and a duplicate key make the whole policy invalid, and an invalid policy fails closed as in EB-60 (ADR 0036 points 4 and 6; the whole-policy rule is a choice of this specification). This deviates from the base rule EB-61, under which a capability that cannot be applied is refused alone while the other capabilities are still served: here a bad capability, like any other fault listed above, invalidates the whole policy, because SPEC-http-executor AC8 requires every `collect` to be refused for each such policy, and a policy that mixes trust modes and credentials is not partly trusted.
- **EH-6** A target has `name` (unique, `[A-Za-z0-9._-]{1,64}`), `base_url`, `tls`, an optional `credential_header` and an optional `in_clear` (choice of this specification for these keys; ADR 0023 for the existence of targets in the local policy).
- **EH-7** `base_url` is `https://host[:port][/path]`, with no user information, query or fragment. A target whose `base_url` is `http://` is valid only with `"in_clear": true`, and no `tls` object (a policy that breaks one of these is invalid). It may have a `credential_header` (EH-22). Every answer for it, `collected`, `refused` or `error`, carries `"in_clear": true` once the target is resolved as one the capability allows (a refusal that comes before, such as a target the capability does not list, carries no flag) (ADR 0011: traffic in clear is shown, not forbidden; the flag and its name are a choice of this specification).
- **EH-8** A capability whose step is `http_request` lists, in `targets`, the targets it may use. The request chooses among them and cannot name another (ADR 0017, ADR 0023).
- **EH-9** The step `http_request` has `method` and `path`, and optionally `query`, `max_response_bytes`, `connect_timeout_s`, `timeout_s` and `stream`. A capability has one reading step (`http_request`, `run` or `read_file`) and at most one `extract` step (EB-57; the step shape is a choice of this specification). The base steps `run` and `read_file` stay available (ADR 0011, ADR 0025).
- **EH-10** `path` starts with `/` and holds literal text and slots `{name}` of declared parameters. A literal dot segment is invalid. There is no request body, so a key `body` in the step is an unknown key and makes the policy invalid (choice of this specification).

## 6. One request, with the policy's method

- **EH-11** `method` is required, written in upper case, and is one of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`. Any other value, a missing `method` and a lower-case one make the policy invalid. The executor sends that method and no other and gives `GET` no special treatment (ADR 0034: accepted methods are a setting of the module; ADR 0037: a method other than `GET` enters a policy only after the user's opt-in; the closed list is a choice of this specification).
- **EH-12** No request body is sent. A method other than `GET` and `HEAD` is sent with `Content-Length: 0` (choice of this specification).
- **EH-13** The request target is the base path of the target, the path with each slot replaced by the percent-encoded value of its parameter, and the query. Percent-encoding keeps only the unreserved characters of RFC 3986 (ADR 0017; the encoding is a choice of this specification).
- **EH-14** `query` is a list of entries, each with a `name` and exactly one of `value` (a constant) and `param` (the name of a declared parameter). The entries are sent in the order of the list, as `name=value` joined by `&`, each part percent-encoded. A value cannot add a `?`, `&`, `=` or `#` (ADR 0017; choice of this specification for the form).
- **EH-15** The only headers the executor sends are `Host`, the credential header of the target, `Content-Length: 0` when EH-12 says so, and `Connection: close`. It sends no `Accept-Encoding`, no `Accept` and no `User-Agent`, and decodes no compression (choice of this specification).
- **EH-16** A redirect is never followed: the `3xx` answer is returned with its status and body. Proxy environment variables are never read. Each request opens its own connection and closes it (ADR 0023: the credential goes only where the policy says; choice of this specification for the rule).

## 7. The credential

- **EH-17** A target may have `credential_header`: the header `name`, an optional constant `prefix` and a `form`. The request cannot set or change any of them (ADR 0034: the policy describes the name and the prefix, and the executor knows no product).
- **EH-18** The name is an RFC 9110 token and is not `Host`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Cookie`, `Accept-Encoding`, `Upgrade`, `Expect`, `TE`, `Trailer`, `Keep-Alive` or `Proxy-Connection` in any letter case. The prefix has no control character. Otherwise the policy is invalid (choice of this specification, to keep a policy-described header from changing the framing of the request).
- **EH-19** Form `value`: `body.credential` is exactly `{"value": "<secret>"}` and the header sent is the prefix followed by the secret. A Bearer token (RFC 6750) is this form with name `Authorization` and prefix `Bearer ` (ADR 0034).
- **EH-20** Form `basic`: `body.credential` is exactly `{"user_id": "...", "password": "..."}` and the value sent is the prefix followed by the Base64 of `user_id`, a colon and `password` (RFC 7617). `user_id` is not empty and has no colon (ADR 0034; the use of the IETF scheme is a choice of this specification).
- **EH-21** Each credential string has at most 4096 bytes and no control character. A credential whose shape does not fit the form, a missing credential for a target that has a `credential_header`, and a credential for a target that has none get `policy.param_invalid`, and nothing is sent (ADR 0023: the credential comes with each request; the code is a choice of this specification).
- **EH-22** The credential is held only for the duration of the request. It is never written to disk, to the log, to stdout or to stderr, and for an `https://` target it is never sent before the certificate check of EH-24 or EH-26 has succeeded (ADR 0023, ADR 0035). A target in clear has no such check: when its policy gives it a `credential_header`, the credential is sent in clear and the answer carries `"in_clear": true` (EH-7; ADR 0011: shown, not forbidden; Q8 of the specification, the maintainer's decision of 12 December 2026).

## 8. Trust: two modes

- **EH-23** Each `https://` target has a `tls` object with a required `trust`, `"pin"` or `"public_roots"`. Any other value, a `pin` with `public_roots` and `pin` mode without a `pin` make the policy invalid. The mode comes from the policy only (ADR 0029, ADR 0038).
- **EH-24** In `pin` mode, the end-entity certificate presented by the server must hash (SHA-256 of its DER encoding) to the pin. A self-signed certificate is accepted when it matches; no chain, host name or date is checked. A mismatch ends the connection before any HTTP byte is sent and gives `error` / `http.pin_mismatch` (ADR 0029, ADR 0035; the pin of the end-entity certificate rather than of its key is a choice of this specification).
- **EH-25** In `pin` mode the signature of the TLS handshake is still verified against the public key of the pinned certificate, so that a replay of the certificate without its private key fails (ADR 0029: a pin that anyone can replay would pin nothing).
- **EH-26** In `public_roots` mode the chain, the validity dates and the host name of the base URL are checked against the roots of `public_roots_file`. A failure ends the connection before any HTTP byte is sent and gives `error` / `http.tls_failed` (ADR 0038).
- **EH-27** `public_roots_file` is a PEM file read once at start, typically the operating system's certificate bundle, kept up to date by the host. A policy that has a `public_roots` target and no readable file with at least one usable certificate is invalid (ADR 0038 as amended on 10 December 2026: the roots are those of the system).

## 9. The answer

```json
{"v":"0.1","id":"e-0002","type":"collected","re":"c-1","body":{"items":[{"value":"{\"status\":\"ok\"}\n"}],"exit_code":null,"truncated":false,"timed_out":false,"started_at":"2026-12-12T08:00:00Z","duration_ms":12,"http_status":200}}
```

- **EH-28** The body of a `collected` answer for an `http_request` step has the members of EB-49 and `http_status`: the status code of the response, or `null` when no status was read. `exit_code` is `null`. When the target is `in_clear` the body also has `"in_clear": true`, as does the body of a `refused` or `error` answer once the target is known (choice of this specification; ADR 0036 point 8 for the base members).
- **EH-29** The body of the response goes through the text rules and the extractor of the capability (EB-40 to EB-48, ADR 0025). There is no JSON-pointer extractor: the core applies it to the `whole` output (ADR 0025).
- **EH-30** A response of any status is returned as such, with its status and the body extracted by the same rules (choice of this specification).
- **EH-31** `max_response_bytes` (1 to 16 777 216, default 1 048 576) caps the decoded body. A body over the cap, whether announced by `Content-Length` or found while reading a chunked or unframed body, ends the read: the answer has `"truncated": true` and no item (ADR 0036 point 8: a cut result is never presented as complete; the cap values and "no item" are a choice of this specification).
- **EH-32** `connect_timeout_s` (1 to 120, default 5) bounds the TCP connection and `timeout_s` (1 to 120, default 30) bounds the whole request, handshake and body included. A deadline reached after the connection gives `collected` with `"timed_out": true` and no item. A connection that cannot be made gives `error` / `http.connect_failed` (ADR 0036 point 10; the values are a choice of this specification).
- **EH-33** The codes added by this capability are `error` codes: `http.pin_mismatch`, `http.tls_failed`, `http.connect_failed` (the connection was not made, or broke before a complete answer) and `http.bad_response` (the answer is not valid HTTP/1.1). They are `error` and not `refused` because the policy refused nothing and the executor could not apply it (ADR 0036 point 6; the names are a choice of this specification). Their `message` is a constant (EB-9).
- **EH-34** A body that is not framed by `Content-Length` or chunks ends at the close of the connection. A TLS close without `close_notify` is then accepted as the end of the body (choice of this specification).

## 10. Bounded read of an event stream

An `http_request` step may carry a `stream` object with exactly three integer members: `events` (1 to 64), `within_seconds` (1 to 30) and `discard` (0 to 8).

```json
{"v":"0.1","id":"e-0003","type":"collected","re":"c-2","body":{"items":[{"value":"{\"cpu\":12}"}],"exit_code":null,"truncated":false,"timed_out":false,"started_at":"2026-12-12T08:00:05Z","duration_ms":1203,"http_status":200,"sample":{"events":1,"discarded":1,"ended_by":"count"}}}
```

- **EH-35** The request is sent as any other (EH-11 to EH-16, EH-22 to EH-26). The executor adds no header of its own. A `stream` step is never read as an ordinary response, and an ordinary step never as a stream (ADR 0025, ADR 0040; the names `stream`, `events`, `within_seconds` and `discard` and their bounds are a choice of this specification).
- **EH-36** `connect_timeout_s` and `timeout_s` bound the time until the status and the headers are read. A deadline reached before then gives `timed_out: true` and no item, with no `sample` (ADR 0036 point 10).
- **EH-37** The stream is recognised at the headers: the media type of `Content-Type` is `text/event-stream`, whatever its parameters and letter case. With another media type, or none, the executor reads no body and answers `collected` with no item, the `http_status` and the sample `{"events":0,"discarded":0,"ended_by":"not_a_stream"}` (choice of this specification).
- **EH-38** The body is read as it arrives, whatever its framing, and parsed as the HTML Living Standard describes for the part used here: lines end with LF, CR LF or CR; an event ends at an empty line; its data is the values of its `data` lines, one leading space dropped, joined by LF; comment lines and the fields `event`, `id` and `retry` are ignored; an event with no `data` line is not an event. The data of each event goes through the text rules (EB-46, EB-47) and is returned without an added LF (choice of this specification, on the WHATWG format).
- **EH-39** The first `discard` events are dropped. The read stops at the first of: `events` events kept (`count`), `within_seconds` elapsed since the end of the headers (`duration`), the end of the body (`closed`), the size cap. The connection is then closed. An unfinished last event is not returned (choice of this specification; ADR 0040 for reading streams).
- **EH-40** The answer has one item per kept event, in order, and the member `sample` with `events` (kept), `discarded` and `ended_by` (`count`, `duration`, `closed` or `not_a_stream`). `truncated` and `timed_out` are `false`: a sample is what was asked for and is marked as one. Fewer events than asked, or none, is valid (ADR 0036 point 8: nothing is presented as complete that is not; choice of this specification for the members).
- **EH-41** When the bytes read reach `max_response_bytes` before any other bound, the answer has `"truncated": true`, no item and no `sample` (ADR 0036 point 8).
- **EH-42** The extractor of a `stream` step is `whole` or absent; another extractor, and a `stream` object with a missing, non-integer, out-of-range or unknown member, make the policy invalid (choice of this specification).
- **EH-43** Nothing stays subscribed between two requests: each request opens its own connection and closes it (ADR 0023, ADR 0036).

## 11. The audit log

- **EH-44** One JSON line is appended for each request that is not a `hello`. This deviates from EB-64, which also covers `hello` requests: a `hello` is not logged here (choice of this specification, pending the maintainer). The line has the keys `at`, `id`, `capability`, `target`, `outcome` (`ok`, `refused` or `error`), `duration_ms`, `code` when refused or in error, `method` when a request was sent (including when it then failed), `http_status` when an answer was read, and `params` (the validated parameters) when they passed validation. Logging `params` deviates from EB-65, which forbids it; this follows Q15's default, applied automatically, pending the maintainer's confirmation. The credential never appears (ADR 0008; the keys are a choice of this specification). The rotation is EB-66.

## 12. Order of the answers to an `http_request` collection

- **EH-45** A request is refused or answered in this order, the first failure ending it: the base checks (EB-27), the target (EH-2), the parameters (EB-30 to EB-33, EH-4), the credential (EH-21), then the connection, the trust check, the request and the response (ADR 0036; the order is a choice of this specification).

## 13. Not specified here

- Request bodies, cookies, HTTP/2, response decompression, redirects, several requests per collection, subscriptions and streams kept between requests.
- How the core generates the policy, where it gets the module's methods, the user's opt-in and the pasted fingerprint (ADR 0035, ADR 0037).
- The account the executor runs under, its packaging and its service unit (ADR 0008).
