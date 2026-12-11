#!/usr/bin/env python3
"""Refuse [patch] and [replace] in any Cargo.toml of a tree (ADR 0021).

Usage: overrides.py ROOT

Every file named Cargo.toml (any letter case, no path excluded) under ROOT is parsed
as TOML. A top-level `patch` or `replace` key, written in any TOML form (table,
dotted key, inline table), is refused. A comment, a string value or a table such as
[package.metadata.patch] is not a top-level key and is accepted. A manifest that
cannot be parsed is refused too: the check must not guess. A symlink to a directory
is refused as well (it is not followed, so its manifests would go unseen), and so is a
directory that cannot be read.
An exception to this refusal needs the maintainer's decision; there is no mechanism
to record one.
"""
import os
import sys
import tomllib

FORBIDDEN = ("patch", "replace")


def manifests(root, links, unreadable):
    def on_error(e):
        # A directory that cannot be listed would be skipped with the manifests it
        # holds: it is refused instead.
        unreadable.append((os.path.relpath(e.filename, root), e.strerror or str(e)))

    for dirpath, dirnames, filenames in os.walk(root, onerror=on_error):
        # os.walk does not follow directory symlinks, so a manifest behind one would
        # go unscanned: a symlinked directory is refused rather than skipped.
        for d in dirnames:
            if os.path.islink(os.path.join(dirpath, d)):
                links.append(os.path.relpath(os.path.join(dirpath, d), root))
        for name in sorted(filenames):
            if name.lower() == "cargo.toml":
                yield os.path.join(dirpath, name)


def main():
    if len(sys.argv) != 2:
        print("usage: overrides.py ROOT", file=sys.stderr)
        return 2
    root = os.path.abspath(sys.argv[1])
    scanned = 0
    refused = 0
    links = []
    unreadable = []
    paths = sorted(manifests(root, links, unreadable))
    for rel, why in sorted(unreadable):
        print(f"REFUSED: {rel} cannot be read ({why}); the [patch]/[replace] "
              "check cannot see the manifests it holds (ADR 0021).")
        refused += 1
    for link in sorted(links):
        print(f"REFUSED: {link} is a symlink to a directory; the [patch]/[replace] "
              "check does not follow it and cannot see its manifests (ADR 0021).")
        refused += 1
    for path in paths:
        rel = os.path.relpath(path, root)
        scanned += 1
        try:
            with open(path, "rb") as f:
                data = tomllib.load(f)
        except (OSError, tomllib.TOMLDecodeError) as e:
            print(f"REFUSED: {rel} cannot be parsed as TOML ({e}); "
                  "the [patch]/[replace] check cannot decide (ADR 0021).")
            refused += 1
            continue
        for key in FORBIDDEN:
            if key in data:
                print(f"REFUSED: {rel} has a [{key}] section (ADR 0021). "
                      "[patch] and [replace] can swap in other code; "
                      "an exception needs the maintainer's decision.")
                refused += 1
    if refused:
        print(f"overrides check: FAIL ({refused} refusal(s) in {scanned} manifest(s))")
        return 1
    print(f"overrides check: PASS ({scanned} manifest(s) scanned)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
