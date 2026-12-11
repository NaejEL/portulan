# Reference minimal shell executor (base level)

`executor.sh` is the reference executor of the base level, written in POSIX `sh` plus `awk`. It implements the written protocol in `docs/protocol/executor-base.md` (rules `EB-n`), which is authoritative. It offers only the base level: `hello` and `collect`, collections named in a local policy, `run` (an argument list, never a shell) and `read_file` (with an optional glob), the extractors `whole`, `line`, `field` and `key_value`, typed parameters, a per-step deadline, a capped output and a rotating log (ADR 0008, 0011, 0017, 0025, 0036).

It was promoted from a feasibility prototype. That does not settle open question U3 (feasibility of a shell-only executor on real targets): the maintainer decides it.

## Usage

```sh
sh executor.sh [--policy PATH] [--log PATH] [--max-request BYTES] [--once]
```

| Option | Meaning |
|---|---|
| `--policy PATH` | The local policy. Default `/etc/portulan/policy.json`. |
| `--log PATH` | The log file. It overrides the policy's `log.path`. |
| `--max-request BYTES` | The request limit. Default 65 536. A smaller value is raised to 65 536 (EB-20). |
| `--once` | One-request mode: the whole of stdin is one request, one answer line, no opening `hello`, exit 0. |

Without `--once` the executor is in stream mode: it writes a `hello`, then one answer line for each input line until end of input.

The configuration comes only from these options. The executor ignores environment variables such as `PORTULAN_POLICY` (EB-62): the target fixes the options, for instance in the forced command of an SSH key, and a client cannot change them.

Try it on the example policy (hostname read from `/proc`):

```sh
printf '%s\n' '{"v":"0.1","id":"readme-1","type":"collect","body":{"collection":"example_linux/hostname"}}' \
  | sh executor.sh --policy policy.example.json
```

The request that this example sends is:

```json
{"v":"0.1","id":"readme-1","type":"collect","body":{"collection":"example_linux/hostname"}}
```

The first output line is the `hello`; the second is a `collected` answer with the host name as the single `value`.

`policy.example.json` shows the policy format. The core generates the policy; the user never edits it (ADR 0008).

## Required tools

On the target: `sh`, `awk` (byte-oriented under `LC_ALL=C`; it needs `sprintf("%c")`, `ENVIRON`, `split`, `match`, recursion, `substr` and `length` by byte), `tr`, `head -c`, `wc -c`, `dd` (stream mode only: it reads the input in blocks), `cat`, `grep -E`, `mktemp -d`, `date -u`, `uname`, `printf`, `mv`, `rm`, `sleep` and `kill` (the deadline mechanism uses a background `sleep` that is killed when the command ends, and a `kill -9` of the command at the deadline), and a writable `/tmp`.

Optional: `sha256sum` (the digest in `hello`; without it the digest is `null`), `timeout` (not used: the deadline does not depend on it).

The executor never runs `jq` or `jsonfilter`, and it does not need them: its strict JSON parser is written in `awk`, because those tools accept duplicate keys and drop `\u0000`.

## Test bench

The bench runs the executor in five containers, from outside, through stdin, stdout and files: `busybox`, `openwrt`, `dash`, `dash-jq` and `ash-jq` (the last two add `jq` to the base, to show that the presence of the tool changes nothing). Images are pinned by digest in `tests/images.env`. Every container has `--network none`, an unprivileged user, a read-only root file system and one read-only mount (this directory).

```sh
bash tools/supply-chain/executor-shell-fetch.sh   # once, with network: pulls the images, builds dash-jq and ash-jq
bash tools/supply-chain/executor-shell-bench.sh   # offline: the five labels, or label arguments such as: busybox openwrt
```

The first wrapper runs `tests/fetch.sh`, the only script that uses the network. The second runs `tests/run.sh`, which prints `PASS <label>` or `FAIL <label>` for each label and then `run: PASS` or `run: FAIL`. `run.sh` also checks every answer line and log line on the host with `python3 -I tests/verify.py` (strict JSON), the examples of the protocol document, and that every rule of the document is covered by a passing check. `run.sh --executor 'COMMAND'` runs the suite against another executor started with the same options.

## Policy notes

- `limits.max_output_bytes` is at most 1 048 576 (1 MiB); a larger value makes the policy invalid. The bound keeps the cost of an answer small on a router. This is a choice of the specification (EB-52).
- A command is run with `exec` in a subshell, so only external programs are found: a policy `["eval", {"param": "x"}]` does not evaluate the parameter, the step ends with exit status 127. The command must not be empty and must not start with `-` (EB-34, EB-35, EB-61).
- `posture`, when present, matches `[a-z_]{1,32}`; `glob` is `true` or `false` (`null` is invalid); a `pattern` stays within the subset of EB-31. Otherwise the policy (or, for a pattern, the capability) is invalid (EB-57, EB-61).
- A JSON string of a request or a policy that has an escape and is longer than 4096 characters after it is treated as unusable (never as a value): the request is refused or the capability is invalid.

## Known limits

- **Unbounded stream-mode input.** The reader (`dd` chunks, then a shell variable) holds a whole line, so a huge line in stream mode can exhaust memory. Only `--once`, or an operating system memory limit on the executor's account, bounds it (EB-68).
- **Grandchildren and deadlines.** The deadline stops the process the executor starts. A process that the command itself starts and that keeps the output open can delay the answer until it exits; POSIX `sh` cannot kill a process group. The core closes the session as the backstop (EB-56). A watchdog that kills a process identified by its number could, in theory, hit a reused number; the executor checks that the process still exists first.
- **Not tested on real hardware or behind Dropbear.** No MIPS or ARM router, no real OpenWrt device, no forced command. The cost of a request (about 30 ms on x86, made of dozens of forks) is unmeasured on a router (EB-69, EB-70).
- **Volatile `/var/log`.** On some targets (OpenWrt, usually) `/var/log` is in RAM, so the target-side log is lost at reboot. A write failure is silent (EB-67).
- **Policy trust.** The executor does not check who can write the policy file. If its own account can write it, the bound disappears; the operating system and the enrolment are what bound the executor (ADR 0008). A policy `pattern` goes to `grep -E`, so a pathological pattern can be slow.
- **Text.** `duration_ms` is always `null` (no sub-second clock in POSIX `sh`). A raw NUL byte in a request, in stream mode as in `--once`, is turned into U+0001 before parsing, so the request is refused as `protocol.malformed` (EB-13).
- **Not implemented** (out of the base level): `act`, `script`, `http` and `stream` capabilities, policy signatures, privilege grants, message size negotiation, `executor.busy`.
