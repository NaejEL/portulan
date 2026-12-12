# opnsense_services

Lists the services of an OPNsense firewall and whether each one runs. It reads over the HTTP API.

## Enrolment

The key is created on the firewall and pasted into Portulan together with the TLS fingerprint, as ADR 0035 decides. The key is sent as HTTP Basic: the key is the user name and the secret is the password. No command is pasted on the appliance.

## Privilege

Status: Services

Warning: the privilege this module needs can also `start` and `stop` services. The module sends `GET` only, and never calls the paths below.

Never-call list:

- `/api/core/firmware`
- `product_info_feed`
- `saveWidgets`, `save_widgets`
- `restoreDefaults`, `restore_defaults`
- `/service/start`, `/service/stop`, `/service/restart`

The key of the target must hold this privilege. A firewall is one target with one credential, so the key of a firewall read by both OPNsense modules holds both privileges. A firewall enrolled a second time as its own target keeps the two keys apart.

## Readings

- One `service` per row: the name is the description when the row has one, otherwise the service name.
- The state `service.run_state` is `running` when the row says so, `stopped` otherwise.
- Every text taken from the firewall is wrapped as untrusted text.

## What the module does not provide

- Temperature, memory or any other measure: the module reads services only.
- The SMART attribute detail of disks.

## Verification status

The shape of the services answer is `UNVERIFIED`: it was written from documentation, not read from a live firewall. That a key holding `Status: Services` alone is admitted is also `UNVERIFIED`, and so is key expiry.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented format, not read from a firewall. The `about.source` key of each file says so. Its values are invented.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script.
