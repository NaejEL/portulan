# openmediavault

Reads an OpenMediaVault host through the shell executor: installed versions of the system and of SnapRAID, SMART health and the SnapRAID arrays of the plugin.

## Status: UNVERIFIED

Every device fact below is UNVERIFIED on a real machine. The module has never run against a live host.

Facts covered, all UNVERIFIED:

- the paths read: `/etc/machine-id`, `/proc/sys/kernel/hostname` and `/etc/snapraid/omv-snapraid-*.conf`;
- the output format of `dpkg-query`, `smartctl --json` and `snapraid --version`;
- the paths `/usr/sbin/smartctl` and `/usr/bin/snapraid` of the privileged commands, and whether sudoers accepts `>&1` unescaped in the `snapraid` line;
- the members of the `smartctl --json` output and its behaviour on a disk in standby;
- the format of the apt upgradable list and of the index stamp given by `date -r`;
- the tagged output of `snapraid status` from version 14, and the name pattern of the plugin's configuration files.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented format of the commands, not read from a machine. The `about.source` key of each file says so.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script. No package index is refreshed and no internet is reached.

## Privileges

Two sudoers lines are installed once, at enrolment:

```
{account} ALL=(root) NOPASSWD: /usr/sbin/smartctl --json -H -A -i -n standby {disk}
{account} ALL=(root) NOPASSWD: /usr/bin/snapraid --conf {conf} --log >&1 status
```

The `{disk}` line is written once per disk entered at enrolment; a disk added later needs the command pasted again. The `{conf}` value must match the plugin's configuration file name.

## Readings

- The arrays are reported as parity only: the plugin's SnapRAID protects with parity and has no mirror. The `protection` field is always `parity_only`.
- SnapRAID below version 14 reports `unknown`: its status output has no tagged lines, so no count is read.
- An absent array list may mean an unreadable directory: a glob cannot tell "no array" from "cannot read `/etc/snapraid`". The reading ends in `ok` with `snapraid.arrays_found` false.
- The web interface is not reported by this module, and no service entity is emitted.
- The latest version is the one in the upgradable list, or the installed version when no update is known. The age of the package index is reported and the index is never refreshed. It is not provided when SnapRAID is read from `snapraid --version`.
- Every text taken from the host is wrapped as untrusted text.
