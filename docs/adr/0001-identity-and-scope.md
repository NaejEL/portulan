# 0001. Identity and scope

- Status: Accepted
- Decided by: the maintainer, 8 December 2026

## Context

A new product and a new repository need a name, an audience and a public stance.

## Decision

- The product is named **Portulan**. A portolan is an old nautical chart of ports and routes, and the name also contains "LAN".
- Portulan is a new product in a new repository. Whether it reuses code from the maintainer's earlier projects is "to be seen, possibly nothing" (the maintainer, 8 December 2026). It draws on what those projects decided and learned, restated on its own terms (ADR 0015).
- It is a personal project, 100 % open source and publishable. Nothing in the product may have the shape of the maintainer's own installation.
- Licence: **AGPL-3.0**.
- The repository is published under the maintainer's personal GitHub account (`NaejEL/portulan`). The GitHub account `portulan` is taken.
- Audience: from the enthusiast to the sysadmin.
- Horizon: ambitious, with regular shipping. The maintainer uses the product on his own homelab to drive it forward.

## Consequences

- Every example, default and test fixture is generic. The maintainer's installation is one test case among others, never the model.
- Using it on the maintainer's homelab supplies real cases. They are restated generically before they enter the project.
- AGPL-3.0 also covers use as a network service: anyone who offers a modified Portulan as a hosted service must publish their changes.
- Every dependency's licence must be compatible with AGPL-3.0.
- Correction (10 December 2026): this record first said "It reuses code from no earlier project", which was stronger than what the maintainer said. The sentence now quotes him.
