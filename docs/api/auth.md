# Login and local accounts

The core has its own login with local accounts (ADR 0029). This page describes what the code does today: the routes under `/api/v1/`, the session cookie, the limits, the first-run procedure and the insecure-HTTP mode. The schema of every body is `schemas/api/auth.schema.json` (JSON Schema draft 2020-12). The decisions are in the ADRs and in `specs/SPEC-login-and-local-accounts.md`.

Borrowed words (ADR 0010): `username` (RFC 8265), session cookie (RFC 6265), problem details (RFC 9457), `429` and `Retry-After` (RFC 6585, RFC 9110), Argon2id (RFC 9106).

## Running the server

```sh
portulan serve --database <connection> [--listen <address>] [--insecure-http]
```

- `--listen` defaults to `127.0.0.1:8080`. The server prints `listening on <address>` on standard error once it is bound.
- `--database` is required: a PostgreSQL connection string. Accounts and sessions are stored in the schema `portulan` (tables `auth_accounts` and `auth_sessions`, created when missing). Without it the command prints an error on standard error and exits with status 2. The in-memory store exists only for the tests.
- The server speaks plain HTTP. TLS is terminated in front of it, by a reverse proxy.

## First run

While the store holds no account, the server prints one line on standard error at startup:

```
setup token: <43 characters>
```

Copy that token. The front end asks for it, or `POST /api/v1/setup` takes it directly. Once an account exists, setup is closed for good: the token is not printed again at the next start, and `POST /api/v1/setup` answers `409`.

## Routes

Every body is JSON, strict: an unknown member, a duplicate key, trailing data or malformed JSON is refused. Every path under `/api/v1/` other than the three routes marked "no session" requires a valid session; without one the answer is `401` `auth.required`, whatever the path, so an unknown path is not revealed. With a session, an unknown path is `404` and a known path with another method is `405` (with an `Allow` header). A path outside `/api/v1/` is `404`.

`transport` is `"secure"` or `"insecure"` (see the insecure-HTTP mode below). `expires_at` and `created_at` are RFC 3339 timestamps in UTC.

| Method and path | Session | Request body | Success | Error statuses and codes |
|---|---|---|---|---|
| `GET /api/v1/setup` | no | none | `200` `{"setup_required": bool, "transport": ...}` | none |
| `POST /api/v1/setup` | no | `{"setup_token", "username", "password"}` | `201` `{"username", "expires_at", "transport"}` and the session cookie | `403` `setup.invalid_token`; `409` `setup.already_done`; `422` `username.invalid`, `password.too_short`, `password.too_long`; `429` `auth.rate_limited`; request errors |
| `POST /api/v1/session` | no | `{"username", "password"}` | `201` `{"username", "expires_at", "transport"}` and the session cookie | `401` `auth.invalid_credentials`; `429` `auth.rate_limited`; request errors |
| `GET /api/v1/session` | yes | none | `200` `{"username", "expires_at", "transport"}` | `401` `auth.required` |
| `DELETE /api/v1/session` | yes | none | `204`, and a `Set-Cookie` that clears the cookie | `401` `auth.required`; `403` `request.forbidden_origin` |
| `POST /api/v1/session/password` | yes | `{"current_password", "new_password"}` | `204` | `401` `auth.required`, `auth.invalid_credentials`; `422` `password.too_short`, `password.too_long`; `429` `auth.rate_limited`; request errors |
| `GET /api/v1/accounts` | yes | none | `200` `{"accounts": [{"username", "created_at"}]}`, ordered by username, no hash | `401` `auth.required` |
| `POST /api/v1/accounts` | yes | `{"username", "password"}` | `201` `{"username", "created_at"}` | `401` `auth.required`; `409` `account.exists`; `422` `username.invalid`, `password.too_short`, `password.too_long`; request errors |
| `DELETE /api/v1/accounts/{username}` | yes | none | `204` | `401` `auth.required`; `404` `account.not_found`; `409` `account.last`; `403` `request.forbidden_origin` |

"Request errors" are, on every route that takes a body: `400` `request.malformed`, `413` `request.too_large`, `415` `request.unsupported_media_type`, and on every state-changing route `403` `request.forbidden_origin`.

Rules that go with the routes:

- **Usernames** are ASCII, lowercased on input, and must match `^[a-z0-9][a-z0-9._-]{0,63}$` once lowercased. Names are unique.
- **Passwords** have 15 to 256 Unicode scalar values. There is no composition rule, no normalisation and no truncation. They are hashed with Argon2id (`m=65536,t=3,p=4`, a random salt for each hash) and stored as PHC strings.
- **All accounts are equal.** Any logged-in account may list, create and delete accounts. The last account cannot be deleted (`account.last`). Deleting an account ends all its sessions. Changing a password ends every other session of the account.
- **Login does not reveal which part was wrong.** An unknown username and a wrong password get the same `401` response, and both cost one password verification.

## Session cookie

| Attribute | Value |
|---|---|
| Name | `__Host-portulan-session` (`portulan-session` in the insecure-HTTP mode, because the `__Host-` prefix requires `Secure`) |
| Value | 256 bits from the operating system's CSPRNG, base64url without padding (43 characters). The server stores only its SHA-256 hash. |
| `HttpOnly` | always |
| `Secure` | always, except in the insecure-HTTP mode |
| `SameSite` | `Strict` |
| `Path` | `/` |
| `Domain` | never set |
| `Max-Age` | 2592000 (30 days) on login; `0` when the cookie is cleared |

The cookie is the only credential. Bearer tokens for API clients and the MCP are not part of this page.

## Session lifetimes

A session ends when it has not been used for **24 hours** (idle timeout), or **30 days** after the login (absolute lifetime), whichever comes first. `expires_at` is that sooner instant, as of the request. Logging out ends the session on the server at once.

## Rate limits

Failed logins, failed password changes and wrong setup tokens are counted over a sliding window of **15 minutes**:

- 5 failures per username (a success resets the count);
- 20 failures per remote address, which is the TCP peer address. `X-Forwarded-For` and `Forwarded` are ignored, so behind a reverse proxy every client shares the proxy's address and the per-address limit throttles everyone together.

A request over a limit is answered `429` `auth.rate_limited` with a `Retry-After` header (an integer number of seconds), and its password is not checked. There is no permanent lockout. The limiter tracks at most 10 000 keys and drops the oldest first.

## Request checks

- A body is at most **16 KiB** (`413`).
- A request with a body needs `Content-Type: application/json`, parameters allowed (`415`).
- On state-changing methods (`POST`, `PUT`, `PATCH`, `DELETE`), an `Origin` header that is present must be the request's own scheme, host and port (`403`). The scheme is `https` in the default mode and `http` in the insecure-HTTP mode; the host and port are the `Host` header's. A request with no `Origin` is checked as usual. There is no CSRF token. **The reverse proxy that terminates TLS must forward the original `Host` header** (for example `proxy_set_header Host $host;` in nginx). If it replaces it with the upstream's address, the expected origin no longer matches the browser's `Origin`, and every state-changing browser request is refused with `403` `request.forbidden_origin`.

## Errors

Every error is an RFC 9457 problem, `Content-Type: application/problem+json`:

```json
{"type": "about:blank", "title": "Unauthorized", "status": 401, "code": "auth.required"}
```

`title` is the reason phrase of the status. `code` comes from a closed list of 15 values, the `enum` of `code` in the schema: `auth.required`, `auth.invalid_credentials`, `auth.rate_limited`, `setup.invalid_token`, `setup.already_done`, `username.invalid`, `password.too_short`, `password.too_long`, `account.exists`, `account.not_found`, `account.last`, `request.malformed`, `request.too_large`, `request.unsupported_media_type`, `request.forbidden_origin`. The answers that have no code of this list carry no `code`: an unknown path (`404`), an unsupported method (`405`) and an internal error (`500`).

## Insecure-HTTP mode

`portulan serve --insecure-http` drops the `Secure` attribute of the cookie, renames it `portulan-session`, makes the `Origin` check expect `http`, and sets `"transport": "insecure"` in `GET /api/v1/setup` and `GET /api/v1/session`, so that the front end can show it. The server prints a warning at startup.

**In this mode passwords and session cookies travel in clear on the network.** Use it only on a network you trust, or for a local test. In the default mode a browser sends a `Secure` cookie only over HTTPS (and to `localhost`), so on a plain `http://` LAN address the login appears not to work: put TLS in front of the core, or use this mode knowingly.

## Mounting other routes

Rust code can register a handler for a path prefix under `/api/v1/` with `Api::mount`. A handler is a function from (method, path, body bytes, username of the session) to (status, content type, body bytes). It is called only for a request that carries a valid session and has passed the request checks above; its error bodies are its own. The shipped binary mounts nothing yet.
