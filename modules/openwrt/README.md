# openwrt

Reads an OpenWrt router through the shell executor, from files and a few commands: identity, memory, CPU, temperature, file systems, board and release, and installed package versions.

## Status: UNVERIFIED

Every device fact below is UNVERIFIED on a real router. The module has never run against a live device.

Facts covered, all UNVERIFIED:

- the paths read: `/etc/machine-id`, `/proc/sys/kernel/hostname`, `/proc/meminfo`, `/proc/stat`, `/proc/loadavg`, `/proc/uptime`, `/sys/class/thermal/thermal_zone*/...`, `/sys/class/hwmon/hwmon*/...`, `/etc/openwrt_release`, `/tmp/sysinfo/model`, `/tmp/sysinfo/board_name`, `/usr/lib/opkg/status` and `/lib/apk/db/installed`;
- the output format of `df -P -k`, `opkg list-upgradable`, `apk list --upgradable` and `date -u -r`;
- the unit of a temperature file (millidegrees Celsius).

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented format of the files and commands, not read from a router. The `about.source` key of each file says so.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script. No package index is refreshed and no internet is reached. `ubus` is not called.

## Installed lines

The module installs `/etc/sysupgrade.conf` with three lines, so that a firmware upgrade keeps the access:

```
{executor_path}
{policy_path}
{account_home}/.ssh/authorized_keys
```

The live test of ADR 0029 has not run: it is not known on a real router that these lines are enough to survive an upgrade.

## Readings

- Package managers are tried in this order: `opkg`, then `apk`. The first one that lists packages is used.
- The upgradable list and the index stamp are read from the router. The lists vanish at reboot (they live in memory), and the latest version is then not provided. When both are read, the latest version is the listed one, or the installed version when no update is listed.
- The latest version of the OpenWrt release itself is not provided.
- `cpu.utilisation` is measured over about one second.
- A router often has no `/etc/machine-id`: the host name is then the only identifier.
- Every text taken from the router is wrapped as untrusted text.
