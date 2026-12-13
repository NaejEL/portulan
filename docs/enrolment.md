# Policy generation and enrolment

This page describes how the core turns module manifests into local policies, how a target is enrolled, and the API that carries it. It applies ADR 0002, ADR 0004, ADR 0005, ADR 0008, ADR 0011, ADR 0013, ADR 0017, ADR 0023, ADR 0024, ADR 0025, ADR 0026, ADR 0027, ADR 0029, ADR 0034, ADR 0035, ADR 0036, ADR 0037 and ADR 0038. Where a rule rests on no Accepted ADR, the text says it is a choice of SPEC-policy-generation-and-enrolment. The core knows no service (ADR 0002): everything below comes from a manifest or from the user.

The published schema of the API is [`schemas/enrolment-api.schema.json`](../schemas/enrolment-api.schema.json). The code is in `core/src/enrolment/`.

## Portulan terms

These words are not in a standard. They are Portulan terms (choice of the specification, Q23):

- **revision**: a number that grows each time the policy a target or the http executor would receive changes. A target has a proposed revision and an applied revision.
- **grant values**: the values the user gives for a `{parameter}` placeholder in the content of an install, for example one disk per sudoers line.
- **`review_required`**: the flag of an active module whose manifest touches changed since the user acknowledged them.
- **`left_in_place`**: the lines a deactivated module appended to a file it did not own, which the command does not remove.

Other words are those of the ADRs: enrolment, target, policy, posture, touches, pin.

## Executor targets

An executor target is a machine that runs the shell executor (ADR 0011). The user gives a label, an address, an SSH port (default 22) and an account name (default `portulan`).

- The core makes one SSH key pair per target and keeps the private half in the vault (ADR 0002). The API never returns it. Secrets are write-only through the API (choice of the specification, Q3, Q12).
- Access is by key only, never by password (ADR 0008). The posture is `observation_only` (ADR 0008).
- The pasted command prints the host keys of the target. The user pastes that text back, and the core pins every valid `portulan-host-key: <type> SHA256:<base64>` line (ADR 0011, ADR 0029). A block with no valid line, or with a malformed line, pins nothing (`fingerprint_invalid`). A different block is refused (`pin_already_set`) unless the user sends `replace: true`; the previous pins then stay in `host_key_history`. A fingerprint that changes is an alert (ADR 0029); raising it belongs to the transport, which this specification does not provide. The pure function `verify_host_key` returns `match`, `mismatch` or `not_pinned`.
- A module may declare parameters the target needs, such as a node name. The user stores values for them (`PUT /api/v1/targets/{target}/parameters`). Each value is checked against the declared type and pattern. Storing a value changes no byte of any policy; the scheduler uses it later.

## HTTP appliances

An appliance is read over HTTP by the http executor next to the core (ADR 0023). No command is generated for it: the pasted command concerns only targets that run an executor (ADR 0035). The API answers `no_command_for_appliance` to a policy request on an appliance.

- The user creates a key on the appliance and pastes it into Portulan (ADR 0035). The credential goes to the vault and is never returned. Its form follows the header the module declares: `{"value": "…"}` for the form `value`, `{"user_id": "…", "password": "…"}` for the form `basic`. An optional `expires_at` (RFC 3339) is kept (ADR 0024).
- The interface must show the credential as weaker than an SSH key (ADR 0024): the target view carries `weaker_than_ssh_key: true`, and each active module carries its `read_only` value. A key that is not read-only is still delivered, with a visible warning (ADR 0038). The sentence belongs to the front end (choice of the specification, Q24).
- The user pastes the TLS fingerprint of the appliance. The core accepts `sha256:<64 lower-case hex>` and the output of `openssl x509 -noout -fingerprint -sha256` (`sha256 Fingerprint=AB:CD:…`, any letter case), and stores `sha256:<64 lower-case hex>`. The core does not connect first to fetch it (choice of the specification, Q14).
- An appliance stays pinned by fingerprint (ADR 0038). A module that declares an internet destination, such as a public list of release dates, is read through a target that trusts the public roots of the core's host.

A module fits a target by the kind of its collections: an executor target takes modules whose collections are all `base`, an appliance takes modules whose collections are all `http`, and a module that mixes them is refused on both with `module_kind_mismatch` (choice of the specification, Q20).

## Touches before activation

The user sees what a module touches before it is activated (ADR 0004). `GET /api/v1/modules/{module}/touches` returns a report read from the loader:

- each collection with its request;
- `files_read`, `commands_run`, `http`, `internet`;
- each credential with `kind`, `read_only` and `weaker_than_ssh_key: true`;
- each install with its path and content verbatim, and `runs_as_root: true` for a file under `/etc/sudoers.d/`;
- `opt_in_methods` and `opted_in_methods`;
- the coverage degrees.

The text of the report is the module's. It is third-party data: the front end renders it as text.

Activation (`POST /api/v1/targets/{target}/modules`) must echo the report the user saw. Without a `touches` member the answer is `touches_required`; with a report that differs from the current one, `touches_changed`. When the manifest of an active module changes later, the module is marked `review_required` and the proposed policy keeps the capabilities and installs the user last acknowledged, until he acknowledges the new report with the same call (choice of the specification, Q21). A module's collections are always activated together (ADR 0040, Q25).

## Methods beyond GET

The manifest declares the request methods it uses. Anything beyond `GET` is an explicit opt-in by the user, in the front end (ADR 0037). The setting is per module, for the whole installation (choice of the specification, Q5, from the maintainer's words « un settings par module »).

- `GET /api/v1/modules/{module}/methods` and `PUT /api/v1/modules/{module}/methods` read and set the accepted methods.
- A method the module declares beyond the default one is accepted. The default method needs no opt-in (`method_needs_no_opt_in`), and a method the module does not declare is refused (`method_not_declared`).
- A capability whose method needs the opt-in is in the http executor's policy only after it. Each change gives a new revision.
- The core holds no list of methods: it reads the declared words from the manifest. The word of the default method is written only where the manifest module and the HTTP layer set it aside.

## Policy generation

Both generators are pure functions, deterministic: compact JSON on one line ending with LF, keys in alphabetical order, capabilities sorted by name. A capability is named `<module>/<collection>`, since two modules may declare the same collection name (choice of the specification, Q7). A name an executor refuses gives `capability_name_invalid`.

**Shell policy** (format in `docs/protocol/executor-base.md`, section 13). One capability per `base` collection, `kind` `collect`, with its typed parameters, its step and its extractor copied from the manifest. A `read_file` path that contains `*` is written with `"glob": true`; any other path is a plain file (choice of the specification, Q27). A whole word of a `run` request equal to `{parameter}` becomes `{"param": "<parameter>"}`. The anchors of a parameter pattern are dropped, as the executors' dialect has none. `posture` is `observation_only`. `limits` are 1 048 576 bytes of output and 60 seconds, instead of the executor's defaults: some modules read long package lists and run slow tools (choice of the specification, Q8). Grants and installs never enter the policy; they go into the command.

**http policy** (format in `docs/protocol/executor-http.md`, section 5). One `pin` target per appliance that has a pasted pin, named by the id of the target; one `public_roots` target per internet destination, named `<module>.<destination>`, with no credential header; `public_roots_file` from the core's configuration (ADR 0038). One capability per `http` collection, allowing exactly the targets where its module is active or its declared destination, with the method, the path template, the `query` and the `stream` of the manifest, and the extractor `whole`. How the keys of the manifest become entries is in [`modules.md`](modules.md).

An example of a capability of the shell policy:

```json
{"kind":"collect","name":"demo_privileged/read_disk","params":[{"name":"disk","pattern":"/dev/(sd[a-z]|vd[a-z])","type":"string"}],"steps":[{"run":["sudo","-n","/usr/sbin/demo-tool","--read",{"param":"disk"}]},{"extract":{"kind":"whole"}}]}
```

An example of a capability of the http policy:

```json
{"kind":"collect","name":"demo_api/node_status","params":[{"name":"node","pattern":"[a-z0-9-]{1,32}","type":"string"}],"steps":[{"http_request":{"method":"GET","path":"/api/nodes/{node}/status","query":[{"name":"detail","value":"1"},{"name":"who","param":"node"}]}},{"extract":{"kind":"whole"}}],"targets":["t1"]}
```

**Who writes the http executor's policy.** The core writes it itself, atomically (a temporary file in the same directory, then a rename), with mode 0644, at `/etc/portulan/http-executor.policy.json` (configurable). This is the maintainer's answer to Q4, on 10 December 2026: « Le cœur l'écrit ». There is no pasted command on the core host. The write happens when the user confirms the proposed revision (`POST /api/v1/http-executor/policy/confirm`); until then the API only shows the proposal and the difference. The file belongs to the user the core runs as; making that user root, or giving the file to root, is a matter of deployment.

## Pasted commands

The command of an executor target is a POSIX `sh` text, made per target and per revision, to be run once as root on the target (ADR 0008, ADR 0025). The user sees what changes before running it (ADR 0025): the difference comes with the command. A command is produced only while a revision is pending.

A first command, in order:

1. refuses to run when `id -u` is not 0;
2. creates the account when it is absent, with `useradd --system` when present, else `adduser -S -D` (BusyBox), else stops with a message. The account gets no password (choice of the specification, Q9);
3. writes the shell executor script, byte for byte the shipped `executors/shell/executor.sh`, read from a configured path (choice of the specification, Q10);
4. writes the policy atomically (temporary file, then rename), owned by root, mode 0644 (choice of the specification, Q8);
5. writes the installs of the active modules (choice of the specification, Q15): a file whose base name starts with `portulan` is written whole, mode 0440 under `/etc/sudoers.d/` and 0644 elsewhere, owned by root, and removed when its module is deactivated; any other file gets the missing lines appended, never removed;
6. adds one `authorized_keys` line for the target's public key, with a forced command and restrictions (choice of the specification, Q11): `command="<executor> --policy <policy>",no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty <type> <key> portulan-<target>`. OpenSSH's `restrict` is not used, because whether Dropbear accepts it is unverified;
7. prints one `portulan-host-key: <type> SHA256:<base64>` line per host key, with `ssh-keygen -l -E sha256` when present, else `dropbearkey -y` (choice of the specification, Q13, ADR 0029).

An update writes only the new policy, the installs that are new or changed, and removes the files the deactivated module owned whole. The text never has a password or a download. Where the choice of a program varies between systems (`useradd` or `adduser`, `ssh-keygen` or `dropbearkey`), it tests for the program with `command -v` first. It also calls standard utilities without a check (`mkdir`, `rm`, `cat`, `mv`, `chmod`, `chown`, `id`, `tail`, `grep`, `sed`, `tr`, `head`, `awk`), which it assumes every POSIX or BusyBox system has. Every write step stops the command with a non-zero exit when it fails. A destination that is a symbolic link or a directory is refused before anything is written, so `mv` never moves a file into it. An account that already exists with a home other than the configured one stops the command, because SSH would never read the key written under the configured home; the home is read from `/etc/passwd` (under the root prefix) with `awk`.

**Safety of the text.** Every byte that comes from a manifest or from the user reaches the shell only as quoted heredoc data or as a single-quoted word. A heredoc delimiter is `PORTULAN_DATA_<n>` with the first `n` for which no data line equals it. Install paths must be absolute and normalised, use only `A-Z a-z 0-9 . _ / -`, and may not be the executor, the policy or the account's `.ssh` directory (`install_invalid`; choice of the specification, Q16). Content with a NUL byte is refused.

**Placeholders.** The content of an install is expanded line by line. `{account}`, `{account_home}`, `{executor_path}` and `{policy_path}` are filled from the target. A line with a `{parameter}` placeholder gives one line per grant value, and no line when there is none; the collection is then listed in `grant_values_missing`. A module parameter named like a reserved placeholder, a line with two different parameter placeholders and a `{…}` that is neither reserved nor a declared parameter are refused with `install_not_allowed` (choice of the specification, Q17).

**Sudo rules** (ADR 0026, ADR 0027). A file under `/etc/sudoers.d/` is accepted only when each line reads `{account} ALL=(root) NOPASSWD: <absolute path> <arguments>`, where the command and the arguments equal the argv that follows `sudo -n` in a `run` request of the same manifest. Anything else is `sudo_rule_not_exact`. The check is lexical: no `sudo` or `visudo` is available to the tests.

**Risk: other locations run as root too.** The exactness check covers only files under `/etc/sudoers.d/`. An install to `/etc/sudoers` or to any other location that root runs or reads (a cron file, a shell profile, a systemd unit) is not checked for its content, because the path rules of Q16 allow it. The command runs as root, so the only safeguard is that the user reads every install verbatim before activation (ADR 0004).

## Revisions

Each executor target, and the http executor, has a proposed revision and an applied revision. Any change of what the target would receive makes a new proposed revision. `GET /api/v1/targets/{target}/policy` returns the proposed policy, the difference from the applied one and the command. The difference lists capabilities added, changed and removed; installs added, changed, removed and `left_in_place`; methods and targets added and removed.

The user confirms that he ran the command with `POST /api/v1/targets/{target}/policy/confirm`. The core cannot check that the command ran, because it has no hash function to compare the digest that `hello` reports with the policy (choice of the specification, Q19). The confirmation is the user's word. A revision other than the proposed one gives `revision_mismatch`.

```json
{
  "target_id": "t1",
  "proposed_revision": 2,
  "applied_revision": 0,
  "pending": true,
  "command_kind": "enrolment",
  "diff": {
    "capabilities": { "added": ["demo_host/hostname"], "changed": [], "removed": [] },
    "installs": { "added": [], "changed": [], "removed": [], "left_in_place": [] },
    "methods": { "added": [], "removed": [] },
    "targets": { "added": [], "changed": [], "removed": [] }
  }
}
```

The state is kept behind a store trait, with an in-memory implementation. State is lost at restart until a specification binds the store to PostgreSQL (choice of the specification, Q2).

## API

The handler is mounted at `/api/v1/` through the mount point of the login layer, so every route needs a valid session. The routes are fixed (ADR 0005): a module enriches the content of a body, never the routes. Adding a module adds no route. A request body is strict JSON: a duplicate key, trailing data or an unknown member is `invalid_request`.

| Route | Purpose |
|---|---|
| `GET /api/v1/modules` | loaded and refused modules, with their kind |
| `GET /api/v1/modules/{module}/touches` | the touches report |
| `GET /api/v1/modules/{module}/methods` | the methods beyond the default one |
| `PUT /api/v1/modules/{module}/methods` | accept methods beyond the default one |
| `POST /api/v1/targets` | create a target |
| `GET /api/v1/targets` | list targets |
| `GET /api/v1/targets/{target}` | read a target |
| `POST /api/v1/targets/{target}/modules` | activate a module with its acknowledged touches |
| `DELETE /api/v1/targets/{target}/modules/{module}` | deactivate a module |
| `PUT /api/v1/targets/{target}/grant-values` | grant values |
| `PUT /api/v1/targets/{target}/parameters` | target parameters |
| `POST /api/v1/targets/{target}/host-keys` | pin the printed host keys |
| `PUT /api/v1/targets/{target}/credential` | the credential of an appliance |
| `PUT /api/v1/targets/{target}/tls-pin` | the TLS pin of an appliance |
| `GET /api/v1/targets/{target}/policy` | proposed policy, difference, command |
| `POST /api/v1/targets/{target}/policy/confirm` | confirm a revision |
| `GET /api/v1/http-executor/policy` | proposed http policy and difference |
| `POST /api/v1/http-executor/policy/confirm` | the core writes the http policy |
| `GET /api/v1/targets/{target}/modules/{module}/listening` | the listening settings of a module on a target, with their state, or the proposal |
| `PUT /api/v1/targets/{target}/modules/{module}/listening` | confirm, change or remove the listening settings |
| `GET /api/v1/stream-receiver/policy` | the policy of the stream receiver in force, and its revision |

An example of an activation body: the `touches` member is the report as the API returned it.

```json
{ "module": "demo_host", "touches": { "module": "demo_host", "…": "the report, unchanged" } }
```

An error is an RFC 9457 problem details object served as `application/problem+json`, with a `code` member (as in `docs/api/auth.md`):

```json
{ "type": "about:blank", "title": "Touches required", "status": 400, "code": "touches_required", "detail": "activation needs the touches report the user saw" }
```

The API returns codes and flags (`weaker_than_ssh_key`, `read_only`, `runs_as_root`, `review_required`); the sentences belong to the front end (Q24).

## Error codes

The list is closed. `module_refused` carries the loader's code in a `refusal` member.

| Code | Status | When |
|---|---|---|
| `invalid_request` | 400 | the body is not strict JSON of the expected shape, or a value is out of range |
| `not_found` | 404 | no such route or target |
| `module_not_loaded` | 404 | no such module |
| `module_refused` | 409 | the loader refused the module |
| `module_kind_mismatch` | 409 | the module does not suit the kind of target, or two modules of an appliance declare different headers |
| `module_already_active` | 409 | the module is active with the same manifest |
| `module_not_active` | 409 | deactivating a module that is not active |
| `touches_required` | 400 | activation without the report |
| `touches_changed` | 409 | the echoed report differs from the current one |
| `method_not_declared` | 400 | the module does not declare this method |
| `method_needs_no_opt_in` | 400 | the method is the default one |
| `install_invalid` | 409 | an install path or content breaks the rules of the command |
| `install_not_allowed` | 409 | a reserved parameter name, two parameter placeholders in a line, or an unknown placeholder |
| `sudo_rule_not_exact` | 409 | a sudo rule is not exact |
| `parameter_invalid` | 400 | a value fails the declared type or pattern |
| `capability_name_invalid` | 409 | a capability name the executor refuses |
| `fingerprint_invalid` | 400 | a host-key block or a TLS fingerprint is malformed |
| `pin_already_set` | 409 | other host keys are pinned |
| `credential_invalid` | 400 | the credential does not have the shape of the module's header |
| `credential_not_applicable` | 409 | an executor target has no API credential or TLS pin |
| `no_command_for_appliance` | 409 | a policy request on an appliance |
| `revision_mismatch` | 409 | only the proposed revision can be confirmed |
| `listen_not_declared` | 400 | the module declares no listening on this transport |
| `bind_invalid` | 400 | the bind address is not an IPv4 or IPv6 literal |
| `port_invalid` | 400 | the port is not from 1024 to 65535 |
| `sender_invalid` | 400 | the senders are not one to eight IPv4 or IPv6 literals |
| `listener_conflict` | 409 | another module has a setting on the same transport, address and port: each would receive the other's messages |
| `sender_conflict` | 409 | a sender address is already stored for another target, on any listener: the receiver's policy names a sender by its address alone, so one address cannot stand for two targets |
| `setting_incomplete` | 400 | a value of a setting is missing from the body |
| `internal_error` | 500 | a server fault, such as the shipped executor script or the http executor's policy file that cannot be read or written; the body names no internal detail |

`install_not_allowed` (409) and `internal_error` (500) were added to the closed list of the specification's scope 9 by the maintainer on 13 December 2026.

## Listening for pushed streams

A module may declare collections that listen: the device pushes messages to the host of the core, and a separate process, the stream receiver, holds them until the core reads them (ADR 0041, ADR 0042). Listening on a port is new exposure for the host of the core, so nothing listens until the user has asked for it. This section is a choice of SPEC-stream-ingestion-and-event-storage where it adds to those ADRs.

- **Activating a module opens nothing.** A `listen` collection of a module with no confirmed setting does not run. Its status is `disabled` with the code `listening_not_enabled`.
- **Portulan proposes; the user confirms.** `GET /api/v1/targets/{target}/modules/{module}/listening` gives, for each transport the module declares, either the stored setting or a `proposed` setting that is marked `"in_force": false`. The proposal stores nothing. Its `bind` is the address that the installer set in the core's configuration (none when there is none), its `port` is the `proposed_port` of the module's request, or the next higher port that no other module's setting uses on that transport and address, and its sender is the address of the target when it is an IP literal. A host name is never resolved, so none is proposed.
- **The user must confirm every value.** `PUT /api/v1/targets/{target}/modules/{module}/listening` carries the values explicitly: there is no way to accept a proposal without sending its values. The body also echoes the `listens` part of the touches report the user saw (`touches_required`, `touches_changed`). A transport set to `null` is removed.
- **What a setting is.** A `bind` address, a `port` from `1024` to 65535 (the receiver needs no privilege), and one to eight sender addresses, all IPv4 or IPv6 literals.
- **The sender check is not authentication.** The receiver drops what comes from another address, which limits what reaches it. An address can be forged, and a message from the right address proves nothing about who sent it.
- **The traffic is in clear.** What the device sends is read as it arrives, with no encryption and no integrity check. Each listener that the API reports carries `"in_clear": true`.
- **Portulan configures nothing on the sender.** The user points the device at the host of the core himself; nothing of this API reaches the device.
- **Loss that cannot be seen.** The state of a transport carries `loss_detectable`, which is false when any stored transport of a collection that uses it is a datagram transport (`udp`): the receiver reads nothing inside a message, so it sees no loss there. It is told for each collection, so with `tcp` and `udp` stored for a collection that listens on both, the `tcp` entry says false too.

```json
{
  "settings": { "tcp": { "bind": "192.0.2.1", "port": 5514, "senders": ["192.0.2.20"] }, "udp": null },
  "listens": [ { "…": "the listens part of the touches report, unchanged" } ]
}
```

The core writes the receiver's policy itself, in one line of compact JSON, with a temporary file and a rename, and restarts the receiver when its content changes: the receiver reads its policy once, when it starts. `GET /api/v1/stream-receiver/policy` returns the policy in force and its revision. No command is pasted on the host of the core. One address cannot be a sender of two targets (`sender_conflict`), whatever the listeners of the two settings: the receiver's policy format makes an address that two sender entries hold invalid (ES-7), so the refusal is wider than "the same listener". And two modules cannot share a transport, address and port (`listener_conflict`). A module that listens suits an executor target and an appliance alike, since the receiver is reached on the host of the core.

The policy gives a capability the listeners of every target where its module has a setting, and the senders of those targets. A target whose module has a setting for one transport only is therefore also allowed on the listener of another transport that the same capability uses, when a second target stored it. The receiver's policy attaches senders to a capability, not to a listener. In plain terms: for a capability whose collection listens on several transports, every target confirmed on any of them is allowed on the listeners of all the transports that are stored for it. A target confirmed on `tcp` alone is accepted on the `udp` listener that another target confirmed for the same capability. This follows from the policy format and is a decision for the maintainer to confirm.

## Not verified on real devices

Nothing here ran on a real device or over a real SSH session. The tests use stubs for `id`, `useradd`, `adduser`, `chown`, `ssh-keygen` and `dropbearkey`, run the command in a test root, and run the shell executor and the http executor on the generated policies.

Open, from `docs/open-questions.md`:

- **U3**: a shell-only executor passed its own tests in containers, not on real hardware. The live test on a real router that ADR 0029 requires has not run.
- **U4**: whether Dropbear filters `command=` and the other restrictions of an `authorized_keys` line is unknown.
- **The ADR 0029 live test** of the dedicated account that is kept across upgrades of OpenWrt has not run.
- Whether `useradd --system`, `adduser -S -D` and the fingerprint printing behave as the command assumes on real systems, including the output format of `dropbearkey -y`.
- Whether sudoers accepts every argument form a module uses; the check is lexical.
- Whether a long paste (tens of kilobytes, because the executor script is embedded) survives every terminal and SSH client.
