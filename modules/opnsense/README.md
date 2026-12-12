# opnsense

Reads an OPNsense firewall over its HTTP API: memory, load, uptime, temperature, file systems, processor utilisation, the installed version and the latest published version.

## Enrolment

The key is created on the firewall and pasted into Portulan together with the TLS fingerprint, as ADR 0035 decides. The key is sent as HTTP Basic: the key is the user name and the secret is the password. No command is pasted on the appliance.

## Privilege

The key's user needs the privilege `Lobby: Dashboard` and nothing else. This privilege can also save dashboard widgets. The module sends `GET` only, and never calls the paths below.

Never-call list:

- `/api/core/firmware`
- `product_info_feed`
- `saveWidgets`, `save_widgets`
- `restoreDefaults`, `restore_defaults`
- `/service/start`, `/service/stop`, `/service/restart`

Key expiry is UNVERIFIED: it is not known whether OPNsense keys can expire.

## Readings

- `cpu.utilisation` is read from a short sample of the processor stream: the module keeps one event, discards the first (an average since boot) and so covers about one second.
- `memory.used` is the firewall's own figure, not total minus available. When the firewall writes `N/A`, the measure is not provided.
- The latest version is read from `endoflife.date`. This is an internet access, shown as such, and no credential is sent to it. What that site publishes is untrusted text.
- Every text taken from the firewall is wrapped as untrusted text.

## What the module does not provide

- A swap figure.
- The SMART attribute detail of disks.
- A temperature when the firewall lists no sensor (the measure is then listed as not provided).

## Verification status

Verified on the maintainer's firewall, by read-only probes:

- on `OPNsense 26.7.3_11`, 27 September 2026: the four health endpoints (`system_resources`, `system_temperature`, `system_time`, `system_disk`) each answered a GET, called in camelCase; a path the firewall lacks answers 404; a version carries a revision suffix (`26.7.3_11`);
- on `OPNsense 26.7`, 3 October 2026: HTTP Basic authentication with the key as user name; the text fields of `system_time` (`uptime`, `loadavg` and the date texts), none of them a number;
- on `OPNsense 26.7`, 9 October 2026: `system_resources` carries memory figures and nothing about the processor; the shape of the processor stream (server-sent events, one about every second).

Still `UNVERIFIED`:

- that a key holding `Lobby: Dashboard` alone is admitted on every path of the module;
- key expiry;
- the snake_case spelling of the five system paths (read in the firmware source, not called);
- the field names and units of `system_resources`, `system_temperature` and `system_disk` as a live firewall returns them (read in source only);
- `system_information` on a live firewall, including the product name a business edition puts in `versions[0]`;
- the values a live `cpu_usage` stream carries: its shape was observed, no value was recorded;
- the shape of the latest-version answer (`endoflife.date`).

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented formats, not read from a firewall. The `about.source` key of each file says so. Its values are invented.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script.
