# 0015. Working method

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

AI agents help design and build Portulan. An agent that approves its own proposals, or contradicts decisions already taken, destroys the maintainer's trust in the project.

## Decision

- Only the maintainer decides. Proposals, open questions and unverified facts are never recorded as decisions.
- Each proposal is put to the maintainer as a question. He settles it, and only then does it become an Accepted ADR.
- Every artifact in the repository is in **English**. Conversation with the maintainer is in **French**.
- The assistant produces documents. The maintainer runs his own harness in the repository to write code.
- Portulan's documents do not refer to the maintainer's other projects. Rules drawn from them are restated on their own terms.

## Consequences

- `CLAUDE.md` turns these rules into instructions for agents.
- `docs/open-questions.md` holds everything that is not decided.
