# Factual research on open questions O10, O11, O15, U4, U5, U6

Researched 2026-12-08/09. No decision is made here: facts are reported with sources, then options with trade-offs. "Master" means the branch head on the fetch date (no commit hashes pinned). Nothing was tested on live equipment unless stated.

---

## O10. End-of-maintenance status of a release series, read-only

### Findings per product

**Proxmox VE**
- Official policy, https://pve.proxmox.com/wiki/FAQ ("How long will my Proxmox VE version be supported?"): "Proxmox VE versions are supported at least as long as the corresponding Debian version is supported by the Debian Security Team, i.e. approximately 3 years after its initial release".
- The same FAQ has an HTML table (`id="faq-support-table"`), read 2026-12-08: PVE 9 / Debian 13 / 2025-08 / tba / tba; PVE 8 / Debian 12 / 2023-06 / Debian EOL 2026-07 / Proxmox EOL 2026-08; PVE 7 / Debian 11 / 2021-07 / 2024-07 / 2024-07.
- No machine-readable vendor feed. Only an HTML table at month granularity.
- endoflife.date `proxmox-ve` (https://endoflife.date/api/v1/products/proxmox-ve/): 9 maintained (latest 9.3, 2026-11-25); 8 `eolFrom` 2026-08-31; 7 `eolFrom` 2024-07-31. `releasePolicy` link points to the Proxmox FAQ.
- **Granularity caveat (added after review, re-read 2026-12-09):** endoflife.date's `latest` for PVE is at **minor-release granularity** (`9.3` dated 2026-11-25, `8.4` dated 2025-04-09, `7.4` dated 2023-03-23), while a node reports `pve-manager` as `9.3.x`. The `8.4` date is the 8.4 release date, not that of the last 8.4.x package. A comparison "installed vs latest on the channel" for PVE cannot use this field directly without a rule (review F20).

**Proxmox Backup Server**
- Official, https://pbs.proxmox.com/docs/faq.html ("How long will my Proxmox Backup Server version be supported?"): PBS 4 / Debian 13 / 2025-08 / TBA / TBA; PBS 3 / Debian 12 / 2023-06 / Debian EOL 2026-07 / Proxmox Backup EOL 2026-08; PBS 2 EOL 2024-07; PBS 1 EOL 2022-07.
- endoflife.date `proxmox-backup-server`: 4 maintained (latest 4.2.15); 3 `eolFrom` 2026-08-31.

**OPNsense**
- https://docs.opnsense.org/manual/updates.html: "two major releases each year, which receive minor updates about every two weeks." The page read has no explicit EOL dates or support-window statement.
- endoflife.date (https://endoflife.date/opnsense): "Only the latest release is supported". 26.7 supported (latest 26.7.11, 2026-12-08); 26.1 ended 2026-07-15; 25.7 ended 2026-01-28. `releasePolicy` link: https://opnsense.org/about/road-map/ (not fetched, so unknown whether it states an official EOL rule).
- So OPNsense EOL is effectively "a newer series exists"; the overlap is derived by endoflife.date, not visibly documented by the vendor in the pages read. Confidence on overlap: low.
- **Update (complements §3, 2026-12-09):** the road-map page lists series and status only, with no EOL rule. No official per-series EOL table was found, but the vendor's **release notes announce EOL at the last release of each series** (e.g. CE_21.1: "This is the end of life release for the 21.1 series with 21.7 being released tomorrow."). Observed pattern (not a stated rule): a series ends when the next major ships, about every six months. EOL remains "derived", now from a documented source (release notes) as well as from endoflife.date.

**OpenWrt**
- Official, https://openwrt.org/docs/guide-developer/security#support_status (table read 2026-12-08): 25.12 Supported, EoL projected 2027-02, latest 25.12.6 (2026-10-18); 24.10 End of Life, EoL 2026-09, latest 24.10.8 (2026-07-26 on this page); 23.05 End of Life 2025-08.
- **Date disagreement for 24.10.8 (re-checked 2026-12-09):** the sources do not agree. The OpenWrt security page table ("24.10.8 2026, July 26") and the release-notes page title ("OpenWrt 24.10.8 - Service Release - 26th July 2026") say 26 July 2026; endoflife.date (`/api/v1/products/openwrt/`, `latest.date`) says `2026-07-25`; the signed git tag `v24.10.8` in `openwrt/openwrt` was created `2026-07-24T23:54:19Z`. These are three different events (tag, build/publication, announcement) or one source is off by a day; none of the three should be presented as "the" publication date without saying which event it is.
- Quoted definitions: "Supported: The OpenWrt project will provide updates for the core packages fixing security and other problems we are aware of." "Security Maintenance: The OpenWrt project will fix only security problems in this release". "End of Life: The OpenWrt project will NOT provide any updates, even for severe security vulnerabilities". Also: "support status applies to the the latest minor release of that branch"; "When the next major release is published, the previous version will move into End of Life status".
- `https://downloads.openwrt.org/.versions.json` (2026-12-09): `stable_version: "25.12.6"`, `oldstable_version: "24.10.8"`, `upcoming_version: ""`, plus `versions_list`. No documentation found defining these keys in support terms; generating script not found.
- Observed inconsistency: `.versions.json` still lists 24.10.8 as `oldstable_version` while the security page marks 24.10 End of Life (endoflife.date also: `isEol` true, `eolFrom` 2026-09-30). So `oldstable_version` means "latest release of the previous series, downloadable", NOT "still supported". Confidence: high for the observation, none for intended semantics.
- The EoL column is "(Projected)", so dates move. Reliable EOL needs the HTML table (scrape-only) or endoflife.date.

**Debian**
- Authoritative, machine-readable: https://salsa.debian.org/debian/distro-info-data/-/raw/main/debian.csv, header `version,codename,series,created,release,eol,eol-lts,eol-elts`. Rows (2026-12-09): 12 Bookworm release 2023-06-10, eol 2026-07-11, eol-lts 2028-06-30, eol-elts 2033-06-30; 13 Trixie release 2025-08-09, eol 2028-08-09, eol-lts 2030-06-30, eol-elts 2035-06-30.
- https://www.debian.org/security/ : support "followed by two years of Long Term Support (LTS)".
- endoflife.date maps `eoas` to "Debian Security Support" and `eol` to "Debian LTS". Debian 11: `eolFrom` 2026-08-31 with `isMaintained` true (ELTS), so `isEol` and `isMaintained` can both be true.

**OpenMediaVault**
- **Superseded finding (complements §6, re-confirmed by the review, F23):** the official docs **do** have a release table with a Status column, https://docs.openmediavault.org/en/stable/releases.html (page "Last updated on Jun 08, 2026"): 5.0 Usul / Debian 10 / "EOL - Jun 2022"; 6.0 Shaitan / Debian 11 / "EOL - Jul 2024"; 7.0 Sandworm / Debian 12 / "EOL - Jun 2026"; 8.0 Synchrony / Debian 13 / "Stable". The EOL month matches the end of Debian security support of the base, but the page states no rule in words, only dates. HTML only, no machine-readable feed found. The original finding below is kept for traceability and is stale.
- (Stale, 2026-12-08/09 first pass) Not found: no EOL table, policy page or API reached. docs.openmediavault.org and openmediavault.org contain no EOL/lifecycle text matching my greps. endoflife.date has no OMV product (`/api/v1/products/openmediavault/` and `/omv/` return 404, 2026-12-09).
- From news sources only (not policy): OMV 8 "Synchrony" is based on Debian 13; OMV 7 on Debian 12; OMV 5 updates ended 2022-06-30 when OMV 6 was announced (computerbase.de, 2022-05). This hints at "previous major ends soon after next ships". Confidence: low.
- Possible proxy: the base Debian release dates.

**Docker images in general**
- Not researched from sources in this run; the following is from general knowledge and unverified here: registries carry no EOL attribute; OCI annotations (`org.opencontainers.image.version`, `.created`, `.source`) are optional and have no lifecycle field. EOL must come from the upstream project's policy (endoflife.date or per-project).
- endoflife.date products relevant to images: alpine-linux, ubuntu, debian, postgresql, mariadb, mysql, redis, nginx, traefik, grafana, nextcloud, etc. `docker-engine` is the daemon, not images (28 `eolFrom` 2026-05-13; 29 maintained; `releasePolicy` https://github.com/moby/moby/blob/master/project/BRANCHES-AND-TAGS.md).

### endoflife.date (generic source)
- Coverage: 490 products (`GET https://endoflife.date/api/v1/products/`, 2026-12-09). Root `https://endoflife.date/api/v1/` lists `products`, `categories`, `tags`.
- Per product: `releases[]` with `name`, `releaseDate`, `isEol`, `eolFrom`, `isMaintained`, `eoasFrom`, `isLts`, `latest{name,date}`; `labels`; CPE `identifiers`; `links.releasePolicy`. Envelope: `schema_version` "1.2.1", `generated_at`, `last_modified`.
- Licence: code is MIT ("Copyright 2020 endoflife.date contributors", https://raw.githubusercontent.com/endoflife-date/endoflife.date/master/LICENSE). README: product descriptions adapted from English Wikipedia under CC BY-SA 3.0; icon CC-BY-SA-4.0. **Update (complements §5):** no separate data licence exists, but the release data lives in the MIT-licensed repository files (`products/<name>.md`), and the OpenAPI spec states `license: name: MIT License`; descriptions (prose) are CC BY-SA 3.0 and should not be copied. No separate terms-of-use page found.
- Stability: README: "The API is currently in Beta, and breaking changes can happen." (still stated; complements §5).
- Transport: `access-control-allow-origin: *`, ETag, `cache-control: public,max-age=0,must-revalidate` (Netlify): conditional GET possible; the OpenAPI spec lists `304 Not Modified`.
- Rate limits: **update (complements §5):** no numeric limit is published; the OpenAPI spec documents `429 Too Many Requests`, "The response may contain a `Retry-After` header", "to prevent abuse of the API and ensure fair usage".
- Data is built from a public repo, so a local mirror is possible.
- Quality issues seen: OpenWrt 24.10 vs `.versions.json` (above); OPNsense page says "Last updated 25 November 2026" yet lists a 2026-12-08 patch; OMV missing; PVE `latest` at minor granularity only (above); OpenWrt 24.10.8 date one day off the vendor pages (above).

### Confidence
High: endoflife.date contents/shape, licence and 429 behaviour, OpenWrt table and definitions, PVE/PBS FAQ tables, Debian CSV, OMV docs table. Low: Docker images, endoflife.date acceptable-use terms (none found).

### Remains unknown
OMV forum announcements (unread); endoflife.date acceptable use beyond the 429 statement; OPNsense official per-series support period (only release-note statements found); intended meaning of `.versions.json` keys (consumer code read, generator not found).

### Options and trade-offs
1. endoflife.date as single generic source. Pro: one schema for most targets. Con: third-party, Beta API, no numeric rate limit (429 + `Retry-After`), no OMV, dates may lag or differ from vendor by a day (OpenWrt 24.10.8), PVE only at minor granularity.
2. Per-vendor primary sources. Debian CSV clean; PVE/PBS/OpenWrt scrape-only HTML; OPNsense only changelog. Pro: authoritative. Con: several fragile parsers.
3. Mirror endoflife.date data locally. Pro: offline, reproducible. Con: staleness; licence now known (MIT for the data files, CC BY-SA 3.0 for descriptions, which must not be copied).
4. User-declared EOL per target, sources as hints. Pro: always works (OMV, images). Con: manual.
5. Mix: Debian CSV + endoflife.date, user declares the rest.

### Effect on O10
Narrows from "a survey" to a choice among the options. Debian has a clean file; endoflife.date covers PVE (minor granularity only), PBS, OPNsense, OpenWrt; OMV has an official HTML table but no endoflife.date entry; generic images are a gap. `.versions.json` cannot serve as an EOL signal.

---

## O11. OPNsense latest available version without side effects

### Verification of the `/api/core/firmware/info` claim
Confirmed from source (master, 2026-12-09):
- `FirmwareController::infoAction()` (https://raw.githubusercontent.com/opnsense/core/master/src/opnsense/mvc/app/controllers/OPNsense/Core/Api/FirmwareController.php, line ~793) calls `configdRun('firmware tiers')` and `configdRun("firmware {$type}")` for `remote` and `local`.
- `src/opnsense/service/conf/actions.d/actions_firmware.conf`: `[remote]` = `launcher.sh -u query remote`, `[tiers]` = `launcher.sh -u query tiers`.
- `src/opnsense/scripts/firmware/query.sh`: `remote) ${PKG} update -q && ${PKG} rquery -U ...` and `tiers) ... ${PKG} update -q && ${PKG} rquery ...`. So `pkg update -q` refreshes the repository catalogue: a network action changing local state. `local` also runs `opnsense-update -Tb` / `-Tk`.
- `infoAction` has no `isPost()` gate: the effect occurs on every call. By contrast `check`, `update`, `upgrade` require POST and are audit-logged.

### Read-only alternatives found
1. `GET /api/core/firmware/status` (`statusAction`): without POST there is no probe (`if ($this->request->isPost()) { ... configdRun('firmware probe'); }`). It reads `firmware product` (`product.php`): `product_latest` (from `latest.php`, scanning the local `/usr/local/opnsense/changelog/index.json` for the newest version in the same series), `product_check` (cached `/tmp/pkg_upgrade.json` from the last check), `product_mirror` (`opnsense-update -M`). If never checked: `status: 'none'`, "Firmware status requires to check for update first".
   - Side-effect-free but possibly stale; `product_latest` filters `$entry['series'] == $series`, so it never reports a new major.
   - The changelog index is refreshed by `changelog.fetch` / `changelog.cron` (random delay up to ~12 h). **Update (complements §3, review F9):** the cron is registered **unconditionally** by core: `src/etc/inc/plugins.inc.d/core.inc`, `core_cron()`: `$jobs[]['autocron'] = ['/usr/local/sbin/configctl -d firmware changelog cron', '0', '22'];` (daily at 22:00, then `sleep $(jot -r 1 600 43800)`, i.e. 10 min to about 12.2 h, before fetching). A fresh OPNsense therefore contacts its firmware server daily by itself, and `product_latest` can lag by up to about a day and a half, not indefinitely. Source reading only, not observed live.
   - `check.sh` not read in full; exact network calls of a POST probe not verified.
2. Upstream GitHub tags: https://github.com/opnsense/core/tags.atom (2026-12-08): 26.7.11 (2026-12-08), 26.7.10 (2026-11-23), 27.1.b (development, 2026-11-11). `releases.atom` also exists. Needs no access to the firewall, but gives latest published, not what the target's mirror/edition offers.
3. pkg mirror https://pkg.opnsense.org/ (open Apache index; e.g. `FreeBSD:15:amd64/26.7/latest/` with `data.pkg`, `meta`; `meta.conf` readable). Layout observed, not found documented as a stable interface; ABI directory varies by series (14 for 26.1, 15 for 26.7).
4. https://opnsense.org/feed/ exists (entries not inspected). https://opnsense.org/changelog/ returns 404. docs.opnsense.org/releases/ not fetched.
5. endoflife.date `opnsense` gives `latest` per series (26.7.11 on 2026-12-08).

### Confidence
High: `info` runs `pkg update`; GET `status` has no probe call. Medium: staleness behaviour (no live run).

### Remains unknown
Live behaviour; whether a privilege exists that allows `status`/`check` but not `update` (see U6: no); behaviour on business/development mirrors. (`changelog.cron` default: now known from source, see above.)

### Options and trade-offs
- A. GET `status`: native, side-effect-free; stale, same series only; needs "System: Firmware" privilege which also grants write actions.
- B. Public sources (tags.atom, endoflife.date): no privilege on the firewall; not the device's own mirror/edition; needs external reachability.
- C. Accept the action (`check` / POST `status`) under the target's policy: accurate; network side effect and write-capable privilege.
- D. Avoid `info`: not read-only.

### Effect on O11
A read-only source exists for "latest in current series" (A) and "latest published upstream" (B). Only "latest available for this mirror/edition" needs an action.

---

## O15. Temperature on a PVE node without lm-sensors

### Findings
- PVE API (https://pve.proxmox.com/pve-docs/api-viewer/apidoc.js, matches pve-manager 9.3.1 per `debian/changelog` on master, read 2026-12-09): zero occurrences of "thermal", "temperature", "sensor", "hwmon". `GET /nodes/{node}/status` ("Read node status", `Sys.Audit`) returns `boot-info`, `cpu`, `cpuinfo` etc., no temperature (conclusion partly from full-text absence; not every property read). `/nodes/{node}/hardware` has only `pci` and `usb`.
- Upstream work exists, unmerged as of 9.3.1: pve-devel patches posted 2025-10-14 (Davide Guerri). "Add a module for hardware sensors reading": "The module queries /sys/class/hwmon to collect sensor readings from CPUs (Intel, AMD), disks (NVMe, SATA/SAS via drivetemp), and fans through various hardware drivers (expected to be installed on the pve node)" (https://lists.proxmox.com/pipermail/pve-devel/2025-October/075984.html). "api: add hardware sensors endpoint and API support" adds `/nodes/{node}/hardware/sensors/` (https://lists.proxmox.com/pipermail/pve-devel/2025-October/075982.html). Endpoint absent from the current apidoc.
- Bugzilla #208 "Feature request: Temperature sensors instrumentation included in Proxmox web interface": ASSIGNED (d.csapak), version 9 (https://bugzilla.proxmox.com/rest/bug/208, 2026-12-09).
- Kernel interfaces needing no lm-sensors package: hwmon `temp[1-*]_input` "Temperature input value" (https://docs.kernel.org/hwmon/sysfs-interface.html); `/sys/class/thermal/thermal_zone[0-*]` (https://docs.kernel.org/driver-api/thermal/sysfs-api.html). Unit: **update (complements §7, review F17):** both kernel ABI files say verbatim "Unit: millidegree Celsius" (`Documentation/ABI/testing/sysfs-class-hwmon` for `tempY_input`, `sysfs-class-thermal` for `thermal_zoneX/temp`). **Exception:** `Documentation/hwmon/sysfs-interface.rst` says that for some chips "all temp* files described above should contain values expressed in millivolt instead of millidegree Celsius", i.e. a `temp*` hwmon channel is not always degrees. Reading `temp*_input` blindly as millidegree Celsius would mislabel those channels. Readings need matching kernel drivers (`coretemp`, `k10temp`, `nvme`, `drivetemp`...); what is loaded on the user's node is unknown.
- IPMI/Redfish: out-of-band via a BMC, needs credentials (Redfish `Thermal` schema: https://redfish.dmtf.org/schemas/v1/Thermal.json). Whether `ipmitool` ships on PVE: not found. Not verified on a real PVE.

### Confidence
High: PVE API has no sensors as of 9.3.1; patches exist and are unmerged. High: kernel units (verbatim ABI text), with the millivolt exception. Low: BMC availability.

### Remains unknown
Which hwmon drivers are loaded on the node (read `/sys/class/hwmon/*/name`); whether `/sys/class/thermal` is populated; which drivers are the millivolt-`temp*` chips (no list read).

### Options and trade-offs
- Read `/sys/class/hwmon/*/temp*_input` over SSH: no package, fits shell-only (ADR 0011); driver-dependent, needs unit/label handling, including the millivolt exception (e.g. treat the unit as unknown for such a driver, or read the channel label/name first; which rule applies is a question, not settled here).
- `/sys/class/thermal/thermal_zone*/temp`: simple; often generic ACPI zones, may be missing.
- Future PVE API `/hardware/sensors`: native; unavailable, no timeline.
- BMC (IPMI/Redfish): OS-independent; needs a BMC, extra credentials, another target type.
- Install `lm-sensors`: changes the target; conflicts with read-only observation.

### Effect on O15
Can state: no PVE API source today; hwmon sysfs is the package-free source; thermal_zone second; BMC a separate source. Needs one reading on the actual node to settle.

---

## U4. Dropbear authorized_keys options on OpenWrt

### Findings
- OpenWrt Dropbear versions (`package/network/services/dropbear/Makefile`, 2026-12-09): main 2026.94 (release 4); `openwrt-25.12` 2025.89 (release 3); `openwrt-24.10` 2024.86 (release 4).
- `Config.in` (main and 25.12): `config DROPBEAR_SVR_PUBKEY_OPTIONS`, "Options in authorized_keys file", `default y`; Makefile maps it into `localoptions.h` (`DROPBEAR_SVR_PUBKEY_OPTIONS,CONFIG_DROPBEAR_SVR_PUBKEY_OPTIONS,1,0`).
- Supported per OpenWrt `Config.in` help: `no-port-forwarding`, `no-agent-forwarding`, `no-X11-forwarding`, `no-pty`, `restrict`, `permitopen="host:port"`, `command="forced_command"`; with SK keys also `no-touch-required`, `verify-required`.
- Dropbear `src/svr-authpubkeyoptions.c` `match_option()` set is identical in 2024.86, 2025.89 and master; master adds `permitlisten="`.
- `from=` is NOT supported: no `from=` in the source; CHANGES: "Allow restrictions on authorized_keys logins ... This is a subset of those allowed by OpenSSH, doesn't yet allow restricting source host." `environment=` also absent.
- Unknown options: man page (https://raw.githubusercontent.com/mkj/dropbear/master/manpages/dropbear.8): "the restrictions are a subset (keys with unknown restrictions are ignored)". In code an unrecognised option is not followed by a comma, so it jumps to `bad_option`, logs "Bad public key options at <file>:<line>" and discards the key. Consequence: a line with `from="..."` is unusable (fail-closed). This matches the forum report of options being "filtered", at least for `from=`.
- CHANGES lists past bypass fixes around `command=` and forced commands (e.g. 2025.89 "Security: Avoid privilege escalation via unix stream forwarding"), so the version matters.
- OpenWrt init script verifies `/etc/dropbear/authorized_keys`; patches `100-pubkey_path.patch` and (25.12) `0006-Rework-pubkey_options-struct.patch` exist (not read).
- Not tested on a live router; a custom image may differ.

### Confidence
High from source for `command=`, `restrict`, `no-*`, `permitopen`; high that `from=` is unsupported and invalidates the key line; medium for OpenWrt-specific patches.

### Remains unknown
Live test on 25.12; contents of the OpenWrt patches above; the forum thread.

### Options
- Use `command="...",restrict` without `from=`; restrict source by a router firewall rule instead.
- Test on a router before documenting.

### Effect on U4
Can become a fact: `command=`/`restrict` work; `from=` is unsupported and silently disables the key. Still needs a live check of the exact build. **Until U4 is settled live, U4 remains Unverified in `docs/open-questions.md`, and any draft rule built on it (e.g. "never emit `from=` for Dropbear targets") is a proposal conditional on U4, not a fact.**

---

## U5. OpenSSH certificates on Dropbear

### Findings
- Not supported. In the Dropbear master tree (downloaded 2026-12-09): no `cert-v01` anywhere; "certificate" appears only in bundled libtomcrypt (X.509, unrelated). `CHANGES` has no certificate entry.
- Open feature request https://github.com/mkj/dropbear/issues/309 "Feature request: Certificate-based SSH logins" (created 2024-06-06, open, 3 comments, updated 2026-11-12). A maintainer comment (2024-06-11) sketches the work (new `signkey_names` entries for `ssh-ed25519-cert-v01@openssh.com` etc.); a later comment (2026-03-12) asks whether it is planned.
- So OpenWrt's Dropbear 2024.86 / 2025.89 / 2026.94 cannot verify OpenSSH user certificates.
- Within existing features: replace keys in `/etc/dropbear/authorized_keys`, or `-D` to use another authorized_keys directory. No per-key expiry option found (not in the supported list above).

### Confidence
High for "not in source"; medium for "no plan" (issue thread only).

### Remains unknown
Unpublished maintainer plans; OpenWrt patches (none seen mentioning certificates).

### Options
- Key rotation by replacing authorized_keys over a trusted channel (needs an action on the router).
- A bastion or VPN with certificate support in front.
- Wait for upstream.
- Install OpenSSH instead of Dropbear (changes the target).

### Effect on U5
Answer is "no, with an open upstream issue". ADR 0008 key rotation/expiry for OpenWrt cannot rely on certificates.

---

## U6. OPNsense API privilege model

### Findings
- API keys belong to a user. https://docs.opnsense.org/development/api.html: "Always make sure the owner of the key is authorized to access the resource in question, the 'Effective Privileges' set on the user shows which resources are accessible."
- Privileges map to URI patterns, not HTTP methods: https://docs.opnsense.org/development/components/acl.html describes `ACL.xml` linking "logical acl keys to uri patterns" with `<pattern>` entries. Nothing in the documented format distinguishes GET from POST.
- Mapping from `src/opnsense/mvc/app/models/OPNsense/Core/ACL/ACL.xml` (master, 2026-12-09):
  - `page-system-firmware-manualupdate` ("System: Firmware"): `ui/core/firmware/*`, `api/core/firmware/*`, `ui/diagnostics/log/core/pkg/*`, `api/diagnostics/log/core/pkg/*`. Covers `status`, `info`, `check`, `update`, `upgrade`, `reboot`, `poweroff`, `install`, `remove`, `reinstall` (all in `FirmwareController`). Read and write cannot be separated.
  - `page-system-login-logout` ("Lobby: Dashboard"): `api/core/dashboard/*`, `api/diagnostics/cpu_usage/*`, `api/diagnostics/firewall/pf_states`, `api/diagnostics/system/system_disk`, `system_information`, `system_resources`, `system_temperature`, `system_time`, `system_mbuf`, `system_swap`. Mostly reads; `api/core/dashboard/*` is a wildcard that may include writable dashboard state (not examined).
  - `page-system-status` ("System: Status"): `api/core/system/status*`, `api/core/system/dismiss_status`.
  - `page-status-services`: `api/core/service/*` (includes start/stop/restart).
  - `page-diagnostics-haltsystem` / `page-diagnostics-rebootsystem`: separate privileges (`api/core/system/halt`, `/reboot`).
- Relevant to U7: ACL lists snake_case URLs (`system_temperature`), whereas U7 lists camelCase (`systemTemperature`). No endpoint was called live.
- Group network constraint (https://docs.opnsense.org/manual/users.html): "Optional constrain this group to specific networks, when not connected via one defined here, the groups privileges do not apply." A source-address restriction at group level; not verified for API-key authentication.
- No fine-grained read-only role found. `<authority>` tags are `unrestricted` (15) or `limited` (2); meaning not documented in what I read.

### Confidence
High: privileges map to URI patterns; firmware read and write share one privilege. Medium: dashboard privilege purely read. Low: group network constraint covers API keys.

### Remains unknown
Live test of a key with only "Lobby: Dashboard"; which other endpoints are readable with narrower sets (e.g. `page-system-gateways` gives `api/routes/gateway/status` together with writable `api/routing/settings/*`); meaning of `authority`.

### Options
- Dedicated user with only "Lobby: Dashboard" (+ "System: Status"): mostly reads; no firmware info; not designed as read-only.
- Add "System: Firmware": gets `status` but also `update`/`upgrade`/`reboot`/`poweroff`.
- Read-only proxy in front: extra component.
- Restrict by source network (group constraint, to verify).

### Effect on U6
Answer is "not strictly": privileges are per URI pattern, not per method, and firmware read/write share a privilege. A read-only role can be approximated (dashboard-only) but not for firmware status. This reinforces the O11 concern.

---

## Summary

| Question | Short answer | Confidence |
|---|---|---|
| O10 | Debian: authoritative CSV. PVE/PBS/OpenWrt/OMV: vendor HTML tables only. OPNsense: derived (release-note EOL statements, endoflife.date). endoflife.date covers PVE (minor granularity only), PBS, OPNsense, OpenWrt (MIT repository data, CC BY-SA 3.0 descriptions, Beta API, `429` + `Retry-After` with no published number). Docker images: no registry EOL metadata. `.versions.json` `oldstable_version` does not mean supported. OpenWrt 24.10.8 date: sources disagree (24, 25, 26 July 2026). | Medium-high |
| O11 | `info` runs `pkg update` (verified). GET `firmware/status` is side-effect-free but cached and same-series; `changelog.cron` is on by default (daily, from source). GitHub tags feed is an upstream alternative. | High (source), not tested live |
| O15 | PVE 9.3.1 API has no sensors (patches Oct 2025 unmerged). hwmon sysfs is the package-free source (millidegree Celsius, except millivolt `temp*` on some chips); thermal_zone second; BMC separate. | High |
| U4 | `command=`, `restrict`, `no-*`, `permitopen` supported; `from=` unsupported and discards the key line. Same in 24.10, 25.12, main. | High (source), no live test |
| U5 | No certificate support; open upstream issue #309. | High |
| U6 | ACL is per URI pattern, not method; `System: Firmware` covers status and update/reboot. No true read-only role for firmware. | High (source), no live test |

---

## Changes after review (9 Dec 2026)

Applied from `docs/drafts/review-of-drafts.md` (sections 3.1, 3.3) and `docs/research/complements.md`. Nothing here is a decision; every item is a factual correction or a source update.

1. O10 PVE: added the endoflife.date minor-granularity caveat (`latest` = `9.3`, `8.4`, not `9.3.x`; review F20, re-read on endoflife.date 2026-12-09).
2. O10 OPNsense: added the release-note EOL statements and the "no rule on the road-map page" finding (complements §3).
3. O10 OpenWrt: replaced the single 24.10.8 date by the three disagreeing sources, re-read 2026-12-09: OpenWrt security page and release notes 26 July 2026; endoflife.date 2026-07-25; git tag `v24.10.8` 2026-07-24T23:54:19Z (review F21). No date is presented as authoritative.
4. O10 OMV: "not found" marked stale; the official docs release table is now cited (complements §6, review F23).
5. endoflife.date: licence (MIT repository data, CC BY-SA 3.0 descriptions), `429` + `Retry-After` with no number, `304` support, Beta API (complements §5). Confidence, unknowns, option 1 and 3 trade-offs, and the summary row updated accordingly.
6. O11: `changelog.cron` default changed from "not verified" to "registered unconditionally, daily at 22:00 plus a random 10 min–12.2 h delay" (complements §3, review F9). Unknowns updated.
7. O15: kernel units changed from "my understanding" to the verbatim ABI text (millidegree Celsius), with the millivolt `temp*` exception for some hwmon chips (complements §7, review F17). Confidence, unknowns and option text updated; the rule for millivolt channels is left as a question.
8. U4: added that U4 stays Unverified until a live test and that any rule built on it is conditional (review §1.3).
