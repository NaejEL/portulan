# linux_host

Reads a Linux host through the shell executor, from files and a few commands: identity, memory, CPU, temperature, file systems, block devices, SMART health and installed package versions.

## Status: UNVERIFIED

Every device fact below is UNVERIFIED on a real machine. The module has never run against a live host.

Facts covered, all UNVERIFIED:

- the paths read: `/etc/machine-id`, `/proc/sys/kernel/hostname`, `/proc/meminfo`, `/proc/stat`, `/proc/loadavg`, `/proc/uptime`, `/sys/class/hwmon/hwmon*/...`, `/sys/class/thermal/thermal_zone*/...`, `/sys/block/*/...`, `/etc/os-release`, and the package databases;
- the path `/usr/sbin/smartctl` of the privileged command, and the members and the standby behaviour of its JSON output;
- the output format of `df -P -k`, `smartctl --json`, and of the package listing commands of each manager;
- the unit of a temperature file (millidegrees Celsius) and the list of chips that report millivolts, which holds only a test entry;
- the format of the upgradable list and of the index stamp of each package manager.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented format of the file or command, not read from a machine. The `about.source` key of each file says so.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script. No package index is refreshed and no internet is reached: the module only reads what the host already holds.

## Privileges

Only SMART health needs a privilege. The module installs one sudoers line, once, at enrolment:

```
{account} ALL=(root) NOPASSWD: /usr/sbin/smartctl --json -H -A -i -n standby {disk}
```

The line is written once per disk entered at enrolment. A disk added later needs the command pasted again. At most 32 disks are read. A disk that is asleep, refused or unreadable is reported as `not_read`, never as failed.

## Readings

- `cpu.utilisation` is measured over about one second: the module reads `/proc/stat`, waits one second, and reads it again. When the second sample is missing, the utilisation is not provided.
- Package managers are tried in this order: `dpkg`, `rpm`, `apk`, `pacman`. The first one that lists packages is used.
- For `dpkg`, `apk` and `pacman`, the latest version is the version of the package in the upgradable list, or the installed version when the list does not name the package. The age of the package index is reported. The index is never refreshed.
- The latest version is not provided on an `rpm` host, and for the operating system item: no package manager there knows it without refreshing an index.
- Every text taken from the host is wrapped as untrusted text.
