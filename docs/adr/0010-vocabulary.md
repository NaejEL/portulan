# 0010. Vocabulary

- Status: Accepted
- Decided by: the maintainer, 8 December 2026
- Amended by: ADR 0028 (UCUM unit codes are adopted for measures)

## Context

An invented vocabulary isolates a project and makes integration harder. Standards already name most of what Portulan handles.

## Decision

- **Do not invent a vocabulary.** Take each term from, in this order of preference:
  1. ISO, when a standard covers the domain;
  2. IETF otherwise;
  3. another recognised standards body (e.g. OASIS);
  4. what is most commonly used in open source;
  5. as a last resort, a Portulan term, **flagged as such**.
- **Borrow the vocabulary, not the machinery.** Take only the useful subset of a standard. Don't implement it.

## Consequences

- `docs/glossary.md` records the intended source of each term.
- The candidates identified on 8 December 2026 (Redfish / ISO/IEC 30115, IETF RFC 8345, OASIS TOSCA, UCUM) are **not adopted**. Whether they express what Portulan needs is unverified (see `docs/open-questions.md`).
