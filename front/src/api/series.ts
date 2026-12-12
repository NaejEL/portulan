import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from './client';
import { store } from './store';
import type { SeriesData, SeriesKey, SeriesPoint } from './types';

export const keyOf = (k: SeriesKey) => `${k.measure}|${k.entity_id}`;
export const parseKey = (s: string): SeriesKey => {
  const i = s.indexOf('|');
  return { measure: s.slice(0, i), entity_id: s.slice(i + 1) };
};

/** Check the shape of a series answer. A module can send anything: a malformed answer is an error, never a guess. */
export function parseSeries(json: unknown): SeriesData[] {
  const list = (json as { series?: unknown } | null)?.series;
  if (!Array.isArray(list)) throw new Error('The answer has no list of series.');
  return list.map((s) => {
    const x = s as Partial<SeriesData>;
    if (typeof x.measure !== 'string' || typeof x.entity_id !== 'string' || typeof x.unit !== 'string') throw new Error('A series has no name, entity or unit.');
    if (!Array.isArray(x.points)) throw new Error(`The points of ${x.measure} are not a list.`);
    for (const p of x.points as SeriesPoint[]) {
      if (typeof p?.t !== 'string' || (p.v !== null && typeof p.v !== 'number')) throw new Error(`A point of ${x.measure} is malformed.`);
    }
    return x as SeriesData;
  });
}

export interface SeriesResult {
  status: 'loading' | 'ready' | 'error';
  error: string | null;
  data: SeriesData[];
  retry: () => void;
}

/**
 * The samples of some series over a range, kept live: measure events from the stream are appended.
 * Every sample is kept (no downsampling), and a missing sample is a null, drawn as a gap.
 */
export function useSeries(keys: SeriesKey[], rangeSeconds: number): SeriesResult {
  const sig = keys.map(keyOf).join(',') + '@' + rangeSeconds;
  const [state, setState] = useState<{ sig: string; status: SeriesResult['status']; error: string | null; data: SeriesData[] }>({ sig, status: 'loading', error: null, data: [] });
  const [attempt, setAttempt] = useState(0);
  const buf = useRef<Map<string, SeriesData>>(new Map());
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    let alive = true;
    buf.current = new Map();
    setState({ sig, status: 'loading', error: null, data: [] });
    if (!keys.length) { setState({ sig, status: 'ready', error: null, data: [] }); return; }
    api<unknown>('POST', '/api/v1/query/series', { series: keys, range_seconds: rangeSeconds })
      .then((json) => {
        if (!alive) return;
        const data = parseSeries(json);
        buf.current = new Map(data.map((s) => [keyOf(s), s]));
        setState({ sig, status: 'ready', error: null, data });
      })
      .catch((e: unknown) => { if (alive) setState({ sig, status: 'error', error: e instanceof Error ? e.message : 'The series could not be read.', data: [] }); });
    return () => { alive = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sig, attempt]);

  useEffect(() => {
    const wanted = new Set(keys.map(keyOf));
    const off = store.onMeasure((m) => {
      const k = `${m.measure}|${m.entity_id}`;
      if (!wanted.has(k)) return;
      const cur = buf.current.get(k);
      if (!cur) return;
      const last = cur.points[cur.points.length - 1];
      if (last && last.t === m.t) return;
      const cutoff = Date.parse(m.t) - rangeSeconds * 1000;
      const pts = cur.points.concat({ t: m.t, v: m.v });
      while (pts.length > 1 && Date.parse(pts[0].t) < cutoff) pts.shift();
      buf.current.set(k, { ...cur, points: pts });
      if (!timer.current) timer.current = setTimeout(() => {
        timer.current = null;
        setState((s) => (s.status === 'ready' ? { ...s, data: [...buf.current.values()] } : s));
      }, 60);
    });
    return () => { off(); if (timer.current) { clearTimeout(timer.current); timer.current = null; } };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sig]);

  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  // After the stream comes back, the samples sent during the gap were lost: query the series again.
  useEffect(() => store.onResync(retry), [retry]);
  // Until the effect has run for a new signature, show loading rather than stale data of another one.
  if (state.sig !== sig) return { status: 'loading', error: null, data: [], retry };
  return { status: state.status, error: state.error, data: state.data, retry };
}

/** The last non-null sample of a series, the value "now" (or the last known one for a source that stopped answering). */
export function lastValue(s: SeriesData | undefined): { v: number; t: string } | null {
  if (!s) return null;
  for (let i = s.points.length - 1; i >= 0; i--) {
    const p = s.points[i];
    if (p.v !== null) return { v: p.v, t: p.t };
  }
  return null;
}
