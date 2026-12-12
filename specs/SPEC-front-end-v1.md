# SPEC — Front end v1: the accepted single-page application as product code
Status: APPROVED
Blocking questions: Q2, Q3
Files scope: front/**, tools/supply-chain/npm/**, docs/api/core-http-api.md, docs/supply-chain-npm.md
Depends on: SPEC-core-model-and-collector-output
Priority: 13
Delivered when: the maintainer has run `bash tools/supply-chain/npm/serve.sh` on the delivered branch, used the front against the mock API on a desktop and a phone-sized window, and said he accepts it. He rejected the first round of prototypes on looks alone, so the verifier's approval is not enough on its own.
Verified: factory-run-20261212-034826

## Context

- **What the maintainer accepted.** On 9 December 2026 he reviewed the single-page prototype (`prototypes/d-app/`, an untracked directory of the maintainer's working copy) and said: « Oui le front beaucoup mieux ». He had rejected the first three prototypes: « si j'ai autorisé React c'est pas pour avoir des interfaces horribles », and « l'UX est censé être la base de l'expérience ». ADR 0020's Consequences say: "The prototype is the reference for the next front-end work; it is not product code." This spec turns that reference into product code. The prototype is untracked (see Q15). Its README describes the shell, the pages, the modals, the tile settings and the palettes. The Scope below restates what the product keeps, so no criterion depends on reading the prototype.
- **Accepted decisions this spec applies. None is contradicted here.**
  - **ADR 0012.**
    - An empty page is not acceptable, even for a clean infrastructure.
    - The front is a dashboard with details one click away.
    - Topology, tiles and time-series graphs "in the style of Grafana" can be mixed freely on one page.
    - A human composes the dashboard in the interface.
    - It must be pretty, modern, responsive and live.
    - It uses React. Web Awesome is rejected.
  - **ADR 0020.**
    - Left menu: Home, Inventory, Topology, Versions & drift, with Sources and Settings at the bottom. Collapsed on a desktop, it becomes an icon rail.
    - Clicking a node opens a centred modal.
    - Every service opens its own modal, with a link to its administration page. The address is discovered by a module or declared by the user, and the declared one wins.
    - A stopped service is an alert if the user declared that it must run, otherwise information. "Must run" is declared both in the service modal and in a list in Settings.
    - A service on an unreachable host shows its last known state, frozen, with its age.
    - A stale source is a warning and still counts as answering.
    - Default Home: "Observe" (WAN throughput, software versions, hardware tiles, CPU) and "Know" (topology, sources, services, drift, inventory summary).
    - The "needs attention" block is fixed at the top. Its count is alerts plus warnings, and information is listed apart.
    - Worst-state order: unreachable > alert > warning = stale > unknown > information > nothing to report > fine. Unreachable and stale count in "needs attention".
    - There are several palettes, each in light and dark. Nord is the default.
    - On a phone, the topology opens as a list.
    - **Every widget is configurable**: each user chooses what each widget shows, not only its place and size. The maintainer insisted: « tout est configurable hein, chaque widget ».
  - **ADR 0033.** On a phone, the menu becomes a drawer. Light or dark follows the operating system until the user chooses.
  - **ADR 0037** (with ADR 0034). The manifest declares the request methods. "Anything beyond GET is an explicit opt-in by the user, in the front end. Without that opt-in, only GET is accepted." SPEC-module-runtime (AC32) exposes per module `opt_in_methods`: the declared methods other than `GET`, sorted.
  - **Other ADRs:**
    - ADR 0019: every entity has a coverage degree, with the same four degrees.
    - ADR 0006: strong and weak identifiers; "Unknown is a valid answer".
    - ADR 0002: data is shown "never through iframes"; an unreachable source is never "nothing to report".
    - ADR 0003: lag is a duration; a newer series is information while the installed one is maintained and an alert after; "not provided" is a normal state; "otherwise the interface says so instead of guessing".
    - ADR 0005: the API is fixed; clients send structured queries only; there is a catalogue route.
    - ADR 0009 and CLAUDE.md §6: text from equipment is untrusted.
    - ADR 0011: the core shows which executor runs on each target, and "this exchange travels in clear on the network".
    - ADR 0024: an API credential is shown as weaker than an SSH key.
    - ADR 0028: untrusted text travels in a `provenance` envelope, and an internet access is made visible.
    - ADR 0013: HTTP + JSON with a published schema, live data over server-sent events, and the supply-chain policy for npm as for crates.
    - ADR 0001: everything is generic, and the licence is AGPL-3.0.
- **Gaps found by reading the repository.**
  - **No spec owns the core's read API (catalogue, structured queries, entities), the SSE stream, the storage of preferences and declarations, or static serving.** SPEC-login-and-local-accounts proposes the core's HTTP server and the session routes only. SPEC-collection-scheduling-and-storage proposes the storage of collected data, with read functions and no route.
    - SPEC-core-model-and-collector-output puts "Database, HTTP API, SSE, MCP, front end" out of scope.
    - SPEC-module-runtime puts "Storing outputs, availability states, the API catalogue and SSE" and "storing his answer" (the opt-in) out of scope.
    - The only shape on record is `docs/drafts/contract.md` §4.1, which is PROPOSED material. It is cited below only as the origin of defaults. See Q1.
  - **Open questions that bear on this work** (`docs/open-questions.md`):
    - O4: component, chart and topology libraries;
    - O5: tile placement;
    - O6: sandboxing of third-party widgets;
    - O16: npm safeguards still to be done;
    - O25: common names shared across modules.
    - See Q2, Q3 and Q5.
  - **Interface login** (ADR 0014, ADR 0029: "local accounts, with sessions and tokens") is specified by SPEC-login-and-local-accounts, and **enrolment** (ADR 0025, ADR 0029, ADR 0035) by SPEC-policy-generation-and-enrolment. Both are proposals and may not be built when this spec is. Neither covers a screen: the login form and the enrolment screens are in no spec yet (see Q7 and Out of scope).
  - **Routes that another spec already proposes.** SPEC-login-and-local-accounts proposes the session routes and the error shape (RFC 9457 problem details with a `code` member). SPEC-policy-generation-and-enrolment proposes `GET /api/v1/modules` and `GET`/`PUT /api/v1/modules/{module}/methods` for the opt-in beyond GET. Scope item 3 reuses them instead of proposing others.
- **Repository state.**
  - There is no `front/` and no npm tooling.
  - `.gitignore` already ignores `/.cache/`.
  - `docs/supply-chain.md` and the existing files of `tools/supply-chain/` are owned by the Rust supply-chain specs. This spec does not touch them: it only adds the new directory `tools/supply-chain/npm/`.

## Scope

1. **The application, in `front/`.** A React + TypeScript single-page application, built with Vite, that delivers the shell, pages, modals, Home grid and settings described in the Acceptance criteria, against the API contract of item 3. UI text is in English (Q14).
2. **Mock API, in `front/mock/`.**
   - It uses the Node standard library only.
   - It serves the built application and every route and SSE event of the contract, from generic data (ADR 0001).
   - It has the scenarios `problems` (default), `healthy`, `loading` and `empty`, plus fault injections: a malformed payload for one tile, a dropped SSE stream, and a 401.
   - A machine-readable route list `front/mock/routes.json` names every route.
   - Scenario selection lives only in the mock. The product has no scenario switch.
3. **API contract document, `docs/api/core-http-api.md`.**
   - Its first line says it is Proposed and not implemented by the core.
   - It covers every route (method, path, request and response JSON with generic examples) and every SSE event type the front uses.
   - It lists the Content-Security-Policy the server must send (Q12) and the common names the front's default presets use, marked Proposed pending O25 (Q5).
   - The routes follow ADR 0005: fixed routes, no module name in any path, and structured queries only.
   - The only writes are user preferences (Q4), the "must run" declaration, the admin-address declaration (set and clear), and per-module accepted-method opt-in.
   - Every path starts with `/api/v1/`. Where SPEC-login-and-local-accounts or SPEC-policy-generation-and-enrolment already proposes a route for the same purpose (the session, the module list, the per-module methods), the document and the mock use that route, its bodies and its codes exactly as that spec's text gives them, and the document names the spec. Every error body is an RFC 9457 problem details object with a `code` member, as in SPEC-login-and-local-accounts. A 401 carries the code `auth.required`.
4. **npm supply chain, in `tools/supply-chain/npm/`** (Q3). Entry points:
   - `fetch.sh`: the only networked step;
   - `build.sh`: offline; typecheck, component tests, production build;
   - `e2e.sh`: offline, in the pinned browser image; end-to-end tests and screenshots;
   - `serve.sh [scenario]`: serves the built front and the mock on `127.0.0.1`;
   - `check-all.sh`: prints one `FE-AC<n>: PASS|FAIL` line per supply-chain criterion.

   Fixtures live in `tools/supply-chain/npm/fixtures/`. The cache and all outputs live under `.cache/` (already git-ignored).
5. **Documentation:** `docs/supply-chain-npm.md` and `front/README.md`.

**Shared definitions for the criteria.**
- `<fetch>`, `<build>`, `<e2e>` and `<check>` are `bash tools/supply-chain/npm/fetch.sh`, `bash tools/supply-chain/npm/build.sh`, `bash tools/supply-chain/npm/e2e.sh` and `bash tools/supply-chain/npm/check-all.sh`, run at the repository root. Only `<fetch>` uses the network.
- "Test `X` passes" means that `.cache/front/out/component.xml` (from `<build>`) or `.cache/front/out/e2e.xml` (from `<e2e>`), both JUnit XML, holds a `<testcase name="X">` with no `<failure>`, `<error>` or `<skipped>` child. In both files, no test case has such a child.
- "Desktop" is a 1440×900 viewport. "Phone" is 390×844.
- `<base>` is the commit the branch starts from.
- **Execution note.** In an unattended cycle only these command forms are permitted: `bash tools/supply-chain/<path>.sh`, `docker …` and `git …`. That is why the npm tooling lives under `tools/supply-chain/npm/`. No criterion needs `npm`, `node` or `npx` on the host: they run only inside the containers the scripts start.

## Acceptance criteria

**Supply chain (ADR 0013, CLAUDE.md §4)**

- [ ] AC1 — **Pinned by hash.**
  - In `front/package.json`, every entry of `dependencies` and `devDependencies` matches `^\d+\.\d+\.\d+$`. It also has `"private": true` and `"license": "AGPL-3.0-or-later"`.
  - `front/package-lock.json` is tracked and has `"lockfileVersion": 3`.
  - Every entry of `packages` except `""` has `resolved` starting with `https://registry.npmjs.org/` and `integrity` starting with `sha512-`.
  - No entry has `link: true`, and no dependency spec uses `file:`, `git`, `github:` or `http`.
  - `<check>` prints `FE-AC1: PASS`.
- [ ] AC2 — **Install scripts disabled.**
  - `front/.npmrc` contains the line `ignore-scripts=true`.
  - `tools/supply-chain/npm/fixtures/install-script/` holds a local package whose `preinstall`, `install` and `postinstall` would each write a marker file. `<check>` runs the fetch procedure on it and prints `FE-AC2: PASS` only if no marker exists afterwards.
  - `docs/supply-chain-npm.md` lists every lockfile entry with `hasInstallScript: true`, or says there is none.
- [ ] AC3 — **Fetch confined.**
  - `<fetch>` runs npm only inside Docker, in a Node image referenced by `@sha256:` digest, as the invoking UID.
  - The container gets a read-only copy of the sources without `.git`, an environment limited to the variables listed in `docs/supply-chain-npm.md`, and no host home, Docker socket or SSH agent. It writes only under `.cache/`.
  - On a fresh `git clone` of HEAD, `<fetch>` exits 0 and `git status --porcelain` is then empty.
- [ ] AC4 — **Automatic audit, blocking.**
  - `<fetch>` runs `npm audit` on the lockfile. Any advisory, of any severity, makes it exit non-zero and print the package name (Q19).
  - On success, it records an audit stamp bound to the SHA-256 of `front/package-lock.json`.
  - `<build>` exits non-zero with `audit stamp missing or stale` when the stamp is absent or the lockfile hash differs.
  - `tools/supply-chain/npm/fixtures/advisory/` serves a synthetic advisory from a local registry stub inside a `--network none` container. `<check>` prints `FE-AC4: PASS` only if the audit fails against that advisory and passes against an empty answer.
- [ ] AC5 — **Licence allow-list, offline.**
  - `<build>` checks the `license` of every installed package against the ADR 0016 list. `A OR B` passes if one branch is allowed. `A AND B` passes only if every part is allowed. A missing licence is refused.
  - Fixtures under `tools/supply-chain/npm/fixtures/licence/` declare `GPL-2.0-only` (refused), no licence (refused), `(MIT OR CC0-1.0)` (passes) and `MIT AND ISC` (passes).
  - `<check>` prints `FE-AC5: PASS`.
- [ ] AC6 — **Offline build.**
  - `<build>` runs in Docker with `--network none` and exits 0.
  - Before any compilation, its log has `isolation probe: PASS`. The probe passes only if the only interface is loopback, DNS resolution of a public name fails, a TCP connection to a public IP fails, and a connection to the host's default gateway (read at run time) fails.
  - The log then shows the audit-stamp check, the licence check, `tsc` with `"strict": true` and no error, the component tests, and the Vite build. `.cache/front/dist/index.html` exists.
  - `git status --porcelain` is empty afterwards.
- [ ] AC7 — **Pinned images.** Every `docker run` and every `FROM` under `tools/supply-chain/npm/` names its image by `@sha256:` digest. `docs/supply-chain-npm.md` gives the command to update each digest.
- [ ] AC8 — **Few, justified dependencies.**
  - `docs/supply-chain-npm.md` has a table with one row per direct dependency of `front/package.json`: name, exact version, licence, reason. The table and the manifest list the same packages.
  - The set is the Q2 default. Any other package means the Builder stops and reports.
  - `.cache/front/dist/` holds no `.woff`, `.woff2`, `.ttf` or `.otf` file.

**Repository hygiene and genericity (ADR 0001, ADR 0002)**

- [ ] AC9 — **Scope.**
  - `git diff --name-only <base>..HEAD` lists only paths that match the Files scope.
  - `git ls-files front` lists nothing under `node_modules/`, `dist/` or `.npm-cache/`.
  - `grep -rn 'prototypes/' front tools/supply-chain/npm` finds nothing.
  - Nothing changes under `CLAUDE.md`, `docs/adr/`, `docs/open-questions.md`, `docs/glossary.md`, `specs/`, `deny.toml`, `Cargo.*`, `core/` or `schemas/`, nor in `tools/supply-chain/` outside `tools/supply-chain/npm/`.
- [ ] AC10 — **No product names, generic data, no external URL.**
  - `grep -rniE 'opnsense|proxmox|openwrt|openmediavault|snapraid|lidarr|navidrome|slskd|unifi|pfsense' front --exclude=package-lock.json` finds nothing.
  - Test `mock_data_is_generic` passes. Every IPv4, IPv6 and MAC literal in `front/mock/` is in RFC 5737, RFC 3849 or RFC 7042 ranges, and every dotted host name ends in `.example`, `.test` or `.invalid`.
  - Test `no_external_url` passes. Every `https?://` literal in `front/src` and `front/mock` has a host that is one of those reserved names or documentation addresses.

**Security (ADR 0002, ADR 0009, CLAUDE.md §6)**

- [ ] AC11 — **Untrusted text is inert.**
  - `grep -rnE 'dangerouslySetInnerHTML|innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function' front/src` finds nothing.
  - Test `untrusted_text_is_inert` passes. A mock entity is named `<img src=x onerror="window.__pwned=1">` followed by U+202E and `abc`. The inventory row and the entity modal show that text literally, `window.__pwned` stays undefined, and no request is made for `x`.
- [ ] AC12 — **Admin link safety, no iframe.**
  - Test `admin_link_schemes` passes:
    - a discovered address `javascript:alert(1)` and a discovered address `data:text/html,x` are shown as text with no link;
    - an `https://` address renders as an anchor with `target="_blank"` and `rel="noopener noreferrer"`;
    - the declare field refuses `ftp://` and `javascript:` input with a visible message and sends no write.
  - Test `no_iframe_anywhere` passes: on every page and every modal that `<e2e>` visits, `document.querySelectorAll('iframe').length` is 0.
  - `grep -rni '<iframe' front/src` finds nothing.
- [ ] AC13 — **Same origin only, CSP clean.**
  - Test `only_same_origin_requests` passes: over the whole `<e2e>` run, every request the page makes goes to the mock's origin.
  - The mock sends the Q12 policy on every HTML response. Test `no_csp_violation` passes: no `securitypolicyviolation` event fires during the run.

**API contract (ADR 0005, ADR 0013)**

- [ ] AC14 — **Documented, fixed, structured routes.**
  - `docs/api/core-http-api.md` exists, and its first line contains `Proposed` and `not implemented by the core`.
  - Test `routes_doc_matches_mock` passes: the (method, path template) pairs in the doc equal those in `front/mock/routes.json`.
  - Test `every_request_is_documented` passes: every request recorded during `<e2e>` matches a pair of `routes.json`.
  - No path template contains a module name. No request body field carries a query-language string; queries are JSON structures only.
  - The writes are exactly those listed in Scope item 3.
  - Live data arrives over one SSE route, read with `EventSource`.
- [ ] AC15 — **Wire values agree with the core.**
  - Test `wire_enums_match_core_schema` passes. The front's entity types, coverage degrees, software levels and series maintenance values equal the `enum` arrays of `schemas/collector-output.schema.json`.
  - Test `state_rank_matches_adr_0020` passes. The display states are, from worst to best: `unreachable`, `alert`, `warning` and `stale` (same rank), `unknown`, `information`, `nothing_to_report`, `fine`.

**Shell, navigation, theme (ADR 0020, ADR 0033)**

- [ ] AC16 — **Desktop menu and rail.**
  - Test `nav_order_desktop` passes. The menu shows Home, Inventory, Topology and Versions & drift in that order. Sources and Settings form a group whose top lies below the bottom of the first group.
  - Test `nav_rail_collapsed` passes. Collapsed, the menu is at most 72 px wide. Every item stays reachable, with an accessible name, and the collapsed state survives a reload.
  - Badges on Home, Versions & drift and Sources show the counts of the scenario.
- [ ] AC17 — **Phone drawer.** Test `nav_drawer_phone` passes. On a phone, the menu is hidden. A burger button opens a drawer with the same six items, and choosing one navigates and closes the drawer.
- [ ] AC18 — **Addresses and headers.**
  - Test `deep_links` passes. Each page opens directly from its address, and `#/inventory?host=<id>` opens the inventory filtered on that host (Q11).
  - Every page starts with a header that has a title and one explanatory line.
- [ ] AC19 — **Theme follows the system until chosen, Nord first.**
  - Test `first_launch_nord_follows_system` passes. With empty storage, the palette control shows Nord as selected. The root's computed `color-scheme` is `dark` under an emulated dark system and `light` under a light one.
  - Test `scheme_choice_persists` passes. After the user picks Light under a dark system, a reload keeps Light.
- [ ] AC20 — **Six palettes, contrast, status words.**
  - Test `six_palettes` passes. The picker offers exactly the palettes of Q9 (default: Industrial, Tokyo Night, Dracula, Nord, Rosé Pine and Catppuccin), each in light and dark. Each is selectable, and the choice survives a reload.
  - Test `contrast_all_palettes` passes. Every text token (body, strong, muted, accent, and the four status colours) on every surface (page, card, hover, frame) has a WCAG 2.x contrast of at least 4.5:1, in all 12 combinations.
  - Test `status_badge_has_icon_and_word` passes. For each of the 8 states, the badge carries an icon and a visible word, not colour alone.
- [ ] AC21 — **Square corners.** Test `radius_at_most_4px` passes. On every page, every element with role `button`, `dialog`, `textbox` or `combobox`, and every Home tile, has a computed `border-radius` of at most 4 px.

**Home (ADR 0012, ADR 0020)**

- [ ] AC22 — **Default content.** Test `default_home` passes. A new user sees the "needs attention" block first. Then comes the section "Observe" (WAN throughput, software versions, hardware tiles, CPU), then the section "Know" (topology, sources, services, drift, inventory summary), with titles in that order.
- [ ] AC23 — **"Needs attention" block.**
  - Test `attention_fixed` passes. In edit mode, the block has no drag handle, no remove control and no gear.
  - Test `attention_count` passes. In `problems`, the displayed count equals the number of mock items whose state is `unreachable`, `alert`, `warning` or `stale`. The test computes this from the mock data on its own. Information items are listed under a heading saying they are not counted.
  - Test `never_empty` passes:
    - in `healthy`, the block says nothing needs attention and shows the facts: sources answering, entities watched, versions tracked, drift checks;
    - in `empty`, Home is not blank and links to Sources (Q13).
- [ ] AC24 — **Composing the dashboard.** Test `edit_layout` passes. In edit mode the user can:
  - add a tile from the catalogue into a chosen section;
  - remove a tile;
  - move a tile by dragging its grip;
  - resize a tile;
  - move and resize a tile with the keyboard on its grip;
  - add and remove a section;
  - reset, after a confirmation.

  After a reload, the layout is restored, and also in a second browser context of the same user (Q4).
- [ ] AC25 — **Every widget is configurable.**
  - Test `every_tile_type_has_settings` passes. For every tile type of the catalogue, edit mode shows a gear that opens a settings panel made of checkboxes, switches and selects, with no free JSON field. A change applies at once and survives a reload. "Back to defaults" restores the defaults.
  - The line under each tile's title states what the tile currently shows.
  - The options per tile are those of Q9.
- [ ] AC26 — **Time series in the style of Grafana.**
  - Test `chart_every_sample_linear` passes. A series of 720 samples is drawn with 720 vertices, joined by straight segments, with no dots.
  - Test `chart_draws_gaps_not_zero` passes. A missing span is drawn as a gap, never as zero.
  - Test `chart_any_catalogue_measure` passes. The time-series tile can show any numeric measure that the catalogue declares (Q10).
- [ ] AC27 — **Live.**
  - Test `live_update` passes. A measure event from the mock changes the displayed value within 3 s, without a reload.
  - The top bar shows "N of M sources answer" and the age of the last update.
  - Test `stream_drop_keeps_values` passes. When the SSE stream drops, the indicator shows a reconnecting state within 5 s. Displayed values stay, with their age. Updates resume when the stream returns.
- [ ] AC28 — **Contained failure and loading.**
  - Test `tile_failure_contained` passes. A tile whose query receives a malformed payload shows an error with Retry, and every other tile renders.
  - Test `loading_skeletons` passes. In `loading`, every page shows skeleton placeholders, never a blank area.

**Modals and services (ADR 0002, ADR 0006, ADR 0019, ADR 0020)**

- [ ] AC29 — **Node click opens a centred modal, never another page.**
  - Test `topology_node_modal` passes. On a desktop, clicking a topology node opens a `dialog` whose centre is within 10 px of the viewport centre. The address stays `#/topology`, and the map stays mounted. Closing the dialog returns to the map at the same zoom.
  - The same modal opens from an inventory row, a Home item and a relation link. A relation link switches the modal to the other entity.
  - On a phone, the modal is full screen.
- [ ] AC30 — **Entity modal content.** Test `entity_modal_content` passes, for one entity of each of the four types and for one unknown device.
  - The header shows type, role and name.
  - A strip shows state, coverage degree with its name on a four-step scale, sources answering, and last read.
  - The modal lists identifiers labelled strong or weak, relations as links, versions, drift and sources.
  - An unreachable source shows an "unreachable · frozen" banner with its age.
  - The opaque device shows an "Unknown is a valid answer" banner that says how it was found.
- [ ] AC31 — **What runs on an equipment.**
  - Test `runs_on_equipment` passes. An equipment modal has a "Runs on this equipment" section. It lists each guest with its services and their run state, and the services that run directly on the equipment. A guest modal has "Runs in this guest". Each line opens its own modal.
  - The inventory row of an equipment says how many guests and services run on it, and selecting that text applies the host filter.
- [ ] AC32 — **Service modal and admin page.** Test `service_admin_page` passes.
  - The admin box shows the full address and its origin ("discovered by a module" or "declared by you"), with an "Open admin page" button.
  - When an address is declared, the declared one is used, and the discovered one stays visible.
  - Declare and edit accept http and https only. A declaration is sent through the API and survives a reload.
  - "Back to discovered" removes the declaration.
  - With no address, the box says "No admin page known".
  - The service section shows run state, the guest and equipment it runs on (as links), address and port, role, coverage, declared or discovered, and the "must run" switch.
- [ ] AC33 — **Must run.**
  - Test `must_run_severity` passes. A stopped service is `alert` when "must run" is on and `information` when it is off.
  - Test `must_run_everywhere` passes. Toggling "must run" in the modal sends one write. Without a reload, the change then shows in the modal, in the inventory, in the Home count and in the Settings list. Toggling in Settings has the same effect.
- [ ] AC34 — **Frozen and stale.**
  - Test `unreachable_host_service_frozen` passes. A service on an unreachable host shows its last known run state, the unreachable marker and its age.
  - Test `stale_counts_as_answering` passes. A stale source is shown as a warning, and it is counted in "N of M sources answer".

**Pages**

- [ ] AC35 — **Inventory.** Test `inventory_table` passes.
  - Columns: name, type, role, address, runs on, coverage, state. Each column sorts.
  - The page has type tabs, a search field, a host filter and a state filter.
  - On a phone, rows render as cards.
- [ ] AC36 — **Topology.** Test `topology_page` passes.
  - On a desktop, the map uses automatic layout and has a show-services switch, zoom controls and a legend. A Map / List switch gives the same entities as a list.
  - On a phone, the List view opens first, and the map is one tap away.
  - In the list, Tab reaches each entity, and Enter opens its modal.
- [ ] AC37 — **Versions & drift.** Test `freshness_rules` passes.
  - The freshness table shows installed version and date, latest version and date, lag as a duration (for example "8 months"), and status. It can be filtered by each of the four levels.
  - A missing date shows "not provided". A lag that cannot be computed shows "lag not computed", never "current".
  - A newer series on a maintained series is information. An `end_of_life` series is an alert.
  - Test `drift_tab` passes. Findings show declared and observed side by side. With no finding, the evaluated rules are listed as "checked, nothing found".
- [ ] AC38 — **Sources.** Test `sources_page` passes.
  - Sources are grouped as unreachable, stale, reporting and nothing to report, with counts. Unreachable and nothing to report have different icons and words. An unreachable source shows the age of its last read.
  - Each source shows:
    - its executor (ADR 0011);
    - its access kind, with an API credential labelled weaker than an SSH key (ADR 0024);
    - any internet access (ADR 0028);
    - "this exchange travels in clear on the network" when the mock flags it (ADR 0011).
- [ ] AC39 — **Settings.** Test `settings_page` passes.
  - Settings has palette cards that show each light and dark variant, the colour scheme, the "must run" list, a Home reset with confirmation, and a Modules section.
  - The production build contains no scenario switch: `grep -rn 'scenario' .cache/front/dist` finds nothing.
- [ ] AC40 — **Opt-in beyond GET (ADR 0037).** Test `method_opt_in` passes, using the request log.
  - For each module, the screen lists its declared methods. GET is shown as accepted and cannot be switched.
  - Each method of `opt_in_methods` is off by default.
  - Turning one on opens a confirmation that names the module and the method. Confirming sends one write; cancelling sends none. The state survives a reload.
  - Turning a method off sends one write.
  - A module whose `opt_in_methods` is empty says it uses GET only.

**Sign-in (ADR 0014, ADR 0029; routes of SPEC-login-and-local-accounts)**

- [ ] AC43 — **Sign-in, first run, sign-out.** The mock implements `GET` and `POST /api/v1/setup`, and `GET`, `POST` and `DELETE /api/v1/session`, with the bodies and codes that SPEC-login-and-local-accounts gives.
  - Test `first_run_page` passes. When `GET /api/v1/setup` answers `"setup_required": true`, the front shows the first-run page: setup token, username, password. A wrong token shows the message for `setup.invalid_token`, and nothing else changes. A right one opens Home.
  - Test `sign_in_page` passes. With no session, every address shows the sign-in page. A wrong password shows one message for `auth.invalid_credentials` that does not say which field was wrong. A `429` shows how long to wait, from `Retry-After`. A right password opens the address first asked for.
  - Test `sign_out` passes. The top bar has a sign-out control. It sends `DELETE /api/v1/session`, and the front then shows the sign-in page and keeps no data on screen.
  - Test `signed_out_on_401` passes. When any request answers 401 with `auth.required`, the front clears its data and shows the sign-in page.
  - Test `insecure_transport_is_shown` passes. When the session or setup answer carries `"transport": "insecure"`, the sign-in and first-run pages say that the password travels in clear on the network.
  - The password fields are `type="password"`, and no password or setup token is written to browser storage or to the address.

**Review material and docs**

- [ ] AC41 — **Screenshots for the maintainer.**
  - `<e2e>` writes PNG files into `.cache/front/out/shots/`:
    - every page, on desktop and phone, in light and dark (Nord);
    - Home in all 12 palette combinations;
    - Home in `healthy` and in `empty`;
    - the entity modal, and the service modal with and without an admin address;
    - edit mode with a tile settings panel open;
    - the opt-in confirmation;
    - the sign-in page and the first-run page.
  - Each file is a valid PNG whose size matches its viewport. `front/README.md` lists the names.
- [ ] AC42 — **Docs.**
  - `front/README.md` explains how to run `serve.sh` with each scenario and where the screenshots go.
  - `docs/supply-chain-npm.md` documents fetch, audit, build, e2e and check-all, the confinement of each container, how to update each image digest, and the limits (`npm audit` needs the network; Docker shares the host kernel).

## Out of scope

- The core's implementation of the API, the SSE stream, storage of preferences and declarations, computation of states, and serving the built files (Q1).
- Authentication itself (ADR 0029): it is the core's (SPEC-login-and-local-accounts). This spec has the sign-in, first-run and sign-out screens only (Q7, AC43). The account-management screen is not in this spec.
- Enrolment, pasting keys and fingerprints, pasted commands, and policy generation (ADR 0025, ADR 0029, ADR 0035). The opt-in only records the user's choice.
- Adding, activating and updating modules, reviewing `touches`, and update notices (ADR 0004).
- Actions, notifications and operations (ADR 0007), and the MCP (ADR 0009).
- Third-party widgets and their sandboxing (O6).
- Several dashboards and a dashboard file format (Q16).
- Writing drift rules, and declaring inventory facts other than "must run" and the admin address.
- Languages other than English. Real-device testing. A full screen-reader audit.
- Any change to the Rust tooling, ADRs, `docs/open-questions.md` (O4, O5 and O16 are updated by the main session once the maintainer approves), or the prototype.

## Risks

- **The contract may diverge from the core.** The routes are a proposal (Q1). A later core API spec may change them and force rework, and the mock can hide behaviour the real core will have.
- **O4, O5 and O16 are open.** Q2 and Q3 are therefore blocking: the maintainer's answers are recorded as an ADR by the main session, not by the Builder, before this spec is built.
- **Common names (O25).** Default tile presets need shared measure and state names that no ADR fixes. If O25 settles on other names, the presets change.
- **Versions and licences.** React 19.3.1, Mantine 9.9.0 and the other prototype versions, and their transitive licences (MPL-2.0 for `lightningcss`, build only), come from the prototype's own reading on 9 December 2026. They are UNVERIFIED for the product lockfile.
- **The audit needs the network.** `npm audit` cannot run offline. The stamp binds the build to the last fetch, and a later advisory is seen at the next fetch only.
- **Bundle size.** The prototype shipped one 427 kB gzip JavaScript chunk and the full Mantine stylesheet. No budget is set here.
- **Known prototype weaknesses carried over:**
  - topology labels around 11 px at desktop zoom;
  - keyboard resize can leave horizontal gaps;
  - chart series colours set per light or dark mode, not per palette.
- **Palette names and values.** Their origin and attribution requirements are UNVERIFIED.
- **Rootful Docker** gives root-equivalent power over its socket (ADR 0016). Containers confine the build; they do not isolate it.
- **The prototype is untracked** (Q15). A worktree Builder cannot see it through git.

## Open questions

- Q1 — **No spec owns the core's read API, SSE, the storage of preferences or static serving.** Options:
  - (a) this spec writes the contract document and a mock, and the core implements them under a later spec;
  - (b) this spec also implements a Rust read API;
  - (c) wait for a core API spec.

  Default: (a). It is the only option that is buildable now and testable offline. (b) would need storage and scheduling that no spec defines yet. The routes start from the PROPOSED shape of `docs/drafts/contract.md` §4.1 (catalogue, structured query, entity, modules, events, declarations), adding a preferences route and a per-module method setting. The main session asks the maintainer for a core API spec.
  Answer: (a). It is the only option that is buildable now and testable offline. (b) would need storage and scheduling that no spec defines yet. The routes start from the PROPOSED shape of `docs/drafts/contract.md` §4.1 (catalogue, structured query, entity, modules, events, declarations), adding a preferences route and a per-module method setting. The main session asks the maintainer for a core API spec. (default applied automatically)
- Q2 — **Libraries (O4, O5).** Proposal put to the maintainer: the prototype's set, at its exact versions:
  - React and React DOM;
  - `@mantine/core`, `@mantine/hooks` and `@mantine/charts`, with `recharts`;
  - `react-grid-layout`;
  - `@xyflow/react`, with its attribution left visible;
  - `@tabler/icons-react`;
  - development: Vite, `@vitejs/plugin-react`, TypeScript and the React types;
  - tests: Vitest, `@testing-library/react`, `jsdom` and `@playwright/test` at the version of the pinned Playwright image (Q18). The image holds the browsers, not the package.

  The maintainer accepted the look of the prototype built with these (« Oui le front beaucoup mieux », 9 December 2026). He was never asked whether the product keeps these libraries, and O4 and O5 are Open in `docs/open-questions.md` ("the maintainer chooses"). **Blocking**: this is one yes-or-no for him, "does the product keep the libraries the accepted prototype was built with?". No default is applied without his answer.
  Answer: yes: the product keeps the prototype's libraries at their exact versions, decided by the maintainer on 10 December 2026 ("Oui aux deux"). Closes O4 and O5.
- Q3 — **npm safeguards (O16).** **Blocking**: O16 is Open and is settled only by "a design for the npm side that applies the same safeguards, accepted by the maintainer". The maintainer settled each of the Rust choices himself (ADR 0016). Proposal put to him: mirror ADR 0016.
  - Docker, with a Node image pinned by digest: `node@sha256:f3690d9da7fcdea20facb2f14f08cbd0f6e442164d8b4bae44f11e850597b48f` (`node:24-bookworm-slim`, the one the prototype used; UNVERIFIED that it is still served).
  - `npm ci --ignore-scripts` at fetch, into `.cache/`.
  - `npm audit` at fetch, blocking, with the build checking the audit stamp.
  - The ADR 0016 licence list, applied offline.
  - `registry.npmjs.org` as the only source.
  - An offline build with the same four-point isolation probe.
  Answer: yes: the npm safeguards mirror ADR 0016 as proposed, decided by the maintainer on 10 December 2026 ("Oui aux deux"). Closes O16.
- Q4 — **Where preferences live.** Options:
  - (a) layout and tile settings per user in the core, palette and scheme in the browser;
  - (b) everything in the browser;
  - (c) everything in the core.

  Default: (a). ADR 0020 says "each user chooses", and ADR 0033 follows each device's system.
  Answer: (a). ADR 0020 says "each user chooses", and ADR 0033 follows each device's system. (default applied automatically)
- Q5 — **Names the front relies on (O25).**
  Default: tiles offer what the catalogue declares. The default presets use names listed in the contract document as Proposed pending O25: memory, disk, CPU, temperature, SMART, network throughput, service run state and admin address.
  Answer: tiles offer what the catalogue declares. The default presets use names listed in the contract document as Proposed pending O25: memory, disk, CPU, temperature, SMART, network throughput, service run state and admin address. (default applied automatically)
- Q6 — **Who computes an entity's state.**
  Default: the API supplies it, and the core stays the single authority. The front ranks states only to sort and filter (AC15).
  Answer: the API supplies it, and the core stays the single authority. The front ranks states only to sort and filter (AC15). (default applied automatically)
- Q7 — **Sign-in.** SPEC-login-and-local-accounts leaves "the login page itself" to this spec, so without it nobody could sign in to the first version (ADR 0014: "authentication"). Options: (a) this spec has the sign-in page, the first-run page and the sign-out control (AC43), against the routes of SPEC-login-and-local-accounts; (b) no form here, only a "signed out" message on a 401, and a later spec adds the form.
  Default: (a). Account management (list, create, delete, change password) has no screen here and is a follow-up.
  Answer: (a). Account management (list, create, delete, change password) has no screen here and is a follow-up. (default applied automatically)
- Q8 — **Opt-in details.**
  Default: every point of the list below.
  Answer: every point of the list below. (default applied automatically)
  - `HEAD` counts as beyond GET, as `opt_in_methods` already does;
  - GET cannot be switched off;
  - turning a method on needs a confirmation, and turning it off does not.
- Q9 — **Choices the prototype guessed and nobody settled.** These are the list of palettes (ADR 0020 says only "several palettes, each in light and dark" with Nord as the default; the prototype has Industrial, Tokyo Night, Dracula, Nord, Rosé Pine and Catppuccin), the status colours and icons, the palette picker in both the top bar and Settings, and the settings each tile offers.
  Default: keep the prototype's. The tile settings are:
  Answer: keep the prototype's. The tile settings are: (default applied automatically)
  - hardware: equipment, measures;
  - throughput: series, range;
  - CPU: hosts, range;
  - freshness: levels, entity;
  - drift: severities, entity;
  - sources: states;
  - inventory: types, degrees;
  - topology: layers;
  - services: host, guest shown, only not running.

  The deliberately broken tile is not a product tile; the mock's fault injection replaces it.
- Q10 — **A generic time-series tile.**
  Default: yes. The CPU and WAN tiles are presets of one tile whose series come from the catalogue. This keeps measure names out of code and serves "every widget is configurable".
  Answer: yes. The CPU and WAN tiles are presets of one tile whose series come from the catalogue. This keeps measure names out of code and serves "every widget is configurable". (default applied automatically)
- Q11 — **Routing.**
  Default: hash routes, as in the prototype, because how the core serves files is undecided.
  Answer: hash routes, as in the prototype, because how the core serves files is undecided. (default applied automatically)
- Q12 — **Content-Security-Policy.**
  Default: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'`. It is recorded in the contract for the core to send.
  Answer: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'`. It is recorded in the contract for the core to send. (default applied automatically)
- Q13 — **A fresh install with nothing watched.**
  Default: Home shows the block with zero facts, "Nothing is watched yet", and a link to Sources.
  Answer: Home shows the block with zero facts, "Nothing is watched yet", and a link to Sources. (default applied automatically)
- Q14 — **UI language.**
  Default: English only in v1.
  Answer: English only in v1. (default applied automatically)
- Q15 — **The prototype is untracked.**
  Default: when `prototypes/d-app/` exists in the working copy, the Builder reads it read-only and may copy code from it. When it does not exist, the Builder builds from this spec alone: every criterion is written so that it does not depend on the prototype. Nothing imports from `prototypes/`. The alternative is to commit its sources first.
  Answer: when `prototypes/d-app/` exists in the working copy, the Builder reads it read-only and may copy code from it. When it does not exist, the Builder builds from this spec alone: every criterion is written so that it does not depend on the prototype. Nothing imports from `prototypes/`. The alternative is to commit its sources first. (default applied automatically)
- Q16 — **Several dashboards, and import/export.**
  Default: not in v1. Home is the one composable dashboard.
  Answer: not in v1. Home is the one composable dashboard. (default applied automatically)
- Q17 — **Where the ADR 0011, 0024 and 0028 markers appear.**
  Default: on the Sources page and in the sources section of the entity modal.
  Answer: on the Sources page and in the sources section of the entity modal. (default applied automatically)
- Q18 — **Test tooling.**
  Default: Vitest with Testing Library in jsdom for component tests. Playwright runs from its pinned image for end-to-end tests and screenshots: `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5` (`v1.65.2-noble`, the one the prototype used; UNVERIFIED that it is still served). Both write JUnit XML.
  Answer: Vitest with Testing Library in jsdom for component tests. Playwright runs from its pinned image for end-to-end tests and screenshots: `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5` (`v1.65.2-noble`, the one the prototype used; UNVERIFIED that it is still served). Both write JUnit XML. (default applied automatically)
- Q19 — **Audit threshold.**
  Default: any advisory blocks, as on the Rust side. Only the maintainer grants an exception.
  Answer: any advisory blocks, as on the Rust side. Only the maintainer grants an exception. (default applied automatically)
- Q20 — **Supply-chain document.**
  Default: a separate `docs/supply-chain-npm.md`, because `docs/supply-chain.md` belongs to the Rust specs.
  Answer: a separate `docs/supply-chain-npm.md`, because `docs/supply-chain.md` belongs to the Rust specs. (default applied automatically)
