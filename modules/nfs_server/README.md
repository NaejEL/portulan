# nfs_server

Reads the exports of an NFS server through the shell executor, from three files. It runs no command and installs nothing.

## Status: UNVERIFIED

Every device fact below is UNVERIFIED on a real server. The module has never run against a live host.

Facts covered, all UNVERIFIED:

- the paths read: `/etc/machine-id`, `/proc/sys/kernel/hostname`, `/etc/exports`, `/etc/exports.d/*.exports` and `/var/lib/nfs/etab`;
- the format of an export line (a path, then clients with optional options in parentheses), and that `etab` lines have the same shape;
- that a client written as `(options)` alone means `*`.

## Recorded answers

Every recorded answer in `testdata/` is synthetic: it was written by hand from the documented format of the files, not read from a server. The `about.source` key of each file says so.

## What the module contains

The module contains no compiled code: one manifest and one JavaScript mapping script. No package index is refreshed and no internet is reached.

## Sources

The three sources read are `/etc/exports`, the files of `/etc/exports.d/` and `/var/lib/nfs/etab` (the table the kernel is serving). The configured list and the effective list are separate datasets, so a difference between them can be seen.

## Limits

- NFSv4 clients are not read. No file under `/proc/fs/nfsd` is read and `exportfs` is not run.
- Default options are not merged: a word that starts with `-` is skipped, and each row carries only the options written on its own line.
- A path with no client word gives no row.
- An empty file is read as an empty list, not as a missing file. A missing `/etc/exports` ends the reading in failure.
- Every text taken from the server is wrapped as untrusted text.
