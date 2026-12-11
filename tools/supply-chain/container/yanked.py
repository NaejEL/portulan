#!/usr/bin/env python3
"""Block yanked crates among the registry packages of lockfiles (ADR 0021).

Usage: yanked.py [--index-dir DIR] LOCKFILE...

Reads each lockfile, and for every package from crates.io checks the sparse index
entry of its crate: the locked version must be present and not yanked. The index is
https://index.crates.io unless --index-dir gives a directory with the same layout;
only check-all.sh passes that option (a synthetic index for the tests), never the
audited tree and never the environment.

Fail closed: an unreachable index, a crate or a version absent from the index, a
package from another source, or an unreadable lockfile is an error, not a pass.
Only an explicit `"yanked": false` passes: a missing key, null, a string or a number
blocks, and so does an index line that is not a JSON object.
Exit 0 only if every locked registry package is present and not yanked. Exit 3 when
the index says that a locked version is yanked, exit 1 when the check could not decide
(the fetch keeps its cache for 1 and removes it for 3), exit 2 for a usage error. The
last line of the output is the only one that starts with "yanked check:".
"""
import json
import os
import sys
import tomllib
import urllib.error
import urllib.request

CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
INDEX_URL = "https://index.crates.io"
TIMEOUT = 20


MISSING = object()


class Undecided(Exception):
    pass


def index_path(name):
    n = name.lower()
    if len(n) == 1:
        return f"1/{n}"
    if len(n) == 2:
        return f"2/{n}"
    if len(n) == 3:
        return f"3/{n[0]}/{n}"
    return f"{n[0:2]}/{n[2:4]}/{n}"


def read_entry(name, index_dir):
    rel = index_path(name)
    if index_dir is not None:
        try:
            with open(f"{index_dir}/{rel}", encoding="utf-8") as f:
                return f.read()
        except FileNotFoundError:
            raise Undecided(f"no entry for crate {name} in the index")
        except OSError as e:
            raise Undecided(f"cannot reach the index for {name}: {e}")
    try:
        with urllib.request.urlopen(f"{INDEX_URL}/{rel}", timeout=TIMEOUT) as r:
            return r.read().decode("utf-8")
    except urllib.error.HTTPError as e:
        if e.code in (404, 410):
            raise Undecided(f"no entry for crate {name} in the index")
        raise Undecided(f"cannot reach the index for {name}: HTTP {e.code}")
    except (urllib.error.URLError, OSError, ValueError) as e:
        raise Undecided(f"cannot reach the index for {name}: {e}")


def is_yanked(name, version, text):
    found = False
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            entry = json.loads(line)
        except ValueError:
            raise Undecided(f"unreadable index entry for crate {name}")
        if not isinstance(entry, dict):
            raise Undecided(f"unreadable index entry for crate {name}: "
                            "a line is not a JSON object")
        if entry.get("vers") == version:
            found = True
            value = entry.get("yanked", MISSING)
            # Only an explicit false passes. Anything else, including a missing key,
            # null, a string or a number, blocks.
            if value is True:
                return True
            if value is not False:
                shown = "absent" if value is MISSING else json.dumps(value)
                raise Undecided(f"{name} {version}: the 'yanked' value is {shown}, "
                                "expected true or false")
    if not found:
        raise Undecided(f"no entry for version {version} of crate {name} in the index")
    return False


def main():
    args = sys.argv[1:]
    index_dir = None
    if args[:1] == ["--index-dir"]:
        if len(args) < 2:
            print("yanked check: FAIL (--index-dir needs a directory)")
            return 2
        index_dir, args = args[1], args[2:]
    if not args:
        print("yanked check: FAIL (no lockfile given)")
        return 2

    packages = set()
    problems = []
    yanked_found = False
    for lock in args:
        try:
            with open(lock, "rb") as f:
                data = tomllib.load(f)
        except (OSError, tomllib.TOMLDecodeError) as e:
            problems.append(f"cannot read lockfile {lock}: {e}")
            continue
        pkgs = data.get("package", [])
        if not isinstance(pkgs, list) or not all(
                isinstance(p, dict) and isinstance(p.get("name"), str)
                and isinstance(p.get("version"), str) for p in pkgs):
            problems.append(f"malformed lockfile {lock}: 'package' must be a list of "
                            "entries with a name and a version")
            continue
        for p in pkgs:
            source = p.get("source")
            if source is None:
                continue  # path package: nothing in the registry
            if source != CRATES_IO:
                problems.append(f"{p.get('name')} {p.get('version')} comes from {source}, "
                                "which the yanked check cannot decide")
                continue
            packages.add((p["name"], p["version"]))

    if packages and index_dir is not None and not os.path.isdir(index_dir):
        problems.append(f"cannot reach the index: {index_dir} is not a directory")
    else:
        cache = {}
        for name, version in sorted(packages):
            try:
                if name not in cache:
                    cache[name] = read_entry(name, index_dir)
                if is_yanked(name, version, cache[name]):
                    problems.append(f"{name} {version} is yanked")
                    yanked_found = True
            except Undecided as e:
                problems.append(str(e))
                if "cannot reach" in str(e):
                    break  # the index is down: do not repeat the same error per crate

    for p in problems:
        print(f"BLOCKED: {p}")
    if problems:
        print(f"yanked check: FAIL ({len(problems)} problem(s), {len(packages)} registry package(s))")
        # 3: the index positively says that a locked version is yanked. 1: the check
        # could not decide. The fetch keeps its cache for 1 and removes it for 3.
        return 3 if yanked_found else 1
    print(f"yanked check: PASS ({len(packages)} registry package(s) checked)")
    return 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception as e:  # fail closed, with the pass-or-fail line and no traceback
        print(f"BLOCKED: unexpected error: {type(e).__name__}: {e}")
        print("yanked check: FAIL (unexpected error)")
        code = 1
    sys.exit(code)
