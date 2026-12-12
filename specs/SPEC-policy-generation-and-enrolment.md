# SPEC — Policy generation and enrolment: local policies from manifests, pasted commands for executor targets, HTTP appliance enrolment, touches before activation, opt-in beyond GET (core side)
Status: PROPOSED
Blocking questions: none
Files scope: core/**, schemas/enrolment-api.schema.json, docs/enrolment.md, docs/modules.md
Depends on: SPEC-module-runtime, SPEC-shell-executor, SPEC-http-executor, SPEC-login-and-local-accounts
Priority: 10

## Context

- **Accepted ADRs this spec applies. None of them is contradicted here.**
  - **ADR 0002.** "The core knows no service." "The core holds: identity; a vault for credentials (SSH keys and API tokens); the module registry…". "The core contains no code specific to any service."
  - **ADR 0004.** A third party adds a module "**without recompiling**". "The manifest declares everything the module touches, and the user sees it before activating the module." "No module ever names another module." "Shipped modules get no privilege that third-party modules lack."
  - **ADR 0005.** "The API is fixed. A module enriches its content, not its routes." "Adding a module never adds a route."
  - **ADR 0008.** "Access is by **SSH key only, never by password**. The product gives the user the CLI commands to add a key." "The core never sends shell." "Trust comes from the **operating system bounding the executor**": "a dedicated unprivileged account, and each privilege is an explicit grant." "A local, **generated** policy file on the target lists named capabilities. The user never edits it by hand." Three postures; "**observation only**: the default at installation"; widening is "a command the user pastes on the target". "The floor of required skill is opening a terminal and pasting a command."
  - **ADR 0011.** SSH is the reference transport. "The SSH host key fingerprint is **pinned at enrolment** and shown to the user." "The core shows which executor runs on each target."
  - **ADR 0013.** The core API is "HTTP + JSON, with a published schema". Storage is PostgreSQL. Few dependencies, each chosen deliberately.
  - **ADR 0017.** The core sends only a collection name and typed parameters. "The executor's local policy maps each collection name to what it runs." Its consequence left open "How a module's collections reach the target's policy"; ADR 0025 settles delivery.
  - **ADR 0022.** The manifest "declares at least the module's named collections and what each returns".
  - **ADR 0023.** An "http" executor runs next to the core with its own local policy. "The credential reaches it from the vault with each request."
  - **ADR 0024.** API credentials are allowed if read-only, expiring "when the product allows it", and "the interface shows it as weaker than an SSH key".
  - **ADR 0025.** "In the first version, the interface gives the user a command to paste on the target at each module installation or update. The user sees what changes before running it." "What reaches a target is JSON." Mandatory base plus independent capabilities. Maintainer's answer: « Commande collée (Recommandé) ».
  - **ADR 0026 / ADR 0027.** Reads needing root "go through sudo rules limited to exact commands" (maintainer: « sudo exact (Recommandé) »).
  - **ADR 0029.** OpenWrt: "the shell executor runs under a dedicated account that is kept across upgrades. This is subject to a live test on a real router" (« Shell, compte dédié (Recommandé) »). "The command pasted on the target prints the SSH or TLS fingerprint, and the user copies it into the interface. A fingerprint that changes is an alert" (« Copié de la cible (Recommandé) »).
  - **ADR 0030 / ADR 0032.** A module is a manifest plus JavaScript; the core stays agnostic: names "are never a list fixed in the core".
  - **ADR 0034.** "The executor's policy describes the name of the authentication header and its prefix. The http executor knows no product." "Accepted request methods are a setting of each module" (« un settings par module… on veut quelque chose de generique »).
  - **ADR 0035.** "Enrolment of an appliance read over HTTP: the user creates the key on the appliance and pastes it into Portulan together with the TLS fingerprint. The pasted command of ADR 0025 and ADR 0029 concerns only targets that run an executor."
  - **ADR 0036.** Base wire profile; `hello` reports the policy `state` and `digest`; "Unknown well-formed keys are … rejected in a policy."
  - **ADR 0037.** "The module's manifest declares the request methods it uses." "Anything beyond GET is an explicit opt-in by the user, in the front end. Without that opt-in, only GET is accepted." "The executor's local policy contains a method other than GET only after the user's opt-in." (« Le manifeste mais faut penser le front en opt in pour plus que du get ».)
  - **ADR 0038.** A non-read-only application key "is still delivered, with a visible warning", seen "before activating". Internet destinations use public roots, read from "the certificate bundle installed on the core's host"; "An appliance stays pinned by fingerprint."
- **What the specs this one depends on deliver, and leave to this spec.**
  - SPEC-module-runtime: the manifest loader and listing; `touches` (`files_read`, `commands_run`, `http` as `{method, path}`, `credentials` with `kind` and `read_only`, `installs` as `{path, content}`); collection `request` (`read_file`, `run` argv, `http`), `extract`, typed `parameters`; the listing's `opt_in_methods` (AC32). It puts out of scope: "Generating the target's policy from the manifest, delivering it", "Asking the user for the opt-in beyond GET, storing his answer, and writing the accepted methods into an executor's policy", "Generating the enrolment command from `touches.installs`", and "showing `touches` to the user before activation".
  - SPEC-shell-executor: `executors/shell/executor.sh`, its policy format (`policy_version` `"0.1"`, `posture`, `capabilities` with `kind`, `params`, `steps`, `limits`, `log`) written in `docs/protocol/executor-base.md`; it puts "Generating the policy on the core side", "privilege grants (sudo rules)" and "The enrolment command, the `authorized_keys` forced command" out of scope.
  - SPEC-http-executor: binary `portulan-executor-http`, policy with `targets` (`https://` base URL, `tls.trust` `pin` or `public_roots`, `credential_header` `{name, prefix, form}`), `public_roots_file`, `http_request` steps with `method`, path template, `query`; its Q26 leaves to "the enrolment specification" whether Portulan fetches the certificate to show its fingerprint. It puts "the enrolment screen where the user pastes the key and the fingerprint", "generating or delivering the policy" out of scope.
  - SPEC-executor-side-collectors ships no policy file (ADR 0040: "Hand-written policy fragments in modules are dropped; the policy generated from the manifest is what gets tested"). Its manifests declare, in `touches.installs`: sudoers files `/etc/sudoers.d/portulan-linux_host` and `/etc/sudoers.d/portulan-openmediavault`, whose lines start with the placeholder `{account}` and carry `{disk}` or `{conf}`, one line per value entered at enrolment; and, for OpenWrt, three lines appended to `/etc/sysupgrade.conf`, written with the placeholders `{executor_path}`, `{policy_path}` and `{account_home}`. Some of its `read_file` requests are globs (a path with `*`).
  - SPEC-api-collectors-opnsense-pve-pbs declares a credential header per module, endoflife.date as an internet destination in the touches of its `opnsense` module, and a PBS `{node}` parameter that the user enters at enrolment (its Q8). It ships two OPNsense modules, which may be active on the same appliance target. The manifest keys for these are defined by SPEC-module-runtime (its Q27 and AC38): a credential `header`, `touches.internet` and an http request's `destination` (Q6).
  - SPEC-login-and-local-accounts: the core's HTTP server, the session, the error shape (RFC 9457 problem details with a `code` member) and a mount point for the handlers of other specs (its AC24). This spec mounts its handler there.
- **Gaps found by reading.** No spec has a vault or an SSH client. SPEC-collection-scheduling-and-storage proposes PostgreSQL storage for collected data and "sources" (one module reading one target through one launcher); it has no table for the targets, pins, revisions and opt-ins of this spec, and nothing yet turns a target with an active module into a source. That link, and the PostgreSQL implementation of this spec's store, are in no spec (see Risks).
- **`docs/drafts/contract.md` §5.6 and §5.8 are PROPOSED material.** They are cited only as the origin of some defaults (enrolment steps, one key per target, root once at enrolment).

## Scope

1. **Policy generation for executor targets** (ADR 0017, ADR 0025). A pure function takes a target, the manifests of the modules active on it, and the target's grant values (scope 7), and returns the target's local policy in the shell executor's documented format:
   - one capability per declared collection whose `capability` is `base`, named `<module>/<collection>` (Q7), with its typed parameters, its `read_file` or `run` step and its extractor, copied from the manifest. A `read_file` path that contains `*` is written with `"glob": true`, the shell executor's form for a glob; any other path is a plain file (Q27);
   - `limits` as Q8 gives them;
   - `posture: "observation_only"` (ADR 0008);
   - only keys that `docs/protocol/executor-base.md` defines. Grants and installs never enter the policy file; they go into the pasted command (scope 4);
   - deterministic output: compact JSON on one line ending with LF, capabilities sorted by name.
2. **Policy generation for the http executor next to the core** (ADR 0023, ADR 0034, ADR 0037, ADR 0038). A pure function takes every HTTP appliance target, the modules active on each, the module opt-ins and the core's configured root-file path, and returns the http executor's policy:
   - one `pin` target per appliance (`https://<address>:<port>`, the pasted pin, the credential header the module declares, Q6);
   - one `public_roots` target per internet destination a module declares, with no `credential_header`;
   - `public_roots_file` set from the core's configuration (ADR 0038 amendment);
   - one capability per declared `http` collection, named `<module>/<collection>`, allowing exactly the targets where the module is active (or the declared destination), with the declared method, path template and query, and the `stream` object when the manifest's request carries one (SPEC-module-runtime Q27), copied as it is into the `http_request` step with the extractor `whole`;
   - a capability whose method is not `GET` is present only if the user opted in to that method for that module (ADR 0037).
3. **Touches before activation** (ADR 0004, ADR 0024, ADR 0038). For each loaded module, a report built from the loader's listing: per collection its request (argv, path, or method + path + destination); `files_read`, `commands_run`, `http`, internet destinations; credentials with `kind`, `read_only` and `weaker_than_ssh_key: true`; every install verbatim (path and content), with installs under `/etc/sudoers.d/` marked `runs_as_root`; `opt_in_methods` and the methods currently opted in; coverage degrees. Activation on a target requires the caller to echo the report it showed (scope 8).
4. **Pasted command for executor targets** (ADR 0008, ADR 0011, ADR 0025, ADR 0029). A POSIX `sh` text, generated per target and per policy revision, meant to be run once as root (Q9). In order, it:
   - refuses to run when not root;
   - creates the dedicated account if absent, by feature detection, never with a password (Q9);
   - writes the shell executor script, byte-equal to the shipped `executors/shell/executor.sh` read from a configured path (Q10);
   - writes the policy atomically (temporary file then rename), owned by root and not writable by the account (Q8);
   - writes or appends the installs of the active modules (Q15), with sudoers lines expanded from grant values (scope 7);
   - installs one `authorized_keys` line for the target's public key, with a forced command and restrictions (Q11);
   - prints one `portulan-host-key: <type> SHA256:<base64>` line per host key it finds (Q13).

   Every byte that comes from a manifest or the user reaches the shell only as quoted heredoc data or as a validated, single-quoted argument. Heredoc delimiters are chosen so that no data line equals them.
   For an update or a deactivation the command writes only what changed: the new policy, the new installs, and the removal of files the deactivated module owned whole (Q15).
5. **Command for the http executor's policy** (Q4): the same mechanism, run on the core host: it writes the http executor's policy atomically, owned by root.
6. **Revisions and diff** (ADR 0025: "The user sees what changes before running it"). Each target, and the http executor, has an applied revision and, when it differs, a proposed one. The API returns the structured difference (capabilities added, removed, changed; installs added, removed; methods added, removed) and the command. The user confirms that he ran it (Q19).
7. **Grant values and target parameters.** Per target, the user supplies: values for `{<parameter>}` placeholders in install contents (for example one sudoers line per disk), each checked against that parameter's declared type and pattern (Q17); and values of declared parameters the target needs (for example a node name), checked the same way and stored for the scheduler (Q18).

   **Expansion of an install's content (Q17).** The content is expanded line by line. Four placeholders are reserved and filled from the target, not from the user: `{account}` (the target's account name), `{account_home}` (that account's home directory), `{executor_path}` and `{policy_path}` (the Q8 paths). A module parameter may not carry one of these four names (409 `install_not_allowed`). A line that holds a `{<parameter>}` placeholder gives one line per grant value of that parameter, and no line when there is no value; a line with two different parameter placeholders is refused. A `{…}` that is neither reserved nor a declared parameter is refused. The path rules of Q16 apply to the install's `path`, not to its content.
8. **Targets and enrolment** (ADR 0029, ADR 0035).
   - **Executor target**: label, address, SSH port, account name; an SSH key pair per target held in the vault (Q12); the host-key pins pasted back from the command's output; posture `observation_only`.
   - **HTTP appliance**: label, address, port; the credential pasted into the vault (form `value` or `basic`, matching the module's declared credential header), with an optional expiry date; the TLS fingerprint pasted and normalised to `sha256:<64 lowercase hex>` (Q14). No command is generated for the appliance itself (ADR 0035).
   - **Module activation** on a target: allowed only for modules whose collections all suit the target kind (Q20), and only with the echoed touches report; when an active module's touches change later, it is marked `review_required` and the proposed revision keeps its last acknowledged capabilities and installs until the user acknowledges again (Q21).
   - **Host-key check** for the future transport: a pure function `verify_host_key(target, key_type, fingerprint)` returning `match`, `mismatch` or `not_pinned`. Raising the alert is out of scope.
9. **Core-side API** (ADR 0005, ADR 0013): a handler of the shape SPEC-login-and-local-accounts mounts (method, path, body bytes, username of the session → status, content type, body bytes), mounted in the core's binary through that spec's mount point, so every route below requires a valid session (Q1). It has a fixed set of routes under `/api/v1/` and a closed list of error codes. An error body is an RFC 9457 problem details object (`application/problem+json`, `type` `"about:blank"`, `title`, `status`) with a `code` member, as in SPEC-login-and-local-accounts. Tests call the handler directly. Routes:

   | Method and path | Purpose |
   |---|---|
   | `GET /api/v1/modules` | loaded and refused modules, with their kind (base, http) |
   | `GET /api/v1/modules/{module}/touches` | the touches report (scope 3) |
   | `GET`, `PUT /api/v1/modules/{module}/methods` | read or set the opt-in methods (ADR 0037) |
   | `POST /api/v1/targets`, `GET /api/v1/targets`, `GET /api/v1/targets/{target}` | create and read targets |
   | `POST /api/v1/targets/{target}/modules`, `DELETE /api/v1/targets/{target}/modules/{module}` | activate (with echoed touches), deactivate |
   | `PUT /api/v1/targets/{target}/grant-values`, `PUT /api/v1/targets/{target}/parameters` | scope 7 |
   | `POST /api/v1/targets/{target}/host-keys` | paste the command's printed host-key lines |
   | `PUT /api/v1/targets/{target}/credential`, `PUT /api/v1/targets/{target}/tls-pin` | HTTP appliance enrolment |
   | `GET /api/v1/targets/{target}/policy`, `POST /api/v1/targets/{target}/policy/confirm` | revisions, diff, command, confirmation |
   | `GET /api/v1/http-executor/policy`, `POST /api/v1/http-executor/policy/confirm` | the same for the http executor (Q4) |

   Error codes (closed list): `invalid_request`, `not_found`, `module_not_loaded`, `module_refused`, `module_kind_mismatch`, `module_already_active`, `module_not_active`, `touches_required`, `touches_changed`, `method_not_declared`, `method_needs_no_opt_in`, `install_invalid`, `sudo_rule_not_exact`, `parameter_invalid`, `capability_name_invalid`, `fingerprint_invalid`, `pin_already_set`, `credential_invalid`, `credential_not_applicable`, `no_command_for_appliance`, `revision_mismatch`.
10. **Store and vault interfaces** (Q2, Q3): Rust traits with in-memory implementations used by the tests. Secrets (SSH private keys, API credentials) are write-only through the API.
11. **Manifest keys used by scope 2** (Q6). They are defined and checked by SPEC-module-runtime's loader (its Q27 and AC38), and this spec changes nothing in the loader: a credential `header` (`name`, optional `prefix`, `form` `value` or `basic`) on `touches.credentials` entries; `touches.internet`, a list of `{name, base_url}` with `https://` URLs; an optional `destination` on an `http` request naming one of them. When an `http` request's `path` contains `?`, the generator splits it there: what precedes is the policy's path template, and what follows becomes the policy's `query` list (constant values, or `{parameter}` slots).
12. **Documentation**: `docs/enrolment.md`; `schemas/enrolment-api.schema.json` (JSON Schema draft 2020-12, as SPEC-core-model-and-collector-output uses); one section of `docs/modules.md` saying how the keys of scope 11 become policy entries.

## Acceptance criteria

**Shared definitions.**
- `<base>` is the commit this spec's branch starts from. `<build-log>` is the combined output of `bash tools/supply-chain/build.sh`, run after a successful `bash tools/supply-chain/fetch.sh`. "Test `X` passes" means `<build-log>` contains a line matching `^test (.*::)?X \.\.\. ok$`.
- "The demo modules" are the fictional, generic modules this spec commits under `core/tests/enrolment/modules/`: `demo_host` (base collections: a `read_file`, a `run` with a typed parameter, an install), `demo_privileged` (a `run` through `sudo -n` with a `{disk}` placeholder sudoers install), `demo_api` (http collections: two `GET`, one `POST`, one `HEAD`, a `value` credential header, one internet destination), `demo_basic_api` (http, `basic` form). Their descriptions say they are fictional.
- "The API" is the handler of scope 9, called directly by the tests with an arranged key source (a committed generic test public key) and in-memory store and vault.
- "Run in a test root" means: the command is generated with a root prefix set to a temporary directory (a generator parameter that no API route exposes), then run by `sh` in the build container as the unprivileged build user, with stub `id` (prints `0`), `useradd`, `adduser`, `chown`, `ssh-keygen` and `dropbearkey` first on `PATH`; each stub appends its arguments to a log file and `ssh-keygen -l` prints a generic fingerprint line.
- No path or test name of this spec contains the string `fixture` (`check-all.sh` `ac15`).

- [ ] AC1 — **Offline build, audit and tests pass.** `bash tools/supply-chain/build.sh` exits 0; `<build-log>` contains `isolation probe: PASS` and `audit: PASS`; clippy with `-D warnings` passes; every `test result:` line reads `ok` with `0 failed` and `0 ignored`; `grep -rn '#\[ignore' core/` prints nothing. `bash tools/supply-chain/check-all.sh` exits 0 with its last line `check-all: PASS`.
- [ ] AC2 — **No new dependency, no unsafe.** `git diff --exit-code <base> -- Cargo.toml Cargo.lock core/Cargo.toml deny.toml` exits 0. `git diff <base> -- core/src` adds no line containing `unsafe`.
- [ ] AC3 — **Shell policy from the manifest.** Test `shell_policy_from_manifest` passes. For a test target with `demo_host` active, the generated policy equals `core/tests/enrolment/expected/demo_host.policy.json` byte for byte. It has one capability per `base` collection, named `demo_host/<collection>`, `kind` `collect`, with the manifest's parameters, step and extractor; `posture` is `observation_only`; it holds no `grants` key and no install content; it is one line of compact JSON ending with LF.
- [ ] AC4 — **Accepted by the shell executor itself.** Test `generated_shell_policy_accepted_by_shell_executor` passes. It writes the AC3 policy, and the policy generated for every immediate subdirectory of `modules/` whose collections are all `base` (when `modules/` exists), to `/tmp`, and runs `sh executors/shell/executor.sh` with that policy in stream mode:
  - `hello` reports `policy.state` `ok` and `posture` `observation_only`;
  - for `demo_host`, each capability called with the parameter values listed in the test answers `collected` (an `exit_code` of 127 is accepted), never `refused` and never `error`;
  - for every other module, each capability without parameters answers `collected`, and none answers `executor.policy_invalid`;
  - an unknown name answers `refused` / `policy.action_not_permitted`.
- [ ] AC5 — **HTTP policy from the manifests.** Test `http_policy_from_manifest` passes. With two appliance targets (RFC 5737 addresses) where `demo_api` is active, one where `demo_basic_api` is active, pins pasted, and no opt-in, the generated policy equals `core/tests/enrolment/expected/http.policy.json` byte for byte. In it:
  - each appliance target has `tls.trust` `pin` with its pasted pin, and the `credential_header` its module declares;
  - the internet destination of `demo_api` is a target with `tls.trust` `public_roots` and no `credential_header`;
  - `public_roots_file` equals the configured path;
  - each `GET` capability allows exactly the targets where its module is active, or its declared destination;
  - no capability has the method `POST` or `HEAD`.
- [ ] AC6 — **Accepted by the http executor itself.** Test `generated_http_policy_accepted_by_http_executor` passes. It runs `$CARGO_TARGET_DIR/debug/portulan-executor-http` (built by the same `build.sh` run; a missing binary fails the test) with the AC5 policy and the AC7 opted-in policy: `hello` reports `policy.state` `ok`; each capability, called with valid parameters and a credential of the declared form, answers `error` with an `http.*` code (the targets are unreachable under `--network none`), never `policy.*` and never `executor.policy_*`; an unknown name answers `policy.action_not_permitted`.
- [ ] AC7 — **Opt-in beyond GET (ADR 0037).** Test `methods_beyond_get_need_opt_in` passes:
  - the touches report of `demo_api` gives `opt_in_methods` `["HEAD", "POST"]` and opted-in methods `[]`;
  - `PUT /api/v1/modules/demo_api/methods` with `["POST"]` returns 200; the proposed revision of the http executor then has the `POST` capability with method `POST`, and still no `HEAD` capability;
  - `["DELETE"]` returns 400 `method_not_declared`; `["GET"]` returns 400 `method_needs_no_opt_in`;
  - `PUT` with `[]` gives a new proposed revision without the `POST` capability;
  - `grep -rn '"GET"' core/src/` finds the method word only where `GET` is excluded from the opt-in.
- [ ] AC8 — **No recompiling for a new module.** Test `unknown_module_generates_valid_policies` passes. It builds, in a temporary directory, one base module and one http module whose module name, collection names, file paths, argv words, header name, header prefix and destination host appear nowhere in `core/src/` (the test searches the source files for each). Both generate policies that pass the checks of AC4 and AC6. In addition, `grep -rniE 'opnsense|proxmox|openwrt|openmediavault|snapraid|smartctl|lidarr|navidrome|slskd|endoflife|pbsapitoken|pveapitoken' core/src` prints nothing.
- [ ] AC9 — **Deterministic output.** Test `generation_is_deterministic` passes: generating the same policies and commands twice, with the modules and targets supplied in reverse order the second time, gives byte-identical results.
- [ ] AC10 — **Touches report (ADR 0004, ADR 0024, ADR 0038).** Test `touches_report_lists_everything` passes. For each demo module, `GET /api/v1/modules/{module}/touches` returns 200 and lists every collection with its request, every `files_read`, `commands_run` and `http` entry, every internet destination, every credential with `kind`, `read_only` and `weaker_than_ssh_key: true`, and every install with its path and content byte-equal to the manifest. The `demo_privileged` sudoers install carries `runs_as_root: true`. A module built with `read_only: false` is listed with `read_only: false`. An unknown module returns 404 `module_not_loaded`; a refused module returns 409 `module_refused` with the loader's code.
- [ ] AC11 — **Activation needs the acknowledged touches.** Test `activation_requires_acknowledged_touches` passes:
  - activation without a `touches` member returns 400 `touches_required`;
  - with a `touches` member that differs in one install byte returns 409 `touches_changed`;
  - with the exact report returns 201 and a proposed revision one higher than before; the applied revision is unchanged;
  - activating a module twice returns 409 `module_already_active`;
  - `demo_api` on an executor target, and `demo_host` on an HTTP appliance, return 409 `module_kind_mismatch`; so does a module mixing `base` and `http` collections, on either kind.
- [ ] AC12 — **A changed module needs review.** Test `changed_touches_require_review` passes. After `demo_host` is active and acknowledged, the loader is given a copy whose `commands_run` gains one argv. The target lists the module as `review_required`; the proposed policy still holds exactly the previously acknowledged capabilities and installs of that module; after the new report is acknowledged, the proposed policy holds the new capability.
- [ ] AC13 — **Executor command content.** Test `enrolment_command_contents` passes for a target with `demo_host` and `demo_privileged`:
  - `sh -n` accepts the command;
  - it contains the policy of AC3 byte-equal inside a quoted heredoc, the shell executor script byte-equal to `executors/shell/executor.sh`, and exactly one `authorized_keys` line holding the test public key, a `command=` option naming the executor and the policy path, and `no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty`;
  - it contains no password, no `passwd` call and no `curl` or `wget`;
  - a sentinel private key placed in the vault for that target appears nowhere in the command or in any API response.
- [ ] AC14 — **The command does what it says, in a test root.** Test `enrolment_command_runs_in_test_root` passes. Run in a test root, the command exits 0 and:
  - creates the executor script, the policy and the `authorized_keys` file at the Q8 paths under the root, with the policy byte-equal to the generated one and mode 0644;
  - the stub log shows the account creation and `chown` of the policy to root;
  - writes `etc/sudoers.d/portulan-demo_privileged` whole, mode 0440, and appends only missing lines to a pre-existing non-`portulan` file;
  - prints one `portulan-host-key:` line per stub host key;
  - a second run leaves the tree byte-identical (no duplicated line);
  - run with the stub `id` printing `1000`, it exits non-zero and creates no file.
- [ ] AC15 — **Hostile manifests cannot inject.** Test `hostile_manifest_cannot_inject_shell` passes. Modules built by the test carry: install paths with `'`, `$(touch PWN)`, a space, a newline, `..`, a relative path, and a path into the account's `.ssh/` or the policy file; install contents with a line equal to every delimiter the generator could choose, `$(touch PWN)`, backticks, NUL and CR; argv words with quotes and `$(…)`. For each, the generator either refuses the module for that target with 409 `install_invalid` (the path cases and NUL), or the command, run in a test root, writes the content literally. After all runs, no file named `PWN` exists anywhere under the temporary directory's parent, and no file was created outside the test root.
- [ ] AC16 — **Sudo rules are exact (ADR 0026, ADR 0027).** Test `sudo_rules_must_be_exact` passes. An install under `/etc/sudoers.d/` is accepted only when each line reads `<account> ALL=(root) NOPASSWD: <absolute path> <arguments>`, where `<account>` is the reserved placeholder `{account}` in the manifest and the target's account name after expansion, and its command and arguments equal, after placeholder expansion, the argv that follows `sudo -n` in a `run` request of the same manifest. Each of these returns 409 `sudo_rule_not_exact` at activation: `ALL` as command, `*`, `?`, `[`, `!`, `sudoedit`, `SETENV`, any tag other than `NOPASSWD`, `(ALL)`, another user, a relative path, and a command matching no declared argv.
- [ ] AC17 — **Grant values.** Test `grant_values_expand_install_lines` passes. With grant values `disk` = `["/dev/sda", "/dev/sdb"]`, the `demo_privileged` sudoers file in the command has exactly two lines, one per value. A value failing the declared pattern returns 400 `parameter_invalid`. With no value, the line is omitted, and the target lists the dependent collection under `grant_values_missing`. Test `reserved_placeholders_expand_from_the_target` passes: on a target whose account is `collector`, a demo install line `{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read {disk}` gives lines starting with `collector `; a demo install with the three lines `{executor_path}`, `{policy_path}`, `{account_home}/.ssh/authorized_keys` gives the Q8 paths and the account's home; a module declaring a parameter named `account`, a line with two parameter placeholders, and a line with `{unknown}` each return 409 `install_not_allowed`.
- [ ] AC18 — **Host-key pinning (ADR 0011, ADR 0029).** Test `host_key_pinning` passes:
  - posting the command's printed block pins each `portulan-host-key: <type> SHA256:<43 base64 characters>` line and ignores other lines;
  - a block with no valid line, or a malformed fingerprint, returns 400 `fingerprint_invalid` and pins nothing;
  - posting a different block returns 409 `pin_already_set`, unless `replace: true`, which pins it and keeps the previous pins in the target's history;
  - `verify_host_key` returns `not_pinned` before pinning, `match` for a pinned fingerprint and `mismatch` for another one.
- [ ] AC19 — **HTTP appliance enrolment (ADR 0024, ADR 0035).** Test `http_appliance_enrolment` passes:
  - `GET /api/v1/targets/{appliance}/policy` returns 409 `no_command_for_appliance`;
  - `PUT …/tls-pin` accepts `sha256:<64 lowercase hex>` and the `openssl x509 -noout -fingerprint -sha256` form (`sha256 Fingerprint=AB:CD:…`, any letter case), and stores both as `sha256:<64 lowercase hex>`; anything else returns 400 `fingerprint_invalid`;
  - `PUT …/credential` with `{"value": …}` for a `value` module and `{"user_id": …, "password": …}` for a `basic` module returns 204; the other shape returns 400 `credential_invalid`; on an executor target it returns 409 `credential_not_applicable`;
  - `GET` of the target shows `credential.set: true`, the optional `expires_at`, `weaker_than_ssh_key: true` and each module's `read_only` value;
  - sentinel credential values appear in no API response, no error body, no generated policy and no command.
- [ ] AC20 — **The http executor's policy reaches its file by a command (Q4).** Test `http_executor_policy_command` passes. `GET /api/v1/http-executor/policy` returns the proposed policy, the diff and a command. Run in a test root, the command writes the policy byte-equal at its Q8 path, mode 0644, chowned to root (stub log), and exits non-zero without root.
- [ ] AC21 — **Revisions, diff and confirmation (ADR 0025).** Test `revision_diff_and_confirmation` passes. After `demo_host` is activated, the diff lists its capabilities and install as added; after confirmation of that revision, the applied revision equals it and no command is proposed; confirming any other revision returns 409 `revision_mismatch`. After a further change, the diff names exactly the changed capability.
- [ ] AC22 — **Deactivation.** Test `deactivation_removes_capabilities_and_owned_files` passes. Deactivating `demo_privileged` gives a proposed policy without its capabilities. The command, run in a test root after the AC14 enrolment, removes `etc/sudoers.d/portulan-demo_privileged`, leaves appended lines in non-`portulan` files, and the diff lists those lines under `left_in_place`.
- [ ] AC23 — **Target parameters.** Test `target_parameters_validated` passes. Values for parameters declared by an active module's collections are stored and returned; an undeclared name, a wrong type or a pattern failure returns 400 `parameter_invalid`; storing a value changes no policy byte.
- [ ] AC24 — **Fixed routes and closed codes (ADR 0005).** Test `api_routes_and_codes_are_closed` passes: the handler's route table equals the scope 9 table; activating every demo module adds no route; the set of error codes equals the scope 9 list; every code is produced by at least one test of this spec; an unknown route returns 404 `not_found`; a body that is not strict JSON (duplicate key, trailing data) returns 400 `invalid_request`; every error body is a problem details object with `type`, `title`, `status` and `code`. Test `enrolment_api_is_mounted_behind_the_session` passes: through the HTTP layer of SPEC-login-and-local-accounts, driven as a function, `GET /api/v1/targets` returns 401 `auth.required` without a session and 200 with one.
- [ ] AC25 — **Published schema.** `schemas/enrolment-api.schema.json` exists and declares draft 2020-12. Test `enrolment_schema_matches_api` passes: the schema names every route and every error code of scope 9 and no other, and every fenced `json` block in `docs/enrolment.md` parses strictly.
- [ ] AC26 — **Manifest keys reach the policy (Q6).** Test `credential_header_and_destinations_reach_the_policy` passes: `demo_api` loads through SPEC-module-runtime's loader unchanged; its credential `header` becomes the `credential_header` of each of its appliance targets; its `touches.internet` entry becomes a `public_roots` target; a request with a `destination` is allowed on that target only; a `path` with `?` gives the path template and the `query` list of scope 11; a `demo_api` request with `stream: {events: 1, within_seconds: 5, discard: 1}` gives a step with the same `stream` object, and the generated policy is accepted by SPEC-http-executor's policy check. `git diff <base>` changes no test of SPEC-module-runtime.
- [ ] AC27 — **Generic test data.** Every file under `core/tests/enrolment/` uses only RFC 5737 or RFC 3849 addresses and host names under `.example`, `.test` or `.invalid`, as checked by the generic-data rule of SPEC-module-runtime AC26, applied by test `enrolment_examples_are_generic`.
- [ ] AC28 — **Documentation.** `docs/enrolment.md` exists, in English, with the sections `## Executor targets`, `## HTTP appliances`, `## Touches before activation`, `## Methods beyond GET`, `## Policy generation`, `## Pasted commands`, `## Revisions`, `## API`, `## Error codes` and `## Not verified on real devices` (the last one lists U3, U4 and the ADR 0029 live test as open). It cites the ADRs it applies and marks every rule no Accepted ADR backs as a choice of this specification. `docs/modules.md` has a section for the scope 11 keys.
- [ ] AC29 — **Scope and decisions untouched.** `git diff --name-only <base>` lists only paths matching the Files scope. Nothing changes in `CLAUDE.md`, `docs/adr/`, `docs/open-questions.md`, `docs/glossary.md`, `docs/drafts/`, `deny.toml`, `executors/`, `modules/`, `tools/` or `specs/`.

## Out of scope

- The screens. SPEC-front-end-v1 has the opt-in toggle only (its AC40). The touches review, the enrolment and pasting forms and the wording of the warnings are in no spec yet. This spec gives codes and data, not sentences.
- The HTTP server, authentication and sessions (SPEC-login-and-local-accounts, Q1). Persistence in PostgreSQL (Q2; in no spec yet). Encryption of the vault at rest (Q3).
- The SSH transport, connecting to targets, scheduling collections, comparing the `hello` digest, and raising the alert when a pinned fingerprint changes. This spec provides `verify_host_key` only.
- Module arrival (link, URL, archive), hash pinning, automatic update and new-version notices (ADR 0004).
- Postures 2 and 3 and actions (ADR 0007, ADR 0008); key rotation and expiry of SSH keys; removing a target entirely from the device (Q22).
- Optional collections inside a module. ADR 0040 puts the OPNsense "Status: Services" option of ADR 0029 into a second module, so a module's collections are always activated together (Q25).
- Plain `http://` appliances; any test on a real device or over a real SSH session; settling U3, U4 or the ADR 0029 live test.
- The MCP (ADR 0009).

## Risks

- **A third-party module writes as root through its installs.** The pasted command runs as root. Apart from the sudo exactness check and the path rules (AC15, AC16), the only safeguard is that the user sees every install verbatim before activation (ADR 0004). A user who pastes without reading grants whatever the module declares.
- **Sudo rules are checked lexically only.** No pinned image has `sudo` or `visudo`. Whether sudoers accepts every argument form the modules use (for example `>&1`) is UNVERIFIED.
- **Account creation, `authorized_keys` options and fingerprint printing differ between OpenSSH and Dropbear.** U4 (Dropbear filtering `command=`) and the Dropbear fingerprint output format are UNVERIFIED. The ADR 0029 live test of the OpenWrt account has not run. The command uses feature detection and stub-based tests; real behaviour is unknown.
- **The shell executor inside the build container.** AC4 assumes `sh` (dash) and `awk` (mawk) in the pinned `rust` image, as on the dash label of SPEC-shell-executor. UNVERIFIED; if absent, the Builder stops and reports instead of skipping.
- **The http executor binary path.** AC6 assumes `build.sh` builds the workspace binaries before `cargo test` and that `CARGO_TARGET_DIR` is set in the container (ADR 0016 lists it). If not, the Builder stops and reports.
- **Paste size.** Embedding the shell executor script makes the command tens of kilobytes. Some terminals or SSH clients may mangle long pastes (tabs, line length). UNVERIFIED.
- **State is lost at restart** until a spec binds the store trait to PostgreSQL. No spec in the queue does. Pins and credentials would have to be pasted again.
- **Targets here, sources there.** SPEC-collection-scheduling-and-storage schedules "sources" and keeps them in PostgreSQL. This spec keeps targets, activations and parameters behind its own store trait. Nothing yet creates a source from an enrolled target, so an enrolment does not start a collection until a spec joins the two.
- **No digest check.** Without a hash function (Q19), the core trusts the user's confirmation that the command ran; a forgotten paste leaves collections refused, which is visible but not explained by the core.
- **Manifest text is third-party data.** Paths, argv and install contents shown in the touches report are untrusted; the front end must render them as text.

## Open questions

- Q1 — **HTTP listener.** The core's HTTP server comes from SPEC-login-and-local-accounts, on which this spec depends. Options: (a) a handler function here, mounted through that spec's mount point, tested by direct calls; (b) a second listener here.
  Default: (a). It adds no dependency and keeps every criterion offline.
- Q2 — **Persistence.** Options: (a) a store trait with an in-memory implementation here, and the PostgreSQL implementation in a follow-up spec; (b) PostgreSQL here.
  Default: (a). How a PostgreSQL server reaches the `--network none` build container is the blocking question of SPEC-collection-scheduling-and-storage.
- Q3 — **Vault at rest.** ADR 0002 says the core holds a vault; no ADR says how secrets are protected at rest. Options: (a) a vault trait here, protection at rest decided later by the maintainer; (b) encryption here with a new crate.
  Default: (a). Secrets are write-only through the API in either case.
- Q4 — **Who writes the http executor's policy file?** ADR 0035 says the pasted command "concerns only targets that run an executor"; the http executor runs next to the core. Options: (a) the core writes the file itself; (b) a command pasted on the core host, like any executor; (c) the core writes GET-only changes, and a pasted command is needed beyond GET.
  **Blocking.** No default is applied without the maintainer's answer, because each option touches a decision of his:
  - (b) adds a command to paste as root on the core host at every appliance enrolment and at every opt-in. ADR 0035 describes that enrolment as creating the key and pasting it into Portulan with the TLS fingerprint, and ADR 0037 places the opt-in "in the front end";
  - (a) lets the core write the policy that bounds the executor next to it. ADR 0008 calls a core that manages rights "delegated management", and does not make it the default;
  - (c) is in between.

  Scope 5, AC20 and the two `http-executor/policy` routes are written for (b). With (a) they are replaced by a write of the file by the core, and with (c) the command is needed only when a method beyond GET is added.
  Answer: (a) the core writes the http executor's policy file itself; no pasted command on the core host, decided by the maintainer on 10 December 2026 ("Le cœur l'écrit"). Scope 5, AC20 and the two `http-executor/policy` routes are rewritten for a write by the core.
- Q5 — **Scope of the opt-in.** Options: (a) per module, for the whole installation; (b) per module and per target.
  Default: (a), from the maintainer's words « un settings par module ».
- Q6 — **Manifest keys for HTTP policies.** The collector modules are built before this spec and need a credential header and an internet destination in their manifests.
  Answer: SPEC-module-runtime defines them (its Q27 and AC38), so that the modules built before this spec can use them. This spec only reads them (scope 11).
- Q7 — **Capability names.**
  Default: `<module>/<collection>`, since two modules may declare the same collection name. A name the executor's documented name rules reject gives 409 `capability_name_invalid` at activation.
- Q8 — **Paths and account on the target.**
  Default: account `portulan`, a per-target value that modules write as `{account}` (scope 7; SPEC-executor-side-collectors Q5); executor `/usr/lib/portulan/executor.sh`; policy `/etc/portulan/policy.json`, root-owned, mode 0644; log directory `/var/log/portulan/`, owned by the account. The generated shell policy carries `limits.max_output_bytes` 1048576 and `limits.timeout_s` 60 instead of the shell executor's defaults (65536 and 5): SPEC-executor-side-collectors reads full package lists, which exceed 64 KiB on an ordinary host, and runs `smartctl` and `snapraid status`, which can take longer than 5 s. The limits are global to a policy (the shell executor has no per-capability limit); a small router gets the same values. On the core host, the http executor's policy at `/etc/portulan/http-executor.policy.json`, root-owned, mode 0644. All paths are configuration of the core, not module data.
- Q9 — **Root once at enrolment.** Creating an account and installing grants needs root.
  Default: the command is run once as root (contract draft C5.28 (a)) and refuses otherwise. The account is created with `useradd --system` when present, else `adduser -S -D` (BusyBox), else the command stops with a message. It gets no password and no login shell beyond what the forced command needs.
- Q10 — **How the executor reaches the target.** Options: (a) the command embeds the shipped `executors/shell/executor.sh`, read by the core from a configured path; (b) the target downloads it from the core.
  Default: (a). (b) needs the target to reach the core over the network, plus an integrity check.
- Q11 — **The `authorized_keys` line.**
  Default: `command="/usr/lib/portulan/executor.sh --policy /etc/portulan/policy.json",no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty <public key> portulan-<target>`, in stream mode. OpenSSH's `restrict` is not used, because whether Dropbear accepts it is UNVERIFIED (U4).
- Q12 — **SSH key pair.** Options: (a) one ed25519 pair per target, made by the host's `ssh-keygen` behind a key-source interface; (b) one pair per core; (c) a Rust crate (a new dependency, the maintainer's choice).
  Default: (a), the contract draft's C5.26 (a). Tests use an arranged key source. Whether `ssh-keygen` exists on the core host is a deployment matter.
- Q13 — **Which host keys are printed and pinned.**
  Default: the command prints every host key it finds, with `ssh-keygen -l -E sha256` when present, else `dropbearkey -y`. The user pastes the block, and every valid line is pinned. Replacing a pin needs `replace: true`.
- Q14 — **TLS fingerprint.** SPEC-http-executor Q26 leaves to this spec whether Portulan fetches the certificate and shows its fingerprint. Options: (a) the user pastes it, in either of the two forms of AC19; (b) the core connects first and shows the fingerprint for confirmation.
  Default: (a). (b) is trust on first use with an extra step, which ADR 0029's "copied from the target" does not describe.
- Q15 — **What an install does.** `touches.installs` is `{path, content}` with no mode and no append flag.
  Default: a file whose base name starts with `portulan` is written whole (mode 0440 under `/etc/sudoers.d/`, 0644 otherwise, owned by root) and removed when its module is deactivated. Any other file gets the missing lines of `content` appended, never removed, and listed under `left_in_place` at deactivation.
- Q16 — **Rules on install paths and the sudo check in the core.**
  Default: a path must be absolute, normalised, in `[A-Za-z0-9._/-]` plus `_` (module names carry underscores, as in `portulan-demo_privileged`), and must not be the account's `.ssh/` directory, the executor or the policy. Lines under `/etc/sudoers.d/` must pass AC16. sudo is an operating-system mechanism named by ADR 0026 and ADR 0027, not a service. Any other install is allowed and shown verbatim, so a future module needs no change to the core.
- Q17 — **Values for sudo lines expanded at enrolment.** SPEC-executor-side-collectors expands one line per disk "at enrolment", when the core has not yet read the disks. Options: (a) the user supplies the values through the API, checked against the declared pattern; (b) the core proposes them from a first collection.
  Default: (a). (b) needs scheduling and storage, out of scope.
- Q18 — **Which parameters the user enters at enrolment** (for example a node name). The manifest does not mark them.
  Default: the API accepts values for any parameter declared by an active module's collections. Using them at collection time belongs to the scheduling spec.
- Q19 — **How the core knows the command ran.** The executor's `hello` reports a SHA-256 digest of its policy, and the core has no hash function. Options: (a) the user confirms; (b) add a SHA-256 crate and compare digests (a dependency the maintainer chooses).
  Default: (a). The confirmation is labelled as the user's.
- Q20 — **Which modules fit which target.**
  Default: an executor target takes modules whose collections are all `base`; an HTTP appliance takes modules whose collections are all `http`; a mixed module is refused on both. This also keeps a module from running `read_file` or `run` steps on the core host through the http executor's base steps.
- Q21 — **An active module whose touches change.**
  Default: it is marked `review_required`, and the proposed policy keeps its last acknowledged capabilities and installs until the user acknowledges the new report (ADR 0004: the user sees before it applies).
- Q22 — **Removing a target from the device.**
  Default: out of scope. Deleting a target in the core is not offered by this spec, so no orphan account is left without the user knowing.
- Q23 — **Vocabulary.**
  Default: the words of the ADRs (enrolment, target, policy, posture, touches, pin). The new names `revision`, `grant values`, `review_required` and `left_in_place` are listed in `docs/enrolment.md` as Portulan terms. Updating `docs/glossary.md` is left to the main session.
- Q24 — **Wording of warnings.**
  Default: the API returns codes and flags (`weaker_than_ssh_key`, `read_only`, `runs_as_root`); the sentences, in each language, belong to the front end.
- Q25 — **Optional privileges within a module** (ADR 0029: "Status: Services" is offered as an option with a warning).
  Answer: given by ADR 0040: "OPNsense 'Status: Services' is carried by a second module." The manifest keeps no notion of an optional collection; a module's collections are activated together. Two modules active on one HTTP appliance target share that target's credential (scope 8).
- Q26 — **The hand-written `policy-fragment.json` files.**
  Answer: given by ADR 0040: they are dropped. SPEC-executor-side-collectors ships none, and AC4 of this spec is the test of the generated policy for every module under `modules/`.
- Q27 — **How does the generator know a `read_file` request is a glob?** SPEC-module-runtime's manifest has one form for `read_file`, an absolute path; the shell executor's policy marks a glob with `"glob": true`.
  Default: a path that contains `*` is a glob. No manifest key is added, so the loader is unchanged. The generator adds no check of its own: a glob path with whitespace makes the shell executor answer `executor.policy_invalid`, which AC4 shows for any module under `modules/`. Test `shell_policy_from_manifest` (AC3) covers one `read_file` with `*` and one without in `demo_host`.

**Shared files.** `core/**` is shared with SPEC-core-model-and-collector-output (owner of `core/src/lib.rs` and the collector-output types), SPEC-module-runtime (owner of the manifest loader, the module test runner and `docs/modules.md`) and SPEC-login-and-local-accounts (owner of `core/src/http/`, `core/src/auth/` and `core/src/main.rs`). This spec is built after the three (Depends on). It creates its own submodules under `core/src/` and `core/tests/enrolment/`, adds module declarations to `lib.rs`, adds the one mount call to `core/src/main.rs`, does not change the loader, and adds one section to `docs/modules.md`. `schemas/**` belongs to SPEC-core-model-and-collector-output; this spec adds only `schemas/enrolment-api.schema.json`. `executors/shell/**` (SPEC-shell-executor), `executors/http/**` (SPEC-http-executor), `modules/**` (the collector specs) and `tools/**` are only read.
