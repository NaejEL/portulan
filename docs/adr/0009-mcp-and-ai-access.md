# 0009. MCP and AI access

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

AI assistants can help users understand and operate their infrastructure. They also widen the attack surface.

## Decision

- The MCP server runs **in the product, not on nodes**. It assists the user and can do only what the user has already decided.
- Two modes:
  - **manual**: each action is confirmed. It is the default.
  - **auto**: the user turns it on within a session, and it ends with that session.
- In both modes, the ceiling is the **target's policy** (ADR 0008).
- AIs, whatever their provider, must be able to use and audit the product: its documents and endpoints are easy for them to read.
- Text read from equipment (names, logs, release notes) is **untrusted**. It may try to steer an AI.

## Consequences

- The MCP adds no privilege. It goes through the same policy as any other action.
- How untrusted text is handed to an AI is still open (see `docs/open-questions.md`).
