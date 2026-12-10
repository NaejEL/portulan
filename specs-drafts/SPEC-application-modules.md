# SPEC — First application modules: Lidarr, Navidrome, slskd

Status: PROPOSED
Blocking questions: Q1, Q2
Files scope: modules/lidarr/**, modules/navidrome/**, modules/slskd/**
Depends on: SPEC-module-runtime, SPEC-http-executor
Priority: 8

## Context

- **ADR 0026 (Accepted)**: "Applications installed outside packages (in containers or guests) are read through each application's own API, one module per application, by the http executor of ADR 0023. The first version includes them for the applications the maintainer uses."
- **ADR 0035 (Accepted, 10 December 2026)**: the applications of the first version are Lidarr, Navidrome and slskd. For an appliance read over HTTP, "the user creates the key on the appliance and pastes it into Portulan together with the TLS fingerprint". Nothing is installed on the target.
- **ADR 0030, ADR 0031 and ADR 0032 (Accepted)**: a module is a directory with a declarative manifest, enough for the simple cases, and a JavaScript script for the rest. Shipped modules are written exactly like third-party modules, with no Rust per module. A script may request declared collections through the host. A shipped module wins a name collision.
- **The maintainer's words on what such a module should be** (design conversation): a module that describes the API and where the credentials are stored. This spec therefore uses the declarative mapping wherever it is enough and a script only where it is not.
- **ADR 0034 (Accepted)**: the credential header is generic: the executor's policy describes its name and prefix, and the http executor knows no product. The accepted request methods are a setting of each module. What that setting is in detail is open (`docs/open-questions.md`, O24).
- **ADR 0024 (Accepted)**: API keys are allowed for API collection if the credential has a read-only role and expires when the product allows it.
- **ADR 0028 (Accepted)**: every string read from equipment is wrapped in the untrusted-text envelope. Each collector fetches the latest version of its own product, and a collector that fetches it from the internet makes that access visible to the user.
- **ADR 0003 (Accepted)**: the installed version is compared with the latest version on the same release channel. Software levels include applications.
- **ADR 0006 and ADR 0019 (Accepted)**: a service is an entity type. Every entity has a coverage degree; "a service whose API a module reads is 'module in read'".
- **ADR 0020 (Accepted)**: a service's modal shows its information and a link to its administration page. A module discovers that address when it can; an address the user declares wins. The maintainer, 9 December 2026: "Oui je veux pouvoir cliquer sur mon lidarr voir ses infos, un lien pour aller vers la page d'admin".
- **ADR 0001 (Accepted)**: examples are generic. Every recorded answer in this spec is synthetic.
- **State of knowledge.** No file on this machine documents the API of any of the three applications, and this spec was drafted without network access. **Every endpoint, field name and credential shape below is UNVERIFIED.** The candidates come from the drafting assistant's memory. They are written down so that they can be checked, not so that they can be built on (Q1).

  | Module | Candidate request for version and identity | Candidate credential | Settles it |
  |---|---|---|---|
  | `lidarr` | `GET /api/v1/system/status` (the path the question put to the maintainer on 10 December 2026 gave as an example), with a `version` field. UNVERIFIED. | an API key sent in a header of the application's own, `X-Api-Key`. UNVERIFIED. Whether a key can be read-only or can expire: UNVERIFIED. | the application's published API description, then one read on a test instance |
  | `navidrome` | UNVERIFIED. Two API families are remembered: a Subsonic-compatible one, whose credentials travel in the query string of each request, and a native one, which is reached after a login request that is not a GET and returns a token. Neither is confirmed. | UNVERIFIED, and possibly not a fixed header at all (Q2). | the application's documentation, then one read on a test instance |
  | `slskd` | `GET /api/v0/application`, with a version field. UNVERIFIED. | an API key sent in a header, `X-API-Key`, with a role set in the application's configuration. UNVERIFIED. Whether a read-only role exists: UNVERIFIED. | the application's documentation, then one read on a test instance |

## Scope

1. **Three module directories**, `modules/lidarr/`, `modules/navidrome/` and `modules/slskd/`, written exactly as a third party would write them. Each holds:
   - a manifest;
   - at most one script, and only if the declarative mapping cannot express the module (the reason is written in the module's README);
   - recorded answers in `testdata/`, all synthetic and labelled as such;
   - JavaScript tests in `tests/`;
   - a `README.md`.

   There is no Rust code, no Cargo manifest and no build script in any of them. Manifest format, file names and the test runner are those of SPEC-module-runtime.
2. **What each module reports**, through the collector output of SPEC-core-model-and-collector-output:
   - **one service entity**, with the coverage degree "module in read" (ADR 0019);
   - **identifiers** of that service: the address and port the collection was sent to, and an instance identifier when the API gives a stable one (Q5);
   - **the installed version**, as a software item at the level `application` (ADR 0003), with its channel when the API gives it;
   - **the latest version** on the same channel, fetched by a collection of the module itself and declared as an internet access (Q3);
   - **a run state**, as a state of type `word` declared by the module, where the API gives more than "it answered" (Q6);
   - **the administration page address**, as a state declared by the module: the base address the collection was sent to (Q7);
   - **`not_provided`** for everything in this list that the API does not give.
3. **What each manifest declares**:
   - its collections, each one request that the http executor runs (ADR 0023), with its method. Every request of these three modules is a GET (ADR 0034; O24);
   - `touches`: the requests on the target, the internet destination of the latest-version collection, the kind of credential, and what the module writes to the inventory;
   - `returns`: every state, identifier scheme and software level it emits;
   - the coverage degree per entity type.
4. **Credential.** Each README says which key the user creates in the application, with which role, whether it can be read-only and whether it can expire (ADR 0024), and the header name and prefix that the executor's policy entry for that target carries (ADR 0034). The module holds no secret.
5. **Enrolment** follows ADR 0035: the README of each module gives the steps to create the key in the application and to read the TLS fingerprint to paste. A target served in clear text is out of this spec's hands (Q8).
6. **Tests** in JavaScript on the synthetic recorded answers. They run through `portulan module test` inside the offline build.
7. **No change outside the three directories.** If a module cannot be written without a change to the runtime, the http executor or the core, the Builder stops and reports.

## Acceptance criteria

The criteria are written for the module shape. Each mention of a request or a field stands for the one that Q1 will have established; until then no criterion can be run, which is why Q1 blocks.

- [ ] AC1 — **Three modules load.** `portulan module test modules/lidarr`, `… modules/navidrome` and `… modules/slskd` each exit 0. The module listing shows the three as loaded, with the origin "shipped".
- [ ] AC2 — **No Rust.** None of the three directories holds a `.rs` file, a `Cargo.toml` or a `build.rs`. The repository test of SPEC-module-runtime (scope 9) covers them.
- [ ] AC3 — **Nothing outside the scope.** Against the base commit, `git diff --name-only` lists only paths under `modules/lidarr/`, `modules/navidrome/` and `modules/slskd/`.
- [ ] AC4 — **Declarative first.** A module has a script only if its README names what the declarative forms could not express. Test `no_script_without_reason` in each module's tests reads the manifest and the README and fails when a script is declared and the README has no section "Why a script".
- [ ] AC5 — **Service entity.** For each module, test `service_entity` passes on the recorded status answer: the output holds exactly one entity, of type `service`, with the coverage degree "module in read".
- [ ] AC6 — **Installed version.** Test `installed_version`: the output holds one software item at the level `application`, whose installed version equals the version of the recorded answer, wrapped in the untrusted-text envelope with the module's provenance.
- [ ] AC7 — **Version absent or unreadable.** Test `version_missing`, on a recorded answer without the version field and on one whose version is an empty string: the output holds no installed version and `not_provided` lists it. The module does not fail.
- [ ] AC8 — **Latest version, same channel.** Test `latest_version`, on the recorded upstream answer of Q3, which lists a stable release and a newer pre-release: the latest version reported for a stable installation is the stable one. On a recorded upstream answer that cannot be read, the latest version is in `not_provided` and the installed version is still reported.
- [ ] AC9 — **Internet access declared.** Test `internet_access_declared`: the manifest's `touches` lists the upstream host of Q3 as an internet destination, and lists no other destination besides the target. A module loaded with that entry removed is refused with `touches_incomplete`.
- [ ] AC10 — **Run state.** Where Q6 retains a run state for the module, test `run_state` passes: the state is of type `word`, its words are declared in `returns`, and a word outside the declared ones makes the output refused by the declaration check. Where Q6 retains none, the README says that the module reports no run state and why.
- [ ] AC11 — **Administration address.** Test `admin_address`: the output holds the state that carries the administration page address, equal to the base address of the target the collection was sent to, with no path, query or credential in it.
- [ ] AC12 — **Hostile text stays data.** Test `hostile_text`, on a recorded answer whose version and instance name hold markup, control characters and a sentence addressed to an assistant: every such string is in the envelope, unchanged apart from the envelope's own rules, and appears nowhere outside it.
- [ ] AC13 — **Unexpected answers.** Test `unexpected_answers`, on recorded answers that are an HTML page, an empty body, a JSON array where an object is expected, and a status of 401: each gives the outcome that SPEC-module-runtime defines for an unusable answer. None produces an entity with invented values.
- [ ] AC14 — **Only GET.** Test `get_only`: every request in each manifest declares the method GET, and `touches` lists each `{method, path}` pair. No manifest holds a request with another method.
- [ ] AC15 — **No secret in the module.** Test `no_secret`: no file of the three directories holds a value shaped like a key. The recorded answers and the README examples use the documentation address ranges of RFC 5737 and the names of RFC 2606, and keys made of a repeated placeholder.
- [ ] AC16 — **Synthetic data labelled.** Every file under `testdata/` is listed in `testdata/README.md` of its module with the word "synthetic" and the request it stands for. Test `testdata_indexed` fails on an unlisted file.
- [ ] AC17 — **README.** Each module's `README.md` has these sections, checked by test `readme_sections`: what the module reads; the key to create, its role, whether it is read-only and whether it expires; the header name and prefix for the executor's policy; the requests it sends; the internet access; what it never provides; a statement that all recorded answers are synthetic and that the API facts were verified, with the date and the application version they were verified on.
- [ ] AC18 — **Offline.** The three test runs of AC1 pass inside `bash tools/supply-chain/build.sh`, in the `--network none` container. No test name, path or message of these modules contains the string `fixture` (the existing check AC15 of `check-all.sh` searches the build log for it).

## Out of scope

- Any action on the applications. Observation only is the default (ADR 0008).
- The applications' content: libraries, queues, downloads, users, shares. This spec reports the service, its version and its state, and nothing a media library holds.
- Linking the service to the guest or equipment it runs on. Linking is the core's work from identifiers (ADR 0006); this spec only emits identifiers.
- Drift rules and their evaluation (`docs/open-questions.md`, O22).
- Other applications. One module per application, added later the same way (ADR 0026).
- How the user pastes the key and the fingerprint, and how the policy entry is produced (ADR 0035; SPEC-http-executor).
- The method setting itself (O24).

## Risks

- **Every API fact is UNVERIFIED** (Q1). Building from memory would produce modules that pass their own synthetic tests and fail on the real applications.
- **Navidrome may not fit the generic header** (Q2). If its credentials travel in the query string, they appear in URLs, which the executor's audit log and any proxy may record. If it needs a login request first, that request is not a GET and returns a token that must be kept between requests, which no draft specification provides for.
- **Keys with full rights.** If an application offers no read-only key, the only credential available gives write access to the application, against ADR 0024's read-only rule (Q4).
- **Certificate pinning and the upstream source.** If the http executor pins a certificate for every target, the internet source of the latest version breaks at each certificate rotation upstream. The same risk is recorded in SPEC-api-collectors-opnsense-pve-pbs for the OPNsense source.
- **Applications served in clear text.** These applications are often reached by plain HTTP inside a network. ADR 0011 says clear traffic is shown, neither hidden nor forbidden, and ADR 0035 speaks of a TLS fingerprint (Q8).
- **Rate limits upstream.** A public release listing may limit anonymous reads. How often the latest-version collection runs is the scheduler's matter, not this spec's.
- **Weak identity.** An address and port identify a service weakly: two applications behind one reverse proxy share them (Q5).

## Open questions

- Q1 — **Blocking. Verification of the API facts.** No endpoint, field or credential shape in this spec has been read in the applications' documentation or on an instance. Somebody with network access must establish, for each application: the request that gives the version; the fields of its answer; the credential and how it is sent; whether a read-only key exists; whether a key can expire; whether a stable instance identifier exists; whether a run state or a health answer exists. Options: (a) the main session reads the three applications' published documentation and records each fact in this spec with its source, and the maintainer confirms by one read on a test instance of his choosing; (b) documentation only, the modules being marked "not tested live" in their README.
  Default: (a). ADR 0026 itself made a live test the judge for the PBS grant.
- Q2 — **Blocking, for `navidrome` only. A credential that is not a fixed header.** If verification (Q1) shows that Navidrome cannot be read with a fixed key in a header, three ways are open: (a) the module is postponed until the http executor and ADR 0034 cover another credential shape, by a decision of the maintainer; (b) the credential shape of the http executor is widened by a new decision (query parameters, or a login step), with the leak risks above written into it; (c) Navidrome is read another way (for example its version from the guest it runs on, by the Linux host module), which changes ADR 0035's list of what this spec covers.
  Default: none. This is a choice between decisions, for the maintainer, once Q1 has given the fact. `lidarr` and `slskd` do not wait for it.
- Q3 — **Source of the latest version, per application.** ADR 0028 says the collector fetches it and shows the access. Which source is not decided for any of the three. Options: (a) the release listing of each project's public source repository; (b) a version endpoint the application or its publisher offers, if one exists (UNVERIFIED for each); (c) a third-party version-tracking site, if it covers the application (UNVERIFIED: whether the site retained for OPNsense by ADR 0035 covers any of the three has not been checked).
  Default: (b) where it exists, otherwise (a). The publisher's own answer follows the application's channels; a third party adds one more site to trust. The choice is recorded per application in its README.
- Q4 — **An application with no read-only key.** ADR 0024 allows API keys "if the credential has a read-only role". If Q1 shows that an application has only full-rights keys, options: (a) the module is still delivered, and its manifest and README state that the key is not read-only, shown to the user before activation (ADR 0004); (b) the module is not delivered until the application offers one. Either is an exception to or a strict reading of ADR 0024.
  Default: none; for the maintainer once the fact is known. ADR 0034 rules out product-specific exceptions in the mechanism, which suggests that (a) would have to be a general rule ("a module may declare a credential that is not read-only, and the user sees it"), not a special case.
- Q5 — **Identifiers of a service.** ADR 0006's identifier kinds describe machines. Default: the module emits the IP address or host name and the port as weak identifiers, and an instance identifier under a scheme of its own when the API gives a stable one; schemes beyond ADR 0006's are accepted and weak (SPEC-core-model-and-collector-output, Q10). No strong identifier is claimed.
- Q6 — **Run state.** Default: a module declares a run state only if the API gives one beyond the fact of answering. A service that does not answer is not reported "stopped" by its own module: the collection fails and the core's source-availability handling says so. Which applications give one is part of Q1.
- Q7 — **Administration page address.** Default: the base address the collection was sent to, since for these three applications the API and the web interface are remembered as served together (UNVERIFIED, part of Q1). A base path configured in the application, if the API reports it, is appended. The user's declared address wins (ADR 0020).
- Q8 — **Application reached in clear text.** ADR 0035 has the user paste the key "together with the TLS fingerprint". Options when the application has no TLS: (a) it is out of the first version until it is put behind TLS; (b) it is read in clear and shown as such (ADR 0011), which SPEC-http-executor would have to allow.
  Default: none here. The answer belongs to SPEC-http-executor and to the maintainer; this spec's modules do not depend on it.
- Q9 — **Module names.** Default: `lidarr`, `navidrome`, `slskd`, the applications' own names in lower case, in the form SPEC-module-runtime accepts.
- Q10 — **One spec or three.** Default: one spec, three modules, each delivered as its own commit, so that `navidrome` can wait for Q2 without holding the other two.
