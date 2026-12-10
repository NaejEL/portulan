# 0037. Request methods: declared by the manifest, opt-in beyond GET

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0004, ADR 0034

## Context

ADR 0034 makes the accepted request methods a setting of each module. It did not say who sets it or what its starting value is (open question O24).

## Decision

In the maintainer's words: « Le manifeste mais faut penser le front en opt in pour plus que du get ».

- **The module's manifest declares the request methods it uses.**
- **Anything beyond GET is an explicit opt-in by the user, in the front end.** Without that opt-in, only GET is accepted.

## Consequences

- The methods are HTTP method tokens from a closed list. The maintainer's earlier sentence said "GET/POST/UPDATE etc."; "UPDATE" is not an HTTP method and he did not say what it meant. The list is fixed by the http executor specification, not by this ADR.
- The executor's local policy contains a method other than GET only after the user's opt-in (ADR 0017: the policy decides).
- Open question O24 is closed.
