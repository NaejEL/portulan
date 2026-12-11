# SPEC — Reference minimal shell executor (base level) and its protocol text
Status: DELIVERED
Blocking questions: none
Files scope: executors/shell/**, docs/protocol/executor-base.md, tools/supply-chain/executor-shell-fetch.sh, tools/supply-chain/executor-shell-bench.sh
Depends on: none
Priority: 3

## Context

- **ADR 0011** (Accepted) calls for "a **minimal executor in shell** for the base level, provided a shell-only executor proves feasible (open question U3)". The base level is mandatory: "run a described collection (run a command, read a file, extract a field) and apply the local policy (ADR 0008)". The protocol is "structured text, no mandatory SDK", and "**The written specification is authoritative.**" A test bench "examines an executor from the outside" and "also tests **refusals**". Consequences: "The specification must be complete enough to write an executor without reading any Portulan code."
- **ADR 0008** (Accepted): "The core never sends shell. It sends only an **action name and typed parameters**." Trust comes from "the operating system bounding the executor": the executor runs under a dedicated unprivileged account. The local policy is generated, and the user never edits it. Every action is logged on the core and on the target, and "The target-side log **rotates** so that it never exhausts the storage of small devices."
- **ADR 0017** (Accepted): the core sends only a collection name and typed parameters. The local policy maps each name to "a command given as an argument list, a file to read, a field to extract". An unknown name is refused.
- **ADR 0025** (Accepted): "What reaches a target is JSON". Executors have a mandatory base (named collection, file read, simple extraction) and then independent capabilities. Extraction uses "four minimal extractors on the executor (whole output, line, field, key=value)". "The text rules (line endings, invalid bytes) are written in the contract."
- **ADR 0029** (Accepted): "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router."
- **ADR 0013 / 0016** (Accepted): network fetching is a separate step from offline work. Images are pinned by digest. Builds use Docker with `--network none`.
- **Prototype** `prototypes/shell-executor/` (the README calls it "Throwaway evidence … It decides nothing"):
  - `executor.sh` is 432 lines of POSIX sh plus awk. It has a stream mode and a `--once` mode, `hello` and `collect`, `run` (argv) and `read_file` (with glob, at most 64 files), and the extractors `whole`, `line`, `field` and `key_value`.
  - Parameters are typed `integer` or `string` with a pattern. Refusal and error codes are constants. It fails closed on a bad policy. Output is capped, escaped and UTF-8 checked. It writes a rotating JSON-lines log.
  - Its strict JSON parser is about 70 lines of awk. There are also optional `jq` and `jsonfilter` backends, which the README calls "weaker validators" (they accept duplicate keys and drop `\u0000`).
  - The README reports results on five labels (busybox 81, openwrt 151, dash 81, dash-jq 158, ash-jq 158 pass, 0 fail), and every response was checked on the host by `tests/verify.py`.
  - Known limits (README "What does not work"):
    1. no real hardware or Dropbear;
    2. stream-mode input is not bounded;
    3. `timeout(1)` is missing from the OpenWrt 23.05.5 rootfs, and where it exists it kills only the direct child (exit 143 on BusyBox, 124 on coreutils);
    4. text normalisation rules;
    5. no control characters in policy values;
    6. object keys limited to `[A-Za-z0-9_-]+`;
    7. not implemented: actions, scripts, http, streams, signatures, grants, size negotiation, sub-second durations (`duration_ms` is `null`); log write failures are ignored.
  - In the prototype the timeout tests are skipped when `timeout(1)` is absent (`tests/run-tests.sh` l. 211–222), so deadlines were never tested on OpenWrt.
  - Bugs found by reading:
    - with a glob, `truncated` reflects only the last file read, because `finish_raw` overwrites `TRUNC` (`executor.sh` l. 310–314, 354–360);
    - the 64-file cap stops silently (l. 356);
    - `read_file` collections report `"exit_code":0` although no process ran (l. 341, 388).
- **The prototype is not in git.** `prototypes/` is excluded through `.git/info/exclude`, so a fresh clone or worktree does not contain it (Q13).
- **Wire profile status.** The base wire profile is decided by **ADR 0036 (Accepted, 10 December 2026)**: newline-delimited JSON; the message frame; the strict JSON profile; the 64 KiB request floor; `refused` and `error` as two answer types, with their codes; the `hello` body; the `collect` request and the `collected` fields `items`, `exit_code`, `truncated`, `timed_out`, `started_at`, `duration_ms`; the text rules (U+FFFD, U+0001 for NUL, lines split on LF only with CR kept, `whole` ending with exactly one LF); a mode with one request per session and no opening `hello`; the deadline enforced by the executor with the core as backstop. The ADR was drafted from this spec and put to the maintainer, who accepted all seven choices ("Oui, tout"). Where this spec and the ADR differ, the ADR wins. What the ADR does not fix stays a choice of this spec: the policy file format, the limit names and default values, `exit_code: null` for a file read, the 64-file bound of a glob (Q4, Q8).
- The `docs/protocol/` and `executors/` directories do not exist yet. `docs/open-questions.md` keeps U3 (shell feasibility) and U4 (Dropbear options) as Unverified.
- **One protocol text for every executor.** `docs/protocol/executor-base.md`, written by this spec, is the only statement of the base wire profile. SPEC-http-executor depends on this spec and refers to that document instead of restating it.
- **ADR 0025 names what an executor declares "capabilities"** (a mandatory base, then independent capabilities). The prototype's `hello` calls that list `levels`. This spec renames it `capabilities`, and SPEC-module-runtime uses the same words (`base`, `http`) in a manifest.
- **ADR 0028's untrusted-text envelope is not applied by an executor.** SPEC-core-model-and-collector-output and SPEC-module-runtime place it in the core, where the module runtime wraps every string. This spec calls the outer object of a protocol message the "message frame", so that "envelope" keeps one meaning.
- **ADR 0032** lets a module script request further collections through the host. Nothing changes here: the executor still receives one `collect` request per collection, with a name and typed parameters. The same ADR keeps "no language is imposed" for executors and for the part of a module that runs on a target.
- **ADR 0037 and ADR 0038 (Accepted)** change nothing here: they concern HTTP request methods, the certificate of internet destinations, and what collectors read.

## Scope

1. **`executors/shell/executor.sh`**: the reference minimal shell executor. It is the prototype promoted, with the deviations this spec lists, and offers only the base level:
   - `hello` and `collect`;
   - collections resolved by name against a local JSON policy;
   - `run` with an argv array and `read_file` with an optional glob;
   - the extractors `whole`, `line`, `field` and `key_value`;
   - typed parameters (`integer`, and `string` with a pattern);
   - constant refusal and error messages;
   - fail-closed when the policy is missing or invalid;
   - output capped, escaped and UTF-8 validated;
   - a rotating target-side log;
   - stream mode, plus a one-request-per-session mode with bounded input;
   - a per-step deadline that does not depend on `timeout(1)`.
2. **The wire profile** (ADR 0036): newline-delimited JSON, strict JSON, an `error` message type distinct from `refused`, and the result fields `exit_code`, `truncated` and `timed_out`.
3. **`executors/shell/policy.example.json`** and **`executors/shell/README.md`**: usage, required tools, known limits.
4. **The test bench** in `executors/shell/tests/`. It mirrors the prototype's matrix (busybox, openwrt, dash, dash-jq, ash-jq), with images pinned by digest, run through Docker with `--network none`. It has:
   - a separate network fetch step, `executors/shell/tests/fetch.sh`;
   - one offline entry point, `executors/shell/tests/run.sh`;
   - a host-side strict verifier;
   - two wrappers, `tools/supply-chain/executor-shell-fetch.sh` and `tools/supply-chain/executor-shell-bench.sh`. Each only changes to the repository root and runs the script it is named after, passing its arguments and its exit code.
5. **`docs/protocol/executor-base.md`**: the written protocol for the base level that the executor implements, with numbered rules that the bench covers.

## Wire and policy shapes

These shapes are part of this spec. They are written out so that the Builder needs nothing outside the repository (Q13). The keys of the frame and of the bodies are ADR 0036's; the keys of the policy are this spec's proposal, taken from the prototype.

- **A `collect` request.** `params` may be absent when the capability declares none.

  ```json
  {"v":"0.1","id":"c-1","type":"collect","re":null,"body":{"collection":"example_linux/hostname","params":{"n":"42"}}}
  ```

- **The name of a collection** is the policy's capability `name`, compared as a whole string. On the wire the core sends `<module>/<collection>` (SPEC-module-runtime Q27). A name must match `[A-Za-z0-9._:/_-]{1,128}`; a name that is not a JSON string or does not match is `protocol.malformed`, and a matching name that names no capability of the policy is `policy.action_not_permitted` (AC17). The underscore is in the set because module and collection names use it (`linux_host/os_release`); the prototype's set did not have it.
- **Parameters.** Each value travels as a JSON string.
  - An `integer` is 1 to 9 ASCII digits. Anything else, a JSON number included, is `policy.param_invalid`.
  - A `string` is at most 256 bytes and must match the capability's `pattern` as a whole. A value containing LF, CR or NUL is refused before any matching. The pattern is a POSIX extended regular expression (the dialect of `grep -E`), limited to literals, bracket expressions, `.`, `*`, `+`, `?`, `{m,n}`, `|` and groups, so that every component can check it the same way.
  - A parameter the capability does not declare is `policy.param_invalid`. Unknown keys elsewhere in a message are ignored (ADR 0036 point 4).
- **The answers.** `re` is the `id` of the request.

  ```json
  {"v":"0.1","id":"r-1","type":"collected","re":"c-1","body":{"items":[{"value":"host1","path":"/proc/sys/kernel/hostname"}],"exit_code":null,"truncated":false,"timed_out":false,"started_at":"2026-12-09T08:00:00Z","duration_ms":null}}
  {"v":"0.1","id":"r-2","type":"refused","re":"c-2","body":{"code":"policy.param_invalid","message":"parameter refused"}}
  {"v":"0.1","id":"r-3","type":"error","re":"c-3","body":{"code":"executor.policy_unavailable","message":"policy unavailable"}}
  ```

  `message` is a constant per code. The `id` of an answer is the executor's own choice within ADR 0036's pattern.
- **A policy.**

  ```json
  {
    "policy_version": "0.1",
    "generated_at": "2026-12-09T08:00:00Z",
    "posture": "observation_only",
    "limits": { "max_output_bytes": 65536, "timeout_s": 5 },
    "log": { "path": "/var/log/portulan/executor.log", "max_bytes": 65536, "keep": 2 },
    "capabilities": [
      { "name": "example_linux/hostname", "kind": "collect",
        "steps": [ { "read_file": "/proc/sys/kernel/hostname" }, { "extract": { "kind": "line", "n": 1 } } ] },
      { "name": "example_linux/meminfo", "kind": "collect",
        "steps": [ { "read_file": "/proc/meminfo" }, { "extract": { "kind": "key_value", "separator": ":", "key": "MemTotal" } } ] },
      { "name": "example_linux/df", "kind": "collect",
        "steps": [ { "run": ["df", "-P", "-k"] }, { "extract": { "kind": "field", "separator": "whitespace", "skip_lines": 1, "n": 6 } } ] },
      { "name": "example_linux/echo", "kind": "collect",
        "params": [ { "name": "msg", "type": "string", "pattern": "[A-Za-z0-9 ._]{1,32}" }, { "name": "n", "type": "integer" } ],
        "steps": [ { "run": ["printf", "%s %s\\n", { "param": "msg" }, { "param": "n" }] } ] }
    ]
  }
  ```

  A parameter is used only as one whole element of a `run` argument list, written `{ "param": "<name>" }`. A `read_file` step may carry `"glob": true`. The extractor kinds are `whole`, `line` (`n`), `field` (`separator`, `skip_lines`, `n`) and `key_value` (`separator`, `key`). The top-level keys are exactly those of the example, and a capability has exactly `name`, `kind`, `params` (optional) and `steps`. Any other key makes the policy invalid (ADR 0036 point 4).
- **Options.** `--policy <path>` (default `/etc/portulan/policy.json`), `--log <path>` (overrides the policy's `log.path`), `--max-request <bytes>` (default 65536, never below it), `--once` (one request is the whole of stdin, one answer). The names of the other options, if any, are the Builder's and are documented in the README.

## Acceptance criteria

**Commands.** Fetch (network, once): `bash tools/supply-chain/executor-shell-fetch.sh`, which runs `executors/shell/tests/fetch.sh`. Acceptance (offline): `bash tools/supply-chain/executor-shell-bench.sh`, which runs `executors/shell/tests/run.sh`. The wrappers exist because a Builder that runs unattended is allowed to run only `bash tools/supply-chain/*`, `docker` and `git`: it cannot start a script under `executors/` directly. Unless stated otherwise:

- each criterion tagged **[bench]** has at least one check in the suite whose name starts with `SH-AC<n>`;
- that check must print `PASS` on **every** label: busybox, openwrt, dash, dash-jq and ash-jq;
- "nothing executed" means that no `collected` answer appears for that request and that the marker file `PWN` is absent from the work directory.

**Entry points and isolation**

- [ ] AC1 — **Fetch step.** `executors/shell/tests/fetch.sh` is the only script under `executors/shell/` that uses the network.
  - It pulls each base image listed in `executors/shell/tests/images.env` as `<name>@sha256:<64 hex>`.
  - It builds the two derived images (dash-jq, ash-jq) `FROM` those digest references.
  - On a host with Docker and network it exits 0, and a second run also exits 0.
  - `images.env` holds exactly these four references, which the prototype used (resolved on 9 December 2026). If the Builder changes one, its report says why.
    - `busybox@sha256:a7dbc319b1438115a207e11930dc4bb3e643dcb3ec0bdd694bb36cd8fad289ec`
    - `openwrt/rootfs@sha256:a44cce5d8f3619e30b0b7cf74e236d4e62cb3bf118953f57e044dc684d7cfc36`
    - `node@sha256:be979e5523c76fa4d5ca4ebd3099078f220aa47ec39c48ad5b5df9314debd6eb` (Debian 12 slim, the dash base)
    - `alpine@sha256:4b7ce07002c69e8f3d704a9c5d6fd3053be500b7f1c69fc0d80990c2ad8dd412`
- [ ] AC2 — **Single offline entry point.** `executors/shell/tests/run.sh`:
  - with no argument, runs the five labels in order;
  - prints one line `PASS <label>` or `FAIL <label>` per label, then `run: PASS` or `run: FAIL`;
  - exits 0 only if every label passes;
  - with label arguments, runs only those labels;
  - with an unknown label, exits non-zero before starting any container.
- [ ] AC3 — **No network at run time.**
  - Every `docker run` in `run.sh` carries `--network none` and `--pull never`.
  - `run.sh` contains none of `docker pull`, `docker build`, `curl` or `wget` (checked with `grep`).
  - After `docker image rm` of the dash-jq image, `run.sh dash-jq` exits non-zero. Its output names the missing image and the fetch command, and no pull happens.
- [ ] AC4 — **Container confinement, as in the prototype.**
  - Each container runs with `--user 1000:1000 --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m --pids-limit 256`.
  - The only mount is `executors/shell/`, read-only.
  - [bench] Inside the container, `id -u` prints `1000`, and writing a file under the mount fails.
- [ ] AC5 — **Host-side strict verification.** `run.sh` passes every response line and every log line of every label to a host verifier under `executors/shell/tests/`, run with `python3 -I`.
  - A label fails if any line is invalid UTF-8, contains a raw control character, has a duplicate key, uses `NaN`/`Infinity`, or does not parse as JSON.
  - The verifier also checks the exact decoded values of AC20 and AC24.

**Executor shape**

- [ ] AC6 — **POSIX sh, no eval, no JSON helper tool.**
  - `executors/shell/executor.sh` starts with `#!/bin/sh`.
  - `grep -nwE 'eval|jq|jsonfilter' executors/shell/executor.sh` prints nothing.
  - The script sets `LC_ALL=C` and a fixed `PATH`.
  - The suite has no backend-dependent expectation: `grep -n LENIENT executors/shell/tests/*` prints nothing (Q1).
- [ ] AC7 — **Configuration not taken from the environment (Q2).**
  - The policy path, the log path override and the request cap are set only by command-line options, which `README.md` documents.
  - [bench] With `PORTULAN_POLICY` set to a valid policy and no policy option, a `hello` reports the state of the default path, not the one in the variable.

**Wire profile**

- [ ] AC8 — **Stream framing.** [bench]
  - In stream mode the first output line is a `hello` with `"re":null`.
  - Every input line, blank or garbage lines included, gets exactly one response line.
  - At end of input the executor exits 0.
- [ ] AC9 — **Message frame.** [bench, plus the verifier]
  - Every response is one object with exactly the keys `v`, `id`, `type`, `re` and `body`.
  - `v` is `"0.1"`, and `id` is unique within the session.
  - `type` is one of `hello`, `collected`, `refused` or `error`.
  - `re` is the request `id`, or `null` when no valid `id` could be read.
- [ ] AC10 — **Strict JSON profile.** [bench] Each case below gets `refused` / `protocol.malformed`, nothing is executed, and the next valid request on the same session is served:
  - a duplicate key (top level, and inside `body`);
  - two objects on one line;
  - trailing data after the object;
  - a trailing comma;
  - a bad literal (`tru`);
  - `\u0000` in a string;
  - an escaped newline in `id`;
  - nesting deeper than 20;
  - a 2000-level nesting;
  - a key outside `[A-Za-z0-9_-]` (non-ASCII key);
  - a top-level array;
  - a top-level string;
  - a raw newline that splits one request (two `malformed` answers);
  - a binary garbage line.
- [ ] AC11 — **Unknown well-formed keys are ignored.** [bench] A valid request with extra keys (including non-ASCII values and `__proto__`) is served.
- [ ] AC12 — **`id` rules.** [bench]
  - An `id` outside `[A-Za-z0-9._:/-]` or longer than 64 bytes is answered `protocol.malformed` with `"re":null`. Cases: `$(…)`, and a 200-character id.
  - No request data other than a valid `id` ever appears in a response.
- [ ] AC13 — **Size.** [bench]
  - A request over 65 536 bytes (an `id` of 100 KB, or a 1.5 MB line) gets `protocol.too_large`, and the next request is served.
  - In one-request mode, 3 MB on stdin gives exactly one `protocol.too_large` line.
- [ ] AC14 — **Version and type.** [bench]
  - `v` other than `"0.1"` gives `protocol.unsupported_version`.
  - `type` `act`, `script`, `http` or `stream` gives `protocol.unsupported_capability`.
  - An unknown `type` gives `protocol.malformed`.
  - A `hello` request gets a `hello` answer with `re` set.
- [ ] AC15 — **hello body.** [bench] It contains:
  - `executor.name` `"portulan-executor-sh"`, `executor.version`, and `executor.implementation` `"posix-sh"`;
  - `contract_versions` `["0.1"]` and `capabilities` `["base"]` (ADR 0025);
  - `posture` (taken from the policy, otherwise `null`);
  - `policy.state` set to `ok`, `missing` or `invalid`;
  - `policy.digest` set to `"sha256:<64 hex>"` when `sha256sum` exists, otherwise `null`;
  - `platform.os` and `platform.arch`.
- [ ] AC16 — **One-request mode.** [bench]
  - With the one-request option, one valid `collect` on stdin gives exactly one output line, the `collected` answer, with no `hello` (Q5), and exit 0.
  - stdin is read with a bound of cap + 1 bytes.

**Policy and collections**

- [ ] AC17 — **Name resolution.** [bench] Nothing is executed in any of these cases:
  - an unknown collection gives `policy.action_not_permitted`;
  - the name of a capability whose `kind` is not `collect` gives `policy.action_not_permitted`;
  - `../../etc/passwd` gives `policy.action_not_permitted`;
  - a name containing `;` or a backtick gives `protocol.malformed`.
- [ ] AC18 — **`read_file`.** [bench]
  - A plain file with `line` n=1 gives `[{"path":"<file>","value":"line one"}]`.
  - A glob gives one item per matching regular file (`alpha` and `beta`), and a non-matching `c.dat` is absent.
  - A glob that matches nothing gives `"items":[]`.
- [ ] AC19 — **`run` without a shell.** [bench]
  - The parameter `$(touch PWN) ; \`touch PWN\` | "' \ * ?` comes back literally, with a final newline, from `printf '%s\n'`, and `PWN` is never created.
  - A `*` parameter is not expanded.
  - The child's stdin is `/dev/null`: a `cat` step does not swallow the next request.
  - The child's stderr does not appear in the answer.
  - Command output that is itself a JSON request is returned as data and never answered as a request.
- [ ] AC20 — **Extractors and text rules.** [bench, plus the verifier, which checks the exact decoded values]
  - `whole` of `line one\nMemTotal:   123 kB\nline three\n` returns that text unchanged.
  - `key_value` with separator `:` and key `MemTotal` returns `123 kB`.
  - `field` whitespace n=2 on `a b c\nd e f\n` returns `b` then `e`.
  - `field` and `line` honour `skip_lines`.
  - `whole` always ends with exactly one LF, added if missing (`no newline at end` → `no newline at end\n`).
  - `line`, `field` and `key_value` return values without a LF.
  - NUL becomes U+0001 (`a\0b\n` → `a\u0001b\n`).
  - Each invalid UTF-8 byte becomes one U+FFFD (`ok\377\376\303(\342\202end\n` → `ok���(��end\n`).
  - Valid UTF-8, including a 4-byte character, is preserved (`café € 😀\n`).
  - The control bytes 0x01, 0x07, 0x08, 0x0C, CR, TAB, 0x1F and 0x7F, plus `"` and `\`, round-trip exactly.
  - All bytes 1–255 round-trip, with bytes ≥ 128 as U+FFFD and a final LF.
  - CR is kept (Q11).
- [ ] AC21 — **Typed parameters.** [bench] Each case gives `policy.param_invalid`, and nothing is executed:
  - a string that fails its pattern (`a;b`);
  - a missing parameter;
  - a leading `-`;
  - a non-ASCII value against an ASCII pattern;
  - a value longer than 256 bytes (300 characters);
  - an integer with a non-digit (`12x`);
  - an integer of 10 digits;
  - a JSON number (`-1`);
  - a `string` parameter whose policy declaration has no pattern.

  A valid value (`ok`, `42`) is served.
- [ ] AC22 — **Result fields.** [bench] Every `collected` body has `items`, `exit_code`, `truncated`, `timed_out`, `started_at` and `duration_ms`:
  - `started_at` matches `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`;
  - `duration_ms` is an integer or `null`;
  - for a `run` step, `exit_code` is the command's exit status (`3` for `echo out; exit 3`, `127` for a missing command);
  - for a `read_file` step, `exit_code` is `null` (Q4);
  - `timed_out` is `false` unless AC24 applies.
- [ ] AC23 — **Output cap.** [bench] With `limits.max_output_bytes` = 4096:
  - 2 MB of command output gives a value of at most 4097 decoded characters, `"truncated":true`, and a whole answer under 20 000 bytes;
  - endless output is capped, and the session goes on;
  - a file larger than the cap gives `"truncated":true`;
  - a glob that matches files under the cap and one over it gives `"truncated":true`, whatever their order (prototype bug fixed);
  - a glob that matches more than 64 files gives at most 64 items and `"truncated":true` (Q4).
- [ ] AC24 — **Deadline without `timeout(1)`.** [bench] On every label, including openwrt where `timeout(1)` is absent, with `limits.timeout_s` = 2:
  - a `run: ["sleep","30"]` step is answered within 5 s (measured with `date +%s` around the request), with `"timed_out":true` and `"exit_code":null` (Q3), and the next request is served;
  - endless output under the deadline is capped (AC23);
  - for a command whose grandchild keeps the output open (`sleep 6`), the suite prints an `INFO` line with the elapsed time, and the session answers that request and the next one within 10 s.
  - The check also prints, as `INFO`, whether `timeout(1)` exists on the label.
- [ ] AC25 — **Fail-closed.** [bench] In each case below, `hello` is still answered with `policy.state` `missing` or `invalid`, every `collect` gets `error` / `executor.policy_unavailable`, and nothing is collected:
  - the policy is missing;
  - the policy is empty;
  - the policy is not JSON;
  - `policy_version` is not `"0.1"`;
  - the policy has a duplicate key;
  - the policy has a key that the policy shape does not have (ADR 0036 point 4: unknown keys are "rejected in a policy");
  - the policy is unreadable (non-root).
- [ ] AC26 — **Unsafe capability.** [bench]
  - A capability whose argv holds a decoded control character or a `\u` escape above ASCII gives `error` / `executor.policy_invalid`. So does a capability with an unknown extractor kind, an empty command, or a glob path containing whitespace.
  - Other capabilities of the same policy are still served.
- [ ] AC27 — **Target-side log.** [bench]
  - The log path comes from the policy's `log.path`. Each request (served, refused or errored) appends one JSON line with exactly the keys `at`, `id`, `capability`, `outcome` (`ok`, `refused` or `error`) and `code`.
  - Parameter values are never written to the log (Q10).
  - With `max_bytes` 600 and `keep` 2:
    - after 31 requests there are 2 or 3 log files, together under 2200 bytes;
    - after 200 requests there are never more than `keep` + 1 files;
    - the refusal of `unknown/x` is in the log.
  - Every log line passes the verifier (AC5).

**Protocol text**

- [ ] AC28 — **`docs/protocol/executor-base.md` exists, in English, with these sections:**
  - status and sources;
  - terms, each with its source in the order of ADR 0010: JSON from RFC 8259, UTF-8 from RFC 3629, timestamps from RFC 3339, "newline-delimited JSON" as open-source usage, and Portulan terms flagged;
  - transport independence and framing (stream mode and one-request mode);
  - the message frame (`v`, `id`, `type`, `re`, `body`);
  - the strict JSON profile;
  - each message type (`hello`, `collect`, `collected`, `refused`, `error`);
  - the order in which a request is checked (size, JSON, `id`, version, type, policy state, name, parameters);
  - the closed table of codes, split between refusals (the policy's decision) and errors (the executor cannot apply a policy);
  - the policy format: keys, `policy_version`, `generated_at`, `posture`, `capabilities`, `params`, `steps`, `limits`, `log`, and defaults;
  - steps, extractors and the text rules of AC20, including line endings;
  - typed parameters;
  - limits and truncation;
  - deadlines: the executor's per-step deadline, its limit on grandchildren, and the core closing the session;
  - logging and rotation;
  - fail-closed;
  - security properties: argv only, no shell, only `id` echoed, values are untrusted text that the core wraps (ADR 0028);
  - conformance.
- [ ] AC29 — **Numbered, covered rules.**
  - Every normative statement in the document has an ID `EB-<n>`.
  - Each suite check names the IDs it covers.
  - `run.sh` lists, per label, the IDs that no passing check covers, and fails the label if the list holds any ID not marked `(not testable in containers)` in the document.
  - The marked IDs include at least: real hardware speed, Dropbear forced command, and the unbounded stream-mode read.
- [ ] AC30 — **Examples are valid.** `run.sh` extracts every fenced `json` block of the document and checks it with the strict verifier, and the run fails if one does not parse. The document has at least one example each of `hello`, `collect`, `collected`, `refused` and `error`, and one policy.
- [ ] AC31 — **No claim of a decision.**
  - The document cites the Accepted ADRs it rests on (0008, 0011, 0017, 0025, 0029, 0036).
  - It cites ADR 0036 for every rule that ADR fixes, and marks every rule that no Accepted ADR backs as a choice of this specification (Q6).
  - It does not state that U3 or U4 is settled.

**Package and hygiene**

- [ ] AC32 — **README and example.**
  - `executors/shell/README.md` gives the command-line options, the required tools (`sh`, `awk`, `tr`, `head -c`, `wc -c`, `cat`, `grep -E`, `mktemp -d`, `date -u`, `uname`, `printf`, `mv`, `rm`, plus whatever the deadline mechanism needs), the optional ones (`sha256sum`, `timeout`), the fetch and run commands, and the known limits: unbounded stream input, grandchildren and deadlines, untested on real hardware or Dropbear, volatile `/var/log` on some targets.
  - `executors/shell/policy.example.json` uses only generic examples (ADR 0001).
  - [bench] Check `SH-AC32`: in each container, the executor started with `--policy` on `executors/shell/policy.example.json` and fed the README's example request for a hostname collection answers `collected`.
- [ ] AC33 — **Scope.**
  - `git diff --name-only <base>` lists only paths matching the Files scope.
  - Nothing changes under `docs/adr/`, `docs/open-questions.md`, `docs/glossary.md`, `docs/drafts/`, `CLAUDE.md`, `README.md`, `Cargo.toml`, `Cargo.lock`, `core/`, or `tools/` other than the two wrappers of the Files scope.
- [ ] AC34 — **Committed.** At hand-back, `git status --porcelain` in the Builder's worktree is empty, and HEAD of its `factory/<slug>` branch contains all changes.

## Out of scope

- The `scripts`, `actions`, `http` and `streams` capabilities, and `policy.posture` handling beyond refusing `act` as unsupported.
- Policy signatures, the policy integrity check beyond the digest in `hello`, privilege grants (sudo rules), message size negotiation, and `executor.busy`.
- The enrolment command, the `authorized_keys` forced command, Dropbear behaviour, and the dedicated account kept across upgrades (ADR 0029: "subject to a live test on a real router").
- Generating the policy on the core side, the manifest format (ADR 0022), the core's own session deadline, and the reference Rust executor.
- Any test on real hardware. Settling U3 or U4: that is the maintainer's review.
- Writing ADRs, or editing `docs/open-questions.md`, `docs/glossary.md`, `docs/drafts/`, `README.md` or `CLAUDE.md` (Q6, Q8, Q14).
- Changes to `prototypes/`, which stays the untracked evidence.
- CI integration.

## Risks

- **Unbounded stream-mode read.** `read -r` buffers a whole line (prototype item 2). A huge line can exhaust memory. Only one-request mode, or an OS memory limit on the account, bounds it, and `ulimit -v` was never tested.
- **Deadline mechanism in plain sh.** A background watchdog that kills a PID can hit a reused PID if the child has already exited. POSIX sh cannot kill a process group, so a grandchild that keeps the output open still delays the answer (AC24 only reports it). Timing checks have a resolution of one second.
- **Real targets are unknown.** On x86 each request cost about 30 ms and dozens of forks. The cost on a MIPS or ARM router, its memory use, and the behaviour of Dropbear are unmeasured (U3, U4).
- **The derived jq images are not fully pinned.** Their bases are pinned by digest, but `apt`/`apk` resolve jq at fetch time, and the dash base is a `node` image, not a plain Debian one (Q9).
- **Two texts for one profile.** ADR 0036 decides the profile and `docs/protocol/executor-base.md` writes it out in full. If the document drifts from the ADR, the ADR wins and the document and the executor change together (AC31).
- **Policy patterns go to `grep -E`.** A pathological pattern can be slow; this was not analysed in the prototype. The policy generator is trusted for argv, paths and patterns.
- **Policy file permissions are not checked.** The executor trusts the OS. If the policy is writable by the executor's own account, the bound disappears (Q15).
- **Log loss.** A log write failure is silent (Q10). On OpenWrt `/var/log` is usually in RAM (general knowledge, UNVERIFIED), which is contract question C5.23.
- **Prototype access.** The prototype is excluded through `.git/info/exclude`, so a Builder in a fresh worktree does not see it (Q13).
- **Docker.** Rootful Docker gives root-equivalent power to whoever controls its socket (ADR 0016). The verifier needs `python3` on the host.

## Open questions

- Q1 — Keep the prototype's `jq` and `jsonfilter` backends? Options:
  - (a) awk parser only;
  - (b) keep all three behind an option;
  - (c) awk by default, the others for diagnosis only.

  Default: (a). The prototype README shows that `jq` and `jsonfilter` accept duplicate keys and drop `\u0000`, which is the parser differential a strict profile exists to prevent, and awk is mandatory anyway. The dash-jq, ash-jq and openwrt labels are kept, to show that the presence of those tools changes nothing.
  Answer: (a). The prototype README shows that `jq` and `jsonfilter` accept duplicate keys and drop `\u0000`, which is the parser differential a strict profile exists to prevent, and awk is mandatory anyway. The dash-jq, ash-jq and openwrt labels are kept, to show that the presence of those tools changes nothing. (default applied automatically)
- Q2 — How does the executor receive its configuration (policy path, log path override, request cap)? Options:
  - (a) `PORTULAN_*` environment variables, as in the prototype;
  - (b) command-line options, fixed by the forced command, with the environment ignored;
  - (c) both.

  Default: (b). ADR 0008 says "the target decides". Whether an SSH server passes client-sent variables to a forced command is UNVERIFIED for Dropbear, and an option fixed in the target's own configuration cannot be changed by the session.
  Answer: (b). ADR 0008 says "the target decides". Whether an SSH server passes client-sent variables to a forced command is UNVERIFIED for Dropbear, and an option fixed in the target's own configuration cannot be changed by the session. (default applied automatically)
- Q3 — *(Option (a) is decided by ADR 0036, point 10 and its deadline choice; the values below remain this spec's.)* Deadline semantics, given that `timeout(1)` may be missing. Options:
  - (a) the executor enforces the per-step deadline on the direct child by its own means on every target, reports `timed_out:true` with `exit_code:null`, and the protocol states that grandchildren are covered only by the core closing the session;
  - (b) use `timeout(1)` where present, declare "cannot enforce" in `hello` otherwise;
  - (c) rely only on the core.

  Default: (a). The OpenWrt root filesystem tested has no `timeout(1)`, and OpenWrt is a first-version target (ADR 0014, ADR 0029), so a deadline that depends on it would not hold there. Draft §11 item 8 (a) already has "the core enforces a deadline by closing the session". `exit_code` is `null` because the prototype saw 124 or 143 depending on the image, so the value would depend on the tool. An absent `limits.timeout_s` means 10 s, as in the prototype.
  Answer: (a). The OpenWrt root filesystem tested has no `timeout(1)`, and OpenWrt is a first-version target (ADR 0014, ADR 0029), so a deadline that depends on it would not hold there. Draft §11 item 8 (a) already has "the core enforces a deadline by closing the session". `exit_code` is `null` because the prototype saw 124 or 143 depending on the image, so the value would depend on the tool. An absent `limits.timeout_s` means 10 s, as in the prototype. (default applied automatically)
- Q4 — Result fields for `read_file`, and truncation across a glob. Options:
  - (a) `exit_code:null` for `read_file`; `truncated:true` if any file was cut or more than 64 files matched;
  - (b) keep the prototype (`exit_code:0`; `truncated` from the last file only; silent stop at 64 files).

  Default: (a). No process runs for a file read. The prototype's `truncated` is a bug (`executor.sh` l. 310–314, 354–360). A silent stop at 64 files would make a partial result look complete, which ADR 0002 forbids in spirit ("never confused with 'nothing to report'").
  Answer: (a). No process runs for a file read. The prototype's `truncated` is a bug (`executor.sh` l. 310–314, 354–360). A silent stop at 64 files would make a partial result look complete, which ADR 0002 forbids in spirit ("never confused with 'nothing to report'"). (default applied automatically)
- Q5 — *(Answered by ADR 0036: the profile allows one request, one answer, no opening `hello`.)* Does one-request mode send a `hello` first? Options: (a) no, exactly one answer line, as in the prototype; (b) `hello`, then the answer.

  Default: (a). It mirrors the prototype. A core that wants the `hello` sends `hello` as the single request.
  Answer: (a). It mirrors the prototype. A core that wants the `hello` sends `hello` as the single request. (default applied automatically)
- Q6 — How do the wire-profile rules that no ADR recorded become decisions? *(Answered: the maintainer asked for an ADR first, then accepted ADR 0036 with all seven of its choices on 10 December 2026.)* Consequences kept in this spec:
  Answer: the maintainer asked for an ADR first, then accepted ADR 0036 with all seven of its choices on 10 December 2026.
  - `docs/protocol/executor-base.md` cites ADR 0036 for the rules it backs: the framing, the frame, the strict profile, the two answer types and their codes, the `hello` and `collected` bodies, the text rules, the deadlines and the 64 KiB floor.
  - A rule that neither ADR 0036 nor another Accepted ADR backs is marked as a choice of this specification (AC31).
  - The Builder never touches `docs/adr/`.
- Q7 — *(Answered by SPEC-core-model-and-collector-output and SPEC-module-runtime: the executor does not emit the ADR 0028 envelope. The protocol text states that every `value` and `path` is untrusted text, and the module runtime in the core wraps it.)*
  Answer: given by SPEC-core-model-and-collector-output and SPEC-module-runtime: the executor does not emit the ADR 0028 envelope. The protocol text states that every `value` and `path` is untrusted text, and the module runtime in the core wraps it.
- Q8 — The names the prototype invented: `limits.max_output_bytes`, `limits.timeout_s`, `log.path` / `max_bytes` / `keep`, `policy.state`, `executor.policy_unavailable`, `executor.policy_invalid`. Options: (a) keep them, flag them as Portulan terms in the document, and leave the glossary to the main session; (b) rename them now. (`levels` is renamed `capabilities`: ADR 0025 already gives the word.)

  Default: (a). Renaming without a source would only invent other names. The prototype README (l. 105) says they are not contract text yet. ADR 0010 requires them to be flagged, which the document does.
  Answer: (a). Renaming without a source would only invent other names. The prototype README (l. 105) says they are not contract text yet. ADR 0010 requires them to be flagged, which the document does. (default applied automatically)
- Q9 — The derived jq images install jq through `apt` or `apk` at fetch time. Options: (a) keep the prototype's recipe, run in the fetch step only, and print the installed jq version; (b) also pin the package version, accepting that the fetch fails when the mirror drops it; (c) drop the dash-jq and ash-jq labels.

  Default: (a). jq is never run by the executor (AC6), so its exact version cannot change a result, and the risk is listed.
  Answer: (a). jq is never run by the executor (AC6), so its exact version cannot change a result, and the risk is listed. (default applied automatically)
- Q10 — What goes into the target log, and what happens when writing fails? Options: (a) one line per request, collections included, without parameter values; a write failure neither blocks nor changes the answer; (b) also log parameter values; (c) a write failure turns the answer into an `error`.

  Default: (a). It is the prototype's behaviour. It logs a superset of "every action" (ADR 0008) whatever the reading of contract question C5.22, and at base level there is no action whose effect a lost log line would hide.
  Answer: (a). It is the prototype's behaviour. It logs a superset of "every action" (ADR 0008) whatever the reading of contract question C5.22, and at base level there is no action whose effect a lost log line would hide. (default applied automatically)
- Q11 — *(Answered by ADR 0036, point 9: LF only, CR kept.)* Line endings (ADR 0025: "line endings" belong to the text rules). Options: (a) lines split on LF only, with a CR kept and escaped as `\r`; (b) a CR before LF is stripped.

  Default: (a). It is the prototype's tested behaviour (the `ctrl` case keeps CR), and the core keeps the higher extraction (ADR 0025).
  Answer: (a). It is the prototype's tested behaviour (the `ctrl` case keeps CR), and the core keeps the higher extraction (ADR 0025). (default applied automatically)
- Q12 — Should the bench be tied to the shell executor or be generic? Options: (a) the suite takes the executor command as a parameter (default: the shell executor) and talks to it only through stdin, stdout and a policy file; (b) a suite dedicated to the shell executor.

  Default: (a). ADR 0011 says the bench "examines an executor from the outside" and "certifies executors". (a) costs one parameter and keeps the suite reusable. It stays in `executors/shell/tests/` for now.
  Answer: (a). ADR 0011 says the bench "examines an executor from the outside" and "certifies executors". (a) costs one parameter and keeps the suite reusable. It stays in `executors/shell/tests/` for now. (default applied automatically)
- Q13 — How does the Builder read a prototype that is not in git? Options: (a) it does not need to: this spec states the shapes (section "Wire and policy shapes"), the image references (AC1) and the behaviours (the criteria); when `prototypes/shell-executor/` happens to be readable, the Builder may read it, and where it differs from this spec, this spec wins; (b) the maintainer commits the prototype first.

  Default: (a). The prototype is deliberately not committed.
  Answer: (a). The prototype is deliberately not committed. (default applied automatically)
- Q14 — Should `README.md` ("There is no product code yet") or `docs/open-questions.md` (U3) be updated? Options: (a) no, both stay out of scope and the main session raises them with the maintainer; (b) the Builder updates them.

  Default: (a). U3 stays Unverified until the maintainer reviews the evidence (contract draft §5.9), and documentation-only changes go straight to `main` (CLAUDE.md §5).
  Answer: (a). U3 stays Unverified until the maintainer reviews the evidence (contract draft §5.9), and documentation-only changes go straight to `main` (CLAUDE.md §5). (default applied automatically)
- Q15 — Should the executor refuse a policy file that its own account can write? Options: (a) no check, as in the prototype; (b) fail closed with `executor.policy_unavailable` when the file is writable by the executor.

  Default: (a). ADR 0008 places trust in the OS and in the enrolment, which is out of scope. The bench runs as uid 1000 on policies it writes itself, so (b) would need a different fixture. Listed in Risks so the maintainer can decide.
  Answer: (a). ADR 0008 places trust in the OS and in the enrolment, which is out of scope. The bench runs as uid 1000 on policies it writes itself, so (b) would need a different fixture. Listed in Risks so the maintainer can decide. (default applied automatically)
- Q16 — Which UID do the containers use? Options: (a) `1000:1000`, as in the prototype; (b) the invoking user's UID, as in ADR 0016's build container.

  Default: (a). It mirrors the prototype. The containers get only a read-only mount, so the UID affects no file on the host.
  Answer: (a). It mirrors the prototype. The containers get only a read-only mount, so the UID affects no file on the host. (default applied automatically)
