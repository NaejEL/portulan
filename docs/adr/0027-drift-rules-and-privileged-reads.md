# 0027. First-version drift rules and privileged reads

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0002, ADR 0018, ADR 0026

## Decision

- **Drift 1 (a backup datastore filling up with no garbage collection)**:
  - an **alert** when no garbage collection is scheduled and usage is at or above 80 %;
  - an **alert** when garbage collection has not run for 14 days and usage is at or above 80 %;
  - a **warning** when the estimated full date is less than 30 days away.

  The thresholds can be changed.
- **Drift 2 (a share still open to a machine that no longer needs it)**:
  - When the user has declared the clients of a share, any difference is an **alert**.
  - When the user has not:
    - a client that is retired, unreachable or unknown to the inventory is a **warning**;
    - a client with no observed use is **information**.
- **Drift 3 at guest level (matching backups to guests)**: through the Proxmox VE storage that points at the backup datastore. Failing that, by VM ID when there is a single Proxmox VE source. Failing that, by a mapping the user declares.
- **Drift rules** in the first version use a fixed set of operators (equal, contains, at least, at most, absent, and so on) combined with all / at least one. There is no query language.
- **Reads that need root** (SMART, SnapRAID status) go through sudo rules limited to exact commands. NFSv4 clients are not read. A SnapRAID older than version 14 reports its status as "unknown".
