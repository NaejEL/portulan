import type { Coverage, Freshness } from './types';
import { COVERAGE_DEGREES } from './types';

/** "14 min ago". The age of a timestamp (RFC 3339) against `now` in ms. */
export function ago(iso: string | null | undefined, now: number): string {
  if (!iso) return 'not provided';
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return 'not provided';
  const s = Math.max(0, Math.round((now - t) / 1000));
  if (s < 60) return `${s}s ago`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h} h ago`;
  return `${Math.round(h / 24)} days ago`;
}

export function humanDuration(days: number): string {
  if (days < 14) return `${days} day${days === 1 ? '' : 's'}`;
  if (days < 60) return `${Math.round(days / 7)} weeks`;
  if (days < 365) return `${Math.round(days / 30.4)} months`;
  const y = Math.floor(days / 365);
  const m = Math.round((days - y * 365) / 30.4);
  return m ? `${y} yr ${m} mo` : `${y} year${y > 1 ? 's' : ''}`;
}

/** "8 months behind", "up to date", or null when the lag cannot be computed (say so, never guess: ADR 0003). */
export function lagText(f: Freshness): string | null {
  if (f.lag_days === null) return null;
  return f.lag_days === 0 ? 'up to date' : `${humanDuration(f.lag_days)} behind`;
}

export const COVERAGE_LABEL: Record<Coverage, string> = {
  declared: 'declared',
  seen_from_outside: 'seen from outside',
  module_in_read: 'module in read',
  module_with_roles: 'module with roles',
};
/** The degree, 1 to 4 (ADR 0019). */
export const coverageDegree = (c: Coverage): number => COVERAGE_DEGREES.indexOf(c) + 1;

export interface UnitInfo { label: string; factor: number }
/** How a catalogue unit is shown. `By/s` is shown as Mbit/s. */
export function unitInfo(unit: string): UnitInfo {
  switch (unit) {
    case 'By/s': return { label: 'Mbit/s', factor: 8 / 1e6 };
    case 'Cel': return { label: '°C', factor: 1 };
    case '%': return { label: '%', factor: 1 };
    default: return { label: unit, factor: 1 };
  }
}

export function formatQuantity(v: number | null | undefined, unit: string): string {
  if (v === null || v === undefined) return 'not provided';
  const u = unitInfo(unit);
  const x = v * u.factor;
  const s = Math.abs(x) >= 100 || Number.isInteger(x) ? x.toFixed(0) : x.toFixed(1);
  return `${s} ${u.label}`;
}

/** An address the front may link to: http or https only (AC12). Anything else is shown as text. */
export function isHttpUrl(u: string): boolean {
  try { const x = new URL(u); return x.protocol === 'http:' || x.protocol === 'https:'; } catch { return false; }
}

export const pct = (v: number) => Math.round(v * 10) / 10;
