# Landscape of existing tools (open question O3)

Research date: 9 December 2026. Written by a research agent and not yet reviewed by the maintainer. These are observations, not decisions (CLAUDE.md §1).

## Method and limits

- **Sources:** each project's README, its documentation, and its repository metadata from the GitHub REST API (licence, language, last push, last release).
- **"Not found"** means not found on the pages read. It does not prove the feature is absent. Several READMEs and doc pages were read through a page-summarising fetcher.
- **Activity data** is from 8–9 December 2026.

### Reading grid, from the ADRs

- A contract plus a service-agnostic core (ADR 0002).
- An API aggregator with its own UI and no iframes (ADRs 0002, 0012).
- Observe, know and act.
- Freshness on four levels, with lag as a duration on the same release channel (ADR 0003).
- A reference inventory with declared-vs-observed drift (ADRs 0002, 0006).
- Third-party modules added without recompiling (ADR 0004).
- A fixed API whose content manifests enrich (ADR 0005).
- Executors bounded by the OS, with a target-side policy (ADRs 0007, 0008).
- SSH by key only (ADR 0008).
- An MCP server in the product.

## Identification of ambiguous names

| Name asked | Project identified | How |
|---|---|---|
| FleetPilot | fleetpilot-dev/FleetPilot, formerly ChristianHandy/FleetPilot (the old URL redirects to repository id 1127308460). Many copies and forks share the same description; only the original is evaluated. | Web search, then the GitHub API redirect. |
| Rackward | Bestbow35/rackward, "self-hosted homelab discovery". Not Rackpad or RackPeek, which are other projects. | The only search hit with this exact name; created 2026-11-29. |
| Fleetdeck | artaeon/fleetdeck, a CLI that deploys Docker Compose projects over SSH with Traefik. Not Cenvero Fleet. | Search hit on artaeon.github.io/fleetdeck; repository confirmed by the API. |
| PatchMon | PatchMon/PatchMon | Unambiguous. |
| Proxmox Datacenter Manager | PDM, from Proxmox Server Solutions; GitHub has a read-only mirror. | Official docs at pdm.proxmox.com. |
| Argus | release-argus/Argus, a release monitor. | Matches "release-argus" in the brief. |
| Pulse | rcourtman/Pulse (monitoring for Proxmox, PBS, Docker and Kubernetes). | Matches "the Proxmox monitoring one". |

## Part 1. Requested tools

### FleetPilot

- **Sources:** https://github.com/fleetpilot-dev/FleetPilot (README, PLUGIN_REPOSITORY.md).
- **Licence and stack:** GPL-3.0-or-later. Python 3.11+, Flask, gunicorn.
- **Activity:** created 2026-01-03; last push 2026-12-08; latest listed release v1.9.0-beta.1 (2026-11-18); last stable v1.8.1 (2026-10-24); 8 stars. The README says most of the code was written with AI assistants and sets a goal to reduce that share.
- **Observe:**
  - SMART disk health, CPU, memory and temperature.
  - Proxmox VMs and containers, TrueNAS, Unraid, PBS, backup tools.
  - Routers (FRITZ!Box, OpenWrt, OPNsense, pfSense, MikroTik, VyOS): status, connected devices, firmware checks.
- **Know:** a home page with a service map and server states, and router pages listing connected devices. An inventory model with links: not found.
- **Act:**
  - OS updates over SSH (Linux and Windows), with live output, schedules and history.
  - Fan control, Wake-on-LAN, scheduled shutdowns, disk formatting and tests.
- **Freshness:**
  - OS and package updates; router firmware checks.
  - CVE scans of packages (OSV.dev), Docker images (Trivy) and pfSense/OPNsense, with severity and fixed version.
  - Application version against upstream, release channel, lag as a duration: not found.
- **Drift:** declared-vs-observed not found. File names such as `arp_tracker.py` and `IP_CHANGE_DETECTION.md` hint at tracking IP changes, but no page read describes it.
- **Extensibility:**
  - Python plugins, listed in a `plugins.json` repository. A plugin defines `addon_meta` and `register(app, core)`.
  - The plugin page says: "Plugins are not dynamically loaded; application restart is required after installation."
  - Only an admin can install a plugin. Sandboxing: not found.
- **Agent and security:**
  - "Agentless over SSH and APIs"; "a read-only install with an unprivileged service user".
  - 2FA (TOTP, passkeys, YubiKey); Admin/Operator/Viewer roles; scoped API tokens; a tamper-evident audit trail; signed releases with SBOM and Sigstore provenance.
  - Not found: the privilege of the SSH account on targets, any target-side policy, key-only SSH.
- **UI:** its own HTTPS web UI, in six languages, WCAG 2.2 AA. Customisable dashboard and iframes: not found.
- **API, AI, MCP:** REST API with scoped tokens, Prometheus `/metrics`, CheckMK, a Home Assistant component. MCP: not found.

### Rackward

- **Sources:** https://github.com/Bestbow35/rackward (README, CONTRIBUTING.md).
- **Licence and stack:** AGPL-3.0. A single Go binary with an embedded web UI (React/TypeScript and SQLite, per the repository topics).
- **Activity:** created 2026-11-29; last push 2026-12-07; latest release v1.5.3 (2026-12-07); 72 stars. Very young.
- **Observe:**
  - Disks, pools, storage and backups (what has no backup, what failed).
  - UPS and power, HTTP/TCP service checks with uptime, syslog.
  - One alert per root cause.
- **Know:**
  - A topology merged from LLDP, LACP and MAC tables into "one device per real thing and one link per cable, each with its evidence and a confidence".
  - Racks, floor plans, port-level front panels, notes and runbooks, assets and warranties.
  - "Discovered data never overwrites what you entered."
- **Act:** read-only by default. Wake-on-LAN, guest power and restarts stay off until enabled in `config.yaml`, each with its own credential.
- **Freshness:** "what's outdated and known CVEs" is stated. Levels, channel and lag as a duration: not found. It notifies only about new releases of itself.
- **Drift:**
  - Each scan is compared with the previous one (devices, guests, links, IP changes).
  - Switch, router and guest configs are versioned with diffs.
  - This compares observed with previously observed. Declared-vs-observed is not described.
- **Extensibility:** collectors are Go code in the repository, compiled into the binary (CONTRIBUTING.md). No external plugin loading is described. Notification targets go through shoutrrr.
- **Agent and security:**
  - No agent. It polls each source's own read-only API, Linux servers running lldpd, and syslog.
  - Credentials are stored encrypted. The setup guide shows how to check that read-only accounts cannot change anything.
  - Key-only SSH: not found.
- **UI:** its own UI with a drag-and-snap map, front panels and racks; phone-friendly. User-composed dashboard: not found.
- **API, AI, MCP:** general API not found; a `probe` CLI prints JSON. AI and MCP: not found.

### Fleetdeck

- **Sources:** https://github.com/artaeon/fleetdeck, https://artaeon.github.io/fleetdeck/.
- **Licence and stack:** MIT. A single Go CLI binary with SQLite, using Docker Compose, Traefik, Authelia and Trivy.
- **Activity:** created 2026-03-09; last push 2026-12-08; latest listed release v0.1.0-rc.7 (2026-12-01); 1 star.
- **Scope:** a deployment tool, not an observation tool.
- **Observe:** HTTP and service checks, Prometheus metrics, Telegram or email alerts, a per-server monitoring view.
- **Know:**
  - A read-only server inventory and an adoption assistant.
  - An opt-in central read-only overview (device certificate and WebAuthn).
  - Links and topology: not found.
- **Act:** deploy, update and restore over SSH. Host OS security updates follow an explicit policy, with no automatic reboot.
- **Freshness:** scheduled release and package checks, plus Trivy scans of running image IDs. It reports changed findings and "never silently upgrades applications". Channels and lag as a duration: not found.
- **Drift:** not described.
- **Extensibility:** editable profiles and templates. Plugin API: not found.
- **Agent and security:**
  - A CLI working over SSH, with SSH agent support and optional SSH TOTP.
  - Each project gets a host account with no login shell and no Docker-group membership.
  - Target-side action policy: not found.
- **UI:** a per-server admin panel (Authelia OIDC). Customisable dashboard: not found.
- **AI and MCP:** not found.

### PatchMon

- **Source:** https://github.com/PatchMon/PatchMon (README).
- **Licence and stack:** AGPL-3.0; a managed cloud offering also exists. Go (chi, sqlc) with React and Vite embedded in one binary, PostgreSQL 17, Redis 7. A Go agent for Linux, FreeBSD and Windows.
- **Activity:** last push 2026-11-24; latest release v2.1.8 (2026-11-06); 3,764 stars; about 2,358 commits.
- **Observe:**
  - Host inventory; package inventory with outdated and vulnerable filters; repository tracking.
  - Docker discovery (containers, images, volumes, networks).
  - OpenSCAP CIS and Docker Bench scans; alerts.
- **Know:** hosts and groups. Topology and dependencies: not found.
- **Act:**
  - Patch management: dry run, approve-and-execute with an audit trail, scheduled policies, live output.
  - Package managers: apt, dnf, yum, apk, pacman, FreeBSD pkg.
  - A browser SSH terminal (direct or through the agent) with an AI assistant.
- **Freshness:** OS packages, with an outdated flag. Docker images are discovered, but registry-based image update tracking was not found. Applications and firmware: not found. Channel and lag as a duration: not found.
- **Drift:** not found.
- **Extensibility:** "33+ integrations" (Proxmox LXC auto-enrolment, getHomepage, Ansible). Third-party plugin system: not found.
- **Agent and security:**
  - An outbound-only agent over HTTPS/WSS ("no SSH or WinRM exposure"), with a per-host API key.
  - Enrolment by a pasted command that "requires root/sudo"; IP allow-lists on enrolment tokens.
  - Rate limiting, RBAC, OIDC.
  - Target-side policy bounding the agent: not found.
- **UI:** its own React UI; per-user drag-and-reorder cards; theming. Free composition of shapes: not found.
- **API, AI, MCP:** REST `/api/v1` with JWT and Swagger. MCP: not found. An AI terminal assistant (OpenRouter, Anthropic, OpenAI, Gemini).

### Proxmox Datacenter Manager (PDM)

- **Sources:** https://pdm.proxmox.com/docs/ (introduction, remotes), https://www.proxmox.com/en/products/proxmox-datacenter-manager/overview, and the mirror https://github.com/proxmox/proxmox-datacenter-manager.
- **Licence and stack:** AGPL-3.0, Rust.
  - Backend: a REST API, with an unprivileged API daemon and a root daemon on a local UNIX socket.
  - Frontend: a Rust (Yew) single-page app compiled to WebAssembly.
- **Activity:** docs version 1.2.1 dated 2026-12-02; mirror last pushed 2026-12-02; 151 stars on the mirror. Release date of 1.2.1: not found as a separate release (complements §2: 1.2 "Released 02. December 2026"; the 1.2.1 docs build carries the same date). PDM's own lifecycle: FAQ table gives PDM 1 EOL "TBA" (complements §2).
- **Observe:**
  - Nodes, guests, storage, RRD metrics, aggregated task logs, available updates and security patches.
  - Each remote has an explicit status: OK, Degraded, Failed, Unknown or Disabled.
  - Update management (1.2, complements §2): a "Remote Updates" widget, update history with APT output, and an explicit "unknown update status when fetching updates failed". `updates refresh` fetches summaries "without running `apt update` on them".
  - Metrics are collected every 10 minutes by default.
- **Know:** a central inventory of PVE and PBS nodes and clusters; custom views; EVPN SDN across remotes. Proxmox only.
- **Act:** power operations; live migration, including across remotes; a central update panel that rolls out patches on PVE remotes; EVPN configuration; automated installations.
- **Freshness:** the installed PVE/PBS version of each remote, and available updates for Proxmox hosts. Other levels, channel and lag as a duration: not found.
- **Drift:** not found.
- **Extensibility:** no plugin system described (only ACME challenge plugins).
- **Agent and security:**
  - No agent. Remotes are reached by API token, with certificate checks or fingerprint pinning.
  - Named privilege checks (e.g. Resource.Audit, Resource.Modify, Sys.PowerManagement).
  - LDAP, AD, OIDC, 2FA. SSH: not found.
- **UI:** its own web UI, with a customisable widget dashboard and a map widget. iframes: not found.
- **API, AI, MCP:** REST API with API tokens. MCP and AI: not found.

### Argus (release-argus)

- **Sources:** https://github.com/release-argus/Argus, https://release-argus.io/docs/config/service/.
- **Licence and stack:** Apache-2.0. Go 1.25+ with an embedded React frontend.
- **Activity:** latest release 0.41.1 (2026-12-08); last push 2026-12-08; 812 stars. Pre-1.0.
- **Purpose:** it watches upstream release sources and notifies. It does not observe hosts. It tracks "services" (software items), each with a latest version and a deployed version.
- **Act:** notifications (Gotify, Slack and others), webhooks, and commands run when a release is found, optionally gated by approval in the UI (`auto_approve`).
- **Freshness:**
  - Latest version: from GitHub, Forgejo, or a scraped URL (regex, replace, split).
  - Deployed version: from a local file, a URL (JSON path or regex) or a manual value.
  - Filters: `regex_version`; `regex_content` on assets; a command that must succeed; a check that a Docker tag exists on ecr, ghcr, Docker Hub or quay.
  - Pre-releases are skipped with `use_prerelease: false`. Semantic versioning is optional. Channel handling is therefore written by hand for each service.
  - Dates of the versions and a lag duration: not found.
- **Drift and inventory:** nothing beyond the list of tracked services.
- **Extensibility:** shell commands and webhooks. Plugin system: not found.
- **Agent and security:** no agent; the deployed side must expose its version (file or URL). Commands run as the Argus process. Optional local authentication with RBAC and API tokens, off by default.
- **UI:** its own React UI, with services grouped by tags. Customisable dashboard: not found.
- **API, AI, MCP:** a versioned REST API with tokens, and Prometheus `/metrics`. MCP and AI: not found.

### Pulse (rcourtman/Pulse)

- **Sources:** https://github.com/rcourtman/Pulse (README, SECURITY.md, cmd/pulse-mcp/README.md).
- **Licence and stack:** MIT, "no dual licensing"; a separate commercial product, Pulse Pro, exists. Go backend, SolidJS/TypeScript frontend, a single binary, SQLite.
- **Activity:** latest release v6.10.0 (2026-12-02); last push 2026-12-08; 7,303 stars; about 23,000 commits.
- **Observe:**
  - Proxmox VE, PBS, PMG, Docker and Podman, Kubernetes, TrueNAS, and Linux/Windows/macOS hosts (health, SMART, temperatures, RAID).
  - Backup coverage (unprotected guests, stale backups).
  - Availability checks (ping, TCP, UDP, HTTP, TLS expiry) and alerts.
- **Know:** resource context, topology and recent changes, exposed through MCP. Cross-source merge rules: not found.
- **Act:** governed actions (plan, approve, execute) through MCP and the API, with scopes. Command execution by the agent is optional.
- **Freshness:** Docker and Podman image update tracking is stated. OS, packages, applications and firmware: not found. Channel and lag as a duration: not found.
- **Drift:** backup-coverage gaps and recent changes. Declared-vs-observed: not found.
- **Extensibility:** notification targets, the API, Helm, third-party Home Assistant add-ons. Module system: not found.
- **Agent and security:**
  - Proxmox, PBS and PMG are read through read-only API tokens.
  - A unified agent sends metrics over HTTPS with an API token.
  - Command execution is off by default (monitoring only). Enabling it needs `--enable-commands` plus an `agent:exec` token. Gated commands need a single-use approval and leave an audit trail.
  - SSH is used for legacy temperature collection, and optionally over the Proxmox inter-node root keys. The security page says this uses `StrictHostKeyChecking=no`.
  - The agent's OS privilege model (AGENT_SECURITY.md, read in complements §1, 2026-12-09): the installer runs the agent as `root` **by default**. An **opt-in least-privilege profile** (`install.sh --least-privilege --enable-privileged-helper`) keeps the networked collector unprivileged, with a root helper on a UNIX socket that admits only the `pulse-agent` UID and takes typed requests, "not a shell". Fresh installs use a local `monitoring-only` command-authority ceiling that "Remote configuration cannot promote"; enabling commands "still requires running the update command on the host itself".
- **UI:** its own web UI with metric history, backup views and alert triage. User-composed dashboard: not found.
- **AI and MCP:** yes.
  - `pulse-mcp` exposes read-only tools (resource context, topology, recent changes, metric history, findings) and write tools (state changes, `plan_action`, `decide_action`, `execute_action`, node provisioning). Each tool requires a token scope.
  - Pulse Patrol runs scheduled AI checks with the user's provider or a local model.

## Part 2. Additions

These were not in the brief's list. They were added for relevance.

- **Beszel** (https://github.com/henrygd/beszel)
  - MIT, Go (PocketBase hub). v0.21.2 (2026-11-12); last push 2026-12-08; 27,984 stars.
  - A hub plus an agent: system, Docker/Podman and SMART metrics, and alerts.
  - Version or update tracking: **update (complements §11):** the Linux binary agent shows the number of pending package updates (`apt-get -s dist-upgrade`, `dnf check-update`, `zypper`, `checkupdates`, apk, xbps), hourly by default; "The agent does not install packages." The Docker agent skips it. Nuance from the review (F25): on Arch and Void the agent refreshes repository metadata ("at most once every 12 hours"), so the check is not strictly read-only there.
  - Agent transport and privileges (complements §11): SSH (hub-initiated to the agent's SSH server, no PTY, no command execution; "The hub does not verify the agent's SSH host key") or WebSocket (agent-initiated, token plus signed handshake). The install script needs root to create a `beszel` user; "The agent process itself does not run as root." Plugins, MCP: not found. "API access" is mentioned, but not documented on the page read.
- **Komodo** (https://github.com/moghtech/komodo)
  - GPL-3.0, Rust. v2.3.4 (2026-10-22); last push 2026-10-23; 13,132 stars.
  - "Build and deploy software across many servers", with a Periphery agent and an API for automation.
  - Periphery security model (complements §10): either side may initiate the connection; "Core and Periphery authenticate using automatically generated public/private key pairs" with a Noise handshake; key rotation on by default; Periphery needs Docker-group access (root-equivalent); remote shell **on by default** (`disable_terminals = false`), switchable off locally. A counterexample to ADR 0008's bounded executor.
  - Freshness (complements §10): per stack/deployment "Poll for Updates" (indicator and alert) or "Auto Update" (redeploys), which "requires a 'rolling' image tag like `:latest`". Drift, plugins, MCP: not found.
- **Diun** (https://crazymax.dev/diun/)
  - MIT, Go. v4.34.0 (2026-11-19); last push 2026-12-08; 5,157 stars.
  - Detects container image tag or digest changes from Docker, Containerd, Kubernetes, Swarm, Nomad, Dockerfile or file providers, and notifies on many channels.
  - Include/exclude tag filters. **Update (complements §12):** `include_tags` / `exclude_tags` are "Semicolon separated list of regular expressions"; watch modes `tag`, `all`, `semver` ("Watch newer stable semantic version tags") and `semver+prereleases`; `sort_tags` includes `semver`. No UI or API found on the pages read.
  - Covers freshness level 4 (container images) only, with no lag duration stated.
- **NetBox** (https://github.com/netbox-community/netbox)
  - Apache-2.0, Python/Django. v4.7.7 (2026-12-08); 22,053 stars.
  - A source of truth for the "intended state". It "does not contact network devices directly"; discovery is a separate NetBox Labs product.
  - Custom fields, validation, change logging, event rules and webhooks, uploaded scripts, plugins that add models and views, a REST API.
  - ADR 0002 names it as an optional synchronised module.
  - Freshness, observation and drift are not part of its core. MCP and AI: not found. The repository contains AGENTS.md, CLAUDE.md and AI_POLICY.md, which were not read.
- **Homarr** (https://github.com/homarr-labs/homarr)
  - Apache-2.0, TypeScript. v2.16.0 (2026-12-05); 5,520 stars.
  - A drag-and-drop dashboard configured in the UI, 80+ integrations (including Proxmox), real-time widgets over WebSocket, OIDC and LDAP.
  - Freshness, drift, a third-party plugin mechanism, iframe usage, MCP: not found.

## Part 3. Matrix

Key: Y = stated; P = partial; - = not found on the pages read. Additions are marked with an asterisk.

| | FleetPilot | Rackward | Fleetdeck | PatchMon | PDM | Argus | Pulse | Beszel* | Komodo* | Diun* | NetBox* | Homarr* |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Licence | GPL-3.0+ | AGPL-3.0 | MIT | AGPL-3.0 | AGPL-3.0 | Apache-2.0 | MIT | MIT | GPL-3.0 | MIT | Apache-2.0 | Apache-2.0 |
| Language | Python | Go | Go | Go | Rust | Go | Go | Go | Rust | Go | Python | TypeScript |
| Last release | 2026-11-18 (beta) | 2026-12-07 | 2026-12-01 (rc) | 2026-11-06 | 1.2.1 (docs 2026-12-02) | 2026-12-08 | 2026-12-02 | 2026-11-12 | 2026-10-22 | 2026-11-19 | 2026-12-08 | 2026-12-05 |
| Observe | Y | Y | P | Y | Y | - | Y | Y | P | - | - | P |
| Know | P | Y | P | P | P (Proxmox only) | - | P | - | - | - | Y (declared) | - |
| Act | Y | P (off by default) | Y | Y | Y | P (commands, webhooks) | Y | - | Y | - | P (scripts) | - |
| Fresh: firmware/OS | P | P | P | P (packages) | P (Proxmox only) | - | - | - | - | - | - | - |
| Fresh: packages | Y | P | P | Y | P (Proxmox) | - | - | Y (Linux binary agent, count only) | - | - | - | - |
| Fresh: applications | - | - | P | - | - | Y | - | - | - | - | - | - |
| Fresh: container images | P (CVE only) | - | P (Trivy) | - | - | P (tag exists) | Y | - | P (rolling-tag poll) | Y | - | - |
| Channel awareness | - | - | - | - | - | P (regex, pre-release flag) | - | - | - | P (regex, semver vs semver+prereleases) | - | - |
| Lag as a duration | - | - | - | - | - | - | - | - | - | - | - | - |
| Declared-vs-observed drift | - | P (vs previous scan) | - | - | - | - | - | - | - | - | - | - |
| Unreachable distinct from empty | - | - | - | P (host down) | Y (incl. "unknown update status") | - | - | - | - | - | n/a | - |
| Third-party extension without recompiling | P (Python, restart) | - | - | - | - | P (commands, webhooks) | - | - | - | - | Y (plugins) | - |
| Manifest-declared data and actions | - | - | - | - | - | - | - | - | - | - | - | - |
| Agent | none (SSH, APIs) | none | none (SSH) | outbound agent | none (API token) | none | optional agent | agent | agent | none | n/a | n/a |
| Target-side policy bounded by OS | - | - | P (no-shell account) | - | P (token privileges) | - | P (opt-in least-privilege profile; local `monitoring-only` ceiling; default root) | P (non-root agent, no PTY) | - (remote shell on by default) | n/a | n/a | n/a |
| SSH key only (stated) | - | - | - | - | - | - | - | - | - | n/a | n/a | n/a |
| Own UI | Y | Y | Y | Y | Y | Y | Y | Y | Y | - | Y | Y |
| User-composed dashboard | - | P (map) | - | P (reorder cards) | Y (widgets) | - | - | - | - | - | - | Y |
| REST API | Y | - | - | Y | Y | Y | Y | P | Y | - | Y | - |
| MCP | - | - | - | - | - | - | Y | - | - | - | - | - |
| AI feature | - | - | - | P (terminal assistant) | - | - | Y (Patrol) | - | - | - | - | - |

Use of iframes was not found in any tool.

## Part 4. What none of them covers

These are observations for the maintainer to judge, not decisions.

1. **Lag as a duration on the same release channel.**
   - No tool in the set states a lag as a duration, and none handles the three dates of ADR 0003.
   - Argus comes closest: it handles the channel by hand-written regex and a pre-release flag, but has no dates. PDM and PatchMon show available updates within their own scope.
   - Nothing found distinguishes "a newer series exists" (information) from "the installed series is no longer maintained" (alert).
2. **All four freshness levels in one place.**
   - Coverage is split: packages (PatchMon, FleetPilot), Proxmox hosts (PDM), applications (Argus), images (Pulse, Diun).
   - No tool found combines OS/firmware, guest packages, applications and images. Firmware appears only as FleetPilot's router firmware checks.
3. **Declared-vs-observed drift.**
   - No tool holds a user-declared reference and compares it with what it observes.
   - Rackward compares each scan with the previous one, and keeps hand-entered items beside discovered ones. NetBox holds the declared state but does not observe.
   - None of the four acceptance cases of ADR 0002 appears as a stated feature. Pulse (backup coverage) and Rackward (backups, disks) come nearest to the "pool with no backup" case.
4. **A contract plus modules declared by manifest.**
   - No tool describes a core that knows no service.
   - Where extension exists, it is code: Python plugins that need a restart (FleetPilot), Go collectors compiled in (Rackward), Django plugins (NetBox), shell commands and webhooks (Argus).
   - Nothing found declares entities, measures and actions in a manifest that is pinned by hash and shown to the user before activation.
5. **A shared entity model.** Rackward merges devices by evidence and confidence, which is the nearest to ADR 0006. Nothing found treats roles, coverage degrees, or "unknown" on a path as first-class concepts.
6. **Executors bounded on the target, and key-only SSH.**
   - The models differ:
     - PatchMon uses an outbound agent enrolled with root.
     - FleetPilot and Fleetdeck use SSH from the server.
     - PDM uses API tokens.
     - Pulse has opt-in command execution with scoped, single-use approvals.
     - Beszel's agent runs as a non-root `beszel` user; its hub does not verify the agent's SSH host key (complements §11).
     - Komodo's Periphery has remote shell on by default and Docker-group power (complements §10).
   - Fleetdeck states a no-shell, no-docker-group account per project.
   - **Update (complements §1):** Pulse is the closest existing tool to ADR 0008: an opt-in least-privilege profile (unprivileged collector, typed root helper), a local `monitoring-only` command ceiling that remote configuration cannot raise, and widening by a command run on the host. Only its default (root) and its fixed typed helper (not a generated capability policy) differ. A double log was not searched for.
   - No tool found states the full ADR 0008 combination by default: an unprivileged account, a locally generated capability policy, widening by a command pasted on the target, and a double log.
   - None states "SSH key only, never password". Pulse's security page mentions `StrictHostKeyChecking=no` for peer sensor collection, which runs against ADR 0008's stance.
7. **Unreachable source versus nothing to report.** Only PDM documents distinct remote states (OK, Degraded, Failed, Unknown, Disabled). For the others, nothing was found.
8. **MCP in the product.** Only Pulse ships an MCP server, with scoped tokens and a plan/approve/execute flow. None builds its MCP from a catalogue that modules enrich (ADR 0005).
9. **A dashboard composed by a human, mixing topology, tiles and time series.** PDM (widgets), Homarr (tiles) and PatchMon (card reordering) offer layout editing. None found mixes the three shapes on one page composed by the user.
10. **Convergence, not a gap.** Several tools install through a single pasted command, including Proxmox LXC scripts (PatchMon, Pulse, FleetPilot, Rackward). This matches the floor set by ADR 0008.

## Other notes

- PDM, PatchMon and Rackward are AGPL-3.0, the same licence as Portulan. This would matter only if code reuse were ever considered; it was not examined.
- Rackward and Fleetdeck are under ten months old. Every "none" above is a snapshot of 9 December 2026.

## Not read

Reading these would settle open points:

- ~~Pulse AGENT_SECURITY.md~~: read in complements §1.
- ~~PDM release notes and update-management docs~~: read in complements §2 (1.2.1 has no separate release date).
- ~~Komodo docs~~: read in complements §10 (Core-side permissioning still unread).
- ~~Beszel docs~~: read in complements §11 (code not read).
- ~~Diun docs~~: read in complements §12.
- The extension hooks in the Argus and PatchMon docs, beyond their READMEs.

---

## Changes after review (9 Dec 2026)

Applied from `docs/drafts/review-of-drafts.md` (section 3.3, F24, F25) and `docs/research/complements.md` sections 1, 2, 10, 11, 12. Nothing here is a decision; the matrix stays a snapshot.

1. Pulse: the agent's OS privilege model is now described (default root; opt-in least-privilege profile; local `monitoring-only` ceiling that remote configuration cannot raise; widening by a command on the host). Gap 6 and the matrix row "Target-side policy bounded by OS" updated; Pulse is noted as the closest tool to ADR 0008.
2. Beszel: pending package updates (hourly, Linux binary agent, "does not install packages", with the review's Arch/Void metadata-refresh nuance), SSH vs WebSocket transport, host key not verified, non-root agent. Matrix rows "Fresh: packages" and "Target-side policy" updated.
3. Komodo: Periphery key-pair handshake, either side may connect, remote shell on by default, Docker-group power; rolling-tag image polling. Matrix rows updated.
4. Diun: regex include/exclude and `semver` / `semver+prereleases` watch modes. "Channel awareness" matrix row updated.
5. PDM: 1.2 date, no separate 1.2.1 release, PDM EOL "TBA", explicit "unknown update status".
6. "Not read" list: items read in complements struck through, with what remains unread.
