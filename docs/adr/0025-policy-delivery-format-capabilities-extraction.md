# 0025. Policy delivery, file format, executor capabilities, extraction

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0011, ADR 0017, ADR 0022
- Clarified by: ADR 0035 (the pasted command concerns only targets that run an executor)

## Decision

- **Policy delivery**: in the first version, the interface gives the user a command to paste on the target at each module installation or update. The user sees what changes before running it.
- **File format** of manifests and policies: both YAML and JSON can be written by hand. What reaches a target is JSON.
- **Executor capabilities**: a mandatory base (named collection, file read, simple extraction), then independent capabilities (scripts, actions, streams, http), each declared by the executor. This clarifies the "capability levels" of ADR 0011.
- **Extraction**: four minimal extractors on the executor (whole output, line, field, key=value); everything else is extracted by the core. The text rules (line endings, invalid bytes) are written in the contract.

## Consequences

- A YAML file is converted to JSON before it reaches a target, so a target never needs a YAML parser.
