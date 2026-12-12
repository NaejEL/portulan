# proxmox_ve

Reads a Proxmox VE node or cluster over its HTTP API: cluster status, nodes, guests (virtual machines and containers), storage, disks, package state and the node health measures.

## Status: UNVERIFIED

Every device fact in this module is UNVERIFIED on a live Proxmox VE. The module has never run against a live device. The paths, field names, permissions and answer shapes come from the public API documentation.

## Enrolment

The API token is created on the server and pasted into Portulan together with the TLS fingerprint, as ADR 0035 decides. No command is pasted on the appliance.

## Credential and privilege

- Role `PVEAuditor` on the path `/`, granted to the token.
- The token is created with privilege separation, so that its rights are its own and not those of its user.
- The token has an expiry (ADR 0035). An expired token is refused by the server.
- The header is `Authorization: PVEAPIToken=<user>@<realm>!<token id>=<secret>`.
- The web interface is expected on port 8006.

The module sends `GET` only. Never-call list:

- `apt/changelog`
- `/agent/`
- `/vncproxy`
- `/termproxy`

## Readings

- A list the credential may have filtered cannot prove absence: the state `inventory.may_be_incomplete` is `false` only when the permissions of `/` were read and hold `VM.Audit` and `Datastore.Audit`.
- `memory.used` is `memory.total` minus `memory.available` when the node gives `available`; otherwise it is the node's own `used` figure. Where neither can be read, the measure is not provided.
- Every text taken from the server is wrapped as untrusted text.

## What the module does not provide

- Temperature of a node.
- The SMART attribute detail of disks.
- Anything a guest agent would answer: the module never calls it.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented formats, not read from a server. The `about.source` key of each file says so. The values of every recorded answer are invented.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script.
