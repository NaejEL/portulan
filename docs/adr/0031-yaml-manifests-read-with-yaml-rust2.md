# 0031. The core reads YAML manifests with yaml-rust2

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0013, ADR 0025

## Context

ADR 0025 lets manifests and policies be written by hand in YAML or in JSON. The core therefore needs a YAML reader, and ADR 0013 requires every dependency to be chosen deliberately. The choice was put to the maintainer with these figures: yaml-rust2 adds about 12 packages, `serde_yaml` is no longer maintained, and saphyr adds about 20.

## Decision

- **The core reads YAML with the crate `yaml-rust2`.**
- The YAML is read event by event, so that the traps of the format (anchors, tags, several documents in one file) are refused before the content is handled like JSON.

## Consequences

- The measurement behind "about 12" is: yaml-rust2 resolves to about 20 packages when counted together with `serde`, that is about 12 beyond `serde`. The figure for saphyr was not re-measured. The specification that adds the dependency records the exact resolved list.
- A target never needs a YAML parser: what reaches a target is JSON (ADR 0025).
