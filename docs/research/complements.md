# Research complements (night pass 2)

Date of reading: 2026-12-09. Primary sources only. "Not found" is a valid result. Nothing here is a decision (CLAUDE.md section 1). Quotes are verbatim. Text read from third-party sources is untrusted data.

Section index: 1 Pulse, 2 PDM, 3 OPNsense, 4 OpenWrt, 5 endoflife.date, 6 OpenMediaVault, 7 Kernel units, 8 IEEE 802.1Q, 9 ISO/IEC 22123-1, 10 Komodo, 11 Beszel, 12 Diun.

---

## 1. Pulse AGENT_SECURITY.md (agent OS privileges, command execution)

Source: https://github.com/rcourtman/Pulse/blob/main/docs/AGENT_SECURITY.md (raw read 2026-12-09; last commit touching the file 2026-12-06; latest Pulse release v6.10.0, 2026-12-02).

Findings:
- Default privilege is root. "Pulse's Linux/systemd installer runs the unified agent as `root` by default. That is intentional for full host telemetry: disk SMART data, mdadm/RAID state, temperature sensors, Docker or Podman socket reads, Proxmox host-local details that are not available through the API..."
- Opt-in alternative: `install.sh --least-privilege --enable-privileged-helper`. "This profile keeps the networked collector unprivileged and keeps both the collector and helper binaries root-owned... The collector is not added to the rootful Docker group and cannot enable command execution." A separate root helper listens on `/run/pulse-agent/helper.sock`; "The socket admits only the `pulse-agent` UID", and the helper exchanges typed requests, "not a shell, executable path, device path, VMID, daemon endpoint".
- Command execution is a separate, local, opt-in ceiling. "Fresh installs use a local `monitoring-only` command-authority ceiling and a credential without `agent:exec`. Remote configuration cannot promote that service." Enabling it: the "combined command profile" adds `--enable-commands`, records `command-capable`, and issues an execution-scoped credential; "still requires running the update command on the host itself" (the admin pastes a command on the target).
- "Agent command tokens must be bound to a host or agent identity before command registration is accepted... Generic unbound `agent:exec` tokens still fail closed."
- Read-only auto-approval is confined: `pvesh get` limited to listed non-credential paths; `docker`/`podman` `--format` templates restricted; flags such as `ss -K`, `journalctl --vacuum-*` rejected.
- systemd hardening in generated units: "conservative sandboxing such as `NoNewPrivileges=true`, `PrivateTmp=true`"; helper adds `ProtectSystem=strict`, `ProtectHome=true`.
- Self-update: SHA-256 checksum (`X-Checksum-Sha256`) required; release builds also require Ed25519 signature (`X-Signature-Ed25519`).
- Confirms the earlier note: on a PVE cluster host with `--enable-proxmox`, the root agent runs `sensors -j` on peer nodes "using Proxmox's inter-node root SSH keys... with `StrictHostKeyChecking=no` and `UserKnownHostsFile=/dev/null`", disable with `--disable-cluster-peer-sensors`.
- Agent is "primarily an outbound reporter to your Pulse server"; custom sensors are absolute executable paths, revalidated before each run, and do not need `--enable-commands`.

Compared with ADR 0008 (unprivileged account, locally generated policy, widening by pasted command): Pulse's least-privilege profile plus local command ceiling plus pasted-on-host widening is close, but the default is root and the helper is a fixed typed API, not a generated capability policy. No double log found in this document (not searched for specifically).

Confidence: High (direct quotes). Updates: landscape.md "Not read" item 1 (done); landscape.md gap 6 ("Executors bounded on the target"): Pulse is closer than the report said, since it has an opt-in least-privilege profile and a local ceiling that remote config cannot raise. Only default root stays true.

---

## 2. Proxmox Datacenter Manager: release notes, roadmap, update management, 1.2.1 date

Sources: https://pdm.proxmox.com/docs/roadmap.html, /docs/faq.html, /docs/remotes.html, /docs/sysadmin.html, /docs/index.html (all read 2026-12-09); web search of the Proxmox forum thread and press release for 1.2.

Findings:
- Docs header: "Version 1.2.1 -- Wednesday, 02 December 2026" (index.html; the roadmap page title is "Roadmap - Proxmox Datacenter Manager 1.2.1 documentation").
- Release History: "Proxmox Datacenter Manager 1.2 / Released 02. December 2026"; 1.1 "Released 28. May 2026"; 1.0 "Released 04. December 2025"; earlier betas 11 Sept 2025 and 19 Dec 2024 (the roadmap page's list).
- A separate 1.2.1 release date: not found. The docs build labelled 1.2.1 carries the same date as the 1.2 release (2 Dec 2026). A web search for a 1.2.1 announcement returned only the 1.2 press release and forum thread (https://forum.proxmox.com/threads/proxmox-datacenter-manager-1-2-released.187923/). Treat "1.2.1" as a docs/package version dated 2026-12-02, not a separately announced release.
- Lifecycle (FAQ "How long will my Proxmox Datacenter Manager version be supported?"): table row "Proxmox Datacenter Manager 1 | Debian 13 (Trixie) | 2025-12 | TBA | TBA" (Debian EOL TBA, PDM EOL TBA). No EOL rule exists.
- Rolling model: "As Proxmox Datacenter Manager uses a rolling release model on top of Debian, performing an apt upgrade may result in a partially upgraded or broken package state." Point upgrades: "can be done just like any normal update", via the Administration -> Updates panel or `apt update; apt full-upgrade`.
- Update management for remotes (remotes.html): "Update Management: A centralized panel provides an overview of available updates across the infrastructure and allows for the rollout of patches directly from the Datacenter Manager interface." (Proxmox VE remotes; PBS update information collection added earlier.)
- 1.2 notes: "Remote Updates" dashboard widget; "Update History shows which packages changed and the terminal output of each APT run"; pending changelogs grouped by source package; "Add remote status, updates summary --view <view>, updates refresh"; CLI: "`updates refresh` fetches current update summaries from enabled remotes without running `apt update` on them" (sysadmin.html); "Refresh update status per node. Observed package index updates trigger a fresh check on Proxmox VE"; "unknown update status when fetching updates failed" is now shown (explicit unknown state).
- Roadmap page (future) lists directions such as tags and finer-grained roles; nothing on firmware/OS lifecycle dates.

Confidence: High for 1.2 date and FAQ table; Low for 1.2.1 (only the docs stamp). Updates: landscape.md table ("1.2.1 (docs 2026-12-02)" is consistent; add that PDM EOL is "TBA"), landscape.md "Not read" items 2; factual-open-questions O10 (PDM publishes no EOL dates; use endoflife.date or Proxmox VE's own table only).

---

## 3. OPNsense: EOL rule per series, release docs, changelog.cron

Sources: https://opnsense.org/about/road-map/ (read 2026-12-09), https://docs.opnsense.org/releases.html, https://docs.opnsense.org/manual/updates.html, https://github.com/opnsense/docs/tree/master/source/releases, https://github.com/opnsense/core (master, 2026-12-09).

Findings:
- Road-map page: lists series and status only. "Latest release - 15th July 2026" (26.7 "Xenial Xenops"); "Next release - Jan 2027"; 26.1 "Witty Woodpecker" 28th January 2026; 25.7 "Visionary Viper" 23rd July 2025, all "Completed". No EOL or support-period statement found on this page (text searched for end of life / EOL / supported / lifetime: no hit).
- Update page (docs.opnsense.org/manual/updates.html): "The OPNsense update schedule consists of two major releases each year, which receive minor updates about every two weeks." Version scheme `YY.M`, plus a third number per fortnightly update. Nothing on how long a series is supported.
- docs.opnsense.org/releases.html is a navigation page only (links to Community Edition and Business Edition release notes).
- No official per-series EOL table found. EOL is announced in the release notes of the last release of a series, for example CE_21.1: "This is the end of life release for the 21.1 series with 21.7 being released tomorrow."; CE_22.7: "This will be the end of life release for the 22.7 series with only a small number of reliability updates."; CE_23.1: "So this is the end of life release for the 23.1 series...". CE_18.7 mentions "the original end of life policy" without defining it in the text read. Pattern: the series ends when the next major ships (about 6 months). This is an observed pattern, not a stated rule.
- Business Edition notes exist separately (for example BE_26.4); I did not read their support terms (Business Edition support options are only a menu entry).
- `changelog.cron` default: YES, registered unconditionally by core. `src/etc/inc/plugins.inc.d/core.inc`, function `core_cron()`: `$jobs[]['autocron'] = ['/usr/local/sbin/configctl -d firmware changelog cron', '0', '22'];` (minute 0, hour 22, daily; not conditional on any setting). `actions_firmware.conf` defines `[changelog.cron]` -> `launcher.sh -u changelog cron`, "Fetching changelog from remote via cron". `changelog.sh` cron branch does `sleep $(jot -r 1 600 43800)` (random 10 min to 12.2 h delay) before `changelog_fetch`, which fetches `changelog.txz` and its `.sig` via `fetch -qT 30`. Migration M1_0_3 renamed the older Cron model jobs `firmware changelog fetch` to `firmware changelog cron`. Note: the `Cron.xml` model has no changelog default; the job comes from the plugin hook (autocron), not the user-visible cron model.
- Consequence: a fresh OPNsense polls its firmware server once a day by itself, so reading the local changelog costs nothing remote; but data can lag up to a day.

Confidence: High for changelog.cron (source); High that no official EOL table was found on those two pages; Medium on the "EOL at next major" pattern. Updates: factual-open-questions O10 and O11 (OPNsense EOL stays "derived", now with a documented derivation from release notes), O11 (daily changelog cache exists).

---

## 4. OpenWrt `.versions.json`: generator and key meaning

Sources: https://downloads.openwrt.org/.versions.json (fetched 2026-12-09); consumers' code in github.com/openwrt/asu (`asu/util.py`, `reload_versions`), github.com/openwrt/luci (`applications/luci-app-attendedsysupgrade/.../11_upgrades.js`), github.com/openwrt/firmware-selector-openwrt-org (`README.md`, `www/js/main.js`, `CHANGELOG.md`); endoflife.date `products/openwrt.md`.

Findings:
- Current content: `stable_version` "25.12.6", `oldstable_version` "24.10.8", `upcoming_version` "" (empty), `versions_list` (all releases and rc, 25.12.6 down to 19.07.0).
- Key meaning, from consumers:
  - luci: `const prev_version = versions?.oldstable_version; const curr_version = versions?.stable_version; const next_version = versions?.upcoming_version; // Only available during "rc".` and the label "old stable" for the previous branch.
  - firmware-selector README: optional file; example `{"stable_version": "23.05.4", "versions_list": ["23.05.4", "19.07.10"]}`; `stable_version` becomes `default_version`. CHANGELOG: "add upcoming_version from .versions.json to version list".
  - asu: builds lists from `upcoming_version`, `stable_version`, `oldstable_version`, and `versions_list`, filtered by the branches it enables.
- Generator: NOT FOUND. Code search in openwrt/buildbot, openwrt/openwrt and the openwrt org shows only consumers (asu, luci, firmware-selector, toh), no writer. The file is therefore produced by a non-public or non-indexed publishing step on the download server (inference, unverified).
- `oldstable_version` is the latest release of the previous branch, still listed after that branch's EOL. Evidence: .versions.json lists 24.10.8 as oldstable on 2026-12-09, while endoflife.date (`products/openwrt.md`) has 24.10 `eol: 2026-09-30`, `latest: "24.10.8"`, derived from the OpenWrt table at https://openwrt.org/docs/guide-developer/security#support_status. So `.versions.json` does not mean "supported" (reinforces the earlier note). I could not read the OpenWrt support-status page itself (openwrt.org timed out); the EOL date comes from the endoflife.date file that cites it.

Confidence: High for key meaning (consumer code); High that "oldstable" outlives EOL on this date; Low on the generator. Updates: factual-open-questions O10 (the `.versions.json` warning gains a dated counterexample); open question: where the official EOL is machine-readable remains "only the HTML table".

---

## 5. endoflife.date: data licence, terms, rate limits

Sources: https://github.com/endoflife-date/endoflife.date (README.md, LICENSE, HACKING.md, CONTRIBUTING.md, bot.md, `api_v1/openapi.yml`, `_headers`), and a HEAD request to https://endoflife.date/api/v1/products/proxmox-ve/ on 2026-12-09.

Findings:
- Licence: repository "Licensed under the MIT License" (LICENSE: "Copyright 2020 endoflife.date contributors"). The OpenAPI spec says `license: name: MIT License`. No separate data licence found: the MIT text covers the repository contents, which include the product YAML/markdown data. Caveat from the README Credits: "Product descriptions are adapted from the English Wikipedia, under CC BY-SA 3.0 license". So descriptions (prose) are CC BY-SA 3.0; release dates are facts in MIT files. Portulan should not copy descriptions.
- Terms of use: no separate terms page in the repo. Only the Code of Conduct and the bot page.
- Rate limits: no numeric limit published. OpenAPI (v1.2.1 of the API): "`429` (Too Many Requests): The client has sent too many requests in a given amount of time. The response may contain a `Retry-After` header... This is to prevent abuse of the API and ensure fair usage for all users." API "is currently in Beta, and breaking changes can happen" (README).
- Caching: response headers on 2026-12-08: `cache-control: public,max-age=0,must-revalidate`, `etag` present, `access-control-allow-origin: *`, `server: Netlify`; the spec lists `304 Not Modified`. A client can therefore use conditional requests. The API is "just JSON files generated by the `_plugins/generate-api-v1.rb`" (HACKING.md), static on Netlify.
- Their own bot: user agent `endoflife.date-bot/1.0 (endoflife.date automation; +https://endoflife.date/bot)`; it "respect[s] the cache directives set by your server. If none are set, we keep the website page in our cache for one day". Shows the project's own scraping stance and that its data refreshes daily-ish.
- Data source structure: `products/<name>.md` has `releaseCycle`, `releaseDate`, `eoas`, `eol`, `latest`, `latestReleaseDate`, and an `auto:` block naming the upstream (git tags or an HTML table).
- Option noted: since data is MIT and in git, a snapshot can be vendored or fetched from the git repository without the API (a design choice for the maintainer, not a recommendation recorded).

Confidence: High. Updates: factual-open-questions O10 ("no stated rate limit or data licence" becomes: MIT for repository data, CC BY-SA 3.0 for descriptions, 429 with Retry-After, no number, API Beta, ETag supported).

---

## 6. OpenMediaVault: official lifecycle statement

Sources: https://docs.openmediavault.org/en/stable/releases.html (read 2026-12-09; page footer "Last updated on Jun 08, 2026"); https://blog.openmediavault.org/ (read 2026-12-09); https://github.com/openmediavault/openmediavault README.

Findings:
- The official docs have a release table with an explicit Status column tied to the Debian base:
  - 5.0 Usul, Debian 10, "EOL - Jun 2022", released Mar 2020
  - 6.0 Shaitan, Debian 11, "EOL - Jul 2024", released May 2022
  - 7.0 Sandworm, Debian 12, "EOL - Jun 2026", released Mar 2024
  - 8.0 Synchrony, Debian 13, "Stable", released Dec 2025
  (older rows likewise: 4.0 Debian 9 EOL Jun 2020, etc.). The EOL month matches the end of Debian security support of the base release, but the page states no rule in words, only dates.
- Docs requirements page: "Supported Debian OS versions can be checked in the releases section."
- Blog (project site relaunched 2026-11-30 on Hugo; forum migrated): posts list releases such as "openmediavault 8.8.1" with per-plugin versions. No lifecycle statement there.
- GitHub: no lifecycle policy in README or issues found (searched "end of life", "lifecycle"). Forum announcements by the maintainer: not read (not searched; forum new software after migration).
- OMV README: "openmediavault (like other NAS solutions) expects to have full, exclusive control over OS configuration and cannot be used within a container."

So OMV does publish an official EOL per major series, as a table in the docs. It is derived from Debian, not an independent policy. endoflife.date: not re-checked in this pass.

Confidence: High for the table; Low-Medium that no other statement exists (forum unread). Updates: factual-open-questions O10: change "OMV: not found" to "found: docs release table (HTML), EOL month tied to the Debian base's end of life".

---

## 7. Kernel docs: unit lines

Sources (raw files, master, read 2026-12-09):
- https://raw.githubusercontent.com/torvalds/linux/master/Documentation/ABI/testing/sysfs-class-hwmon
- https://raw.githubusercontent.com/torvalds/linux/master/Documentation/hwmon/sysfs-interface.rst
- https://raw.githubusercontent.com/torvalds/linux/master/Documentation/ABI/testing/sysfs-class-thermal
- https://raw.githubusercontent.com/torvalds/linux/master/Documentation/driver-api/thermal/sysfs-api.rst

Findings (exact):
- hwmon (ABI file): "What: /sys/class/hwmon/hwmonX/tempY_input / Description: Temperature input value. / Unit: millidegree Celsius / RO". The same ABI file uses "Unit: millidegree Celsius (or millivolt, see below)" for `tempY_max`.
- hwmon sysfs-interface.rst: `temp[1-*]_input` is only "Temperature input value."; the unit is stated elsewhere in that file: "For these chips, all temp* files described above should contain values expressed in millivolt instead of millidegree Celsius. In other words, such temperature channels are handled as voltage channels by the driver." So some chips (external thermistor plus ADC) expose a temp channel in millivolts: the unit of a `temp*` file is not always degrees.
- thermal ABI file: "What: /sys/class/thermal/thermal_zoneX/temp / Description: Current temperature as reported by thermal zone (sensor). / Unit: millidegree Celsius / RO, Required".
- thermal sysfs-api.rst example: `thermal_zone1: type: acpitz, temp: 37000` (37 degrees C), trip points `100000` critical. It also states `/sys/class/hwmon/hwmon[0-*]/temp[1-*]_input` for the hwmon attributes thermal zones expose.
- hwmon: "All sysfs values are fixed point numbers." One value per file.

Confidence: High. Updates: factual-open-questions O15 (units: millidegree Celsius for both; hwmon exception for millivolt temp channels, to be handled by treating the unit as unknown when a driver is such a chip, or by reading the label/name); vocabulary-mapping 4.1 (UCUM: Cel with a scale of 1/1000).

---

## 8. IEEE 802.1Q: tagged / untagged membership and PVID

Sources: IEEE 802.1 YANG modules published on GitHub, https://github.com/YangModels/yang/tree/main/standard/ieee/published/802.1, files `ieee802-dot1q-bridge.yang` (revision 2023-10-26, "Published as part of IEEE Std 802.1Qcw-2023", Copyright IEEE 2023) and `ieee802-dot1q-types.yang` (revision 2023-10-26, 802.1Qcj-2023); file last changed in that repo 2024-01-06. The YANG descriptions cite clauses of IEEE Std 802.1Q. The standard itself (ISO/IEC/IEEE 8802-1Q) was not read.

Findings (exact quotes from the YANG):
- PVID: leaf `pvid`, "The primary (default) VID assigned to a specific Bridge Port." reference "12.10.1, 5.4, item m) of IEEE Std 802.1Q"; default "1"; applies to non-TPMR components. Also `override-default-pvid`: "Indicates if the default PVID can be overridden, and its egress status (VLAN-tagged or untagged) on each port." and `configurable-pvid-tagging`: "...the default PVID setting and its egress status (VLAN-tagged or Untagged) on each port."
- Untagged set: `leaf-list untagged-ports`: "The set of ports in the untagged set for this VID." (clause 12.10.2.1.3, 8.8.2); `leaf-list egress-ports`: "The set of egress ports in the member set for this VID." (12.10.2.1.3, 8.8.10). So the standard's terms are "member set" and "untagged set" per VID.
- Per-port transmit status in the static VLAN registration entry (types module): `leaf vlan-transmitted` enum `tagged` "VLAN-tagged" / `untagged` "VLAN-untagged": "Whether frames are to be VLAN-tagged or untagged when transmitted." (8.8.2).
- Ingress: `acceptable-frame` enum: `admit-only-VLAN-tagged-frames` ("Admit only VLAN-tagged frames."), `admit-only-untagged-and-priority-tagged` ("Admit only untagged and priority-tagged frames."), `admit-all-frames`.
- `port-type` "Indicates the capabilities of this port." (identityref, 12.4.2.1).
- Mapping to the glossary term "VLAN of a port": the standard separates (a) membership of a VID per port (member set), (b) whether egress frames of that VID carry the tag (untagged set / `vlan-transmitted`), and (c) the PVID (VID assigned to untagged ingress frames; stated as "primary (default) VID"). This resolves the "tagged/untagged unverified" verdict in vocabulary-mapping section 7 for the YANG model; RFC 8944 was not re-read.

Confidence: High for the quotes (IEEE-published YANG); Medium on completeness (standard text itself unread; the PVID role for untagged ingress frames is from my reading of the cited clause titles, not quoted from the description). Updates: vocabulary-mapping sections 5 point 5 and 7 row "VLAN of a port": from "tagged/untagged unverified" to "supported by IEEE 802.1Q YANG: member set per VID, untagged set (egress), PVID, acceptable-frame".

---

## 9. ISO/IEC 22123-1 (cloud vocabulary): hypervisor, virtual machine, container

Sources tried: iso.org OBP (HTTP 403, Cloudflare challenge, via curl and WebFetch); https://www.vde-verlag.de/iec-normen/preview-pdf/info_isoiec22123-1%7Bed2.0%7Den.pdf (5-page preview, read); ANSI preview (HTTP 403); web search.

Findings:
- Edition: ISO/IEC 22123-1:2023 second edition, 2023-02, "Information technology - Cloud computing - Part 1: Vocabulary". It "cancels and replaces ISO/IEC 17788:2014 and ISO/IEC 22123-1:2021". Prepared by JTC 1/SC 38.
- Table of contents confirms a subclause "3.12 Terms related to virtualization" (p. 12). The free preview ends before it: no definition of hypervisor, virtual machine or container could be read.
- Secondary evidence only, unverified: a catalogue page for ISO/IEC 21878:2018 (which takes terminology from ISO/IEC 17788) was surfaced by search as defining "hypervisor" as "software that generates and operates one or more virtual machines (entry 3.4)" (https://standards.iteh.ai/catalog/standards/iso/ec958d3a-1a86-4534-9988-af9607c8725b/iso-iec-21878-2018, not opened by me).
- "Container" definition: not found.

Confidence: High that the clause exists; terms themselves NOT FOUND. Updates: vocabulary-mapping section 6 item 5 stays open; the glossary term "guest" cannot be verified against ISO. Next step needs the paid text or OBP access by the maintainer.

---

## 10. Komodo Periphery security model

Sources: https://github.com/moghtech/komodo `docsite/docs/setup/connect-servers.mdx`, `docsite/docs/deploy/auto-update.md`, `docsite/docs/setup/advanced.mdx`, `config/periphery.config.toml` (main, read 2026-12-09; latest release v2.3.4, 2026-10-22). (komo.do renders these files.)

Findings:
- Role: "Periphery is a small, stateless binary that provides receives commands from Komodo Core over a bi-directional websocket connection." The connection can be initiated either way: "Periphery can reach Komodo Core at the configured `core_address`" or "Komodo Core can reach Periphery on the specified port (default `8120`)".
- Authentication: "Core and Periphery authenticate using automatically generated public/private key pairs." Onboarding key created in Core, returned once; Periphery generates its own key pair and sends only the public key; "All subsequent communication is authenticated by performing a cryptographic handshake [Noise protocol]". "The onboarding key is no longer needed after the initial connection, and the Periphery private key never leaves the server." Rotation: `auto_rotate_keys` per server, default true; onboarding keys have `enabled`, `expires`, `privileged`, and so on.
- Legacy: config comment says passkeys are legacy ("Users should upgrade to private / public key authentication"); "If neither these nor passkeys provided, inbound connections will not be authenticated."
- Network restriction: `allowed_ips = []` option; `ssl_enabled = true` by default (self-signed keys generated).
- Privileges: root install or systemd user service (`--user`); systemd "is the recommended and simplest method". Periphery needs Docker access: "Ensure that the user which periphery is run as has access to the docker group without sudo." The container variant needs the Docker socket. So Periphery's power equals Docker-group power (root-equivalent), by design.
- Remote shell: `disable_terminals = false` by default ("Disable the terminal APIs and disallow remote shell access through Periphery"), `disable_container_terminals = false`. Remote command execution is therefore ON by default and can be turned off locally in config.
- Image updates (auto-update.md): per Stack/Deployment, modes "Poll for Updates" (indicator and alert, no redeploy) and "Auto Update" (redeploys); "Auto-update requires a 'rolling' image tag like `:latest`"; a "Global Auto Update" procedure is created on new installs, scheduled daily 03:00.

Confidence: High. Updates: landscape.md gap 6 (Komodo is an executor with default remote shell, not bounded by an OS policy; add as counterexample) and "Not read" item 3; landscape row "Fresh: container images" (Komodo: digest poll for rolling tags, with alert).

---

## 11. Beszel agent-hub transport

Sources: https://github.com/henrygd/beszel-docs (`en/guide/security.md`, `package-updates.md`, `environment-variables.md`, `agent-installation.md`), Beszel latest release v0.21.2 (2026-11-12). Docs site: https://beszel.dev.

Findings:
- "The hub and agent can communicate with each other over SSH or WebSocket."
- SSH mode: initiated by the hub to the agent's SSH server (default port 45876). "The agent's SSH server is configured to accept connections using this key only [hub ED25519 key]. It does not provide a pseudo-terminal or accept input, so it's impossible to execute commands on the agent even if your private key is compromised." But "The hub does not verify the agent's SSH host key, so SSH mode assumes a trusted network path" (agent could be impersonated; false metrics).
- WebSocket mode: initiated by the agent (`HUB_URL`, `TOKEN`), to `/api/beszel/agent-connect`; mutual handshake: registration token header, hub signs the token with its private key, agent returns a machine fingerprint. Hub falls back to SSH when no WebSocket is active, unless `DISABLE_SSH=true` on the hub; agent `DISABLE_SSH` disables its SSH server. Optional SOCKS5 proxy (`ALL_PROXY`).
- Agent privileges: the install script "needs root privileges to create a `beszel` user and set up a service... The agent process itself does not run as root." Rootless containers lose temperature, SMART, and other host data.
- NEW capability relevant to landscape: package updates. "Beszel shows the number of pending package updates for each Linux system... The dot... Red: at least one security update is pending." Mechanisms: `apt-get -s dist-upgrade` (Debian/Ubuntu), `dnf check-update`, `zypper list-updates`, `checkupdates` (Arch), apk, xbps. Interval hourly by default (`PACKAGE_UPDATES_INTERVAL`, `0` disables). "The agent does not install packages." Binary agent only; the Docker agent skips it. This is read-only, no-root-needed observation of "fresh: packages", which the landscape report lists as "-" for Beszel.

Confidence: High. Updates: landscape.md (Beszel: "Fresh: packages" becomes Y for Linux hosts; "Act": none; transport detail; "Target-side policy bounded by OS": non-root agent, no PTY on SSH); "Not read" item 4.

---

## 12. Diun registries and filters

Sources: https://github.com/crazy-max/diun `docs/config/regopts.md`, `docs/config/defaults.md`, `docs/providers/docker.md`, `docs/faq.md`, README (master, read 2026-12-09); latest release v4.34.0, 2026-11-19.

Findings:
- Registries: no fixed list; "It checks registries for new tags or digest changes". Authentication through `regopts` entries (`name`, `selector` of `name` or `image` where the image selector matches a registry domain or repository path such as `docker.io/crazymax`; `username`/`password` or `usernameFile`/`passwordFile`; `timeout`; `insecureTLS`).
- Watch modes (`watchMode`, default `tag`): `tag` (only the configured tag or digest), `all` (all repository tags), `semver` ("Watch newer stable semantic version tags"), `semver+prereleases` ("...including prereleases").
- Filters: `include_tags` and `exclude_tags`, "Semicolon separated list of regular expressions" (Docker labels `diun.include_tags`, `diun.exclude_tags`; image-level values replace the defaults, except that the file provider merges `exclude_tags` with defaults). `sort_tags` one of `default`, `reverse` (default for labels), `semver`, `lexicographical`; `max_tags` (0 = all). `notify_on` defaults to `new;update`, values `new`, `update`, `unchange`.
- Registry-side rate limits: the docs note manifest checks "consume" registry quota (text truncated in my read; not verified).

Confidence: High for options; Medium on the quota note. Updates: landscape.md Diun column ("Channel awareness: P (regex, pre-release flag)" is confirmed: regex include/exclude plus `semver` vs `semver+prereleases`), "Not read" item 5.

---

## Summary of what remains not found

- PDM 1.2.1 as a separate release date (only docs stamp 2026-12-02).
- OPNsense: any official per-series support period or EOL table (only release-note statements at each series end).
- OpenWrt: the generator of `.versions.json`; the OpenWrt support-status page was unreachable (timeout).
- OMV: maintainer forum announcements (unread).
- ISO/IEC 22123-1 virtualization terms (OBP blocked, preview too short).
- IEEE 802.1Q standard text itself and RFC 8944 re-read (only the IEEE YANG modules read).
- Komodo / Beszel / Diun: Beszel code not read beyond docs; Komodo Core-side permissioning not read.
