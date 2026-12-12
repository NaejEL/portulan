# proxmox_backup

Reads a Proxmox Backup Server over its HTTP API: node status, identity, services, disks, package state, datastores with garbage collection, and backup groups.

## Status: UNVERIFIED

Every device fact in this module is UNVERIFIED on a live Proxmox Backup Server. The module has never run against a live device. The paths, field names, permissions and answer shapes come from the public API documentation.

## Enrolment

The API token is created on the server and pasted into Portulan together with the TLS fingerprint, as ADR 0035 decides. No command is pasted on the appliance.

## Credential and privilege

- `Audit` on `/`, without propagation.
- `Audit` on `/system`.
- `DatastoreAudit` on `/datastore`.
- Fallback, when the server refuses the grants above: `Audit` on `/` (ADR 0026).
- Tokens have an expiry field. Set one (ADR 0035): an expired token is refused by the server.
- The header is `Authorization: PBSAPIToken=<token id>:<secret>`.

The module sends `GET` only. Never-call list:

- `apt/changelog`
- `apt/update-changelogs`
- `download`
- `catalog`
- `pxar-file-download`
- `/reader`
- `/backup/`

## Node value

Collections of the node take a `{node}` value, entered at enrolment. The value `localhost` is UNVERIFIED: it is not known to be accepted on every server.

## Readings

- `cpu.utilisation` is measured since the last query, as the server reports it.
- `memory.used` is the server's own figure.
- An absent last garbage-collection time is reported as "never ran": the field `gc_ran` is `false` and no time is given.
- The state `inventory.may_be_incomplete` is `true` when the permissions could not prove the token sees every datastore, and when a datastore request fails or the bound on requests is reached.
- Every text taken from the server is wrapped as untrusted text.

## What the module does not provide

- Temperature of the host.
- The SMART attribute detail of disks.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented formats, not read from a server. The `about.source` key of each file says so. The values of every recorded answer are invented.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script.
