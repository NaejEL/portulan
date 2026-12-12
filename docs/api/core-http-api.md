# Core HTTP API (v1): Proposed, not implemented by the core

Status: **Proposed**. Nothing here is decided by the maintainer beyond what the ADRs cited say. No core code implements these routes yet (SPEC-front-end-v1, Q1 option a). The front end is built against this contract and against a mock (`front/mock/`) that serves exactly these routes. A later core API specification may move any route; that would be a breaking change.

## Purpose

The single-page front end reads everything it shows, and writes the few things a user declares, through this API. ADR 0005 applies: the routes are fixed, no route contains a module name as a fixed segment, and clients send **structured queries only** (JSON structures, never a query-language string). ADR 0013 applies: HTTP and JSON, with live data over server-sent events (SSE).

## Conventions

- Every path starts with `/api/v1/`. Bodies are JSON (`application/json`), except errors.
- Timestamps are RFC 3339 in UTC, for example `2026-12-12T10:00:00Z`.
- Every route except `GET /api/v1/setup`, `POST /api/v1/setup` and `POST /api/v1/session` needs a valid session cookie. Without one, any path under `/api/v1/` answers `401` with code `auth.required`.
- The session cookie is `portulan_session`, with `HttpOnly`, `SameSite=Strict` and `Path=/`, and `Secure` when the transport is secure. No password and no setup token is ever stored by the front end.
- Errors are RFC 9457 problem details (`application/problem+json`), `type` `"about:blank"`, with `title`, `status` and a `code` member:

```json
{ "type": "about:blank", "title": "Sign in first", "status": 401, "code": "auth.required" }
```

- Error codes used by this contract:
  - from SPEC-login-and-local-accounts: `auth.required`, `auth.invalid_credentials`, `auth.rate_limited`, `setup.invalid_token`, `setup.already_done`, `username.invalid`, `password.too_short`, `password.too_long`, `request.malformed` (Q14's closed list; the sign-in routes use no other code);
  - from SPEC-policy-generation-and-enrolment: `invalid_request`, `not_found`, `module_not_loaded`, `module_refused`, `method_not_declared`, `method_needs_no_opt_in`;
  - added by this contract (Proposed): `method_not_allowed` (405), `not_a_service` (409), `unavailable` (503).
- Wire values: entity types `equipment`, `guest`, `service`, `network`; coverage `declared`, `seen_from_outside`, `module_in_read`, `module_with_roles`; software levels `firmware_os`, `package`, `application`, `container_image`; maintenance `maintained`, `end_of_life` (the enums of `schemas/collector-output.schema.json`). An opaque device ("Unknown is a valid answer", ADR 0006) is an `equipment` with `"opaque": true`.
- Display states, supplied by the API and never computed by the front (Q6), from worst to best: `unreachable`, `alert`, `warning` and `stale` (same rank), `unknown`, `information`, `nothing_to_report`, `fine` (ADR 0020). Unreachable, alert, warning and stale are counted in "needs attention".
- Text that comes from equipment (names, notes, details) is untrusted data (CLAUDE.md section 6). The front shows it literally and never interprets it.

## Routes

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/v1/setup` | Is first-run setup required, and is the transport secure |
| `POST` | `/api/v1/setup` | Create the first account with the setup token |
| `GET` | `/api/v1/session` | The current session |
| `POST` | `/api/v1/session` | Sign in |
| `DELETE` | `/api/v1/session` | Sign out |
| `GET` | `/api/v1/catalogue` | What can be asked: types, states, measures and the available series |
| `POST` | `/api/v1/query/entities` | Structured query of entities |
| `POST` | `/api/v1/query/series` | Structured query of time series |
| `GET` | `/api/v1/topology` | Relations between entities |
| `GET` | `/api/v1/sources` | Data sources and whether each answers |
| `GET` | `/api/v1/freshness` | Software freshness items |
| `GET` | `/api/v1/drift` | Drift findings and the checks that ran |
| `GET` | `/api/v1/attention` | The "needs attention" items and the facts around them |
| `GET` | `/api/v1/events` | Server-sent events (live data) |
| `GET` | `/api/v1/preferences/home` | The user's Home layout and tile settings |
| `PUT` | `/api/v1/preferences/home` | Save the user's Home layout and tile settings |
| `PUT` | `/api/v1/entities/{entity_id}/declarations/must-run` | Declare whether a service must run |
| `PUT` | `/api/v1/entities/{entity_id}/declarations/admin-address` | Declare the admin address of a service |
| `DELETE` | `/api/v1/entities/{entity_id}/declarations/admin-address` | Remove the declared admin address |
| `GET` | `/api/v1/modules` | Loaded and refused modules with their methods |
| `GET` | `/api/v1/modules/{module}/methods` | Read the opt-in methods of a module |
| `PUT` | `/api/v1/modules/{module}/methods` | Set the opted-in methods of a module |

`{entity_id}` and `{module}` are parameters, not fixed segments: no path names a module or a product. A known path with another method answers `405` (`method_not_allowed`); an unknown path answers `404` (`not_found`) with a session and `401` without.

### Reused from other specifications

- `GET`/`POST /api/v1/setup` and `GET`/`POST`/`DELETE /api/v1/session` are the routes, bodies and codes of **SPEC-login-and-local-accounts** (Q16 and its acceptance criteria). This document repeats the shapes only so that the front can be read on its own.
- `GET /api/v1/modules`, `GET /api/v1/modules/{module}/methods` and `PUT /api/v1/modules/{module}/methods` are the routes of **SPEC-policy-generation-and-enrolment** (scope 9, AC7). That spec gives no body for `GET /api/v1/modules`, nor for the `GET` answer of `methods`: the shapes below are Proposed. The `PUT` body (a JSON array such as `["POST"]`) and the codes (`400 method_not_declared`, `400 method_needs_no_opt_in`, `404 module_not_loaded`) are as that spec gives them. `opt_in_methods` is the declared methods other than `GET`, sorted (SPEC-module-runtime AC32).

### Sign-in, first run, sign-out

`GET /api/v1/setup` answers `200`:

```json
{ "setup_required": true, "transport": "insecure" }
```

`POST /api/v1/setup`, request then `201` response (with `Set-Cookie`):

```json
{ "setup_token": "setup-token-example", "username": "alice", "password": "example-password-1" }
```

```json
{ "username": "alice", "expires_at": "2026-12-12T18:00:00Z", "transport": "secure" }
```

Errors: `403 setup.invalid_token` (nothing else changes), `409 setup.already_done`, `400 username.invalid`, `400 password.too_short` (fewer than 15 Unicode scalar values), `400 password.too_long` (more than 256), `400 request.malformed` (an unknown or missing field, or a body that is not valid JSON). `POST /api/v1/session` answers a malformed body with `400 request.malformed` too; `invalid_request` belongs to the other routes only.

`POST /api/v1/session` takes `{ "username", "password" }` and answers `201` with the same body as the setup `201` and a `Set-Cookie`. A wrong password and an unknown username give `401 auth.invalid_credentials` with identical bodies. Too many attempts give `429 auth.rate_limited` with a `Retry-After` header holding an integer number of seconds. `GET /api/v1/session` answers `200` with the same body, or `401 auth.required`. `DELETE /api/v1/session` answers `204` and clears the cookie (`Max-Age=0`).

When `transport` is `"insecure"`, the password travels in clear on the network, and the front says so on the sign-in and first-run pages.

### Catalogue

`GET /api/v1/catalogue` lists what can be asked. Tiles offer what it declares; no measure name is in the front's code except the default presets listed under "Names the front relies on".

```json
{
  "entity_types": ["equipment", "guest", "service", "network"],
  "coverage_degrees": ["declared", "seen_from_outside", "module_in_read", "module_with_roles"],
  "software_levels": ["firmware_os", "package", "application", "container_image"],
  "maintenance": ["maintained", "end_of_life"],
  "display_states": ["unreachable", "alert", "warning", "stale", "unknown", "information", "nothing_to_report", "fine"],
  "measures": [{ "name": "cpu.utilization", "label": "CPU utilization", "unit": "%" }],
  "series": [{ "measure": "cpu.utilization", "entity_id": "hv-1", "label": "CPU utilization · hv-1", "unit": "%" }]
}
```

Units come from the closed list of the collector schema (`%`, `By/s`, `Cel`, ...).

### Query entities

`POST /api/v1/query/entities`. The body is a JSON structure; every member is optional, and any other member is refused with `400 invalid_request`.

```json
{ "filter": { "types": ["service"], "ids": ["s-dns"], "host_id": "hv-1", "states": ["alert", "warning"] } }
```

Response:

```json
{
  "entities": [{
    "id": "s-git", "type": "service", "name": "Git server", "role": "web application", "opaque": false,
    "coverage": "seen_from_outside", "state": "alert", "state_word": "stopped",
    "parent_id": "apps-01", "host_id": "hv-1", "link_ids": [],
    "address": null, "mac": null, "os": null, "note": null,
    "found_by": "Its port answers on the network; no module reads the service itself.", "declared": true,
    "identifiers": [{ "name": "Port", "value": "192.0.2.35:3000", "strength": "weak" }],
    "hardware": [], "smart": [], "disk_label": null, "temperature_source": null,
    "source_ids": [], "last_read": null,
    "service": {
      "run_state": "stopped", "must_run": true, "run_display_state": "alert", "endpoint": "192.0.2.35:3000",
      "admin": { "discovered": "https://192.0.2.35:3000/", "declared": null, "effective": "https://192.0.2.35:3000/", "origin": "discovered" }
    }
  }]
}
```

`service` is `null` for every entity that is not a service. `run_display_state` is the display state of the run state, supplied by the API: `fine` when running, `alert` when not running and `must_run` is true, `information` otherwise (ADR 0020). The front shows it and never derives it from `must_run`. A service on an unreachable host shows its last known `run_state`, and its `state` is `unreachable`.

### Query series

`POST /api/v1/query/series`. The body has exactly `series` (a list of `{ measure, entity_id }`) and `range_seconds` (a number between 1 and 86400). A measure that is not in the catalogue, a missing or extra member, or a non-structured value gives `400 invalid_request`.

```json
{ "series": [{ "measure": "cpu.utilization", "entity_id": "hv-1" }], "range_seconds": 1800 }
```

```json
{
  "series": [{
    "measure": "cpu.utilization", "entity_id": "hv-1", "unit": "%",
    "points": [{ "t": "2026-12-12T09:30:00Z", "v": 21.4 }, { "t": "2026-12-12T09:30:02Z", "v": null }]
  }]
}
```

Every sample is returned, with no downsampling (a 30 minute range at one sample per 2.5 s holds 720 samples). A missing sample is `"v": null`: a gap, never zero. A source that does not answer produces nulls.

### Topology

`GET /api/v1/topology` answers the relations. Entities come from the entity query.

```json
{ "edges": [
  { "id": "e2", "source": "isp", "target": "fw-1", "kind": "path", "label": "unknown" },
  { "id": "e9", "source": "hv-1", "target": "media-01", "kind": "hosted_on", "label": null }
] }
```

`kind` is `link`, `hosted_on` (the target is hosted on the source), `member_of` or `path`.

### Sources

`GET /api/v1/sources`:

```json
{ "sources": [{
  "id": "s3", "module": "storage API", "target": "nas-1", "state": "unreachable", "last_contact": "2026-12-12T09:46:00Z",
  "detail": "Connection timed out.", "executor": "http executor", "in_clear": false, "access_kind": "api_credential", "internet": []
}] }
```

`state` is `reporting`, `nothing_to_report`, `unreachable` or `stale`. A stale source still counts as answering. `executor` (ADR 0011), `in_clear` (ADR 0011: "this exchange travels in clear on the network"), `access_kind` (`ssh_key`, `api_credential` or `none`; an API credential is weaker than an SSH key, ADR 0024) and `internet` (destinations contacted, ADR 0028) are shown on the Sources page and in the entity modal.

### Freshness

`GET /api/v1/freshness`:

```json
{ "items": [{
  "id": "f3", "name": "Media server", "level": "application", "entity_id": "media-01", "channel": "stable",
  "installed": "1.41.2", "installed_published": "2026-04-02", "installed_on": "2026-04-05",
  "latest": "1.43.0", "latest_published": "2026-12-01", "newer_series": null, "maintenance": "maintained",
  "lag_days": 243, "state": "warning", "status": "update_available", "note": null
}] }
```

`status` is `current`, `update_available`, `newer_series`, `series_ended` or `lag_not_computed`. A missing date or version is `null` ("not provided"). `lag_days` is `null` when the lag cannot be computed, and the status is then `lag_not_computed`, never `current` (ADR 0003). A newer series while the installed one is maintained is `information`; an `end_of_life` series is `alert`.

### Drift

`GET /api/v1/drift`:

```json
{
  "findings": [{
    "id": "d2", "severity": "warning", "title": "Storage pool not covered by any backup job",
    "declared": "All guest storage backed up nightly", "observed": "3 guest disks are in no backup job",
    "entity_id": "hv-1", "subject": "pool \"ssd-pool\"", "since": "2026-11-14", "projection": null
  }],
  "checks": [{ "id": "check-d2", "label": "Storage pools that no backup covers", "result": "found", "finding_id": "d2" }]
}
```

`severity` is `alert`, `warning` or `information`. A check with `"result": "nothing_found"` is listed as "checked, nothing found".

### Attention

`GET /api/v1/attention` is the one list behind every "N need attention" count, with the facts shown beside it so that the block is never empty (ADR 0012):

```json
{
  "items": [{ "id": "src-s3", "state": "unreachable", "kind": "source", "ref": "s3", "title": "nas-1 cannot be reached", "detail": "storage API · last read 14 min ago" }],
  "facts": { "sources_total": 8, "sources_answering": 7, "entities_watched": 29, "versions_tracked": 9, "drift_checks": 4, "drift_open": 4 }
}
```

`kind` is `source`, `freshness`, `drift`, `entity` or `service`; `ref` is the id of the thing the item points to. The count shown is the number of items whose state is `unreachable`, `alert`, `warning` or `stale`; the other items (`information`) are listed apart and not counted.

### Preferences

Layout and tile settings are per user and live in the core (Q4, option a). The palette and the colour scheme stay in the browser (ADR 0033).

`PUT /api/v1/preferences/home` takes `{ "layout": { ... } }` and answers `200 { "layout": { ... } }`. `GET` answers `{ "layout": null }` until a layout has been saved. The core stores the structure without interpreting it.

### Declarations

The user declares two facts about a service. Nothing else is declared in v1.

`PUT /api/v1/entities/{entity_id}/declarations/must-run` takes `{ "value": true }` and answers:

```json
{ "entity_id": "s-git", "must_run": true, "state": "alert" }
```

`PUT .../declarations/admin-address` takes `{ "url": "https://admin.example/" }` (http or https only; anything else is `400 invalid_request`) and `DELETE` removes the declaration. Both answer:

```json
{ "entity_id": "s-wiki", "admin": { "discovered": null, "declared": "https://admin.example/", "effective": "https://admin.example/", "origin": "declared" } }
```

The declared address wins over the discovered one, which stays visible (ADR 0020). An unknown entity is `404 not_found`; an entity that is not a service is `409 not_a_service`. The front opens the address in a new tab and never in an iframe (ADR 0002).

### Modules and the opt-in beyond GET (ADR 0037)

`GET /api/v1/modules`:

```json
{ "modules": [{
  "name": "hypervisor_api", "kind": "http", "status": "loaded",
  "declared_methods": ["GET", "HEAD", "POST"], "opt_in_methods": ["HEAD", "POST"], "opted_in_methods": []
}] }
```

`GET /api/v1/modules/{module}/methods` answers `{ "module": "hypervisor_api", "opt_in_methods": ["HEAD", "POST"], "opted_in_methods": [] }`. `PUT` takes the full list of opted-in methods as a JSON array, for example `["POST"]`, and answers the same shape. `GET` is always accepted and cannot be switched. `404 module_not_loaded` for an unknown module, `409 module_refused` for a refused one.

## Server-sent events

`GET /api/v1/events` (`text/event-stream`) is the only live route. The front reads it with `EventSource`, which reconnects by itself; the server sends `retry: 1000`. A comment line `: keepalive` is sent about every 10 seconds. Event types:

| Event | Data | Meaning |
|---|---|---|
| `hello` | `{ "server_time": "2026-12-12T10:00:00Z" }` | First event of each connection |
| `measure` | `{ "measure": "cpu.utilization", "entity_id": "hv-1", "t": "2026-12-12T10:00:02Z", "v": 23.1 }` | A new sample. Nothing is sent for a source that does not answer |
| `changed` | `{ "resources": ["entities", "attention"] }` | The named resources changed: the front fetches them again. Values: `entities`, `sources`, `freshness`, `drift`, `attention`, `modules` |

When the stream drops, the front shows a reconnecting state, keeps the values it has, with their age, and resumes when the stream returns.

## Content-Security-Policy

The server must send this policy on every HTML response (Q12). The front loads nothing from another origin and embeds nothing (ADR 0002):

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'
```

## Names the front relies on

**Proposed, pending O25** (common names shared across modules). Tiles offer what the catalogue declares; only the default presets use these names.

| Name | Kind | Unit or values | Used by |
|---|---|---|---|
| `cpu.utilization` | measure | `%` | CPU preset, hardware tile |
| `memory.utilization` | measure | `%` | hardware tile |
| `disk.utilization` | measure | `%` | hardware tile |
| `temperature` | measure | `Cel` | hardware tile (absent when no source provides it: "not provided") |
| `network.in`, `network.out` | measures | `By/s` | WAN throughput preset (series of the entity whose role is `firewall`), hardware tile |
| `firewall`, `hypervisor`, `storage`, `switch` | entity roles | text | WAN preset, labels |
| `running`, `stopped`, `restarting` | service run states | words | service tile and modal |
| `admin.discovered`, `admin.declared` | admin address fields | URL or null | service modal |

## Writes

The API has exactly these writes, and no other route changes anything:

1. user preferences (`PUT /api/v1/preferences/home`);
2. the "must run" declaration (`PUT .../declarations/must-run`);
3. the admin-address declaration, set and cleared (`PUT` and `DELETE .../declarations/admin-address`);
4. the per-module accepted-method opt-in (`PUT /api/v1/modules/{module}/methods`);
5. the session and first-run setup, which belong to SPEC-login-and-local-accounts (`POST` and `DELETE`).

Everything else is a read, or a structured query that reads (`POST /api/v1/query/...`). Anything beyond `GET` toward an appliance is an explicit opt-in by the user, in the front end (ADR 0037).
