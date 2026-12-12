import { LineChart } from '@mantine/charts';
import type { SeriesData, SeriesPoint } from '../api/types';

const hhmm = (t: number) => new Date(t).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
const hhmmss = (t: number) => new Date(t).toLocaleTimeString('en-GB');

export interface Row { t: number; [key: string]: number | null }

/** Merge series that share instants into one row per instant; a missing sample stays null (a gap, never zero). */
export function buildRows(data: SeriesData[], keyOf: (s: SeriesData) => string, factor: number): Row[] {
  const rows = new Map<number, Row>();
  for (const s of data) {
    const k = keyOf(s);
    for (const p of s.points) {
      const t = Date.parse(p.t);
      let r = rows.get(t);
      if (!r) { r = { t }; rows.set(t, r); }
      r[k] = p.v === null ? null : p.v * factor;
    }
  }
  return [...rows.values()].sort((a, b) => a.t - b.t);
}

/**
 * Grafana-like time series: straight segments between samples (no curve), every sample drawn
 * (no downsampling), no dots, and a tooltip listing every series at the hovered instant.
 * Missing samples (null) stay gaps: a source that does not answer never draws a zero.
 */
export function TimeSeries({ rows, series, unit, max }: {
  rows: Row[]; series: { key: string; label: string }[]; unit: string; max?: number;
}) {
  return (
    <LineChart
      h="100%"
      data={rows}
      dataKey="t"
      series={series.map((s, i) => ({ name: s.key, label: s.label, color: `var(--series-${(i % 6) + 1})` }))}
      curveType="linear"
      withDots={false}
      strokeWidth={1.4}
      connectNulls={false}
      gridAxis="xy"
      withLegend
      legendProps={{ verticalAlign: 'top', height: 28 }}
      tooltipAnimationDuration={0}
      valueFormatter={(v) => `${Number.isInteger(v) ? v : v.toFixed(1)} ${unit}`}
      xAxisProps={{ type: 'number', scale: 'time', domain: ['dataMin', 'dataMax'], tickFormatter: hhmm, minTickGap: 48 }}
      yAxisProps={{ width: 44, domain: [0, max ?? 'auto'], tickFormatter: (v: number) => String(v) }}
      tooltipProps={{ labelFormatter: (t: unknown) => (Number.isFinite(Number(t)) ? hhmmss(Number(t)) : '') }}
      lineProps={{ isAnimationActive: false }}
      className="ts"
    />
  );
}

/** Tiny unsmoothed line of the last samples; null samples break the line (no data is not zero). */
export function Spark({ points, max = 100, label }: { points: SeriesPoint[]; max?: number; label: string }) {
  const W = 300, H = 40;
  const n = points.length;
  const segs: string[] = [];
  let cur: string[] = [];
  points.forEach((p, i) => {
    if (p.v === null) { if (cur.length) segs.push(cur.join(' ')); cur = []; return; }
    cur.push(`${((i / Math.max(1, n - 1)) * W).toFixed(1)},${(H - (Math.min(max, p.v) / max) * H).toFixed(1)}`);
  });
  if (cur.length) segs.push(cur.join(' '));
  const lastNull = n > 0 && points[n - 1].v === null;
  return (
    <span className="spark" role="img" aria-label={label}>
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden>
        <line x1="0" x2={W} y1={H / 2} y2={H / 2} className="spark-mid" />
        {segs.map((pts, i) => <polyline key={i} points={pts} />)}
      </svg>
      {lastNull && <span className="spark-gap">no data</span>}
    </span>
  );
}
