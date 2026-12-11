# Executor protocol: base level

## 1. Status and sources

- Status: written by the specification `SPEC-shell-executor`. It is the only statement of the base wire profile. The reference shell executor (`executors/shell/`) and its test bench implement and check it. Every other executor refers to this document and repeats nothing (ADR 0036 point 11).
- This document does not settle open questions U3 (feasibility of a shell-only executor) and U4 (Dropbear options). They stay as `docs/open-questions.md` lists them. The maintainer decides them.
- Accepted ADRs it rests on:
  - ADR 0008: the core never sends shell, only an action name and typed parameters; the operating system bounds the executor; the target keeps a log that rotates.
  - ADR 0011: the protocol is structured text with no mandatory SDK; the written specification is authoritative; a test bench examines an executor from the outside and tests refusals.
  - ADR 0017: the core sends only the name of a collection and typed parameters; the local policy maps each name to a command as an argument list, a file to read, a field to extract; an unknown name is refused.
  - ADR 0025: what reaches a target is JSON; a mandatory base and then independent capabilities; four extractors (whole output, line, field, key=value); the text rules are written in the contract.
  - ADR 0029: the shell executor runs under a dedicated account (subject to a live test on a real router; out of scope here).
  - ADR 0036: the base wire profile. Each rule below says which point of ADR 0036 backs it. Where this document and the ADR differ, the ADR wins and the document changes.
- Rules are numbered `EB-<n>`. A rule that no Accepted ADR backs is marked "choice of this specification": it binds nobody until the maintainer accepts it. A rule that the bench cannot check inside a container is marked "(not testable in containers)".
- Keywords: "must" states a requirement on an executor.

## 2. Terms

Each term is taken, in the order of ADR 0010, from a standard, then open-source usage, and only as a last resort is a Portulan term.

| Term | Meaning | Source |
|---|---|---|
| JSON, object, array, string, number, member, name | As in RFC 8259. | IETF RFC 8259 |
| UTF-8, invalid byte sequence | As in RFC 3629. | IETF RFC 3629 |
| Timestamp (`started_at`) | The `date-time` of RFC 3339, in UTC with a `Z` suffix and whole seconds. | IETF RFC 3339 |
| Newline-delimited JSON | One JSON text per line, lines ended by LF. | Open-source usage (ndjson) |
| LF, CR, NUL | The control characters U+000A, U+000D, U+0000. | ISO/IEC 646 names, as in Unicode |
| Exit status | The value a process returns to its parent. | POSIX |
| Message, message frame, request, answer | A JSON object exchanged on the wire; the outer object with the keys `v`, `id`, `type`, `re`, `body`; a message sent to the executor; a message sent by it. | Portulan terms |
| Collection, capability | A named read that the policy allows. In the policy a collection is a capability whose `kind` is `collect`. | Portulan terms (ADR 0025 uses "capability" for what an executor declares) |
| Policy, step, extractor | The local file that says what the executor may do; one action of a collection (`run` or `read_file`); the rule that turns output into values. | Portulan terms |
| `policy.state`, `executor.policy_unavailable`, `executor.policy_invalid`, `truncated`, `timed_out`, `max_output_bytes`, `timeout_s` | Names fixed by ADR 0036 or by this specification. | Portulan terms (to be flagged in `docs/glossary.md` by the maintainer) |
| Refusal, error | `refused`: the executor understood and says no; `error`: the executor could not apply its policy. | Portulan terms (ADR 0036 point 6) |

## 3. Transport independence and framing

- **EB-1** One message is one JSON object on one line, ended by LF. The profile does not depend on the transport: it needs a reliable ordered byte stream in each direction (ADR 0036 points 1, 3).
- **EB-2** Stream mode. Every input line, blank lines and garbage included, gets exactly one answer line (ADR 0036 point 3). The opening `hello` answer with `"re":null`, written before the first input line is read, and the exit with status 0 at end of input are a choice of this specification.
- **EB-3** One-request mode. The whole of the input is one request and it gets exactly one answer line, with no opening `hello` (ADR 0036, the choice "One request per session"; a core that wants the `hello` sends a `hello` request as the single request). That the executor reads at most the request limit plus one byte and exits with status 0 is a choice of this specification.
- **EB-4** A raw LF ends a message. A request that contains a raw LF is therefore several lines, and each line gets its own answer (ADR 0036 point 1).

## 4. The message frame

- **EB-5** Every answer is an object with exactly the keys `v`, `id`, `type`, `re` and `body` (ADR 0036 point 2).
- **EB-6** `v` is the string `"0.1"`. `id` matches `[A-Za-z0-9._:/-]{1,64}` (ADR 0036 point 2). That an answer `id` is unique among the answers of one session, and that its value is the executor's own choice, are a choice of this specification.
- **EB-7** The `type` of an answer is one of `hello`, `collected`, `refused` or `error`. The `type` of a request is `hello` or `collect` (ADR 0036 point 3).
- **EB-8** `re` is the `id` of the request answered, or `null` when no valid `id` could be read from the request (ADR 0036 point 2).
- **EB-9** An answer echoes nothing of the request except a valid `id`. The `message` of a `refused` or `error` body is a constant for its code: no request data appears in it (ADR 0036 points 2, 6).

## 5. The strict JSON profile

A request that breaks one of these rules gets `refused` with the code `protocol.malformed`, `"re"` set as EB-8 says, and nothing is executed. The session goes on (ADR 0036 point 4).

- **EB-10** A duplicate key in any object, at any level, is rejected.
- **EB-11** The line must be exactly one JSON object. Trailing data after the object, a second object, a top-level array, string, number or literal, and an empty line are rejected.
- **EB-12** Any other departure from the grammar of RFC 8259 is rejected: a trailing comma, a bad literal such as `tru`, `NaN`, `Infinity`, a bad escape, a number with a leading zero.
- **EB-13** A string must not contain a raw control character (U+0000 to U+001F) or the escape `\u0000`.
- **EB-14** Nesting deeper than 20 levels is rejected. The outermost object is level 1.
- **EB-15** An object name must match `[A-Za-z0-9_-]+`. A name outside this set, a non-ASCII name and an empty name are rejected.
- **EB-16** A line that is not valid UTF-8 (RFC 3629) is rejected.
- **EB-17** A key that the message does not define is ignored, whatever its name and whatever its value, when the object is well formed under EB-10 to EB-16 (ADR 0036 point 4). The same key in a policy is rejected (EB-57).
- **EB-18** An `id` must be a string that matches `[A-Za-z0-9._:/-]{1,64}`. A missing `id`, an `id` that is not a string, one that contains an escaped control character, one longer than 64 bytes and one outside the set are answered `protocol.malformed` with `"re":null` (ADR 0036 point 2).

## 6. Size

- **EB-19** A request longer than 65 536 bytes (LF excluded) gets `refused` / `protocol.too_large` with `"re":null`. The read stays bounded where the mode allows it (EB-3) and the session goes on (ADR 0036 point 5).
- **EB-20** An executor never accepts less than 65 536 bytes. A configured limit below that value is raised to it. A larger limit is allowed (ADR 0036 point 5; the option is a choice of this specification).

## 7. Message types

### 7.1 `hello`

A request `{"v":"0.1","id":"h-1","type":"hello","body":{}}` asks for the state of the executor.

- **EB-21** A request whose `v` is a string other than `"0.1"` gets `refused` / `protocol.unsupported_version`. A request whose `v` is missing or is not a string gets `protocol.malformed` (the second case is a choice of this specification).
- **EB-22** A request whose `type` is `act`, `script`, `http` or `stream` gets `refused` / `protocol.unsupported_capability` at the base level (ADR 0036 point 6).
- **EB-23** A request whose `type` is missing, is not a string or is any other value gets `protocol.malformed` (choice of this specification).
- **EB-24** A `hello` request is answered with a `hello` answer whose `re` is the request `id`, whatever the state of the policy (ADR 0036 points 3, 6).
- **EB-25** The body of a `hello` answer has these members (ADR 0036 point 7; the member names are the shape written in `SPEC-shell-executor`):
  - `executor`: an object with `name` (`"portulan-executor-sh"` for the reference executor), `version` and `implementation` (`"posix-sh"`);
  - `contract_versions`: `["0.1"]`;
  - `capabilities`: a list that always holds `"base"` (ADR 0025);
  - `posture`: the policy's `posture` string, or `null`;
  - `policy`: an object with `state` and `digest`;
  - `platform`: an object with `os` and `arch`, short lower-case tokens.
- **EB-26** `policy.state` is `ok` (a usable policy), `invalid` (the file exists and cannot be used) or `missing` (there is no file, or it cannot be read). `policy.digest` is `"sha256:"` followed by 64 lower-case hexadecimal digits, the SHA-256 of the policy file, or `null` when the executor cannot compute it (ADR 0036 point 7; the digest format is a choice of this specification).

```json
{"v":"0.1","id":"e-0002","type":"hello","re":"h-1","body":{"executor":{"name":"portulan-executor-sh","version":"0.1.0","implementation":"posix-sh"},"contract_versions":["0.1"],"capabilities":["base"],"posture":"observation_only","policy":{"state":"ok","digest":"sha256:0000000000000000000000000000000000000000000000000000000000000000"},"platform":{"os":"linux","arch":"x86_64"}}}
```

### 7.2 `collect`

A request names a collection and gives its parameters. `params` may be absent when the collection declares none.

```json
{"v":"0.1","id":"c-1","type":"collect","re":null,"body":{"collection":"example_linux/echo","params":{"msg":"hello","n":"42"}}}
```

### 7.3 `collected`

```json
{"v":"0.1","id":"e-0003","type":"collected","re":"c-1","body":{"items":[{"value":"hello 42\n"}],"exit_code":0,"truncated":false,"timed_out":false,"started_at":"2026-12-09T08:00:00Z","duration_ms":null}}
```

- **EB-49** The body of a `collected` answer has exactly the members `items`, `exit_code`, `truncated`, `timed_out`, `started_at` and `duration_ms` (ADR 0036 point 8). Each item has a `value` (a string) and, for a file read, a `path` (a string).
- **EB-50** `exit_code` is the exit status of the command for a `run` step. It is `null` for a `read_file` step (no process runs) and `null` when the step timed out (EB-54). A process ended by a signal has the status that the shell reports (128 plus the signal number). The first two cases are a choice of this specification.
- **EB-51** `started_at` is a timestamp as in section 2. `duration_ms` is an integer number of milliseconds or `null`; the reference executor always sends `null` because POSIX sh has no sub-second clock (choice of this specification).

### 7.4 `refused` and `error`

```json
{"v":"0.1","id":"e-0004","type":"refused","re":"c-2","body":{"code":"policy.param_invalid","message":"parameter refused"}}
```

```json
{"v":"0.1","id":"e-0005","type":"error","re":"c-3","body":{"code":"executor.policy_unavailable","message":"policy unavailable"}}
```

The codes are in section 9.

## 8. The order in which a request is checked

- **EB-27** An executor checks a request in this order and stops at the first failure: size (EB-19), JSON profile (EB-10 to EB-16), `id` (EB-18), version (EB-21), type (EB-22, EB-23), policy state (EB-60), collection name (EB-28, EB-29), parameters (EB-30 to EB-33). The order is a choice of this specification, so that two executors answer the same request the same way.

## 9. The closed table of codes

Refusals are the policy's decision or a fault of the request. Errors are cases where the executor cannot apply a policy. The table is closed: an executor sends no other code at the base level (ADR 0036 point 6). Names are Portulan terms.

| Code | Type | When |
|---|---|---|
| `protocol.malformed` | refused | EB-10 to EB-18, EB-21, EB-23, EB-28 |
| `protocol.too_large` | refused | EB-19 |
| `protocol.unsupported_version` | refused | EB-21 |
| `protocol.unsupported_capability` | refused | EB-22 |
| `policy.action_not_permitted` | refused | EB-29 |
| `policy.param_invalid` | refused | EB-30 to EB-33 |
| `executor.policy_unavailable` | error | EB-60 |
| `executor.policy_invalid` | error | EB-61 |

## 10. Collections

### 10.1 Name resolution

- **EB-28** The `collection` member of the body must be a string that matches `[A-Za-z0-9._:/_-]{1,128}`. Anything else, including a missing member and a name with `;`, a backtick, `$`, a space or a control character, gets `protocol.malformed`. The set is a choice of this specification; the core sends `<module>/<collection>`.
- **EB-29** A name that matches the set and is not the `name` of a capability of the policy, compared as a whole string, gets `refused` / `policy.action_not_permitted`. So does the name of a capability whose `kind` is not `collect`. Nothing is executed (ADR 0017).

### 10.2 Typed parameters

Each parameter value travels as a JSON string.

- **EB-30** A parameter of type `integer` is 1 to 9 ASCII digits (leading zeros allowed). Anything else, a JSON number included, gets `policy.param_invalid` (ADR 0036 point 8; the bound of 9 digits is a choice of this specification).
- **EB-31** A parameter of type `string` is at most 256 bytes, does not start with `-`, contains no control character, and matches the capability's `pattern` as a whole. The pattern is a POSIX extended regular expression (the dialect of `grep -E`) limited to literals, bracket expressions, `.`, `*`, `+`, `?`, `{m,n}` with bounds below 256, `|` and balanced groups; no backslash, no `^` or `$` outside a bracket expression. A value that fails gets `policy.param_invalid` (ADR 0036 point 8; the limits are a choice of this specification). The executor enforces the subset when it applies the capability: a capability whose pattern is outside it is invalid (EB-61).
- **EB-32** A parameter that the capability does not declare, a declared parameter that is missing, a value that is not a JSON string, and a `params` member that is not an object all get `policy.param_invalid`.
- **EB-33** A `string` parameter whose declaration has no `pattern` is refused with `policy.param_invalid` for every value.
- **EB-34** A parameter is used only as one whole element of a `run` argument list, written `{"param":"<name>"}`, and never as the first element (the command). A capability that breaks this, or that names a parameter it does not declare, is invalid (EB-61). The command (first element) is a literal that is not empty and does not start with `-`; a capability that breaks this is invalid (EB-61). This is a choice of this specification.

### 10.3 Steps

A capability has one step that reads (`run` or `read_file`) and optionally one `extract` step.

- **EB-35** `run` executes an argument list directly. The executor never builds a shell command line and never passes request data to a shell. A parameter value reaches the command unchanged, as one argument, and is never expanded (ADR 0008, ADR 0017). The command is looked up as an external program only: a name that is a shell builtin, a shell keyword or a function of the executor (`eval`, `cd`, `exec`, `usage`) is not run as such. If no program of that name exists the step ends with the exit status 127 (choice of this specification).
- **EB-36** The standard input of the command is empty (`/dev/null`). Its standard error is discarded and never appears in an answer. This is a choice of this specification.
- **EB-37** The output of a command or file is data. It is returned in `items` and never interpreted as a request (ADR 0036 point 9: every returned string is untrusted text; the rule that it is never read as a request is a choice of this specification).
- **EB-38** `read_file` reads one file, each as one item with its `path` (ADR 0036 point 8). With `"glob":true` the path is a pattern and the executor reads every regular readable file that matches, in the order of the shell's pathname expansion. A pattern that matches nothing gives `"items":[]`. A file that does not exist or cannot be read gives no item. The glob and these cases are a choice of this specification.
- **EB-39** A glob reads at most 64 files. If more match, the answer has at most 64 items and `"truncated":true` (choice of this specification).

### 10.4 Extractors and the text rules

An extractor turns the output of a step into items (ADR 0025 sets the four extractors; ADR 0036 point 9 sets that `line`, `field` and `key_value` return values without a LF). `whole` is the default when there is no `extract` step (choice of this specification). The parameters of each extractor below are a choice of this specification.

- **EB-40** `whole` returns the text unchanged, as one value. The value always ends with a LF: one is added if it is missing, and an empty output gives `"\n"` (ADR 0036 point 9).
- **EB-41** (Extractor `line` of ADR 0025; choice of this specification for its details.) `line` with `n` returns the line number `n` (the first is 1), after the lines skipped by `skip_lines`, without its LF. If there is no such line there is no item.
- **EB-42** (Extractor `field` of ADR 0025; choice of this specification for its details.) `field` with `separator`, `n` and optional `skip_lines` returns, for each line after the skipped ones, the field number `n`, without a LF. The separator is `whitespace` (runs of spaces and tabs, leading and trailing ones ignored) or a literal string. A line with fewer than `n` fields gives no item.
- **EB-43** (Extractor `key=value` of ADR 0025; choice of this specification for its details.) `key_value` with `separator` and `key` returns, for the first line whose part before the first separator, trimmed of spaces and tabs, equals `key`, the part after the separator, trimmed of spaces and tabs, without a LF. With the separator `whitespace` the key is the first field and the value is the rest of the line. If no line matches there is no item.
- **EB-44** `skip_lines` (a non-negative integer, default 0) skips that many lines before `line` and `field` look at the output. This is a choice of this specification.
- **EB-45** Lines are split on LF only. A CR is part of the line and is kept (ADR 0036 point 9).
- **EB-46** A NUL byte in the output becomes U+0001 (ADR 0036 point 9).
- **EB-47** Each byte that is not part of a valid UTF-8 sequence (RFC 3629) becomes one U+FFFD (ADR 0036 point 9).
- **EB-48** Values are returned as JSON strings. Valid UTF-8, including 4-byte characters, is preserved. The control characters, `"` and `\` are escaped so that the decoded value is exact (ADR 0036 point 9).

Every value and every `path` is untrusted text. The executor does not wrap it. The core does (ADR 0028, ADR 0036 point 9).

## 11. Limits and truncation

- **EB-52** The executor reads at most `limits.max_output_bytes` bytes (default 65 536; a policy value above 1 048 576, 1 MiB, makes the policy invalid, so that the cost of an answer stays bounded) from the command or from the files of one collection, together. If there is more, the rest is dropped, `"truncated":true` is sent, and the answer is still a `collected`. A command that writes without end is stopped by the cap. An answer never presents a cut result as complete (ADR 0036 point 8; the limit name, the default and the maximum are choices of this specification).
- **EB-53** In a glob, `truncated` is `true` if any file was cut or not read because of the cap, whatever the order of the files (ADR 0036 point 8: a cut result is always marked; the glob case is a choice of this specification).

## 12. Deadlines

- **EB-54** The executor enforces a deadline of `limits.timeout_s` seconds on the process that a `run` step starts, by its own means and without relying on a `timeout` tool. When the deadline passes it stops that process, sends `"timed_out":true` and `"exit_code":null`, still answers with a `collected`, and serves the next request (ADR 0036 point 10; the semantics of `exit_code` are a choice of this specification).
- **EB-55** An absent `limits.timeout_s` means 10 seconds (choice of this specification).
- **EB-56** The deadline covers the direct child only. A process started by the command that keeps the output open can delay the answer until it exits or the core closes the session. The core enforces its own deadline by closing the session (ADR 0036 point 10).

## 13. The policy

The policy is a JSON file that the executor reads at the start of a session. The core generates it. The user never edits it (ADR 0008, ADR 0017). The keys below are a choice of this specification, taken from the reference executor; ADR 0036 fixes only that unknown keys are rejected in a policy.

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
    { "name": "example_linux/df", "kind": "collect",
      "steps": [ { "run": ["df", "-P", "-k"] }, { "extract": { "kind": "field", "separator": "whitespace", "skip_lines": 1, "n": 6 } } ] },
    { "name": "example_linux/echo", "kind": "collect",
      "params": [ { "name": "msg", "type": "string", "pattern": "[A-Za-z0-9 ._]{1,32}" }, { "name": "n", "type": "integer" } ],
      "steps": [ { "run": ["printf", "%s %s\\n", { "param": "msg" }, { "param": "n" }] } ] }
  ]
}
```

- **EB-57** The top-level keys are `policy_version` (required), `generated_at`, `posture`, `limits`, `log` and `capabilities` (required). A capability has exactly `name`, `kind`, `params` (optional) and `steps`. A parameter has `name`, `type` and, for a string, `pattern`. A step has one of `run` (a list), `read_file` (a string) with optional `glob` (a boolean), or `extract` (an object with `kind` and, as the kind needs, `n`, `separator`, `skip_lines`, `key`). `limits` has `max_output_bytes` (1 to 1 048 576) and `timeout_s` (1 to 3600), positive integers; `log` has `path`, `max_bytes` (1 to 1 073 741 824) and `keep` (0 to 9), integers. `glob` must be `true` or `false`; `null` is invalid. `posture`, when present, is a string that matches `[a-z_]{1,32}`; any other value is invalid. Any other key, a value of another JSON type, and a duplicate key make the whole policy invalid (ADR 0036 point 4).
- **EB-58** `policy_version` must be the string `"0.1"`. Any other value makes the policy invalid.
- **EB-59** The policy state follows the file: no file or an unreadable file is `missing`; an empty file, a file that is not JSON under the strict profile (EB-10 to EB-16), or a file that breaks EB-57 or EB-58 is `invalid`; otherwise it is `ok`.
- **EB-62** The executor takes its policy location, its log location and its request limit only from its own command line, which the target fixes (for instance in the forced command of an SSH key). It never takes them from the request or from environment variables that a client can set (ADR 0008: the target decides). This is a choice of this specification.
- **EB-63** The policy is read once, when the session starts. A changed policy needs a new session (choice of this specification).

Defaults when a key is absent: `max_output_bytes` 65 536, `timeout_s` 10, `log.max_bytes` 65 536, `log.keep` 2, no `posture` (`null` in `hello`), no log when no path is given (choice of this specification).

## 14. Fail closed

Nothing is collected unless the policy says it may be, and a policy that cannot be applied never leads to a guess (ADR 0036 point 6).

- **EB-60** When the policy state is not `ok` (EB-59), `hello` is still answered (EB-24) and every `collect` request that passes the checks before the policy state (EB-27) gets `error` / `executor.policy_unavailable`. Nothing is collected (ADR 0036 point 6).
- **EB-61** A capability whose steps cannot be applied gets `error` / `executor.policy_invalid` when it is requested, and the other capabilities of the same policy are still served. A capability is unusable if: a string that the executor would use (a command element, a path, an extractor value, a pattern, a name) contains a control character or an escaped non-ASCII character, or is longer than 4096 characters after an escape; the command is empty or starts with `-`; an extractor kind is unknown, or has a key it does not use, or lacks one it needs (`key_value` needs `separator` and `key`); a glob path contains a space or a tab; a parameter type is not `integer` or `string`; a pattern is outside the subset of EB-31; EB-34 is broken (ADR 0036 point 6; the cases are a choice of this specification).

## 15. Logging and rotation

- **EB-64** If a log path is configured, the executor appends one JSON line for each request it answers (served, refused or errored; a `hello` request included; the opening `hello` of stream mode excluded). The line has exactly the keys `at` (a timestamp), `id` (the valid request `id` or `null`), `capability` (the valid collection name or `null`), `outcome` (`ok`, `refused` or `error`) and `code` (the code or `null`). ADR 0008 requires the log; the keys are a choice of this specification.
- **EB-65** Parameter values are never written to the log (choice of this specification).
- **EB-66** The log rotates so that it never exhausts the storage of a small device (ADR 0008): when the file has reached `log.max_bytes` before a line is written, it becomes `<path>.1`, the older ones shift up to `<path>.<keep>`, and the oldest is removed. With `keep` 0 the file is removed. There are never more than `keep` + 1 files.
- **EB-67** A failure to write the log neither blocks nor changes the answer (choice of this specification).

## 16. Security properties

- The core sends a collection name and typed parameters, never shell (ADR 0008, ADR 0017). The executor runs argument lists without a shell (EB-35). The command of an argument list is found as an external program only, so a policy cannot make the executor run a builtin such as `eval` on a parameter (EB-34, EB-35).
- Only a valid `id` of the request appears in an answer (EB-9).
- Every `value` and `path` is untrusted text that the core wraps (ADR 0028). Text read from a target never carries instructions for the executor or the core (EB-37).
- The strict profile removes parser differences between components: duplicate keys, `\u0000`, deep nesting and invalid UTF-8 are rejected (EB-10 to EB-16).
- The executor trusts the operating system to bound it (ADR 0008) and trusts the policy generator for the argument lists, paths and patterns. It does not check who can write the policy file.

## 17. Conformance

- A conforming base executor implements every rule above that is not marked "(not testable in containers)", and the test bench (`executors/shell/tests/`) checks each of them; for each rule the bench lists which check covers it.
- **EB-68** In stream mode a line is read in full before its size is checked, so a very long line can exhaust memory. Only one-request mode (EB-3) or an operating system limit on the executor's account bounds the read (not testable in containers).
- **EB-69** The time and memory that a request costs on real small hardware (MIPS or ARM routers) are not specified by this document (not testable in containers).
- **EB-70** The behaviour of the executor behind a Dropbear forced command, and the account that the executor runs under across upgrades (ADR 0029), are not specified here (not testable in containers).
