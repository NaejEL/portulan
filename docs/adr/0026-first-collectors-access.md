# 0026. First collectors: access paths and scope

- Status: Accepted
- Decided by: the maintainer, 10 December 2026
- Complements: ADR 0018, ADR 0024

## Decision

- **OpenMediaVault**: read by an executor on the NAS over SSH, under an unprivileged account. It reads files and runs a few commands. sudo is limited to exact commands (`smartctl`, `snapraid`). Its RPC API is not used, because it requires the administrator role.
- **Proxmox Backup Server**: a read-only API token with a narrow grant, namely `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore`. If a live test shows it is not enough, fall back to `Audit` on `/`.
- **Generic Linux host module** in the first version: CPU, memory, disks, temperature and package versions. This enlarges the first version beyond ADRs 0014 and 0018, so that a plain NFS server is covered for drift 4.
- **Applications installed outside packages** (in containers or guests) are read through each application's own API, one module per application, by the http executor of ADR 0023. The first version includes them for the applications the maintainer uses.
- **SnapRAID is not backup.** It is shown as "parity only", and a pool protected only by SnapRAID still counts as not backed up (drift 3).
