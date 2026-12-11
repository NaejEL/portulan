# First-version collectors added by ADR 0018: Proxmox Backup Server, OpenMediaVault (with SnapRAID), NFS; OPNsense refreshed — draft research

- **Status: PROPOSED. Nothing in this document is decided.**
- Written by an agent on 10 December 2026, for the maintainer to arbitrate. An agent never approves its own specification (CLAUDE.md §1). The questions at the end (§9) are for the main session to put to the maintainer; they are not entries of `docs/open-questions.md`.
- Scope: the first targets ADR 0018 names for the backup-server and NAS / NFS collectors (Proxmox Backup Server; OpenMediaVault, including SnapRAID; NFS), plus a refresh of what `docs/drafts/collectors-v1.md` says about OPNsense. ADR 0018 requires the first version to detect **all four** drifts of ADR 0002.
- Builds on `docs/drafts/contract.md` and `docs/drafts/collectors-v1.md` (both PROPOSED). Where this draft relies on one of their suggested defaults it says "assumes C*n*.*m* default" or "as in collectors-v1 K*n*". `collectors-v1.md` was being updated by another session while this draft was written (a §10 and questions K27–K29 for these same targets were announced there but not yet present); this draft numbers its own questions **T1…** to avoid collisions.
- **Method.** Primary sources only: vendor API schemas, vendor documentation, vendor source code, man pages, kernel source. All were read on **10 December 2026**; each is cited by a tag listed in §8 with its URL. Source code on a development branch (`master`, `HEAD`) is not a release: a claim read there is "verified in source, not live". **Nothing was tested on live equipment.** Anything not read is marked **UNVERIFIED**.
- All examples are generic. Addresses come from RFC 5737 (`192.0.2.0/24`, `198.51.100.0/24`). Names (`pbs-1`, `nas-1`, `pve-a`) describe no real installation (ADR 0001).
- **Updated 10 December 2026 (second pass)** against ADRs 0022–0031 (Accepted 10 December 2026). Questions T1–T9, T11 and T12 are marked **Answered by ADR NNNN** or **Partly answered** in §9 (ADRs 0023, 0024, 0026, 0027, 0028, 0029); T10 stays open. Proposals those ADRs overtake (version-source module, reading NFSv4 clients, the drift rules) are marked **Overtaken by ADR NNNN** in place; nothing was deleted. Where this draft and an Accepted ADR differ, the ADR wins.

## Contents

1. Common frame
2. Proxmox Backup Server
3. OpenMediaVault, including SnapRAID
4. NFS server (Linux exports)
5. OPNsense: what changes in `collectors-v1.md`
6. The four acceptance drifts across all first-version collectors
7. Contradictions and gaps found
8. Sources
9. Decisions needed from the maintainer

---

## 1. Common frame

### 1.1 Settled (cited, not re-decided)

- Every collector is a module; the core knows none of them (ADR 0002, ADR 0004, ADR 0018).
- The first version detects the four drifts of ADR 0002: (1) garbage collection never configured on a backup server whose storage fills up; (2) a network file share still open to a machine that no longer needs it; (3) a storage pool that no backup covers; (4) the root filesystem of a remote server filling up (ADR 0002, ADR 0018).
- Freshness: installed version, its date, and the latest version **on the same release channel**; lag as a duration; three optional dates; "not provided" is normal (ADR 0003).
- Access by SSH key only, never by password; observation only by default; the core asks, the target decides (ADR 0008). API keys and tokens are allowed for API collection, with a read-only role, an expiry when the product allows it, and shown as weaker than an SSH key (ADR 0024, added in the second pass).
- A collector ideally runs on the edge device; pulling remotely, including from an API, must also be possible; traffic in clear is shown, not hidden (ADR 0011).
- The core sends only a collection **name** and typed parameters; the target's local policy maps the name to what it runs; an unknown name is refused (ADR 0017).
- Every entity has a coverage degree (declared; seen from outside; module in read; module with roles), guests and services included (ADR 0006, ADR 0019).
- Each service has a modal with, when known, a link to its administration page; the address is discovered by a module when it can, and can be declared or corrected; the declared address wins (ADR 0020).
- A stopped service is an alert if the user declared it must run, otherwise information; a stale source is a warning (ADR 0020).
- Text read from equipment is untrusted (CLAUDE.md §6).

### 1.2 Conventions this draft assumes (all PROPOSED elsewhere)

- Module ids (working names, as in `collectors-v1.md` §1.2): `portulan.proxmox-backup`, `portulan.openmediavault`, `portulan.snapraid`, `portulan.nfs-server`, `portulan.linux-host` (the last one is a proposal of this draft, see §4.6 and T9; a generic Linux host module is now in the first version, ADR 0026).
- Collection names are `<module id>/<collection>`, as in `contract.md` §5.2.
- HTTP API pulls run on an executor with the `http` capability, usually next to the core (assumes contract C5.8 default (d); `collectors-v1.md` K1). The credential comes from the vault per request (assumes C5.9 (a)). TLS fingerprint pinned at enrolment (assumes C5.11 (a)). **Answered by ADR 0023** (10 December 2026): an "http" executor runs next to the core, with its own local policy, and the credential reaches it from the vault with each request. **Answered by ADR 0029** (10 December 2026): the command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface; a fingerprint that changes is an alert.
- On-device collections are argv lists in the target's generated policy; parameters are substituted only into declared argv slots after type validation (`contract.md` §5.2).
- Value states and source availability as in `collectors-v1.md` §1.2 (assumes C2.32 (a), C2.34 (b), C2.35 (a)). Lists silently filtered by the credential's rights raise contract C2.49 ("partial by permission"). For a value a collector does not provide, ADR 0028 now says: the field is absent and listed in a `not_provided` list of dotted paths; there is no separate "not applicable" state.

---

## 2. Proxmox Backup Server

### 2.1 Access paths

| Path | What it reaches | Status in this draft |
|---|---|---|
| **A. HTTPS API with an API token**, executor next to the core | node status, disks and SMART, datastores, GC / prune / verify / sync jobs, backup groups and snapshots, APT state, services | **Proposed for v1** |
| B. Executor on the PBS host over SSH (base level) | `/sys/class/hwmon` for temperature (the API has none, see 2.2); `/etc/machine-id` | Optional, same reasoning as `collectors-v1.md` K4 for Proxmox VE |
| C. Executor on the PBS host reading the API on `localhost` | same as A, credential and traffic stay on the host | Option (T1) |

**On the device (ADR 0011).** PBS is a Debian-based server for 64-bit x86 only: "Proxmox Backup Server only supports 64-bit CPUs (AMD or Intel)" [PBS-FAQ]. It is therefore hardware a reference x86_64 executor can serve; paths B and C are possible. That OpenSSH and a dedicated unprivileged account behave on PBS as on any Debian host is general knowledge, **UNVERIFIED** here.

**Authentication.** Tokens are `user@realm!tokenname` plus a secret, passed "by setting the Authorization HTTP header with method PBSAPIToken to the value TOKENID:TOKENSECRET" [PBS-UM]. "Newly generated API tokens don't have any permissions" [PBS-UM]. "API tokens can never do more than their corresponding user", and they "require their own ACL entries" [PBS-UM]. Tokens have an `expire` field (shown by `proxmox-backup-manager user list-tokens`) [PBS-UM]. The API listens on TCP 8007 over HTTPS, served by `proxmox-backup-proxy`, which "runs as user backup and has very limited permissions" [PBS-SYSADMIN]. The URL prefix (`/api2/json/…`) and the node name to put in `/nodes/{node}` were not found in the pages read: **UNVERIFIED**.

**Minimal read-only privilege.** PBS has only built-in roles [PBS-UM]. In source, role `Audit` = `Sys.Audit | Datastore.Audit`, and `DatastoreAudit` = `Datastore.Audit` [PBS-ACL-SRC]. The documentation describes `Audit` as "Can view the status and configuration of things, but is not allowed to change settings" and `DatastoreAudit` as "Can view datastore metrics, settings and list content. But is not allowed to read the actual data" [PBS-UM]. Permission checks per endpoint, from the published schema [PBS-API]:

| Endpoint (GET) | Check in the schema | Used for |
|---|---|---|
| `/version` | `user: all` | `version` ("major.minor"), `release`, `repoid` |
| `/nodes/{node}/status` | `Sys.Audit` on `/system/status` | `cpu`, `wait`, `loadavg`, `memory{total,used,free}`, `swap`, `root{total,used,avail}`, `uptime`, `current-kernel`, `cpuinfo`, `boot-info`, `info.fingerprint` |
| `/nodes/{node}/disks/list` | `Sys.Audit` on `/system/disks` | per disk: `name`, `devpath`, `model`, `serial`, `wwn`, `vendor`, `size`, `disk-type` (`unknown/hdd/ssd/usb`), `status` (SMART: `passed/failed/unknown`), `wearout`, `used`; parameter `skipsmart` |
| `/nodes/{node}/disks/smart` | `Sys.Audit` on `/system/disks` | `status`, `wearout`, `attributes[]`; parameter `healthonly` |
| `/nodes/{node}/disks/zfs` | `Sys.Audit` on `/system/disks` | pools: `name`, `size`, `alloc`, `free`, `frag`, `dedup`, `health` |
| `/nodes/{node}/disks/directory` | `Sys.Audit` on `/system/disks` | datastore mount units: `name`, `path`, `device`, `filesystem`, `removable` |
| `/nodes/{node}/services` | `Sys.Audit` on `/system/services` | systemd units: `service`, `name`, `desc`, `state` (SubState), `unit-state` |
| `/nodes/{node}/identity` | `user: all` | `pbs-instance-id`, "derived from `/etc/machine-id`" |
| `/nodes/{node}/apt/update` (GET) | `Sys.Audit` on `/` | available updates: `Package`, `OldVersion`, `Version`, `Origin`… |
| `/nodes/{node}/apt/versions` | `Sys.Audit` on `/` | versions of the important PBS packages |
| `/nodes/{node}/apt/repositories` (GET) | `Sys.Audit` on `/` | configured repositories and `standard-repos` with their status |
| `/nodes/{node}/apt/history` | `Sys.Audit` on `/` | past APT transactions: `start-time`, `end-time`, `packages[{package, old-version, new-version, action}]` |
| `/nodes/{node}/apt/installed-changelog` | `Sys.Audit` on `/` | changelog entries of an installed package: `version`, `date`, `distributions`, `urgency` |
| `/nodes/{node}/subscription` | `user: all` | `status`; `serverid` and `key` "if permitted to access" |
| `/config/datastore` | `user: all`, filtered: only datastores where the caller has `Datastore.Audit` [PBS-DSCFG] | `name`, `path`, `gc-schedule?`, `prune-schedule?`, `keep-*?`, `verify-new?`, `maintenance-mode?`, `backing-device?`, `notify?` |
| `/admin/datastore` | `user: all` | `store`, `mount-status`, `maintenance?`, `backend-type` |
| `/status/datastore-usage` | `user: all` | per store: `total`, `used`, `avail`, `estimated-full-date?`, `history[]`, `gc-status?`, `mount-status`, `error?` |
| `/admin/datastore/{store}/status` | `Datastore.Audit` or `Datastore.Backup` on `/datastore/{store}` "for the full statistics" | `total`, `used`, `avail`, `gc-status`, `counts{vm,ct,host,other}` |
| `/admin/gc` | "Requires Datastore.Audit or Datastore.Modify on datastore" (filtered in source: `Datastore.Audit` or `Datastore.Backup` [PBS-GC-SRC]) | one entry per datastore: `store`, `schedule?`, `last-run-state?`, `last-run-endtime?`, `next-run?`, `duration?`, plus GC counters (`removed-bytes`, `pending-bytes`, `disk-bytes`…) |
| `/admin/prune` | "Requires Datastore.Audit or Datastore.Modify on datastore" | prune jobs: `id`, `store`, `ns?`, `schedule`, `disable?`, `keep-*?`, `last-run-state?`, `last-run-endtime?`, `next-run?` |
| `/admin/verify` | "Requires Datastore.Audit or Datastore.Verify on datastore" | verify jobs: `store`, `schedule?`, `outdated-after?`, `last-run-*`, `next-run?` |
| `/admin/sync` | `Datastore.Audit` on the target datastore **and** `Remote.Audit` on the source remote | sync jobs: `store`, `remote?`, `remote-store`, `sync-direction?`, `schedule?`, `last-run-*` |
| `/admin/datastore/{store}/namespace` | `Datastore.Audit`, `Datastore.Modify` or `Datastore.Backup` | namespaces |
| `/admin/datastore/{store}/groups` | `Datastore.Audit` for all groups, or `Datastore.Backup` for owned groups | `backup-type` (`vm/ct/host`), `backup-id`, `last-backup`, `backup-count`, `owner?`, `comment?`, `files[]`; parameter `ns` |
| `/admin/datastore/{store}/snapshots` | same as groups | `backup-type`, `backup-id`, `backup-time`, `size?`, `protected`, `verification{state: ok/failed}?`, `files[]`; parameters `ns`, `backup-type`, `backup-id` |
| `/nodes/{node}/tasks` | own tasks only, "unless they have Sys.Audit on /system/tasks" | task history (GC, prune, verify results) |

Endpoints **never** used: every POST, PUT, DELETE. Notably `POST /nodes/{node}/apt/update` refreshes the package index and needs `Sys.Modify` [PBS-APT-SRC]; `GET /nodes/{node}/apt/changelog` and `GET …/apt/update-changelogs` need `Sys.Modify` [PBS-API], so they are outside observation. `GET /admin/datastore/{store}/{download,catalog,pxar-file-download}` read backup **data** (`Datastore.Read`) [PBS-API]; the observation role never needs them.

Two grant shapes satisfy every check above (both **UNVERIFIED live**):

- **G1**: role `Audit` on `/`, propagated. Simple. It also gives `Sys.Audit` on `/access` and below, which shows all users, tokens and ACLs (`/access/acl`: "Returns all ACLs if user has Sys.Audit on '/access/acl'"; `/access/users/{userid}/token` checks `Sys.Audit` on `/access/users`) [PBS-API].
- **G2**: `Audit` on `/` **not** propagated (for the `apt/*` checks on `/`), `Audit` on `/system` propagated, `DatastoreAudit` on `/datastore` propagated. It leaves out `/access` and `/remote`. It relies on "Permissions on deeper, more specific levels replace those inherited from an upper level" [PBS-UM] and on the propagate flag of ACL entries [PBS-UM]; whether a non-propagated entry on `/` behaves as needed is **UNVERIFIED**.

**Answered by ADR 0026** (10 December 2026): a read-only API token with a narrow grant, namely `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore` (G2); if a live test shows it is not enough, fall back to `Audit` on `/` (G1).

Neither grant includes `Remote.Audit`, so `/admin/sync` returns only sync jobs without a remote condition met: sync jobs are **partial by permission** (contract C2.49). Same for every datastore the token lacks `Datastore.Audit` on: it disappears from `/config/datastore` [PBS-DSCFG] instead of showing as refused.

### 2.2 Hardware health

| Measure / state | Source | Unit | Note |
|---|---|---|---|
| `cpu.utilisation` | `status.cpu` ("Total CPU usage since last query") | fraction → `%` (fraction **UNVERIFIED**) | "since last query" means the value depends on who else queries the API: two pollers see different values. Flag for the bench. |
| `cpu.iowait` (new) | `status.wait` ("Total IO wait since last query") | same | same caveat |
| `load.average.*` | `status.loadavg` (array of numbers) | `1` | |
| `memory.total`, `memory.used` | `status.memory` | `By` (bytes **UNVERIFIED**: the schema says "Total memory", no unit) | |
| `swap.*` | `status.swap` | `By` (same caveat) | |
| `filesystem.size/used/avail` for `/` | `status.root` ("bytes") | `By` | **drift 4** for the PBS host |
| `uptime` | `status.uptime` | `s` (unit not stated in the schema, **UNVERIFIED**) | |
| disk SMART overall | `disks/list` `status` ∈ `passed/failed/unknown` | state | mapping `failed` → alert, `unknown` → unknown |
| disk wear-out | `disks/list` `wearout`, `disks/smart` `wearout` | `%` (**UNVERIFIED** direction: remaining or used) | |
| SMART attributes | `disks/smart` `attributes[]` (`id`, `name`, `raw`, `normalized`, `threshold`, `worst`) | per attribute | Whether reading SMART wakes a sleeping disk is **UNVERIFIED** (same as `collectors-v1.md` K19). Use `skipsmart=1` on the frequent cadence. |
| ZFS pool health | `disks/zfs` `health` | state | vendor strings, mapping to write (as `collectors-v1.md` K16) |
| temperature | **none**: no field containing "temperat" exists anywhere in the published PBS schema (searched in [PBS-API]) | — | `not_provided` over path A; path B reads hwmon like Proxmox VE (`collectors-v1.md` §3.2, K4, K23) |
| strong identifier | `identity.pbs-instance-id`, derived from `/etc/machine-id` by a keyed derivation with a static key [PBS-NODE] | — | Stable per host, but **not equal** to `/etc/machine-id`; an on-device collector reading `/etc/machine-id` would not match it unless it reproduces the derivation. Serial numbers: disks only. |

### 2.3 Freshness (ADR 0003)

| Field | Source | Status |
|---|---|---|
| installed version | `/version` (`major.minor` + `release`); `apt/versions` (`proxmox-backup-server` and others) | structured |
| `installed.installed_at` | `apt/history`: the `end-time` of the last transaction whose `packages[]` has `package = proxmox-backup-server` and `new-version` = installed version (`Sys.Audit`) | **available**, a new possibility compared with what `collectors-v1.md` found for Proxmox VE. Since which PBS release these `apt/history` endpoints exist is **UNVERIFIED** (the schema read is dated 1 December 2026 by its `Last-Modified` header). |
| `installed.version_published` | `apt/installed-changelog?name=proxmox-backup-server` → `date` of the entry for the installed version | **available**, with a caveat: it is the date the vendor wrote in the Debian changelog, not necessarily the day the package reached the repository. Whether the maintainer accepts it as "publication date" is T4. |
| latest on the same channel | `GET apt/update`: reads the cached package state file, never refreshes it [PBS-APT-SRC] | the cache is refreshed by `proxmox-backup-daily-update`, which calls the same "update APT database" handler [PBS-DAILY], on a timer `OnCalendar=*-*-* 1:00`, `RandomizedDelaySec=5h`, `Persistent=true` [PBS-DAILY]. So the index age is bounded (about one day plus up to five hours) when the timer runs; it is not returned by the API, so `latest.checked_at` stays `not_provided` (as `collectors-v1.md` KF-17). |
| `latest.version_published` | not in `apt/update`; `update-changelogs` needs `Sys.Modify` | via a version-source module, or `not_provided`. **Overtaken by ADR 0028**: each collector fetches the latest version of its own product, and makes that internet access visible to the user. |
| channel | `apt/repositories` → `standard-repos[{handle, name, status}]`; the documented repositories are "Enterprise", "No-Subscription" and "Test" [PBS-SYSADMIN headings] | vendor string; stability `testing` for Test (proposal, as in `collectors-v1.md` §3.3) |
| series and maintenance | vendor FAQ table: PBS 4 / Debian 13 / first release 2025-08 / EOL "TBA"; PBS 3 / Debian 12 / Proxmox Backup EOL 2026-08 [PBS-FAQ]; endoflife.date also covers PBS (`docs/research/factual-open-questions.md` O10) | version-source module (a proposal; where the end-of-maintenance status comes from is still open, O10; ADR 0028 settles only who fetches the latest version: each collector) |

### 2.4 Datastores, garbage collection, prune, verify, sync

- **Datastore**: `/config/datastore` (configuration) + `/status/datastore-usage` (usage, `estimated-full-date`, a month of usage `history`) + `/admin/datastore` (`mount-status`, maintenance). A datastore is not one of ADR 0006's four entity types; it is proposed as a **component** of the PBS equipment, like a PVE storage in `collectors-v1.md` (KF-11).
- **Garbage collection.** The vendor's own words: GC "completes the pruning of backup snapshots, which deletes only the metadata, not the underlying backup data", and "It's recommended to setup a schedule … For most setups a weekly schedule provides a good interval to start" [PBS-MAINT]. Two independent signals:
  - **No schedule**: `gc-schedule` absent from the datastore's configuration (it is optional in the schema [PBS-API]), equivalently `schedule` absent from that datastore's `/admin/gc` entry.
  - **Never or not recently run**: `last-run-endtime` absent or old in `/admin/gc`.

  A datastore created in the web interface gets `daily` as the default GC and prune schedule (`scheduleValue = name ? null : 'daily'` for a new datastore [PBS-GUI-DS]). One created through the API or the CLI gets none: `gc-schedule` is optional and the create handler sets no default ([PBS-DSCFG]; `prune_schedule: None` is set explicitly when converting to a prune job). Drift 1 therefore occurs naturally for datastores not created in the GUI.
- **Prune**: per-datastore `prune-schedule` + `keep-*` (legacy, in the datastore configuration) and prune jobs in `/admin/prune` (with `ns`, `keep-*`, `last-run-*`). No prune at all means the datastore only grows; prune without GC frees nothing [PBS-MAINT].
- **Verify**: verify jobs (`/admin/verify`) and per-snapshot `verification.state` (`ok/failed`) [PBS-API]. Not needed for the four drifts; useful as health of the backups.
- **Sync**: sync jobs to or from remotes; partial by permission without `Remote.Audit` (2.1).

### 2.5 What is backed up and what is not

- PBS knows **backup groups**, not guests. A group is `<type>/<id>`, type `vm`, `ct` or `host`; the ID is "Usually the virtual machine or container ID. host type backups normally use the hostname" [PBS-TERM]. Groups live in namespaces.
- So PBS answers "which groups exist and when was each last backed up" (`groups.last-backup`). It **cannot** answer "which guests have no backup": a guest with no backup simply has no group.
- That second answer comes from Proxmox VE: `/cluster/backup-info/not-backed-up` ("Shows all guests which are not covered by any backup job") and `/cluster/backup` (`collectors-v1.md` §3.1, [PVE-API] there).
- Joining PBS groups to PVE guests: `backup-id` = VMID is **weak**: VMIDs repeat across PVE clusters, and namespaces exist to separate them. A PVE storage of type PBS names the datastore (and namespace) it writes to; that the PVE storage API returns `datastore` and `namespace` for such a storage is general knowledge, **UNVERIFIED** (T7).
- **Storage pools** (a ZFS pool, an OMV filesystem, a SnapRAID array): PBS has no notion of them. Only `host` groups back up files, and their archive names (`<name>.pxar`, `<name>.img` [PBS-TERM]) are chosen by whoever runs the client. Linking a pool to a `host` group is either declared by the user or inferred weakly (T8; this draft first wrote T6 here by mistake).

### 2.6 Services and administration page (ADR 0020)

- Services: `/nodes/{node}/services` gives systemd units with `state` and `unit-state` [PBS-API]. The two PBS daemons are `proxmox-backup-proxy` (API on 8007) and `proxmox-backup` (management API on `127.0.0.1:82`) [PBS-SYSADMIN].
- Administration page: "You can access the web interface … using HTTPS on port 8007. For example at https://<ip-or-dns-name>:8007" [PBS-INSTALL]. The web interface and the API share the proxy [PBS-SYSADMIN], so the address the collector uses is the administration page. Proposal: discovered as `https://<collector's target address>:8007/`, declared address wins (ADR 0020).

### 2.7 Coverage degree (ADR 0006, ADR 0019)

ADR 0028 (10 December 2026): each module declares the degree it brings to each entity. The degrees below remain this draft's proposals for what the module would declare.

| Entity | Proposed degree | Why |
|---|---|---|
| PBS host (equipment) | module in read | its API is read |
| PBS service (`proxmox-backup-proxy`) | module in read | ADR 0019 example: "a service whose API a module reads is 'module in read'" |
| a guest seen only as a PBS backup group | **no entity created** (proposal; T7) | a group is evidence about a guest, not a view of it; creating guests from group IDs would invent entities from weak identifiers |
| module with roles | not reached in v1 | v1 does not act (ADR 0014); ADR 0006's role list has no "backup server" role yet (§7, F9) |

### 2.8 Named collections (ADR 0017)

All run on the `http` executor next to the core (path A); the policy entry lists method `GET` and the exact path template. `{node}` and `{store}` are typed parameters validated against the schema patterns (e.g. datastore name `^(?:[A-Za-z0-9_][A-Za-z0-9._\-]*)$`, 3–32 characters [PBS-API]).

| Collection | Request(s) | Cadence (proposal) |
|---|---|---|
| `portulan.proxmox-backup/node_status` | `GET /nodes/{node}/status` | 60 s |
| `portulan.proxmox-backup/disks` | `GET /nodes/{node}/disks/list?skipsmart=1`, `GET /nodes/{node}/disks/zfs` | 15 min |
| `portulan.proxmox-backup/disk_smart` | `GET /nodes/{node}/disks/smart?disk={disk}&healthonly=1` | 6 h |
| `portulan.proxmox-backup/identity` | `GET /version`, `GET /nodes/{node}/identity` | 15 min |
| `portulan.proxmox-backup/services` | `GET /nodes/{node}/services` | 5 min |
| `portulan.proxmox-backup/apt_state` | `GET /nodes/{node}/apt/{versions,update,repositories,history}`, `GET …/apt/installed-changelog?name={package}` | 6 h |
| `portulan.proxmox-backup/datastores` | `GET /config/datastore`, `GET /admin/datastore`, `GET /status/datastore-usage` | 15 min |
| `portulan.proxmox-backup/jobs` | `GET /admin/gc`, `GET /admin/prune`, `GET /admin/verify`, `GET /admin/sync` | 1 h |
| `portulan.proxmox-backup/groups` | `GET /admin/datastore/{store}/namespace`, `GET /admin/datastore/{store}/groups?ns={ns}` | 1 h |
| `portulan.proxmox-backup/hwmon` (path B, optional) | on-device `read_file` on `/sys/class/hwmon/hwmon*/temp*_input`, `name`, `temp*_label` | 60 s |

Never-call list for the bench: every non-GET; `apt/changelog`, `apt/update-changelogs`; any `download*`, `catalog`, `pxar-file-download`, `/reader`, `/backup`.

### 2.9 Drifts

| Drift | PBS contribution |
|---|---|
| 1. GC never configured, storage filling | **Yes, fully.** Rule over two observed facts of one datastore: no GC schedule (or GC never / not recently run) **and** usage above a threshold or `estimated-full-date` within a horizon (T3, answered by ADR 0027; see §9). |
| 2. NFS export open to a retired machine | No. |
| 3. Pool no backup covers | **Part**: which guests have a recent backup group (with PVE, which lists guests without a job); pool level only by declaration or weak inference (T8; first written T6 by mistake). |
| 4. Root filesystem of a remote server filling | **Yes** for the PBS host (`status.root`); the datastore filling is drift 1's second half. |

---

## 3. OpenMediaVault, including SnapRAID

### 3.1 Access paths

| Path | What it reaches | Status in this draft |
|---|---|---|
| A. OMV RPC over the web interface (`rpc.php`, session login) | everything the web UI shows | **Not proposed** (see below) |
| **B. Executor on the NAS over SSH, unprivileged account**, reading files and running a few commands, with explicit grants for the privileged ones | filesystems, SMART, SnapRAID, NFS exports, OMV version and pending updates, services | **Proposed for v1** (T2). **Answered by ADR 0026** (10 December 2026): OpenMediaVault is read by an executor on the NAS over SSH, under an unprivileged account; its RPC API is not used, because it requires the administrator role. |
| C. Executor on the NAS calling `omv-rpc` for a fixed list of read methods | same as A without the web session | Option (T2) |

**Why path A is not proposed.** In OMV's RPC layer, almost every method checks `"role" => OMV_ROLE_ADMINISTRATOR` before doing anything: all NFS methods including `getShareList` and `getStats` [OMV-RPC-NFS], all SMART methods [OMV-RPC-SMART], filesystem methods [OMV-RPC-FS], `Services.getStatus` [OMV-RPC-SVC], and all SnapRAID plugin methods [SR-PLUGIN-RPC]. There are two roles only, administrator and user (`OMV_ROLE_ADMINISTRATOR = 0x1`, `OMV_ROLE_USER = 0x2` [OMV-ROLES]); a login gets the administrator role when its permissions say `admin`, otherwise the user role [OMV-SESSION]. `System.getInformation` gives a non-administrator only `ts`, `time` and `hostname`; version, CPU, memory, uptime, load and the count of pending updates are added only for an administrator [OMV-RPC-SYS]. No API token mechanism was found in the files read (**UNVERIFIED** that none exists). Consequences:

- path A needs an **administrator password** in the vault, which ADR 0008 excludes ("never by password");
- that credential can also run `SnapRAID.executeCommand` (sync, scrub, fix) [SR-PLUGIN-RPC], `System.reboot`/`shutdown` [OMV-RPC-SYS] and `Apt.upgrade` (`…/rpc/apt.inc`), all gated only by the administrator role: observation-only posture would be Portulan's intent, not the target's bound (same problem as `collectors-v1.md` KF-3, but worse);
- the web interface defaults to HTTP on port 80 with SSL off (`port` default 80, `enablessl` default false, `sslport` default 443 [OMV-WEBADMIN]), so by default that password would travel **in clear** (ADR 0011 would show it, not forbid it).

**Path C.** `omv-rpc [-u user] <service> <method> [params]` runs RPC methods from the command line, as user `admin` unless `-u` is given [OMV-RPC-CLI]. Who may call it (it talks to `omv-engined`) is **UNVERIFIED**; as administrator it carries the same write power, so a sudo grant would have to pin the exact service, method and parameters.

**Path B in detail.** OMV is Debian with OMV's packages on top, and "cannot be used within a container" (OMV README, `docs/research/complements.md` §6). OMV's repository publishes `amd64` and `arm64` builds (`Architectures: amd64 arm64` [OMV-REPO]); an ARM NAS falls outside the hardware ADR 0011 promises a reference executor for, unless the maintainer can test it (as `collectors-v1.md` K5 for routers). What an unprivileged account can read without a grant is **UNVERIFIED** item by item below; those needing root use an explicit sudo grant with exact argv (ADR 0008: "each privilege is an explicit grant"), T5.

### 3.2 What is read (path B)

| Fact / measure | Source on the NAS | Privilege | Note |
|---|---|---|---|
| OMV version | `dpkg-query -W -f='${Version}' openmediavault`, the same query OMV's own `ProductInfo::getVersion()` runs [OMV-PRODUCT] | none expected (**UNVERIFIED**) | structured |
| pending updates (latest on the device's channel) | `/var/lib/openmediavault/apt/upgradeindex.json`, written by `omv-mkaptidx` with `name`, `oldversion`, `version`, `repository` per upgradable package [OMV-APTIDX] | file mode **UNVERIFIED** | refreshed after every successful `apt update` by an APT hook (`APT::Update::Post-Invoke-Success … omv-mkaptidx`) [OMV-APTIDX]. Whether OMV runs `apt update` by itself: OMV installs an apticron cron job only when the "apt" notification is enabled [OMV-APTICRON]; that apticron refreshes the index is general knowledge, **UNVERIFIED**. So the index age is unknown by default. |
| CPU, memory, load, uptime | `/proc/stat`, `/proc/meminfo`, `/proc/loadavg`, `/proc/uptime` | none | same reads as the OpenWrt draft (`collectors-v1.md` §4.2); generic Linux |
| filesystems (all, incl. root) | `findmnt --json --bytes -o TARGET,SOURCE,FSTYPE,SIZE,USED,AVAIL,UUID` or `df -P -B1` | none expected (**UNVERIFIED** for every mount) | **drift 4** for the NAS. OMV's own RPC reports `used` as a formatted string (`binary_format(...)`) next to numeric `size` and `available` [OMV-RPC-FS]: one more reason not to use the RPC. |
| temperature | `/sys/class/hwmon/*` | none | as `collectors-v1.md` K23 (millivolt caveat) |
| SMART per disk | `smartctl --json -H -A -n standby /dev/{disk}`: `-j/--json` "Enables JSON or YAML output mode"; `-n POWERMODE` makes smartctl "exit before performing any checks when the device is in a low-power mode … to prevent a disk from being spun-up" [SMARTCTL8] | **root** (general knowledge, **UNVERIFIED**) → sudo grant | `{disk}` typed and validated (e.g. `^/dev/(sd[a-z]{1,2}|nvme[0-9]+n[0-9]+)$`). Exit status 2 in standby [SMARTCTL8] → `not_provided` for that reading, never "failed". |
| NFS exports | see §4 (same module) | | OMV writes `/etc/exports` from its database: one line per shared folder under `/export/<name>` with `client(fsid=<uuid>,<options>[,<extraoptions>])`, plus an NFSv4 pseudo-root line `/export <client>(ro,fsid=0,…)` per distinct client [OMV-EXPORTS] |
| services | `systemctl is-active <unit>` / `systemctl show -p ActiveState,SubState <unit>` for a fixed unit list (nginx, php-fpm, nfs-server, smbd, ssh…) | none expected (**UNVERIFIED**) | unit names per OMV release **UNVERIFIED** |
| administration page | not readable without root: OMV's configuration database (`/etc/openmediavault/config.xml`, mode **UNVERIFIED**) holds `port`/`sslport`/`enablessl` [OMV-WEBADMIN] | — | proposal: discovered as `http://<target>:80/` from the vendor default, flagged "default, not read", user declares otherwise (T10) |

### 3.3 SnapRAID

- **What it is, in the vendor's words**: "SnapRAID is a backup program designed for disk arrays, storing parity information for data recovery in the event of up to six disk failures", and "a hybrid between a RAID and a backup program"; but also "With a backup, you can recover from a complete failure of the entire disk array" [SR-MAN]. Whether a SnapRAID array counts as "covered by a backup" for drift 3 is a question, not a fact (T8). **Answered by ADR 0026** (10 December 2026): SnapRAID is not backup; it is shown as "parity only", and a pool protected only by SnapRAID still counts as not backed up (drift 3).
- **OMV plugin layout**: one configuration file per array, `/etc/snapraid/omv-snapraid-<uuid>.conf` [SR-PLUGIN-RPC]; content files `<drive path>/[<subfolder>/]snapraid.content` [SR-PLUGIN-CONF]; the plugin's scheduled script logs to `/var/log/snapraid.log` with lines `[YYYY-MM-DD HH:MM:SS] <script>: <PRIORITY>: '<message>'` [SR-PLUGIN-DIFF]. Plain SnapRAID uses `/usr/local/etc/snapraid.conf` if it exists, otherwise `/etc/snapraid.conf` [SR-MAN].
- **Status**: `snapraid status` "Prints a summary of the state of the disk array … how old the blocks are without checking, and all recorded silent errors … Nothing is modified" [SR-MAN]. With `--log ">&1"`, SnapRAID prints structured tags `NAME:VALUE:…` "designed to be used by tools monitoring the SnapRAID processing state" [SR-LOG]. Relevant tags [SR-LOG]:
  - `summary:exit:<ok|bad|unsynced>` (`unsynced`: "The array has an interrupted sync"; `bad`: blocks marked bad);
  - `content_info:block_unsynced:<n>` ("need a sync … parity data is out of date"), `content_info:block_bad:<n>`, `content_info:block_unscrubbed:<n>`;
  - `summary:scrub_oldest_days`, `scrub_median_days`, `scrub_newest_days`;
  - `content_info:bucket:<unix time>:<scrubbed>:<new>` (when blocks were last scrubbed or synced);
  - per disk: `summary:disk_used:<name>`, `disk_free`, `disk_use_percent`; `version:<version>`.
- **Version gate**: SnapRAID's HISTORY for 14.0 (2026/03) says "More log tags for all commands in preparation for the upcoming SnapRAID Daemon" [SR-HIST]. The OMV plugin requires `snapraid (>= 12)` [SR-PLUGIN-CTRL]; Debian 13 "trixie" (OMV 8's base, [OMV-REL]) ships snapraid **12.4-1**, `forky`/`sid` 14.9-1 [SR-DEB]; upstream's latest release is v15.2 of 2026-11-16 [SR-REL]. Which of the tags above exist in 12.x is **UNVERIFIED**; on a stock OMV 8 they may be missing (T5). ADR 0027 (10 December 2026): a SnapRAID older than version 14 reports its status as "unknown".
- **Sync needed**: `snapraid diff` returns exit code 2 "If a sync is required", 0 otherwise, 1 on error [SR-MAN]. It reads file metadata on every data disk, so it may spin disks up (inference, **UNVERIFIED**); slow cadence only.
- **SMART**: `snapraid smart` prints a SMART report with a failure-probability estimate, and "If SMART reports that a disk is failing, FAIL or PREFAIL is printed for that disk, and SnapRAID returns with an error" [SR-MAN]. Redundant with smartctl; not proposed.
- **Privilege**: whether `snapraid status` runs without root depends on the content-file permissions (**UNVERIFIED**); a sudo grant with exact argv is the proposal (T5). **Answered by ADR 0027** (10 December 2026): reads that need root (SMART, SnapRAID status) go through sudo rules limited to exact commands.
- **SnapRAID Daemon** (upstream, separate project): "a modern REST API interface along with an integrated Web UI" [SRD-README], default port 7627, bound to loopback by default, optional HTTP Basic authentication with a **single** credential (`net_auth_credential`), plus an IP ACL (`net_acl`) [SRD-DOC]. Its `GET /snapraid/v1/state` returns a `health` field (`PENDING`, `PASSED`, `CORRUPT`, `DEGRADED`, `PREFAIL`, `FAILING`) [SRD-API, SRD-DOC]. The same credential reaches action endpoints such as `/snapraid/v1/maintenance` and `/snapraid/v1/stop` [SRD-API] (their methods not read). Whether the OMV plugin uses the daemon: nothing in the plugin files read refers to it (it calls `/usr/bin/snapraid` [SR-PLUGIN-RPC]). An option for later, not v1 (T5).
- **Freshness of SnapRAID**: version from `snapraid --version` or the `version:` tag; latest on the channel from the installed package's APT candidate (Debian or another repository) or upstream GitHub releases [SR-REL]. Which one is "the same channel" depends on where it was installed from (T11, answered by ADR 0028; see §9).

### 3.4 Coverage degree

| Entity | Proposed degree |
|---|---|
| NAS (equipment) | module in read |
| OMV web interface (service) | seen from outside if only its port is known; the module does not read its API on path B. ADR 0019's examples do not cover "a service whose configuration files a module reads" (contract C2.54); proposal: module in read when its unit state is read, flagged. |
| NFS server (service) | module in read (exports and unit state read) — same flag |
| SnapRAID array | a component of the NAS, not an entity type (proposal) |

### 3.5 Named collections (path B, on-device; ADR 0017)

| Collection | Steps in the local policy | Privilege |
|---|---|---|
| `portulan.linux-host/meminfo`, `/loadavg`, `/uptime`, `/stat` | `read_file` | none |
| `portulan.linux-host/filesystems` | `run ["findmnt","--json","--bytes","-o","TARGET,SOURCE,FSTYPE,SIZE,USED,AVAIL,UUID"]` | none (**UNVERIFIED**) |
| `portulan.linux-host/hwmon` | `read_file` glob `/sys/class/hwmon/hwmon*/{name,temp*_input,temp*_label}` | none |
| `portulan.linux-host/smart` | `run ["sudo","-n","/usr/sbin/smartctl","--json","-H","-A","-n","standby","{disk}"]` | sudo grant, exact argv |
| `portulan.linux-host/units` | `run ["systemctl","show","-p","Id,ActiveState,SubState,UnitFileState","{unit}"]`, `{unit}` from a closed list | none (**UNVERIFIED**) |
| `portulan.openmediavault/version` | `run ["dpkg-query","-W","-f=${Version}","openmediavault"]` | none (**UNVERIFIED**) |
| `portulan.openmediavault/pending_updates` | `read_file /var/lib/openmediavault/apt/upgradeindex.json` | file mode **UNVERIFIED** |
| `portulan.snapraid/arrays` | `read_file` glob `/etc/snapraid/omv-snapraid-*.conf`, `/etc/snapraid.conf` | mode **UNVERIFIED** |
| `portulan.snapraid/status` | `run ["sudo","-n","/usr/bin/snapraid","--conf","{conf}","--log",">&1","status"]`, `{conf}` must match one of the files found by `arrays` | sudo grant |
| `portulan.snapraid/log_tail` | `read_file /var/log/snapraid.log` (last N lines) | mode **UNVERIFIED** |
| `portulan.nfs-server/*` | §4.5 | |

The argv element `">&1"` is passed literally (no shell); SnapRAID interprets it itself ("the special arguments `>&1` or `>&2`" [SR-LOG]). The SnapRAID `diff` command is **not** proposed for v1 (disk spin-up, cost).

### 3.6 Drifts

| Drift | OMV / SnapRAID contribution |
|---|---|
| 1 | No. |
| 2 | **Yes** through the NFS part (§4). |
| 3 | **Supplies the pools** (filesystems, SnapRAID arrays). Coverage itself needs a backup source (PBS `host` groups, or a declaration) (T6, T8; ⚠ second pass: T6 is the drift 2 rule, the drift 3 questions are T7 and T8). Out of the floor but visible: an array with `block_unsynced > 0` or `scrub_oldest_days` above a threshold. |
| 4 | **Yes** for the NAS's root filesystem and data filesystems. |

---

## 4. NFS server (Linux exports)

### 4.1 Access path

NFS has no management API; the server is the Linux kernel plus nfs-utils. The only path is an **executor on the server** (ADR 0011's ideal case), over SSH, unprivileged. No credential other than the SSH key, so ADR 0008 applies as written. The same module serves a bare Linux server and an OMV NAS (OMV's NFS is the same kernel server, configured through `/etc/exports` [OMV-EXPORTS]).

### 4.2 What exists to be read

| Source | What it is | Readable by an unprivileged account? |
|---|---|---|
| `/etc/exports`, `/etc/exports.d/*.exports` | the **configured** exports; "only files that end with .exports are used" [EXPORTFS8] | usually world-readable: general knowledge, **UNVERIFIED** |
| `/var/lib/nfs/etab` | "The master export table … read by rpc.mountd when a client sends an NFS MOUNT request"; `exportfs` writes it and can add or delete exports **without** touching `/etc/exports` [EXPORTFS8] | **UNVERIFIED** |
| `exportfs -v` | "Invoking exportfs without options shows the current list of exported file systems. Adding the -v option causes exportfs to display the export options" [EXPORTFS8]; `exportfs -s` "Display the current export list suitable for /etc/exports" [EXPORTFS8] | whether it runs without root is **UNVERIFIED** |
| `/proc/fs/nfsd/exports` | the kernel's export cache: created with mode `S_IRUGO` (world-readable) [K-NFSCTL]; header `# Path Client(Flags) # IPs`, one line per path and client domain with flags [K-EXPORT] | **yes**, per kernel source; but it is a **cache** filled on demand by mountd upcalls, so it shows what was recently resolved, not the configuration (inference from [EXPORTFS8] and [K-EXPORT], **UNVERIFIED** in detail) |
| `/proc/fs/nfsd/export_stats` | per export and client: start time, `fh_stale`, `io_read`, `io_write` [K-EXPORT]; mode `S_IRUGO` [K-NFSCTL]; present only on recent kernels (since which release **UNVERIFIED**) | yes, per kernel source |
| `/proc/fs/nfsd/clients/<n>/info` | one directory per **NFSv4** client: `clientid`, `address`, `status` (confirmed / courtesy / expirable…), `seconds from last renew`, `name`, `minor version` [K-NFS4STATE]; file mode `S_IRUSR` (owner only) [K-NFS4STATE] | **no**: root only → sudo grant or not read. **Overtaken by ADR 0027**: NFSv4 clients are not read. |
| `/var/lib/nfs/rmtab` | NFSv3 mounts recorded by `rpc.mountd`; "there is little to guarantee that the contents … are accurate", stale entries remain after a client reboots, and it "is not updated to reflect any NFSv4 activity" [MOUNTD8] | **UNVERIFIED**; low value |

### 4.3 Exports and allowed clients

- Client forms in an export line: single host (short name, FQDN, IPv4, IPv6), IP network (`address/netmask` or `/len`), wildcards (`*`, `?`, `[...]`), NIS netgroups (`@group`), and anonymous `*` [EXPORTS5]. When a client matches several forms, "the first match from the above list order takes precedence - regardless of the order they appear on the export line" [EXPORTS5].
- Proposed parsed fact per export: `nfs_export.path`, `nfs_export.clients[] = {spec, kind: host|network|wildcard|netgroup|anonymous, options[]}` — this is the attribute `contract.md` §2.3 already uses as its example (`nfs_export.allowed_clients`).
- **Configured vs effective**: `/etc/exports` (+ `.d`) is what the admin wrote; `etab` is what is exported, and can differ after a manual `exportfs` [EXPORTFS8]. Reading both lets the module report that difference itself (an observed-vs-observed finding, outside the four drifts).
- **Resolving a client to an inventory entity**: a host spec by IP or name is a weak identifier (ADR 0006); a network, wildcard, netgroup or `*` resolves to no single entity. Names inside export lines are untrusted text.

### 4.4 "A machine that no longer needs it" (drift 2)

NFS itself does not record who still needs an export. Signals that exist:

1. **Declared**: the user declares which clients each export is for; drift = an observed allowed client not in the declared set (`contract.md` C2.11, rule `set_equal` / `subset`).
2. **Inventory**: an allowed client that resolves to an entity the inventory knows as gone (declared retired, or unreachable for N days), or to nothing known at all.
3. **Activity**: an allowed client that shows no consumption: no PVE storage of type NFS pointing at the export (from the PVE collector, `collectors-v1.md` §3.2 storage list), no NFSv4 client entry with its address (`/proc/fs/nfsd/clients`, root only), no `rmtab` entry (unreliable [MOUNTD8]). Absence of activity is weak evidence: a client may mount only occasionally.

Which of these defines the drift is question **T6**. **Answered by ADR 0027** (10 December 2026): when the user has declared the clients of a share, any difference is an alert; when the user has not, a client that is retired, unreachable or unknown to the inventory is a warning, and a client with no observed use is information. NFSv4 clients are not read, so the NFSv4 client entry of signal 3 is not available as evidence.

### 4.5 Named collections (ADR 0017)

| Collection | Steps | Privilege |
|---|---|---|
| `portulan.nfs-server/exports_config` | `read_file /etc/exports`; `read_file` glob `/etc/exports.d/*.exports` | none (**UNVERIFIED**) |
| `portulan.nfs-server/exports_effective` | `read_file /var/lib/nfs/etab`; fallback `run ["/usr/sbin/exportfs","-v"]` | **UNVERIFIED** |
| `portulan.nfs-server/kernel_exports` | `read_file /proc/fs/nfsd/exports`, `read_file /proc/fs/nfsd/export_stats` | none (kernel source) |
| `portulan.nfs-server/v4_clients` (only under T5 (b)). **Overtaken by ADR 0027**: NFSv4 clients are not read, so this collection is not part of the first version. | `read_file` glob `/proc/fs/nfsd/clients/*/info`. A sudo rule around a generic reader such as `cat` is **not** proposed: it would let the policy read any root-only file | root-only files; needs a dedicated grant (T5) |
| `portulan.nfs-server/unit` | `run ["systemctl","show","-p","ActiveState,SubState","nfs-server.service"]` (unit name **UNVERIFIED** per distribution) | none |

### 4.6 What the NFS collector alone cannot do

- **Hardware health and freshness** of a bare Linux NFS server are outside "NFS". Without a host collector, such a server is a black box except for its exports.
- **Drift 4** is "the root filesystem of a **remote server** filling up" (ADR 0002). The v1 collectors of ADR 0014 cover a firewall, a hypervisor node and a router; PBS and OMV cover themselves. A plain Linux server (the typical NFS server) has no collector that reads its root filesystem unless one is added. Proposal: a minimal `portulan.linux-host` module (root and data filesystems, memory, load, uptime, OS release and pending updates), used by both the NFS and the OMV targets (T9). It is the same set of base-level reads the OpenWrt draft already uses. **Answered by ADR 0026** (10 December 2026): a generic Linux host module is in the first version, with CPU, memory, disks, temperature and package versions, so that a plain NFS server is covered for drift 4.

### 4.7 Services, admin page, coverage

- Service: the NFS server unit; state from systemd. Administration page: none of its own; `not_provided` unless the user declares one (e.g. the host's management UI). ADR 0020 allows declaring it.
- Coverage: the server host is "module in read" only if `linux-host` is read; with the NFS module alone, the host is "module in read" for its NFS facts only. Whether a degree is per entity or per aspect is not said by ADR 0019 (flagged in §7, F10). ADR 0028 adds that each module declares the degree it brings to each entity; it does not speak of a degree per aspect.
- NFS clients known only from an export line: weak identifiers, **no entity created** unless they resolve to an existing one (proposal, same as PBS groups).

### 4.8 Freshness

NFS-specific versions (nfs-utils, kernel) are host packages: read by `linux-host` (`dpkg-query`/`os-release`), latest from the host's package index if readable. Not NFS-specific; not detailed here.

---

## 5. OPNsense: what changes in `collectors-v1.md`

Re-read on 10 December 2026 in `opnsense/core` `master` (verified in source, not live). Only differences with `collectors-v1.md` §2 are listed.

1. **`system_disk` shape is now known** (lifts an UNVERIFIED and makes drift 4 firm). The configd action `system diag disk` runs `/usr/local/opnsense/scripts/system/disk_info.py` [OPN-ACT-SYS], which runs `df -abT --libxo json` and returns `{"devices":[{device, type, total_bytes, used_bytes, available_bytes, used_pct, mountpoint, total, used, available, blocks}]}`, keeping only types `cd9660, msdosfs, tmpfs, ufs, zfs`; the `*_bytes` fields are 512-byte blocks × 512; `total/used/available/blocks` are formatted strings (`"12.3G"`) to ignore [OPN-DISK]. Measures: `filesystem.size` ← `total_bytes`, `filesystem.used` ← `used_bytes`, component = `mountpoint`, unit `By`. The endpoint itself answers a GET (verified on the maintainer's firewall, OPNsense 26.7.3_11, 27 September 2026); the field names above are read in source only and were not recorded live (U11).
2. **`system_time` now also returns `bootid`** (`kern.boot_id`) [OPN-SYS]. A change of `bootid` is a reliable "rebooted" signal, better than parsing `boottime`. **Not in the live answer**: on the maintainer's firewall (OPNsense 26.7, 3 October 2026) `system_time` returned five fields, all text (`uptime`, `datetime`, `boottime`, `config`, `loadavg`) and no `bootid`. `bootid` is read on `master` and may belong to a later release; nothing may rely on it before it is seen on a release.
3. **Authentication confirmed**: the vendor's how-to passes key and secret as HTTP Basic credentials (`requests.get(url, auth=(api_key, api_secret))`, `curl -u key:secret`) [OPN-APIDOC]. "Secrets are not stored on OPNsense and can be downloaded only once" [OPN-APIDOC]. Basic authentication with key and secret is also verified on the maintainer's firewall (OPNsense 26.7, 3 October 2026).
4. **"Lobby: Dashboard" is not read-only.** It grants `api/core/dashboard/*` [OPN-ACL], which includes `saveWidgets` and `restoreDefaults`; both are POST-gated and call `Config::getInstance()->save()`, i.e. they write the firewall's configuration file [OPN-DASH]. The privilege `collectors-v1.md` K2 (a) proposes is therefore "read plus a write of the user's own dashboard layout". The core-side policy's GET-only rule blocks it from Portulan's side; the key itself can do it (same nature as KF-3, smaller impact). ADR 0029 (10 December 2026) keeps this privilege: the API key holds "Lobby: Dashboard" only by default, and Portulan sends only GET requests.
5. **New never-call entry**: `GET api/core/dashboard/product_info_feed` runs configd `firmware feed` → `launcher.sh -u feed` → `feed.sh`, which does `fetch -qT 30 -o - 'https://forum.opnsense.org/index.php?board=11.0&action=.xml;limit=5;type=rss2'` [OPN-ACT-FW, OPN-FEED]: each call makes the firewall reach the internet. It is a forum RSS, not a release source. Add it to the bench's never-call list next to `firmware/info`.
6. **Services (ADR 0020)**: `GET api/core/service/search` lists services with `id`, `name`, `description`, `running` (from "is running" in the status text), `locked` [OPN-SVC]. It needs the privilege "Status: Services" = `api/core/service/*` [OPN-ACL], which also grants `start`, `restart`, `stop` (POST-gated in the controller [OPN-SVC]). Same trade-off as "Status: Interfaces" (T12). **Answered by ADR 0029** (10 December 2026): "Status: Services" is offered as an option, with a warning that it can also start and stop services.
7. **Administration page**: the vendor's examples call the API on the same host and port as the web GUI (`https://<address>/api/...` [OPN-APIDOC]; the vendor's own example address is not reproduced here), so the collector's target URL is the administration page. Proposal: discovered as `https://<target>/`, declared wins.
8. **U7 / snake_case**: unchanged; the ACL still lists snake_case URLs (`api/diagnostics/system/system_disk` …) [OPN-ACL] while controller methods are camelCase (`systemDiskAction`) [OPN-SYS]; routing remains **UNVERIFIED live**. **Updated 11 December 2026**: the router turns each URL segment into camelCase, so both spellings reach the same handler (read in source, `Mvc/Router.php`, tag 26.7.3), and the default ACLs are written in snake_case since the 25.7 series (its release notes). `systemResources`, `systemTemperature`, `systemTime` and `systemDisk` answered in camelCase (verified on the maintainer's firewall, OPNsense 26.7.3_11, 27 September 2026); the snake_case spelling of these paths was not called live (U7, narrowed).
9. **O11 (latest version)**: unchanged; nothing read today gives a read-only on-device "latest" beyond `firmware/status` (privilege F). ADR 0028 (10 December 2026) settles who fetches it: the OPNsense collector itself, with its internet access made visible; which upstream source it reads is still open (O11).
10. **Drifts**: OPNsense contributes to drift 4 only (now firm, item 1). Coverage degree: firewall "module in read"; services listed through privilege "Status: Services" would be "module in read", otherwise not listed.
11. **Processor utilisation** (added 11 December 2026). `api/diagnostics/cpu_usage/stream` answers a GET as a stream of server-sent events that does not end, about one event a second, each `event: message` and `data: {"total", "user", "nice", "sys", "intr", "idle"}` (verified on the maintainer's firewall, 9 October 2026). Read in source at tag 26.7.3: the values are integer percentages printed from `iostat -w 1 cpu`, `total` is the sum of the others less `idle`, the first event is the average since boot (iostat(8)), the response is `Content-Type: text/event-stream` whatever the request carries, and "Lobby: Dashboard" admits `api/diagnostics/cpu_usage/*` (`Core/ACL/ACL.xml`). `system_resources` returns memory only, and `api/diagnostics/activity/getActivity` returns the header lines of `top` as text (same probe): the stream is the only numeric source. ADR 0040 has the http executor read a bounded sample of it.

---

## 6. The four acceptance drifts across all first-version collectors

| Drift | Facts needed | Who provides them | Rule kind (contract C2.11) | Status with this draft |
|---|---|---|---|---|
| 1. GC never configured, backup storage filling | datastore GC schedule / last GC run; datastore usage and `estimated-full-date` | PBS (§2.4) | two observed facts of one component: absence + threshold | **Detectable**; thresholds T3 |
| 2. NFS export open to a machine that no longer needs it | export → allowed clients; clients → inventory entities and their state; optionally declared clients and activity | NFS server (§4), OMV (§3), inventory, PVE NFS storages | declared vs observed, or observed vs absence of a relationship | **Detectable once the rule is chosen** (T6) |
| 3. Storage pool no backup covers | pools (PVE storages, ZFS pools, OMV filesystems, SnapRAID arrays); backup coverage relationships | PVE (`not-backed-up`, jobs), PBS (groups, `last-backup`), OMV (pools), user declarations | absence of a `backed_up_by` relationship (contract §2.4) | **Guest level: detectable. Pool level: only by declaration or weak inference** (T7, T8) |
| 4. Root filesystem of a remote server filling | `/` usage per host | OPNsense (§5), PVE, OpenWrt, PBS, OMV; **a plain Linux server needs `linux-host`** | threshold on a measure | **Detectable** for the listed products; for other servers only with T9 |

Second pass (10 December 2026): the questions this table cites are answered as follows. T3 by ADR 0027 (drift 1 rules and thresholds); T6 by ADR 0027 (drift 2); T7 by ADR 0027 (drift 3 at guest level); T9 by ADR 0026 (generic Linux host module in the first version); T8 partly by ADR 0026 (SnapRAID is not backup; how a pool is linked to a backup stays open). ADR 0027 also fixes the rule kind: first-version drift rules use a fixed set of operators (equal, contains, at least, at most, absent, and so on) combined with all / at least one, with no query language. See §9.

---

## 7. Contradictions and gaps found

Each item is a finding for the maintainer, not a correction. Cited as **F*n***.

1. **OMV's API needs an administrator password** (no token, no read-only role found) [OMV-RPC-*, OMV-ROLES, OMV-SESSION]. ADR 0008 says "never by password". Path B avoids it (T2). **Answered by ADR 0026** (10 December 2026): path B; the RPC API is not used.
2. **OMV's web interface defaults to plain HTTP** (`enablessl` false, port 80) [OMV-WEBADMIN]: any API use, and the discovered admin link, travel in clear by default (ADR 0011 display).
3. **"Read" privileges that write**: PBS is clean on this point (every write needs `Modify`, `Sys.Modify` or similar [PBS-API]), but OPNsense's "Lobby: Dashboard" writes the configuration file (widgets) [OPN-DASH], and OMV has no read role at all.
4. **Partial by permission** (contract C2.49) also hits PBS: datastores, GC jobs and sync jobs disappear from lists instead of being refused [PBS-DSCFG, PBS-GC-SRC, PBS-API].
5. **ADR 0002 drift 2 has no definition of "no longer needs it"**, and NFS records no reliable consumer: `rmtab` is "little to guarantee … accurate" and ignores NFSv4 [MOUNTD8]; NFSv4 client state is root-only [K-NFS4STATE]. The drift needs a declared or inventory-based rule (T6). **Answered by ADR 0027** (10 December 2026): see T6 in §9.
6. **ADR 0002 drift 3 has no definition of "storage pool" or "covers"**. PBS cannot see pools; PVE sees guests; SnapRAID calls itself "a backup program" while noting a backup survives "a complete failure of the entire disk array" [SR-MAN] (T7, T8). **Partly answered by ADRs 0026 and 0027** (10 December 2026): SnapRAID is not backup (ADR 0026), and guest-level matching is defined (ADR 0027); what "storage pool" and "covers" mean at pool level stays open.
7. **Drift 4 "remote server" vs the collector list**: ADR 0014 + 0018 list no generic Linux collector, so a plain NFS or application server's root filesystem is unobserved (T9). **Answered by ADR 0026** (10 December 2026): a generic Linux host module is added to the first version.
8. **SnapRAID's structured status needs SnapRAID ≥ 14.0** for the full tag set [SR-HIST], while OMV 8's Debian base ships 12.4 [SR-DEB]; the plugin accepts ≥ 12 [SR-PLUGIN-CTRL]. A stock OMV 8 may give only human-readable output. ADR 0027 (10 December 2026): a SnapRAID older than version 14 reports its status as "unknown".
9. **Roles (ADR 0006)** list firewall, hypervisor, DNS, reverse proxy, tunnel, switch "…": no backup-server or file-server (NAS) role exists yet; operations "written against roles" (ADR 0006) would need them later. Not needed for v1 observation.
10. **Coverage degree per entity vs per aspect** (ADR 0019): a Linux server read only for its NFS exports, or a NAS read without its web API, is "module in read" for some facts and blind for others. ADR 0019 gives one degree per entity (related to contract C2.54).
11. **PBS strong identifier ≠ machine-id**: `pbs-instance-id` is a keyed derivation of `/etc/machine-id` [PBS-NODE], so an on-device reading of `/etc/machine-id` and the API's identity do not merge without reproducing it (ADR 0006 strong-identifier merging).
12. **PBS freshness is richer than PVE's** in the schema read: install time (`apt/history`) and changelog dates (`apt/installed-changelog`) under `Sys.Audit` [PBS-API]. Whether Proxmox VE's API now offers the same was not checked (**UNVERIFIED**); if so, `collectors-v1.md` §3.3's `not_provided` for PVE install date could change.
13. **"since last query" CPU values** in PBS `status.cpu` and `status.wait` [PBS-API] depend on other pollers (the web UI, another monitor); the measure is not comparable over time without knowing the interval.

---

## 8. Sources

All read on 10 December 2026. Source code is the branch head on that date, not a release.

**Proxmox Backup Server**

- **[PBS-API]** `https://pbs.proxmox.com/docs/api-viewer/apidoc.js` (HTTP `Last-Modified: Tue, 01 Dec 2026`), parsed for permissions, parameters and return fields.
- **[PBS-UM]** `https://pbs.proxmox.com/docs/user-management.html` (API tokens, `PBSAPIToken` header, privileges, roles, token permissions, ACL propagation).
- **[PBS-MAINT]** `https://pbs.proxmox.com/docs/maintenance.html` (garbage collection, prune).
- **[PBS-TERM]** `https://pbs.proxmox.com/docs/terminology.html` (backup type, backup ID, group, snapshot).
- **[PBS-FAQ]** `https://pbs.proxmox.com/docs/faq.html` (supported versions table, 64-bit CPUs).
- **[PBS-SYSADMIN]** `https://pbs.proxmox.com/docs/sysadmin.html` (service daemons, port 8007, repositories).
- **[PBS-INSTALL]** `https://pbs.proxmox.com/docs/installation.html` (web interface URL).
- **[PBS-ACL-SRC]** `https://git.proxmox.com/?p=proxmox.git;a=blob_plain;f=pbs-api-types/src/acl.rs;hb=HEAD` (role definitions).
- **[PBS-APT-SRC]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=src/api2/node/apt.rs;hb=HEAD` (GET reads the cached state file; POST updates with `Sys.Modify`).
- **[PBS-DAILY]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=src/bin/proxmox-daily-update.rs;hb=HEAD` and `…;f=etc/proxmox-backup-daily-update.timer;hb=HEAD`.
- **[PBS-DSCFG]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=src/api2/config/datastore.rs;hb=HEAD` (list filtered by `Datastore.Audit`; create handler).
- **[PBS-GC-SRC]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=src/api2/admin/gc.rs;hb=HEAD`.
- **[PBS-GUI-DS]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=www/window/DataStoreEdit.js;hb=HEAD` (default `daily` schedules for new datastores in the GUI).
- **[PBS-NODE]** `https://git.proxmox.com/?p=proxmox-backup.git;a=blob_plain;f=src/api2/node/mod.rs;hb=HEAD` (identity derived from `/etc/machine-id`).

**OpenMediaVault** (repository `https://github.com/openmediavault/openmediavault`, branch `master`, paths under `deb/openmediavault/`)

- **[OMV-RPC-NFS]** `usr/share/openmediavault/engined/rpc/nfs.inc`; **[OMV-RPC-SYS]** `…/rpc/system.inc`; **[OMV-RPC-SMART]** `…/rpc/smart.inc`; **[OMV-RPC-FS]** `…/rpc/filesystemmgmt.inc`; **[OMV-RPC-SVC]** `…/rpc/services.inc`; the apt RPC `…/rpc/apt.inc`; `…/rpc/webgui.inc`.
- **[OMV-ROLES]** `usr/share/php/openmediavault/globals.inc`.
- **[OMV-SESSION]** `var/www/openmediavault/rpc/session.inc`.
- **[OMV-RPC-CLI]** `usr/sbin/omv-rpc`.
- **[OMV-EXPORTS]** `srv/salt/omv/deploy/nfs/files/etc-exports.j2`; `usr/share/openmediavault/datamodels/rpc.nfs.json`.
- **[OMV-WEBADMIN]** `usr/share/openmediavault/datamodels/conf.webadmin.json`.
- **[OMV-PRODUCT]** `usr/share/php/openmediavault/productinfo.inc`.
- **[OMV-APTIDX]** `usr/sbin/omv-mkaptidx`; `etc/apt/apt.conf.d/99openmediavault-mkaptidx`; `usr/share/php/openmediavault/system/system.inc` (`getAptUpgradeList`).
- **[OMV-APTICRON]** `srv/salt/omv/deploy/apticron/20cron.sls`.
- **[OMV-REPO]** `https://packages.openmediavault.org/public/dists/synchrony/Release` (Date 09 Dec 2026, `Architectures: amd64 arm64`) and `…/main/binary-amd64/Packages` (`openmediavault` `8.8.4-1`).
- **[OMV-REL]** `https://docs.openmediavault.org/en/stable/releases.html` (8.0 Synchrony / Debian 13 / Stable; 7.0 Sandworm EOL Jun 2026).

**SnapRAID**

- **[SR-PLUGIN-RPC]** `https://github.com/OpenMediaVault-Plugin-Developers/openmediavault-snapraid/blob/HEAD/usr/share/openmediavault/engined/rpc/snapraid.inc`; **[SR-PLUGIN-CONF]** `…/srv/salt/omv/deploy/snapraid/files/etc-snapraid_conf.j2`; **[SR-PLUGIN-DIFF]** `…/usr/sbin/omv-snapraid-diff`; **[SR-PLUGIN-CTRL]** `…/debian/control`.
- **[SR-MAN]** `https://www.snapraid.it/manual`.
- **[SR-LOG]** `https://github.com/amadvance/snapraid/blob/master/doc/snapraid_log.txt`.
- **[SR-HIST]** `https://github.com/amadvance/snapraid/blob/master/HISTORY`.
- **[SR-REL]** `https://api.github.com/repos/amadvance/snapraid/releases/latest` (v15.2, 2026-11-16).
- **[SR-DEB]** `https://sources.debian.org/api/src/snapraid/` (trixie 12.4-1; forky/sid 14.9-1).
- **[SRD-README]** `https://github.com/amadvance/snapraid-daemon/blob/HEAD/README`; **[SRD-API]** `…/snapraidd.yaml`; **[SRD-DOC]** `…/doc/snapraidd.txt`.

**NFS and Linux**

- **[EXPORTS5]** `https://man7.org/linux/man-pages/man5/exports.5.html`.
- **[EXPORTFS8]** `https://man7.org/linux/man-pages/man8/exportfs.8.html`.
- **[MOUNTD8]** `https://man7.org/linux/man-pages/man8/rpc.mountd.8.html`.
- `https://man7.org/linux/man-pages/man8/nfsdclnts.8.html` (layout of `/proc/fs/nfsd/clients`).
- **[K-NFSCTL]** `https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/plain/fs/nfsd/nfsctl.c` (`exports`, `export_stats` mode `S_IRUGO`).
- **[K-EXPORT]** `…/plain/fs/nfsd/export.c` (`e_show`, `svc_export_show`).
- **[K-NFS4STATE]** `…/plain/fs/nfsd/nfs4state.c` (`client_files`: `info`, `states` mode `S_IRUSR`; `client_info_show`).
- **[SMARTCTL8]** `https://github.com/smartmontools/smartmontools/blob/master/smartmontools/smartctl.8.in` (`-j/--json`, `-n POWERMODE`).

**OPNsense** (repository `https://github.com/opnsense/core`, branch `master`, paths under `src/opnsense/`)

- **[OPN-SYS]** `mvc/app/controllers/OPNsense/Diagnostics/Api/SystemController.php`.
- **[OPN-ACT-SYS]** `service/conf/actions.d/actions_system.conf`; **[OPN-ACT-FW]** `service/conf/actions.d/actions_firmware.conf`.
- **[OPN-DISK]** `scripts/system/disk_info.py`.
- **[OPN-FEED]** `scripts/firmware/feed.sh` and `scripts/firmware/launcher.sh`.
- **[OPN-ACL]** `mvc/app/models/OPNsense/Core/ACL/ACL.xml`.
- **[OPN-SVC]** `mvc/app/controllers/OPNsense/Core/Api/ServiceController.php`; **[OPN-DASH]** `…/Core/Api/DashboardController.php`.
- **[OPN-APIDOC]** `https://docs.opnsense.org/development/how-tos/api.html`.

**Project documents**: ADRs 0002, 0003, 0006, 0008, 0011, 0014, 0017–0021; `docs/drafts/contract.md`; `docs/drafts/collectors-v1.md` (its [PVE-API] citation for `/cluster/backup-info/not-backed-up`); `docs/research/factual-open-questions.md` (O10); `docs/research/complements.md` (§6).

**Not read** (claims depending on them are UNVERIFIED): file modes of `/etc/exports`, `/var/lib/nfs/etab`, OMV's `config.xml` and `upgradeindex.json`, SnapRAID content files; whether `exportfs`, `findmnt`, `dpkg-query`, `systemctl show` and `snapraid status` work unprivileged; PBS API URL prefix and node name; the PVE storage API fields for a PBS storage; OMV forum and plugin (`openmediavault-omvextrasorg`) repositories.

---

## 9. Decisions needed from the maintainer

Each has concrete options and a recommendation. The recommendation is only a suggestion.

**T1. Proxmox Backup Server: access path and grant.**
- (a) API token, core-side `http` executor, grant **G1** (role `Audit` on `/`, propagated). Simplest; the token can also list users, tokens and ACLs.
- (b) Same, grant **G2** (`Audit` on `/` not propagated + `Audit` on `/system` + `DatastoreAudit` on `/datastore`). Narrower; needs a live test of PBS's ACL inheritance first.
- (c) (a) or (b) plus an optional on-device executor on the PBS host for temperature (hwmon), as proposed for Proxmox VE in `collectors-v1.md` K4.
- (d) On-device executor only, reading the API on `localhost` with the token (credential never crosses the network).
- *Recommendation: (b), falling back to (a) if the ACL test fails; with (c) as an option.* Either way K21 (API tokens vs "SSH key only") and K22 (where the policy lives) from `collectors-v1.md` apply to PBS unchanged.
- **Answered by ADR 0026** (10 December 2026): a read-only API token with a narrow grant, namely `Audit` on `/` without propagation, `Audit` on `/system` and `DatastoreAudit` on `/datastore`; if a live test shows it is not enough, fall back to `Audit` on `/` (option (b), falling back to (a)). The collection runs on the "http" executor next to the core, and an executor on the device itself remains possible (ADR 0023); API tokens are allowed for API collection under the conditions of ADR 0024. Whether the optional on-device executor of (c) is part of the first version is not said by an ADR and stays open.

**T2. OpenMediaVault: access path.**
- (a) OMV RPC over the web interface with an administrator login and password.
- (b) Executor on the NAS over SSH, unprivileged account, reading files and running a few commands, with explicit sudo grants for the privileged reads (T5).
- (c) Executor on the NAS calling `omv-rpc` through sudo, for a fixed list of read methods with fixed parameters.
- *Recommendation: (b).* (a) stores a password with full write power and, by default, sends it in clear; (c) runs as administrator inside OMV and still needs one sudo rule per method.
- **Answered by ADR 0026** (10 December 2026): option (b). OpenMediaVault is read by an executor on the NAS over SSH, under an unprivileged account; it reads files and runs a few commands; sudo is limited to exact commands (`smartctl`, `snapraid`); its RPC API is not used, because it requires the administrator role.

**T3. Drift 1 rule and thresholds.**
- (a) Alert when a datastore has **no GC schedule** and usage ≥ a threshold (proposal: 80 %).
- (b) Alert when GC **has not run** for N days (proposal: 14) and usage ≥ the threshold, whatever the schedule says.
- (c) (a) or (b), plus an earlier warning when `estimated-full-date` is within a horizon (proposal: 30 days).
- *Recommendation: (c)*, with the three numbers set by the maintainer and editable per datastore.
- **Answered by ADR 0027** (10 December 2026): an alert when no garbage collection is scheduled and usage is at or above 80 %; an alert when garbage collection has not run for 14 days and usage is at or above 80 %; a warning when the estimated full date is less than 30 days away. The thresholds can be changed. Both (a) and (b) apply, not one of them; the ADR does not say whether thresholds are set per datastore.

**T4. PBS freshness dates.**
- (a) `installed_at` from `apt/history`; `version_published` from the changelog `date` of the installed version, labelled "changelog date".
- (b) `installed_at` from `apt/history`; `version_published` not provided (left to a version-source module).
- (c) Neither in v1.
- *Recommendation: (a)*, as it fills two of the three ADR 0003 dates from the device itself; the label avoids presenting a packaging date as a release date.
- **Answered by ADR 0028** (10 December 2026): option (a). Proxmox Backup Server version dates are the install date (package history) and the changelog date, labelled as such.

**T5. Privileged reads on the NAS / NFS host (SMART, SnapRAID status, NFSv4 client list).**
- (a) Enrolment generates sudo rules with **exact argv** (`smartctl --json -H -A -n standby <validated disk>`, `snapraid --conf <array conf> --log ">&1" status`); NFSv4 client state is not read in v1.
- (b) (a), plus read access to `/proc/fs/nfsd/clients/*/info` for the executor's account.
- (c) No privileged reads in v1: SMART `not_provided` on these hosts, SnapRAID from its log file only.
- *Recommendation: (a).* For SnapRAID, use the structured tags when SnapRAID ≥ 14 and report `unknown` otherwise, with the plugin's `/var/log/snapraid.log` as the source for last sync and scrub times; no parsing of human-readable output; the SnapRAID Daemon API left for later.
- **Answered by ADR 0027** (10 December 2026): option (a). Reads that need root (SMART, SnapRAID status) go through sudo rules limited to exact commands; NFSv4 clients are not read; a SnapRAID older than version 14 reports its status as "unknown". The use of `/var/log/snapraid.log` and the SnapRAID Daemon are not covered by the ADR.

**T6. Drift 2 rule: what "no longer needs it" means.**
- (a) **Declared**: the user declares the intended clients per export; drift = an allowed client not declared.
- (b) **Inventory**: drift = an allowed host that the inventory knows as retired, unreachable for N days, or unknown.
- (c) **Activity**: drift = an allowed host with no observed consumer (PVE NFS storage, NFSv4 client) for N days.
- (d) (a) when the export has declarations; otherwise (b) as a warning and (c) as information.
- *Recommendation: (d).* Networks, wildcards, netgroups and `*` cannot be judged per host; they are shown as "open to a range" information, not as drift.
- **Answered by ADR 0027** (10 December 2026): option (d). When the user has declared the clients of a share, any difference is an alert. When the user has not, a client that is retired, unreachable or unknown to the inventory is a warning, and a client with no observed use is information. The ADR gives no number of days and does not say how networks, wildcards, netgroups and `*` are shown; those points stay open.

**T7. Drift 3 at guest level: joining PBS backups with PVE guests.**
- (a) Guest coverage from PVE only (`not-backed-up` endpoint and backup jobs); PBS adds only "last backup age" per group.
- (b) (a), and PBS groups are matched to PVE guests through the PVE storage that points at the PBS datastore and namespace (fields to be verified).
- (c) (a), and matching by VMID alone when exactly one PVE source exists, otherwise user mapping.
- In all options, a PBS group never creates a guest entity by itself.
- *Recommendation: (b), with (c) as fallback when the storage fields do not allow it.*
- **Answered by ADR 0027** (10 December 2026): matching goes through the Proxmox VE storage that points at the backup datastore; failing that, by VM ID when there is a single Proxmox VE source; failing that, by a mapping the user declares. The ADR does not say whether a backup group may create a guest entity.

**T8. Drift 3 at pool level, and SnapRAID.**
- (a) Pool coverage only by **declaration**: the user links a pool to a backup (datastore, job, or "external, not observed"); a pool with no link is the drift.
- (b) (a), plus a weak inference from PBS `host` groups whose ID is the host's name (shown as a proposal to confirm, never automatic).
- (c) SnapRAID parity counts as coverage.
- (d) SnapRAID parity is shown as "parity only, no backup": the pool still counts as not covered.
- *Recommendation: (b) and (d).* The vendor itself contrasts SnapRAID with a backup that survives the loss of the whole array.
- **Partly answered by ADR 0026** (10 December 2026): option (d). SnapRAID is not backup; it is shown as "parity only", and a pool protected only by SnapRAID still counts as not backed up (drift 3). How a pool is linked to a backup ((a) or (b)) stays open.

**T9. A minimal generic Linux host collector in v1.**
- (a) Yes: `portulan.linux-host` (filesystems including `/`, memory, load, uptime, hwmon, OS release, pending updates), used by the NFS and OMV targets and by any Linux server.
- (b) No: the NFS module reads only exports; drift 4 is covered only for the named products.
- (c) The NFS module includes the root filesystem reading only.
- *Recommendation: (a).* Drift 4 names "a remote server", which (b) leaves out for plain servers; (a) reuses the base-level reads the OpenWrt collector already needs. It enlarges v1 beyond ADR 0014 + 0018, so it needs the maintainer's explicit yes.
- **Answered by ADR 0026** (10 December 2026): option (a). A generic Linux host module is in the first version: CPU, memory, disks, temperature and package versions. This enlarges the first version beyond ADRs 0014 and 0018, so that a plain NFS server is covered for drift 4.

**T10. Administration page addresses (ADR 0020).**
- (a) Discovered from the address the collector uses plus the product's documented default (PBS `https://<host>:8007/`; OPNsense `https://<host>/`; OMV `http://<host>/`), marked "default, not read"; declared wins.
- (b) Read from the product's configuration where possible (OMV needs root to read it); otherwise (a).
- (c) Declared only.
- *Recommendation: (a)*, and the OMV link shown with ADR 0011's "travels in clear" notice when it is HTTP.
- Not answered by ADRs 0022–0031 (checked 10 December 2026): this question stays open. ADR 0020 only says the address is discovered by a module when it can, and that the declared address wins.

**T11. "Same channel" for SnapRAID and other packages installed from a distribution.**
- (a) The channel is the repository the package came from (APT candidate): Debian's 12.4 is "up to date" on trixie even though upstream is at 15.2.
- (b) The channel is upstream's releases: lag is computed against 15.2.
- (c) (a) as the lag, with upstream's newer series shown as information (ADR 0003's rule for newer series).
- *Recommendation: (c).*
- **Answered by ADR 0028** (10 December 2026): option (c). For a distribution package, the lag is measured against the repository the package comes from; a newer upstream series is shown as information.

**T12. OPNsense privileges after the refresh (complements `collectors-v1.md` K2).**
- (a) "Lobby: Dashboard" only, accepting that the key can also save dashboard widgets into the configuration; GET-only enforced on Portulan's side; `product_info_feed` and `firmware/info` on the never-call list.
- (b) (a) plus "Status: Services" for the services list (ADR 0020), with the warning that the key can start, stop and restart services.
- (c) No API at all for observation; SSH path B only (needs a FreeBSD executor).
- *Recommendation: (a)* for v1; (b) offered behind the same explicit warning as K2's other privileges.
- **Answered by ADR 0029** (10 December 2026): the API key holds the "Lobby: Dashboard" privilege only by default, and Portulan sends only GET requests; "Status: Services" is offered as an option, with a warning that it can also start and stop services ((a) by default, (b) as an option). The never-call list is not covered by the ADR.
