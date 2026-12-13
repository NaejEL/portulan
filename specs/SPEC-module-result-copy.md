# SPEC — Faster copy of a module's returned value

Status: DELIVERED
Blocking questions: none
Files scope: core/src/module/**, core/tests/module_runtime/**, Cargo.toml
Depends on: SPEC-module-runtime
Priority: 9

## Context

- **SPEC-module-runtime** bounds each script call to a 32 MiB heap and 2 s of the script's own time. The prelude (`core/src/module/prelude.js`, `walk()`) copies the value a module returns into plain data, or refuses it with a reason, inside that same call.
- **Measured** while building SPEC-opnsense-pushed-flows-and-traffic (builder reports, 12 December 2026, test build of `tools/supply-chain/build.sh`): a NetFlow batch of 500 messages, 24 records each (12 000 records), decodes within the bound, but the call ends with `script_timeout`. With the script returning only a count after decoding all 12 000 records, it finishes within the bound. Returned batches of 1 200 and 1 440 records pass; 1 800 and more time out. The cost is the copy: about 40 values per record, one `Object.defineProperty` per key.
- **The maintainer's decision** (12 December 2026): make the core's copy cheaper; the bounds (32 MiB, 2 s) stay unchanged; then build the OPNsense flows spec as written.

## Need

A module that returns 12 000 records of about 40 values each gets its value copied well within the 2 s bound, in the test build, with the same refusals as today.

## Acceptance criteria

- [ ] AC1 — **A large result fits the bound.** Rust test `large_result_is_copied_within_bounds` in `core/tests/module_runtime` passes: a script that builds and returns 12 000 records, each an object holding about 40 strings, numbers and booleans in nested objects and arrays (shaped like a flow record), ends with outcome `ok` and the 12 000 records unchanged, under the unchanged bounds (32 MiB, 2 s), in the build run by `tools/supply-chain/build.sh`. The test also passes with 24 000 records, so the margin is at least twofold.
- [ ] AC2 — **Same refusals.** Every existing test of `core/tests/module_runtime` passes unchanged. A returned value holding a non-finite number, `undefined`, a function, a BigInt, a symbol, a non-plain object (a Promise, a class instance, a Date), more than 64 levels of nesting or a cycle is refused with the same reason as before.
- [ ] AC3 — **Read once.** Rust test `returned_value_read_once` passes: a returned object whose property is a getter that counts its calls and returns a different value each time appears in the output with the first value, and the getter is called exactly once. An array whose length changes while it is read gives the elements read, never an error from the core.
- [ ] AC4 — **Bounds unchanged.** The 32 MiB and 2 s limits of SPEC-module-runtime are unchanged, and the copy still counts within the call's 2 s. `git diff` changes no limit constant.
- [ ] AC5 — **Build.** `tools/supply-chain/build.sh` and `tools/supply-chain/check-all.sh` pass. No new dependency; `Cargo.lock` unchanged.

## Questions

- Q1 — May the change also build the script engine's C code with optimisation in the test build (a `[profile.dev.package.rquickjs-sys]` `opt-level` in `Cargo.toml`), if a cheaper copy in the prelude alone does not meet AC1?
  Default: yes, for `rquickjs-sys` only, and only if the prelude change alone does not meet AC1; the Builder reports the figures with and without it.
  Answer: yes, and wider than the default: `rquickjs-sys`, `rquickjs-core` and `portulan-core` are built with `opt-level = 3` in the test build. Decided by the maintainer on 13 December 2026, given the figures measured in round 3 (rquickjs-sys alone: 24 000 records time out; all three: 24 000 records copied in 0.3 to 0.6 s).

## Out of scope

- Any change to the OPNsense modules (SPEC-opnsense-pushed-flows-and-traffic is built afterwards, unchanged).
- Any change to the limits, or moving work out of the script's counted time.

## Risks

- A copy that skips the per-key define (for example a JSON round trip) can silently drop `undefined` or turn `NaN` into `null`. AC2 guards against this.
- Optimising the C code only in the test build makes the test build faster than before, not faster than the release build; the release build already optimises it.
