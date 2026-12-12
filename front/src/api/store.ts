import { useSyncExternalStore } from 'react';
import { api, ApiError, setUnauthorizedHandler } from './client';
import type {
  AttentionItem, Catalogue, ChangedResource, Drift, DriftCheck, Edge, Entity, Facts, Freshness, ModuleInfo,
  SessionInfo, SetupInfo, Source,
} from './types';

/** Everything the pages read. Loaded once after sign-in and refreshed when the server says it changed. */
export interface Data {
  catalogue: Catalogue;
  entities: Entity[];
  edges: Edge[];
  sources: Source[];
  freshness: Freshness[];
  drifts: Drift[];
  checks: DriftCheck[];
  attention: AttentionItem[];
  facts: Facts;
  modules: ModuleInfo[];
}

export const EMPTY_DATA: Data = {
  catalogue: { entity_types: [], coverage_degrees: [], software_levels: [], maintenance: [], display_states: [], measures: [], series: [] },
  entities: [], edges: [], sources: [], freshness: [], drifts: [], checks: [], attention: [],
  facts: { sources_total: 0, sources_answering: 0, entities_watched: 0, versions_tracked: 0, drift_checks: 0, drift_open: 0 },
  modules: [],
};

export type Auth = 'booting' | 'setup' | 'signed_out' | 'signed_in';
export type LiveState = 'connecting' | 'live' | 'reconnecting';

export interface Snap {
  auth: Auth;
  transport: 'secure' | 'insecure';
  username: string | null;
  /** loading: the first data has not arrived; the pages show skeletons. */
  status: 'loading' | 'ready' | 'error';
  error: string | null;
  data: Data | null;
  live: LiveState;
  /** Time of the last server message, in ms since the epoch. */
  lastEventAt: number | null;
}

const initial: Snap = {
  auth: 'booting', transport: 'secure', username: null, status: 'loading', error: null, data: null,
  live: 'connecting', lastEventAt: null,
};

let snap: Snap = initial;
const listeners = new Set<() => void>();
function set(p: Partial<Snap>) { snap = { ...snap, ...p }; listeners.forEach((l) => l()); }

export type MeasureEvent = { measure: string; entity_id: string; t: string; v: number | null };
const measureListeners = new Set<(e: MeasureEvent) => void>();
/** Called when the stream comes back after a drop: events sent during the gap are lost, so readers re-query. */
const resyncListeners = new Set<() => void>();
/** True once a `hello` was received since the last sign-in: every later `hello` is a reconnection. */
let helloSeen = false;

let es: EventSource | null = null;
let retryTimer: ReturnType<typeof setTimeout> | null = null;

function closeStream() {
  if (retryTimer) { clearTimeout(retryTimer); retryTimer = null; }
  if (es) { es.close(); es = null; }
}

function signedOut() {
  closeStream();
  helloSeen = false;
  set({ auth: 'signed_out', data: null, status: 'loading', error: null, username: null, live: 'connecting', lastEventAt: null });
}
setUnauthorizedHandler(signedOut);

async function fetchPart(r: ChangedResource | 'catalogue'): Promise<Partial<Data>> {
  switch (r) {
    case 'catalogue': return { catalogue: await api<Catalogue>('GET', '/api/v1/catalogue') };
    case 'entities': {
      const [e, t] = await Promise.all([
        api<{ entities: Entity[] }>('POST', '/api/v1/query/entities', { filter: {} }),
        api<{ edges: Edge[] }>('GET', '/api/v1/topology'),
      ]);
      return { entities: e.entities, edges: t.edges };
    }
    case 'sources': return { sources: (await api<{ sources: Source[] }>('GET', '/api/v1/sources')).sources };
    case 'freshness': return { freshness: (await api<{ items: Freshness[] }>('GET', '/api/v1/freshness')).items };
    case 'drift': {
      const d = await api<{ findings: Drift[]; checks: DriftCheck[] }>('GET', '/api/v1/drift');
      return { drifts: d.findings, checks: d.checks };
    }
    case 'attention': {
      const a = await api<{ items: AttentionItem[]; facts: Facts }>('GET', '/api/v1/attention');
      return { attention: a.items, facts: a.facts };
    }
    case 'modules': return { modules: (await api<{ modules: ModuleInfo[] }>('GET', '/api/v1/modules')).modules };
  }
}

const ALL: (ChangedResource | 'catalogue')[] = ['catalogue', 'entities', 'sources', 'freshness', 'drift', 'attention', 'modules'];

async function loadAll() {
  const parts = await Promise.all(ALL.map(fetchPart));
  return Object.assign({}, EMPTY_DATA, ...parts) as Data;
}

async function refresh(resources: ChangedResource[]) {
  if (snap.auth !== 'signed_in' || !snap.data) return;
  try {
    const parts = await Promise.all(resources.map(fetchPart));
    if (snap.auth === 'signed_in' && snap.data) set({ data: Object.assign({}, snap.data, ...parts) as Data });
  } catch { /* a failed refresh keeps what is on screen; the next event retries */ }
}

function openStream() {
  closeStream();
  const stream = new EventSource('/api/v1/events');
  es = stream;
  // A burst of measure events (one per series) must not re-render the whole app once per event:
  // the chip's age only needs a fresh instant when the state changes or about every two seconds.
  const touch = () => {
    const now = Date.now();
    if (snap.live !== 'live' || snap.lastEventAt === null || now - snap.lastEventAt >= 2000) set({ live: 'live', lastEventAt: now });
  };
  stream.onopen = () => set({ live: 'live', lastEventAt: Date.now() });
  stream.addEventListener('hello', () => {
    touch();
    // A later hello means the stream was down: what changed during the gap was never announced, so reload it.
    if (helloSeen) {
      void refresh(ALL.filter((r): r is ChangedResource => r !== 'catalogue'));
      resyncListeners.forEach((l) => l());
    }
    helloSeen = true;
  });
  stream.addEventListener('measure', (ev) => {
    touch();
    try { const m = JSON.parse((ev as MessageEvent<string>).data) as MeasureEvent; measureListeners.forEach((l) => l(m)); } catch { /* ignore a malformed event */ }
  });
  stream.addEventListener('changed', (ev) => {
    touch();
    try { void refresh((JSON.parse((ev as MessageEvent<string>).data) as { resources: ChangedResource[] }).resources); } catch { /* ignore */ }
  });
  stream.onerror = () => {
    if (es !== stream) return;
    set({ live: 'reconnecting' });
    // EventSource reconnects by itself unless the server answered with an error status. Then it is closed:
    // look at the session (a 401 signs out) and open a new stream.
    if (stream.readyState === EventSource.CLOSED) {
      stream.close();
      if (retryTimer) clearTimeout(retryTimer);
      retryTimer = setTimeout(() => {
        api<SessionInfo>('GET', '/api/v1/session').then(() => { if (snap.auth === 'signed_in') openStream(); }).catch(() => { /* a 401 already signed out */ });
      }, 2000);
    }
  };
}

async function start() {
  set({ status: 'loading', error: null });
  helloSeen = false;
  openStream();
  try {
    const data = await loadAll();
    if (snap.auth === 'signed_in') set({ data, status: 'ready' });
  } catch (e) {
    if (snap.auth === 'signed_in') set({ status: 'error', error: e instanceof Error ? e.message : 'The data could not be loaded.' });
  }
}

export const store = {
  subscribe(l: () => void) { listeners.add(l); return () => { listeners.delete(l); }; },
  get: () => snap,

  async boot() {
    try {
      const s = await api<SetupInfo>('GET', '/api/v1/setup');
      set({ transport: s.transport });
      if (s.setup_required) { set({ auth: 'setup' }); return; }
    } catch (e) {
      set({ auth: 'signed_out', error: e instanceof Error ? e.message : 'The server did not answer.' });
      return;
    }
    try {
      const se = await api<SessionInfo>('GET', '/api/v1/session');
      set({ auth: 'signed_in', username: se.username, transport: se.transport });
      void start();
    } catch { set({ auth: 'signed_out' }); }
  },

  async signIn(username: string, password: string) {
    const se = await api<SessionInfo>('POST', '/api/v1/session', { username, password });
    set({ auth: 'signed_in', username: se.username, transport: se.transport });
    void start();
  },

  async setup(setupToken: string, username: string, password: string) {
    const se = await api<SessionInfo>('POST', '/api/v1/setup', { setup_token: setupToken, username, password });
    set({ auth: 'signed_in', username: se.username, transport: se.transport });
    void start();
  },

  async signOut() {
    try { await api<void>('DELETE', '/api/v1/session'); } finally { signedOut(); }
  },

  refresh,
  retry() { if (snap.auth === 'signed_in') void start(); },

  async setMustRun(id: string, value: boolean) {
    await api('PUT', `/api/v1/entities/${encodeURIComponent(id)}/declarations/must-run`, { value });
    await refresh(['entities', 'attention']);
  },
  async setAdminAddress(id: string, url: string) {
    await api('PUT', `/api/v1/entities/${encodeURIComponent(id)}/declarations/admin-address`, { url });
    await refresh(['entities']);
  },
  async clearAdminAddress(id: string) {
    await api('DELETE', `/api/v1/entities/${encodeURIComponent(id)}/declarations/admin-address`);
    await refresh(['entities']);
  },
  async setMethods(module: string, methods: string[]) {
    await api('PUT', `/api/v1/modules/${encodeURIComponent(module)}/methods`, methods);
    await refresh(['modules']);
  },

  onMeasure(cb: (e: MeasureEvent) => void) { measureListeners.add(cb); return () => { measureListeners.delete(cb); }; },
  onResync(cb: () => void) { resyncListeners.add(cb); return () => { resyncListeners.delete(cb); }; },
};

export function useStore(): Snap { return useSyncExternalStore(store.subscribe, store.get); }

/** One shared one-second clock, so that every displayed age moves without each component owning a timer. */
let tickNow = Date.now();
const tickListeners = new Set<() => void>();
let tickTimer: ReturnType<typeof setInterval> | null = null;
function tickSubscribe(l: () => void) {
  tickListeners.add(l);
  if (!tickTimer) {
    tickNow = Date.now();
    tickTimer = setInterval(() => { tickNow = Date.now(); tickListeners.forEach((f) => f()); }, 1000);
  }
  return () => {
    tickListeners.delete(l);
    if (!tickListeners.size && tickTimer) { clearInterval(tickTimer); tickTimer = null; }
  };
}
export function useNow(): number { return useSyncExternalStore(tickSubscribe, () => tickNow); }

export { ApiError };
