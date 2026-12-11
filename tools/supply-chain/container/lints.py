#!/usr/bin/env python3
"""Refuse a workspace member that does not take the workspace lints (ADR 0016).

Usage: cargo metadata --no-deps --format-version 1 | lints.py

`unsafe_code = "deny"` and `clippy::undocumented_unsafe_blocks = "deny"` are set in
`[workspace.lints]`. They reach a crate only if its manifest says
`[lints] workspace = true`. A member without that line, or with a `[lints]` table of
its own, would compile `unsafe` freely, so it is refused before anything is compiled.
The clippy command line (run.sh) adds a second barrier that does not depend on any
manifest.
"""
import json
import sys
import tomllib


def main():
    meta = json.load(sys.stdin)
    refused = 0
    checked = 0
    root = meta["workspace_root"] + "/Cargo.toml"
    try:
        with open(root, "rb") as f:
            workspace_lints = tomllib.load(f).get("workspace", {}).get("lints")
    except (OSError, tomllib.TOMLDecodeError) as e:
        print(f"REFUSED: {root} cannot be read ({e}); the lints check cannot decide.")
        print("lints check: FAIL")
        return 1
    if not workspace_lints:
        # A workspace with no [workspace.lints] has no rule to inherit (the test
        # projects of check-all.sh are like that). The clippy command line still
        # applies the unsafe rules to its crates.
        print("lints check: SKIPPED (the workspace defines no [workspace.lints])")
        return 0
    for pkg in meta.get("packages", []):
        path = pkg["manifest_path"]
        checked += 1
        try:
            with open(path, "rb") as f:
                data = tomllib.load(f)
        except (OSError, tomllib.TOMLDecodeError) as e:
            print(f"REFUSED: {path} cannot be read ({e}); the lints check cannot decide.")
            refused += 1
            continue
        if data.get("lints") != {"workspace": True}:
            print(f"REFUSED: {path} must contain `[lints] workspace = true` and no other "
                  "lint table: without it the workspace rule unsafe_code = \"deny\" and "
                  "clippy::undocumented_unsafe_blocks do not apply to this crate.")
            refused += 1
    if refused:
        print(f"lints check: FAIL ({refused} refusal(s) in {checked} workspace member(s))")
        return 1
    print(f"lints check: PASS ({checked} workspace member(s) take the workspace lints)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
