/*
 * Wire types of the core HTTP API as the front end uses it (docs/api/core-http-api.md).
 * This file is the single place where the shapes are written down for the front; the mock
 * (front/mock/) produces exactly these shapes. Timestamps are RFC 3339 UTC strings.
 * The enum values equal those of schemas/collector-output.schema.json (AC15).
 */

/** The four entity types (ADR 0006). An opaque device is an `equipment` with `opaque: true`. */
export const ENTITY_TYPES = ['equipment', 'guest', 'service', 'network'] as const;
export type EntityType = (typeof ENTITY_TYPES)[number];

/** The coverage degree, 1 to 4, in this order (ADR 0019). */
export const COVERAGE_DEGREES = ['declared', 'seen_from_outside', 'module_in_read', 'module_with_roles'] as const;
export type Coverage = (typeof COVERAGE_DEGREES)[number];

/** The four freshness levels (ADR 0003). */
export const SOFTWARE_LEVELS = ['firmware_os', 'package', 'application', 'container_image'] as const;
export type SoftwareLevel = (typeof SOFTWARE_LEVELS)[number];

/** Whether the installed release series is maintained (ADR 0003). */
export const MAINTENANCE = ['maintained', 'end_of_life'] as const;
export type Maintenance = (typeof MAINTENANCE)[number];

/** The eight display states (ADR 0020), supplied by the API. Order of the worst-state rule: see state.ts. */
export const DISPLAY_STATES = [
  'unreachable', 'alert', 'warning', 'stale', 'unknown', 'information', 'nothing_to_report', 'fine',
] as const;
export type DisplayState = (typeof DISPLAY_STATES)[number];

export type SourceState = 'reporting' | 'nothing_to_report' | 'unreachable' | 'stale';
export type RunState = 'running' | 'stopped' | 'restarting';
export type Strength = 'strong' | 'weak';

export interface Identifier { name: string; value: string; strength: Strength }
export interface Fact { label: string; value: string }
export interface SmartDisk {
  device: string; model: string; status: 'passed' | 'warning' | 'failed' | 'not_provided';
  reallocated: number; power_on_hours: number;
}

export interface AdminAddress {
  /** What a module discovered, if anything. */
  discovered: string | null;
  /** What the user declared, if anything. It wins over the discovered one (ADR 0020). */
  declared: string | null;
  /** The address to use: declared, else discovered. */
  effective: string | null;
  origin: 'discovered' | 'declared' | null;
}

export interface ServiceFacts {
  run_state: RunState;
  must_run: boolean;
  /** Supplied by the API (Q6, ADR 0020): `fine` when running, otherwise `alert` or `information`. The front only ranks it. */
  run_display_state: DisplayState;
  endpoint: string | null;
  admin: AdminAddress;
}

export interface Entity {
  id: string;
  type: EntityType;
  name: string;
  role: string | null;
  /** An opaque device: nothing is known inside it ("Unknown is a valid answer", ADR 0006). */
  opaque: boolean;
  coverage: Coverage;
  /** Worst state of the entity, computed by the core (Q6). */
  state: DisplayState;
  /** One word for the state when it needs more than the generic wording, for example "stopped". */
  state_word: string | null;
  parent_id: string | null;
  /** The equipment this entity ultimately runs on (itself for an equipment). */
  host_id: string | null;
  /** Related entities that are not parent or child (links on the map). */
  link_ids: string[];
  address: string | null;
  mac: string | null;
  os: string | null;
  note: string | null;
  /** How an entity without a module was found. */
  found_by: string | null;
  declared: boolean;
  identifiers: Identifier[];
  hardware: Fact[];
  smart: SmartDisk[];
  disk_label: string | null;
  temperature_source: string | null;
  source_ids: string[];
  /** Last successful read among its sources; null when no module reads it. */
  last_read: string | null;
  service: ServiceFacts | null;
}

export interface Source {
  id: string;
  module: string;
  target: string;
  state: SourceState;
  last_contact: string;
  detail: string;
  /** ADR 0011: which executor runs on the target. */
  executor: string;
  /** ADR 0011: the exchange travels in clear on the network. */
  in_clear: boolean;
  /** ADR 0024: how the module authenticates. */
  access_kind: 'ssh_key' | 'api_credential' | 'none';
  /** ADR 0028: internet destinations the module contacts, as host names. */
  internet: string[];
}

export interface Freshness {
  id: string;
  name: string;
  level: SoftwareLevel;
  entity_id: string;
  channel: string;
  installed: string;
  installed_published: string | null;
  installed_on: string | null;
  latest: string | null;
  latest_published: string | null;
  newer_series: string | null;
  /** Maintenance of the installed series; null when not provided. */
  maintenance: Maintenance | null;
  /** Lag in whole days between the two publication dates; null when it cannot be computed. */
  lag_days: number | null;
  state: DisplayState;
  /** What the status means, in the words the page shows. */
  status: 'current' | 'update_available' | 'newer_series' | 'series_ended' | 'lag_not_computed';
  note: string | null;
}

export interface Drift {
  id: string;
  severity: 'alert' | 'warning' | 'information';
  title: string;
  declared: string;
  observed: string;
  entity_id: string;
  subject: string;
  since: string;
  projection: string | null;
}

export interface DriftCheck { id: string; label: string; result: 'found' | 'nothing_found'; finding_id: string | null }

export interface AttentionItem {
  id: string;
  state: DisplayState;
  kind: 'source' | 'freshness' | 'drift' | 'entity' | 'service';
  title: string;
  detail: string;
  /** Id of the source, freshness item, drift finding or entity the item points to. */
  ref: string;
}

export interface Facts {
  sources_total: number;
  sources_answering: number;
  entities_watched: number;
  versions_tracked: number;
  drift_checks: number;
  drift_open: number;
}

export interface CatalogueMeasure { name: string; label: string; unit: string }
export interface CatalogueSeries { measure: string; entity_id: string; label: string; unit: string }
export interface Catalogue {
  entity_types: EntityType[];
  coverage_degrees: Coverage[];
  software_levels: SoftwareLevel[];
  maintenance: Maintenance[];
  display_states: DisplayState[];
  measures: CatalogueMeasure[];
  series: CatalogueSeries[];
}

export interface SeriesKey { measure: string; entity_id: string }
export interface SeriesPoint { t: string; v: number | null }
export interface SeriesData { measure: string; entity_id: string; unit: string; points: SeriesPoint[] }

export interface Edge { id: string; source: string; target: string; kind: 'link' | 'hosted_on' | 'member_of' | 'path'; label: string | null }

export interface ModuleInfo {
  name: string;
  kind: 'base' | 'http';
  status: 'loaded' | 'refused';
  declared_methods: string[];
  /** The declared methods other than GET, sorted (SPEC-module-runtime AC32). */
  opt_in_methods: string[];
  opted_in_methods: string[];
}

export interface SessionInfo { username: string; expires_at: string; transport: 'secure' | 'insecure' }
export interface SetupInfo { setup_required: boolean; transport: 'secure' | 'insecure' }

/** RFC 9457 problem details with a `code` member. */
export interface Problem { type: string; title: string; status: number; code: string; detail?: string }

/** Server-sent events of GET /api/v1/events. */
export type ServerEvent =
  | { type: 'hello'; data: { server_time: string } }
  | { type: 'measure'; data: { measure: string; entity_id: string; t: string; v: number | null } }
  | { type: 'changed'; data: { resources: ChangedResource[] } };
export type ChangedResource = 'entities' | 'sources' | 'freshness' | 'drift' | 'attention' | 'modules';
export const EVENT_TYPES = ['hello', 'measure', 'changed'] as const;
