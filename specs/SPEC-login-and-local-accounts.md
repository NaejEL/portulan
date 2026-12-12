# SPEC — Portulan's own login and local accounts (core side: accounts, password hashing, sessions, first run, logout, rate limiting, HTTP endpoints)
Status: DELIVERED
Blocking questions: none
Files scope: core/Cargo.toml, core/src/lib.rs, core/src/main.rs, core/src/auth/**, core/src/http/**, core/tests/auth_*.rs, core/tests/http_*.rs, core/tests/data/auth/**, schemas/api/**, Cargo.lock, tools/supply-chain/check-all.sh, tools/supply-chain/check-all-checks.sh, docs/api/**, docs/supply-chain.md, README.md
Depends on: SPEC-core-model-and-collector-output
Priority: 12

## Context

- **Accepted decisions this spec builds on. Nothing here contradicts them.**
  - **ADR 0014**: the first usable version includes "authentication".
  - **ADR 0018**: the maintainer's "authentication of the page" means "the login of the Portulan interface itself". His answer of 10 December 2026 to "« auth de la page », c'est quoi ?" was "Login de Portulan".
  - **ADR 0029**: "Interface login in the first version: local accounts, with sessions and tokens. OIDC / SSO comes later, as a module." The maintainer's answer of 10 December 2026 was "Comptes locaux (Recommandé)".
  - **ADR 0002**: "The core holds: identity; a vault …". **ADR 0004** lists "identity providers" as modules, so OIDC belongs to a later module and is not in this spec.
  - **ADR 0013**:
    - "The core API is HTTP + JSON, with a published schema."
    - "Live data goes over server-sent events."
    - "Storage: PostgreSQL."
    - "Few dependencies, each one chosen deliberately"; "Every new dependency needs a reason."
  - **ADR 0016, ADR 0021 and ADR 0039**:
    - the offline build runs through `tools/supply-chain/build.sh`, after `fetch.sh`, with `--network none`;
    - the audit runs first in every build;
    - the licence allow-list is in `deny.toml`, and crates.io is the only allowed source;
    - `unsafe_code = "deny"`, and clippy runs with `-D warnings`.
  - **ADR 0001**: AGPL-3.0, and every dependency's licence must be compatible with it. Every example and default is generic.
  - **ADR 0008**: the floor of required skill is "opening a terminal and pasting a command". **ADR 0009 and CLAUDE.md §6**: untrusted input is never followed.
  - **ADR 0020**: "each user chooses what each widget shows", which implies more than one account.
  - **ADR 0010**: terms come from standards first. This spec borrows these words: `username` (IETF RFC 8265), session cookie (IETF RFC 6265), problem details (IETF RFC 9457), status 429 and `Retry-After` (IETF RFC 6585, RFC 9110), and Argon2id (IETF RFC 9106).
- **The maintainer's own words about login.** He said only "Login de Portulan" and "Comptes locaux (Recommandé)". He decided nothing on hashing, session lifetime, rate limits, roles, transport security or routes. Each of those points is under Open questions, with a default.
- **PROPOSED material, cited only as the origin of defaults:**
  - `docs/drafts/contract.md`:
    - the `/api/v1/` route prefix (§4.1 and the versioning section);
    - C4.3 and item 24 ("a session cookie for the interface, bearer tokens for API clients and the MCP");
    - its note that token scopes and "whether the first version has several users are not said".
  - `docs/drafts/security-ai-and-widgets.md` §2.3: "Session cookie `HttpOnly`, `Secure`, `SameSite=Strict`".
- **Repository state, from reading it:**
  - `core/` is the library crate `portulan-core`. It has no binary target, no HTTP server and no storage.
  - No spec introduces an HTTP server:
    - SPEC-core-model-and-collector-output lists "Database, HTTP API, SSE, MCP, front end" as out of scope;
    - SPEC-module-runtime states "There is no binary target";
    - SPEC-http-executor is an HTTP *client*.
  - PostgreSQL is proposed by SPEC-collection-scheduling-and-storage, which is blocked on how a PostgreSQL server reaches the offline tests. That spec stores collected data; it has no table for accounts or sessions.
  - The sign-in and first-run screens are in SPEC-front-end-v1 (its AC43), which calls the routes of this spec. The account-management screen is in no spec.
- **Ownership of the shared files:**
  - **This spec introduces the core's HTTP server**: the first binary of `portulan-core`, under `core/src/http/` and `core/src/main.rs`. Later API specs (catalogue, query, SSE, MCP) build on it (Q1).
  - `core/Cargo.toml` and `core/src/lib.rs` belong to SPEC-rust-supply-chain-safeguards, which created them. SPEC-core-model-and-collector-output extends them first, and SPEC-module-runtime extends them too. This spec only adds module declarations and dependencies to them.
  - `schemas/` is introduced by SPEC-core-model-and-collector-output. This spec adds only `schemas/api/`.
  - `tools/supply-chain/check-all.sh` belongs to SPEC-rust-supply-chain-safeguards, and SPEC-rust-supply-chain-corrections owns `tools/supply-chain/**`. SPEC-core-model-and-collector-output, SPEC-module-runtime and SPEC-http-executor each amend its `ac1` direct-dependency check. This spec amends `ac1` only.
  - `docs/supply-chain.md` belongs to SPEC-rust-supply-chain-safeguards. This spec adds rows to the dependency table that SPEC-core-model-and-collector-output creates.
  - `README.md` is shared by several specs. This spec adds one sentence.
  - `Cargo.lock` is shared by every Rust spec.
- **Dependencies: no crate count was measured for this spec.** Every figure below is UNVERIFIED, and AC3 makes the Builder measure and record the real ones.

## Scope

1. **Account store** (Q2).
   - An account holds a `username`, a password hash in PHC string format, and a creation timestamp (RFC 3339, UTC).
   - The store is reached through an interface with two implementations in this spec: PostgreSQL, which the running core uses, and an in-memory one for the tests (Q2, maintainer's decision of 12 December 2026). The PostgreSQL implementation is tested against the throwaway test server that SPEC-collection-scheduling-and-storage brought into the build image.
   - Raw passwords and raw session tokens are never stored.
2. **Username rules** (Q5): ASCII, lowercased on input, matching `^[a-z0-9][a-z0-9._-]{0,63}$` after lowercasing. Names are unique.
3. **Password rules and hashing** (Q4, Q6):
   - length counted in Unicode scalar values, with a minimum of 15 and a maximum of 256;
   - no composition rule and no truncation;
   - hashing with Argon2id at fixed parameters, with a random salt for each hash.
4. **First run** (Q7).
   - While the store holds no account, the server prints a one-time setup token on standard error at startup.
   - `POST /api/v1/setup` creates the first account and opens a session for it. It requires that token.
   - Once any account exists, setup is closed for good.
5. **Sessions** (Q8, Q9, Q10).
   - A session token has 256 bits from the operating system's CSPRNG and is encoded in base64url without padding.
   - It travels in one cookie with `HttpOnly`, `SameSite=Strict`, `Path=/` and no `Domain`. `Secure` is also set unless the server was started in the documented insecure-HTTP mode.
   - The store keeps only a hash of the token.
   - Sessions have an idle timeout and an absolute lifetime.
6. **Logout**: `DELETE /api/v1/session` ends the session on the server and clears the cookie.
7. **Account management by a logged-in account** (Q11):
   - list, create and delete accounts;
   - change one's own password, which requires the current one.
   - The last account cannot be deleted. Deleting an account ends all its sessions. Changing a password ends every other session of that account.
8. **Rate limiting of login and setup attempts** (Q12, Q13):
   - failures are counted per username and per remote address over a sliding window;
   - once a limit is reached, the request is answered `429` with `Retry-After`, without checking the password;
   - the limiter's memory is bounded.
9. **HTTP layer** (Q1, Q3, Q14, Q15, Q16).
   - The routes are listed in AC10. Every other path under `/api/v1/` requires a valid session.
   - **Mount point for the other API specs.** The HTTP layer lets Rust code register a handler for a path prefix under `/api/v1/`. A mounted handler is a function from (method, path, body bytes, username of the session) to (status, content type, body bytes). It is called only for a request that carries a valid session and has passed the request checks of this item. Its error bodies are its own. This spec mounts nothing in the shipped binary; AC24 tests the interface with a handler built by the test.
   - Request bodies are strict JSON with a size cap.
   - State-changing requests are checked for content type and `Origin`.
   - Errors are RFC 9457 problem details with a `code` extension member taken from a closed list.
10. **Published schema**: JSON Schema draft 2020-12 for every request and response body of these routes, in `schemas/api/auth.schema.json`.
11. **Documentation**:
    - `docs/api/auth.md` covers the routes, cookie attributes, limits, the first-run procedure and the insecure-HTTP mode with its warning;
    - rows in the dependency table of `docs/supply-chain.md`;
    - one sentence in `README.md`.
12. **Supply-chain upkeep**: amend `ac1` of `check-all.sh` so that it accepts the direct dependencies this spec adds.

## Acceptance criteria

**Shared definitions.**
- `<build-log>` is the combined output of `bash tools/supply-chain/build.sh`, run at the repository root after a successful `bash tools/supply-chain/fetch.sh`. Every check runs offline in the `--network none` container.
- "Test `X` passes" means `<build-log>` has a line matching `^test (.*::)?X \.\.\. ok$`.
- Unless an AC says otherwise, tests drive the HTTP layer as a function from request to response, with no socket. They use the in-memory store and a clock the test sets. AC20 is the only test that opens a socket, on loopback.

- [ ] AC1 — **Offline build, audit and tests pass.**
  - `bash tools/supply-chain/build.sh` exits 0.
  - `<build-log>` contains `isolation probe: PASS` and `audit: PASS`.
  - Clippy passes with `-D warnings`.
  - Every `test result:` line reads `ok` with `0 failed` and `0 ignored`.
  - `grep -rn '#\[ignore' core/` finds nothing.
- [ ] AC2 — **Supply-chain checks still pass.**
  - `bash tools/supply-chain/check-all.sh` exits 0, and its last line is `check-all: PASS`.
  - Its `ac1` asserts exactly the set of direct dependencies present in `core/Cargo.toml` at the end of this spec's build, including those added by specs delivered earlier.
- [ ] AC3 — **Dependencies measured, justified and within policy.**
  - `git diff <base> -- deny.toml` is empty: no licence or source exception is added. If any added package needs one, the Builder stops and reports.
  - Every `[[package]]` added to `Cargo.lock` has `source = "registry+https://github.com/rust-lang/crates.io-index"` and a `checksum`.
  - `docs/supply-chain.md` lists each new direct dependency with three things: the reason for it, its licence expression as read from the vendored `Cargo.toml`, and the number of registry packages this spec adds to `Cargo.lock`, measured as a diff of `Cargo.lock` against `<base>`.
  - That number does not exceed the ceiling of Q17. If it would, the Builder stops and reports before going further.
- [ ] AC4 — **Username rules.** Test `username_rules` passes.
  - Accepted, and stored as shown: `alice`; `Alice` stored as `alice`; `a`; `ops-2.backup_x`; a name of 64 characters.
  - Rejected with problem code `username.invalid`: `""`, `-alice`, `.alice`, `al ice`, `alicé`, `alice/x`, and a name of 65 characters.
  - Creating `Alice` when `alice` already exists gets `409` with code `account.exists`.
- [ ] AC5 — **Password rules.** Test `password_rules` passes.
  - A password of 14 Unicode scalar values is rejected with `password.too_short`.
  - One of 15 is accepted, including one made only of non-ASCII scalars such as `é` repeated 15 times.
  - One of 257 is rejected with `password.too_long`.
  - Two passwords that are equal up to their 256th scalar but differ in their last scalar both stay valid. The account accepts only the exact one it was created with, which shows that nothing is truncated.
- [ ] AC6 — **Hashing.** Test `password_hash_is_argon2id` passes.
  - The stored hash starts with the PHC prefix of Q4's parameters (default `$argon2id$v=19$m=65536,t=3,p=4$`).
  - Two accounts with the same password get different stored hashes.
  - The stored record of an account, serialised for inspection, does not contain the password.
- [ ] AC7 — **First run.** Test `first_run_setup` passes.
  - With an empty store:
    - `GET /api/v1/setup` returns `200` with `{"setup_required": true}`;
    - starting the server writes exactly one line matching `^setup token: [A-Za-z0-9_-]{43}$` to standard error.
  - `POST /api/v1/setup` with a wrong token returns `403` with code `setup.invalid_token`, and no account is created.
  - With the right token, a valid username and a valid password, it returns `201` and sets the session cookie. A following `GET /api/v1/session` with that cookie returns `200` with the username.
  - After that:
    - `GET /api/v1/setup` returns `{"setup_required": false}`;
    - any `POST /api/v1/setup`, the right token included, returns `409` with code `setup.already_done`;
    - restarting the server against the same store prints no setup token.
  - Test `first_run_setup_race` passes. Two `POST /api/v1/setup` requests with the right token, run concurrently, produce exactly one `201` and one `409`, and the store holds exactly one account.
- [ ] AC8 — **Login.** Test `login_success_and_failure` passes.
  - `POST /api/v1/session` with `{"username","password"}` correct returns `201`. Its body holds the username and an RFC 3339 UTC `expires_at`. It sets the cookie of AC9.
  - A wrong password and an unknown username each return `401` with code `auth.invalid_credentials`. The two responses have byte-identical bodies and the same headers, apart from `Date`.
  - Test `unknown_user_still_hashes` passes. With a counting test double of the password verifier, a login with an unknown username and one with a wrong password each call the verifier exactly once.
- [ ] AC9 — **Session cookie and token.** Test `session_cookie_attributes` passes.
  - In the default mode, the `Set-Cookie` header carries `HttpOnly`, `Secure`, `SameSite=Strict` and `Path=/`, has no `Domain` attribute, and uses the cookie name of Q10.
  - Its value matches `^[A-Za-z0-9_-]{43}$`.
  - Two logins give two different values.
  - The in-memory store, serialised for inspection, contains neither token.
  - Test `insecure_http_mode_cookie` passes. In the insecure-HTTP mode of Q9, the cookie has no `Secure` attribute, and `GET /api/v1/setup` and `GET /api/v1/session` both carry `"transport": "insecure"`. In the default mode they carry `"transport": "secure"`.
- [ ] AC10 — **Route table and authentication by default.** Test `routes_require_session_by_default` passes.
  - Without a cookie, `GET /api/v1/setup`, `POST /api/v1/setup` and `POST /api/v1/session` are reachable.
  - Without a cookie, each of these returns `401` with code `auth.required`:
    - `GET /api/v1/session`, `DELETE /api/v1/session`, `POST /api/v1/session/password`;
    - `GET /api/v1/accounts`, `POST /api/v1/accounts`, `DELETE /api/v1/accounts/alice`;
    - `GET /api/v1/does-not-exist`: an unknown path is not revealed before authentication.
  - With a valid session, `GET /api/v1/does-not-exist` returns `404`, and a known path with an unsupported method returns `405`.
  - A path outside `/api/v1/` returns `404`.
- [ ] AC11 — **Logout.** Test `logout_ends_session` passes.
  - `DELETE /api/v1/session` with a valid cookie returns `204`, and its `Set-Cookie` clears the cookie (same name, empty value, `Max-Age=0`).
  - Replaying the old cookie on `GET /api/v1/session` returns `401`.
  - Another session of the same account stays valid.
- [ ] AC12 — **Session expiry.** Test `session_idle_and_absolute_expiry` passes, with Q8's defaults (idle 24 h, absolute 30 days):
  - a session used again 23 h 59 min after its last use is valid;
  - a session used again 24 h 1 min after its last use returns `401`;
  - a session used every hour is still valid at 29 days 23 h after login, and returns `401` at 30 days 1 min.
- [ ] AC13 — **Account management.** Test `account_management` passes. As a logged-in account:
  - `POST /api/v1/accounts` with a valid username and password returns `201`, and the new account can log in;
  - `GET /api/v1/accounts` returns `200` with the list of usernames and creation timestamps, and no hash;
  - `DELETE /api/v1/accounts/<other>` returns `204`, and every session of the deleted account then returns `401`;
  - deleting the only remaining account returns `409` with code `account.last`;
  - deleting an unknown account returns `404` with code `account.not_found`.
- [ ] AC14 — **Password change.** Test `password_change` passes.
  - `POST /api/v1/session/password` with a wrong `current_password` returns `401` with code `auth.invalid_credentials`, and the password is unchanged.
  - With the right one and a valid `new_password`, it returns `204`. Then:
    - the old password fails at login and the new one succeeds;
    - the session that made the change stays valid;
    - another session of the same account returns `401`.
  - The endpoint is subject to the per-username limit of AC15.
- [ ] AC15 — **Rate limiting.** Test `login_rate_limit` passes, with Q12's defaults (5 failures per username, 20 per remote address, sliding window of 15 min):
  - after 5 failed logins for `alice` within 15 min, the 6th attempt returns `429` with code `auth.rate_limited` and a `Retry-After` header whose value is an integer number of seconds greater than 0. This holds even with the correct password, and the counting verifier of AC8 is not called;
  - 15 min after the oldest failure, a correct login succeeds;
  - a successful login resets the per-username count;
  - from one remote address, 20 failures spread over 20 different usernames make the 21st attempt from that address return `429`, while the same username from another address is still checked;
  - setup-token failures count against the per-address limit: the 21st wrong-token attempt from one address returns `429`.
  - Test `rate_limiter_memory_bounded` passes. After failures from 100 000 distinct addresses and usernames, the limiter tracks no more keys than the bound of Q13.
- [ ] AC16 — **Strict request bodies and request checks.** Test `request_checks` passes. On every route that takes a body:
  - an unknown field, a duplicate key, trailing data or malformed JSON returns `400` with code `request.malformed`;
  - a body over the cap of Q15 (default 16 KiB) returns `413` with code `request.too_large`;
  - a `Content-Type` other than `application/json` returns `415` with code `request.unsupported_media_type`.
  - On every state-changing route, an `Origin` header that differs from the request's own scheme, host and port returns `403` with code `request.forbidden_origin`. A request with no `Origin` header is checked as usual.
- [ ] AC17 — **Error format.** Test `errors_are_problem_details` passes.
  - Every error response of AC4 to AC16 has `Content-Type: application/problem+json`.
  - Its body has `type` `"about:blank"`, `title` equal to the reason phrase of the status, `status` equal to the HTTP status, and `code` taken from the closed list of Q14.
  - Test `problem_codes_closed_list` passes: the Rust list of codes equals the `enum` of `code` in `schemas/api/auth.schema.json`.
- [ ] AC18 — **Published schema.** The file `schemas/api/auth.schema.json` exists. Test `auth_schema_shape` passes. It asserts:
  - the file has `"$schema": "https://json-schema.org/draft/2020-12/schema"`;
  - every subschema with `"type": "object"` has `"additionalProperties": false`;
  - there is a definition for each request and response body of AC10's routes.
- [ ] AC19 — **Secrets never leak.** Test `secrets_never_logged_or_echoed` passes. It runs setup, a success, a failure, a rate-limited attempt, a password change and a logout, using sentinel passwords. Afterwards, neither a sentinel password nor any session token appears in captured standard output or standard error, in any response body, or in any file under the test's temporary directory. The only exception is the setup token on its single startup line.
- [ ] AC20 — **Runs as a server.** Test `http_server_loopback_round_trip` passes. It starts the built binary through `CARGO_BIN_EXE_*` on `127.0.0.1` port 0, reads the bound address from its standard error, then performs setup, `GET /api/v1/session` and logout over a real TCP connection, and stops the process.
- [ ] AC21 — **No unsafe, no lint bypass.**
  - `grep -rn 'unsafe' core/src/auth core/src/http core/src/main.rs` finds nothing.
  - `grep -rn '#!\[allow' core/` finds nothing.
  - `[workspace.lints]` in the root `Cargo.toml` is unchanged from `<base>`.
- [ ] AC22 — **Documentation.**
  - `docs/api/auth.md` exists. For every route of AC10 it gives the method, path, body, statuses and codes.
  - It also gives the cookie attributes, the session lifetimes, the rate limits, the first-run procedure (where the setup token appears), and the insecure-HTTP mode. For that mode it states that passwords and cookies then travel in clear on the network.
  - `README.md` has one sentence saying that the core has a login with local accounts.
- [ ] AC24 — **Mounted handlers sit behind the session.** Test `mounted_handler_requires_session` passes. A handler built by the test is mounted at `/api/v1/example/`.
  - Without a cookie, `GET /api/v1/example/x` returns `401` with code `auth.required`, and the handler is not called.
  - With a valid session, the handler receives the method, the path, the body bytes and the session's username, and its status, content type and body are returned unchanged.
  - A `POST` to it with a foreign `Origin`, a body over the cap or a wrong `Content-Type` is answered by the checks of AC16, and the handler is not called.
  - A path under `/api/v1/` that no route and no mounted prefix matches still returns `404` with a session and `401` without.
- [ ] AC23 — **Decisions untouched.** `git diff <base> --stat` shows no change to any of these: `CLAUDE.md`, `LICENSE`, `deny.toml`, `docs/adr/**`, `docs/drafts/**`, `docs/open-questions.md`, `docs/glossary.md`, `specs/**`.

## Out of scope

- The front end, including the sign-in page itself. SPEC-front-end-v1 has the sign-in and first-run screens and calls these routes.
- API and MCP tokens. ADR 0029 requires "tokens" in the first version; see Q18.
- OIDC / SSO and identity-provider modules (ADR 0029: "later, as a module").
- The PostgreSQL implementation of the store, and migrations (Q2). No spec has it yet.
- Roles and permissions between accounts (Q11).
- Per-user preferences such as dashboards, widget options and palette (ADR 0020).
- TLS termination by the core (Q9).
- Account recovery when every password is lost, multi-factor authentication, and checking passwords against breach lists.
- The catalogue, query and SSE routes, `/api/v1/schema`, and the MCP. The MCP's "session" (ADR 0009 auto mode) is not this login session.
- Changes to ADRs, `CLAUDE.md`, the glossary, `docs/open-questions.md` or `deny.toml`.

## Risks

- **Until a PostgreSQL store for accounts exists, accounts and sessions do not survive a restart** (Q2). Each restart reopens first-run setup. No spec in the queue writes that store: the login is not usable in production before a follow-up spec does.
- **Insecure-HTTP mode.** Passwords and session cookies cross the network in clear. With `Secure` set, which is the default, a browser on a plain `http://` LAN address other than `localhost` will not send the cookie back, so login appears to "not work" without TLS in front (Q9).
- **Behind a reverse proxy, every client shares the proxy's address** (Q13). The per-address limit then throttles everyone at once, and an attacker can lock out legitimate users. `X-Forwarded-For` is ignored by default because it can be forged.
- **Argon2id memory.** At the default 64 MiB per hash, concurrent logins can use hundreds of MiB on a small host. Argon2id is also slow in debug-mode tests.
- **Dependency counts are UNVERIFIED.**
  - The HTTP server crate (Q1), `argon2` and its RustCrypto dependencies, and the CSPRNG crate (Q3) are estimated at 15 to 40 registry packages together.
  - `Cargo.lock` also lists dependencies used only on other platforms (for example `wasi` or `windows-*`), which `cargo vendor` fetches, so the lockfile count is higher than what is compiled.
  - The licence expressions are believed to be `MIT OR Apache-2.0` (UNVERIFIED). The audit decides.
- **`ac1` of `check-all.sh` is amended by several specs.** Whichever lands later must include the dependencies of the others, or AC2 fails.
- **`ac15` of `check-all.sh` fails if the root build log contains the string `fixture`.** Tests and data paths must avoid that word.
- **Loopback in `--network none`** is assumed bindable for AC20 (the probe already requires loopback-only). That is UNVERIFIED in this repository.
- **The HTTP server choice shapes every later API spec, including SSE** (ADR 0013). Choosing badly now means rework later.
- **The values of NIST SP 800-63B-4 and RFC 9106 behind the defaults of Q4 and Q6 were not re-read.** They are UNVERIFIED.
- **Not normalising passwords** (no Unicode NFKC) means the same password typed on two keyboards may produce different bytes.

## Open questions

- Q1 — Which spec introduces the core's HTTP server, and with which crate? No measurement exists for any candidate. Options:
  - (a) `tiny_http`, synchronous with one thread per connection; about 5 packages, licence believed `MIT OR Apache-2.0`, maintenance status not known (all UNVERIFIED);
  - (b) `hyper` 1.x server with `tokio`; about 25 to 40 packages (UNVERIFIED);
  - (c) `axum` with `tokio` and `hyper`; over 60 packages (UNVERIFIED);
  - (d) a minimal HTTP/1.1 server written on `std::net`, which adds no package but is a parser to maintain and an attack surface.

  Default: this spec introduces the server, in `core/src/http/` with a binary `core/src/main.rs`, using (a). The Builder measures it under AC3, and stops and reports if it fails the audit or the ceiling. Whether it can stream SSE later is UNVERIFIED and is for the SSE spec to check. Reason: the fewest packages among the options that do not hand-write HTTP parsing (ADR 0013).
  Answer: (b) `hyper` 1.x server on `tokio`, decided by the maintainer on 12 December 2026 ("hyper sur tokio"). `tokio` is already in `Cargo.lock` through `postgres` (SPEC-collection-scheduling-and-storage), and the front end's live data needs a streaming response. The Builder measures the added packages under AC3 and Q17.
- Q2 — Where are accounts and sessions stored, given that ADR 0013 says PostgreSQL and no spec introduces it yet? Options:
  - (a) a store interface with an in-memory implementation here, and the PostgreSQL implementation in a follow-up spec;
  - (b) bring PostgreSQL in here, which would also require a PostgreSQL server in the build image for offline tests;
  - (c) a file store.

  Default: (a). A file store would be a second storage beside ADR 0013's PostgreSQL. Option (b) needs a PostgreSQL server in the build image, which is the blocking question of SPEC-collection-scheduling-and-storage. The PostgreSQL implementation of this store is a follow-up spec that the main session puts to the maintainer.
  Answer: (b) PostgreSQL, decided by the maintainer on 12 December 2026: the reason for (a) is gone, since SPEC-collection-scheduling-and-storage brought PostgreSQL and its test server into the core. The maintainer approved this summary ("Oui, tout").
- Q3 — Source of randomness for salts, session tokens and the setup token. Options:
  - (a) the `getrandom` crate, which the RustCrypto stack can already pull in (UNVERIFIED);
  - (b) reading `/dev/urandom` with `std` only, with no package but Linux only;
  - (c) a random API in `std`, whose stability in Rust 1.100.1 is UNVERIFIED.

  Default: (a) if it is already in the tree through `argon2`, otherwise (b). The core's target platforms are not decided.
  Answer: (a) `getrandom`, decided by the maintainer on 12 December 2026 ("Oui, tout"): it is already in `Cargo.lock`.
- Q4 — Password hashing algorithm and parameters. Options:
  - (a) Argon2id with the second recommended option of RFC 9106 §4 (t=3, p=4, m=64 MiB; figures UNVERIFIED);
  - (b) Argon2id with t=2, p=1, m=19 MiB (the figures commonly cited from OWASP; UNVERIFIED);
  - (c) scrypt or PBKDF2.

  Default: (a), using the `argon2` crate (RustCrypto, package count UNVERIFIED). It is an IETF document, which ADR 0010 ranks before other sources. The parameters are written in the PHC string, so a later change needs no migration.
  Answer: (a), using the `argon2` crate (RustCrypto, package count UNVERIFIED). It is an IETF document, which ADR 0010 ranks before other sources. The parameters are written in the PHC string, so a later change needs no migration. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q5 — Username form. Options:
  - (a) ASCII `[a-z0-9][a-z0-9._-]{0,63}`, lowercased on input;
  - (b) the full RFC 8265 UsernameCaseMapped profile, which needs Unicode tables and so a dependency.

  Default: (a). It borrows the word `username` from RFC 8265, not the machinery (ADR 0010).
  Answer: (a). It borrows the word `username` from RFC 8265, not the machinery (ADR 0010). Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q6 — Password length. Options:
  - (a) minimum 15 Unicode scalar values, which is believed to be NIST SP 800-63B-4's minimum for a password used alone (UNVERIFIED), with a maximum of 256;
  - (b) a minimum of 8 or 12;
  - (c) no minimum.

  Default: (a), with no composition rule and no truncation. The maximum bounds the hashing work.
  Answer: (a), with no composition rule and no truncation. The maximum bounds the hashing work. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q7 — Protecting first-run setup, since anyone on the network could otherwise claim the first account. Options:
  - (a) a one-time token printed on the server's standard error at startup, required by `POST /api/v1/setup`;
  - (b) setup accepted only from loopback;
  - (c) no protection.

  Default: (a). It matches ADR 0008's floor ("open a terminal and paste"), and it works when the core runs on a remote host.
  Answer: (a). It matches ADR 0008's floor ("open a terminal and paste"), and it works when the core runs on a remote host. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q8 — Session lifetimes. Options:
  - (a) idle 24 h, absolute 30 days;
  - (b) idle 30 min, absolute 12 h;
  - (c) configurable.

  Default: (a), fixed in this spec. A dashboard is a long-lived page (ADR 0012), and short lifetimes would log the user out constantly. Making them configurable can come later.
  Answer: (a), fixed in this spec. A dashboard is a long-lived page (ADR 0012), and short lifetimes would log the user out constantly. Making them configurable can come later. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q9 — Transport security of the core, which no ADR settles. Options:
  - (a) the core speaks plain HTTP, TLS is terminated in front of it, and the `Secure` cookie is set by default; an explicit start-up option (insecure-HTTP mode) drops `Secure`, and the API reports `"transport": "insecure"` so that the front end can show it;
  - (b) the core terminates TLS itself, which adds a TLS stack and a certificate story;
  - (c) plain HTTP only.

  Default: (a). It follows the spirit of the maintainer's answer of 8 December 2026 on clear-text traffic: the product shows "cet échange circule en clair" rather than hiding or forbidding it. That answer was about module traffic, not about login, so the maintainer should confirm that it applies here.
  Answer: (a), decided by the maintainer on 12 December 2026 ("Proxy devant, clair affiché"): TLS is terminated in front of the core, an explicit insecure-HTTP mode drops `Secure`, and the front end shows that the exchange travels in clear.
- Q10 — Cookie name. Options:
  - (a) `__Host-portulan-session` in the default mode and `portulan-session` in insecure-HTTP mode (the `__Host-` prefix requires `Secure`);
  - (b) `portulan-session` always.

  Default: (a). This is a Portulan name, to be flagged in `docs/glossary.md` by the main session.
  Answer: (a). This is a Portulan name, to be flagged in `docs/glossary.md` by the main session. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q11 — Rights between accounts. ADR 0029 says "local accounts" and nothing about roles. Options:
  - (a) every account is equal, and any logged-in account may create or delete accounts;
  - (b) an administrator role that only the first account holds;
  - (c) only the first account can manage accounts, with no named role.

  Default: (a). Roles would be a requirement no decision states. The risk that any user can delete the others is recorded for the maintainer.
  Answer: (a) every account is equal, decided by the maintainer on 12 December 2026 ("Tous égaux"). Deleting the last account is refused (`account.last`).
- Q12 — Rate-limit thresholds.
  Default: every point of the list below.
  - 5 failures per username and 20 per remote address, in a sliding 15-minute window;
  - `429` with `Retry-After`, with no permanent lockout, so that an attacker cannot lock out an account for good;
  - a success resets the per-username count.

  These are common figures, not taken from a standard.
  Answer: every point of the list above. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q13 — Remote address behind a reverse proxy, and limiter memory. Options:
  - (a) use the TCP peer address only, and ignore `X-Forwarded-For` and `Forwarded`;
  - (b) trust `Forwarded` (RFC 7239) from a configured proxy address.

  Default: (a), with at most 10 000 tracked keys. When the bound is reached, the oldest key is dropped first. Option (b) can come with the deployment spec.
  Answer: (a), with at most 10 000 tracked keys. When the bound is reached, the oldest key is dropped first. Option (b) can come with the deployment spec. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q14 — Error shape.
  Default: RFC 9457 problem details with `type: "about:blank"` and a `code` extension taken from this closed list:
  - `auth.required`, `auth.invalid_credentials`, `auth.rate_limited`;
  - `setup.invalid_token`, `setup.already_done`;
  - `username.invalid`, `password.too_short`, `password.too_long`;
  - `account.exists`, `account.not_found`, `account.last`;
  - `request.malformed`, `request.too_large`, `request.unsupported_media_type`, `request.forbidden_origin`.

  The dotted style follows ADR 0036's codes, such as `protocol.malformed`.
  Answer: RFC 9457 problem details with `type: "about:blank"` and a `code` extension taken from this closed list: Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q15 — Request body cap and CSRF checks.
  Default: every point of the list below.
  - 16 KiB per body;
  - `Content-Type: application/json` required on bodies;
  - on state-changing routes, an `Origin` header that is present must match the request's own scheme, host and port;
  - `SameSite=Strict` on the cookie.

  No CSRF token is used, which avoids adding state the front end must carry.
  Answer: every point of the list above. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q16 — Route prefix and paths.
  Default: the `/api/v1/` prefix proposed in `docs/drafts/contract.md`, with these routes:
  - `GET` and `POST /api/v1/setup`;
  - `GET`, `POST` and `DELETE /api/v1/session`;
  - `POST /api/v1/session/password`;
  - `GET` and `POST /api/v1/accounts`;
  - `DELETE /api/v1/accounts/{username}`.

  Request bodies, with exactly these members:
  - `POST /api/v1/setup`: `setup_token`, `username`, `password`;
  - `POST /api/v1/session`: `username`, `password`;
  - `POST /api/v1/session/password`: `current_password`, `new_password`;
  - `POST /api/v1/accounts`: `username`, `password`.

  Response bodies:
  - `GET /api/v1/setup`: `setup_required` (boolean) and `transport` (`"secure"` or `"insecure"`);
  - `GET` and `POST /api/v1/session`, and the `201` of `POST /api/v1/setup`: `username`, `expires_at` and `transport`;
  - `GET /api/v1/accounts`: `accounts`, a list of `{username, created_at}`.

  A later API spec may move the routes, and that is a breaking change.
  Answer: the `/api/v1/` prefix proposed in `docs/drafts/contract.md`, with these routes: Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q17 — Ceiling on registry packages this spec may add to `Cargo.lock`, counting every platform.
  Default: 40. Above it, the Builder stops and reports, so that the maintainer chooses with measured figures, as he did for QuickJS (ADR 0030) and YAML (ADR 0031).
  Answer: 40. Above it, the Builder stops and reports, so that the maintainer chooses with measured figures, as he did for QuickJS (ADR 0030) and YAML (ADR 0031). Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q18 — API and MCP tokens. ADR 0029 says "sessions and tokens" for the first version, but no decision says who uses tokens or with which scopes. Options:
  - (a) a separate follow-up spec;
  - (b) include personal bearer tokens here, with no scopes.

  Default: (a). The main session should raise the follow-up with the maintainer, because the first version still needs it.
  Answer: (a). The main session should raise the follow-up with the maintainer, because the first version still needs it. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q19 — Glossary. The terms `username`, session, setup token and the cookie name are new to the project.
  Default: the Builder leaves `docs/glossary.md` alone, and the main session puts these terms to the maintainer under ADR 0010.
  Answer: the Builder leaves `docs/glossary.md` alone, and the main session puts these terms to the maintainer under ADR 0010. Default accepted by the maintainer on 12 December 2026 ("Oui, tout").
- Q20 — **The maintainer reviews this spec's open questions before it is built.** Asked on 10 December 2026 whether the defaults of this spec may be applied without him under the `auto` policy, he answered "Je relis avant". The spec is not built until he has read its open questions and given his answer here.
  Answer: Reviewed by the maintainer on 12 December 2026: Q1, Q9 and Q11 answered as given, every other question takes its Default ("Oui, tout").
