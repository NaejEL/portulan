# 0043. Login: HTTP server, transport security and rights between accounts

- Status: Accepted
- Decided by: the maintainer, 12 December 2026
- Complements: ADR 0029 (interface login in the first version), ADR 0040 ("Je relis avant"), ADR 0013

## Context

ADR 0029 decides local accounts with sessions and tokens for the first version. ADR 0040 records that the login specification is not built until the maintainer has read its open questions. He read them on 12 December 2026. Three were product choices; the others had defaults.

## Decision

- **HTTP server of the core**: `hyper` 1.x on `tokio`. `tokio` is already in the tree through the PostgreSQL client, and the front end's live data needs a streaming response. ("hyper sur tokio")
- **Transport security**: the core speaks plain HTTP and TLS is terminated by a reverse proxy in front of it. An explicit insecure-HTTP mode exists, and the front end shows that the exchange travels in clear, as for module traffic (ADR 0011). ("Proxy devant, clair affiché")
- **Rights between accounts**: every local account is equal and may create or delete accounts. The last account cannot be deleted. ("Tous égaux")
- **Accounts and sessions are stored in PostgreSQL** (ADR 0013), now that the core has it.
- **Every other open question of the login specification takes its default**: Argon2id with RFC 9106's second recommended parameters, a 15-character minimum password, a one-time setup token printed at first start, sessions of 24 h idle and 30 days at most, rate limits of 5 failures per username and 20 per address in 15 minutes, and API tokens in a follow-up specification. ("Oui, tout")

## Consequences

- `specs/SPEC-login-and-local-accounts.md` records each answer and is no longer blocked.
- `specs/SPEC-policy-generation-and-enrolment.md`, whose only blocking question was already answered on 10 December 2026, is no longer blocked either.
