# Reference `http` executor (capability `http`, with `streams`)

`portulan-executor-http` is a Rust executor that runs next to the core and talks HTTP/1.1 over TLS to the appliances and services that its local policy names. It implements the base level of `docs/protocol/executor-base.md` (rules `EB-n`) and the capability described in `docs/protocol/executor-http.md` (rules `EH-n`), which are authoritative. It offers `hello` and `collect`, the steps `http_request`, `run` (an argument list, never a shell) and `read_file`, the extractors `whole`, `line`, `field` and `key_value`, typed parameters, deadlines, capped output, a bounded read of event streams and a rotating log (ADR 0008, 0011, 0017, 0023, 0025, 0029, 0034, 0036, 0038, 0040).

The HTTP/1.1 client is written in the crate (no HTTP library); TLS is `rustls` with the `ring` provider. The core generates the policy; the user never edits it (ADR 0008).

## Usage

```sh
portulan-executor-http [--policy PATH] [--log PATH] [--max-request BYTES]
```

| Option | Meaning |
|---|---|
| `--policy PATH` | The local policy. Default `/etc/portulan/policy.json`. |
| `--log PATH` | The log file. It overrides the policy's `log.path`. |
| `--max-request BYTES` | The request limit. Default 65 536. A smaller value is raised to 65 536 (EB-20). |

The executor writes a `hello`, then one answer line for each input line until end of input. The configuration comes only from these options; environment variables (including proxy variables) are ignored.

## Policy

The policy is one JSON document in the strict profile of the base. Keys of the base apply (`policy_version`, `posture`, `log`, `capabilities`); this capability adds `public_roots_file` and `targets`. An unknown key, a wrong type, an out-of-range value or a duplicate key makes the whole policy invalid, and the executor then fails closed (EH-5).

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
    }
  ]
}
```

- `method` is required and is one of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`. No request body is ever sent (EH-11, EH-12).
- `path` holds literal text and slots `{name}` of declared parameters. Values are percent-encoded; a value that is `.` or `..` or holds `/`, `\`, `?`, `#` or `%` is refused (EH-4, EH-10, EH-13).
- `query` entries have a `name` and exactly one of `value` (constant) and `param` (a declared parameter) (EH-14).
- A target whose `base_url` is `http://` needs `"in_clear": true` and no `tls`; it may have a `credential_header`, and then the credential is sent in clear (no certificate check exists for it) and the answer says so; every answer for it, `collected`, `refused` or `error`, carries `"in_clear": true` once the target is resolved as one the capability allows (EH-7, EH-22).
- Redirects are never followed, no `Accept-Encoding` is sent and nothing is decompressed (EH-15, EH-16).

## Messages

A request names the capability, the target and the typed parameters, and carries the credential when the target has a credential header. Anything else in the body (`url`, `method`, `path`, `headers`, `tls`, `pin`, ...) is ignored (EH-3).

```json
{"v":"0.1","id":"c-1","type":"collect","body":{"collection":"example_http/node_status","target":"appliance-a","params":{"node":"node-01"},"credential":{"user_id":"example","password":"EXAMPLE-SECRET"}}}
```

The answer is a `collected` message. `http_status` is the status of the response (any status is returned as such); `exit_code` is `null`:

```json
{"v":"0.1","id":"e-0002","type":"collected","re":"c-1","body":{"items":[{"value":"{\"status\":\"ok\"}\n"}],"exit_code":null,"truncated":false,"timed_out":false,"started_at":"2026-12-12T08:00:00Z","duration_ms":12,"http_status":200}}
```

The codes this capability adds are `error` codes, with a constant message: `http.pin_mismatch`, `http.tls_failed`, `http.connect_failed` and `http.bad_response`. These names and `http_status` are choices of the specification (EH-33), not decisions.

A `stream` object on a step (`events` 1 to 64, `within_seconds` 1 to 30, `discard` 0 to 8) turns it into a bounded read of a `text/event-stream` response. The answer has one item per kept event and a `sample` member with `events`, `discarded` and `ended_by` (`count`, `duration`, `closed` or `not_a_stream`) (EH-35 to EH-43).

## Credentials

A target may describe one credential header: its `name`, an optional constant `prefix` and a `form` (EH-17).

| Form | `body.credential` | Header value |
|---|---|---|
| `value` | `{"value": "<secret>"}` | prefix, then the secret (a Bearer token is name `Authorization`, prefix `Bearer `) |
| `basic` | `{"user_id": "...", "password": "..."}` | prefix, then the Base64 of `user_id:password` (RFC 7617) |

The request cannot set or change the name, the prefix or the form. Each string has at most 4096 bytes and no control character. A credential of the wrong shape, a missing one, or one given to a target without a credential header gives `policy.param_invalid` and nothing is sent. The credential is held in memory for the request only: it is never written to disk, to the log, to stdout or to stderr, and, for an `https://` target, it is sent only after the certificate check succeeded. For an `in_clear` (`http://`) target no certificate check exists: the credential is sent in clear and the answer says so (EH-21, EH-22).

## Pinning

In `pin` mode the SHA-256 of the DER encoding of the end-entity certificate must equal the pin, written `sha256:` followed by 64 lower-case hexadecimal digits. No chain, host name or date is checked, so a self-signed certificate works. The TLS handshake signature is still verified against the key of the pinned certificate, so a replay of the certificate without its private key fails. A mismatch ends the connection before any HTTP byte is sent and gives `http.pin_mismatch` (EH-24, EH-25).

Print the fingerprint of a certificate file in this notation:

```sh
openssl x509 -in server.pem -noout -fingerprint -sha256 | sed 's/^.*=//' | tr -d ':' | tr 'A-F' 'a-f' | sed 's/^/sha256:/'
```

This README documents only the command. How the core obtains the fingerprint for the user to confirm is not decided here (Q26 of the specification).

## Public roots

In `public_roots` mode the chain, the validity dates and the host name of the base URL are checked against the roots in `public_roots_file`, a PEM file read once at start (EH-26, EH-27). The file is not part of this crate: it is typically the operating system's certificate bundle, and the host's own updates keep it current (ADR 0038 as amended). A policy that has a `public_roots` target and no readable file with at least one usable certificate is invalid, and the executor fails closed.

## Limits

| Limit | Value |
|---|---|
| Request line | 65 536 bytes by default (`--max-request`, never lower) |
| `max_response_bytes` | 1 to 16 777 216, default 1 048 576; a longer body gives `truncated: true` and no item |
| `connect_timeout_s` | 1 to 120, default 5 |
| `timeout_s` | 1 to 120, default 30, handshake and body included; reached after the connection gives `timed_out: true` |
| Connections | one per request, closed at the end; no keep-alive, no HTTP/2 |
| Credential string | 4096 bytes |

## Audit log

One JSON line is appended for each request that is not a `hello` (EH-44): `at`, `id`, `capability`, `target`, `outcome`, `duration_ms`, `code` when refused or in error, `method` when a request was sent, `http_status` when an answer was read, and the validated `params`. The credential never appears. The file rotates by `log.max_bytes` (default 65 536) and keeps `log.keep` older files (default 2, at most 9) (EB-66).

## Tests

The tests start an in-process HTTPS server and drive the executor through stdin and stdout. The certificates in `tests/certs/` are generated once and committed; they are valid until 2126. Renew them with `bash executors/http/tests/gen-certs.sh`, which uses only the `openssl` command line (Q16). The result can be inspected with `openssl x509 -in executors/http/tests/certs/server.pem -noout -text`.

## Dependencies

Direct dependencies of this crate (there is no `[dev-dependencies]` entry), with the versions found in `Cargo.lock`:

| Crate | Version | Licence | Why |
|---|---|---|---|
| `rustls` | 0.23.49 | `Apache-2.0 OR ISC OR MIT` | The TLS client, with a custom certificate verifier for the pin mode (`default-features = false`, features `ring`, `std`, `tls12`: no `aws-lc-rs`, no bundled roots). |
| `ring` | 0.17.14 | `Apache-2.0 AND ISC` | SHA-256 for the policy digest and the certificate pin; it is also the crypto provider of `rustls`. |

`Cargo.lock` holds 52 registry packages in total (the output of `grep -c '^source = "registry+' Cargo.lock`), the dependencies of `portulan-core` included.

Root set (`public_roots`, SPEC risk "Root set"): the PEM root file is parsed and the chain and host name are validated with packages that `rustls` already depends on, so `public_roots` adds no package of its own. Read from `Cargo.lock`, these are `rustls-webpki` 0.103.17 (chain, validity dates and host name; depends on `ring`, `rustls-pki-types`, `untrusted`), `rustls-pki-types` 1.16.0 (PEM and DER types; depends on `zeroize`), and, for `rustls-webpki`, `untrusted` 0.9.0 and `zeroize` 1.9.2. All come from crates.io with a checksum. `rustls` also pulls in `once_cell` 1.21.4 and `subtle` 2.6.1; `ring` pulls in `cc`, `cfg-if`, `getrandom`, `libc` and the `windows-*` target crates. No root data enters `Cargo.lock`.

No dependency uses `git` or a `path` outside the workspace. The JSON parser, the HTTP/1.1 client, the pattern matcher and the event-stream parser are written in the crate. Licences are checked by `cargo deny` against `deny.toml`.
