import { Component, useMemo, type ReactNode } from 'react';
import { Button } from '@mantine/core';
import { IconRefresh } from '@tabler/icons-react';
import { useApp } from '../app/context';
import { runLevel, runsOn, type EntityView } from '../app/model';
import {
  StatusTag, StatusIcon, Meter, NotProvided, Loading, sourceLevel, SOURCE_WORD, TYPE_PLURAL,
} from '../ui/bits';
import { TimeSeries, Spark, buildRows } from '../ui/Chart';
import { TopoMap } from '../ui/TopoMap';
import { ago, lagText, formatQuantity, unitInfo, COVERAGE_LABEL, coverageDegree } from '../api/format';
import { useNow } from '../api/store';
import { lastValue, useSeries, keyOf } from '../api/series';
import { COVERAGE_DEGREES, type SeriesData } from '../api/types';
import { levelOf } from '../app/model';
import { kindOf } from '../ui/icons';
import type { Item } from './layout';
import { cfgOf, list, LAYERS, resolveSeries } from './config';

/** A tile whose query failed: the error and a way to retry. The rest of the page is not affected (AC28). */
export function TileError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="tile-error" role="alert">
      <StatusTag level="alert">this tile could not be drawn</StatusTag>
      <p className="mono small">{message}</p>
      <p className="muted small">The rest of the page is not affected.</p>
      <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} onClick={onRetry}>Retry</Button>
    </div>
  );
}

/** A tile that throws while drawing stays contained: the rest of the page keeps working. */
export class TileBoundary extends Component<{ children: ReactNode }, { err: Error | null; n: number }> {
  state = { err: null as Error | null, n: 0 };
  static getDerivedStateFromError(err: Error) { return { err }; }
  render() {
    if (this.state.err) return <TileError message={this.state.err.message} onRetry={() => this.setState((s) => ({ err: null, n: s.n + 1 }))} />;
    return <div key={this.state.n} className="tile-fill">{this.props.children}</div>;
  }
}

/** A service or guest line: clickable, opens its own modal. State as icon + word, never colour alone. */
function RunLine({ v, guest }: { v: EntityView; guest?: string }) {
  const { open } = useApp();
  const now = useNow();
  const frozen = v.level === 'frozen';
  const st = v.svc?.run_state ?? (v.e.type === 'guest' ? (v.level === 'ok' ? 'running' : v.word) : v.word);
  const src = frozen ? v.sources.find((x) => x.state === 'unreachable') : undefined;
  const lv = v.svc ? runLevel(v) : v.level;
  return (
    <button type="button" className={`run-line ${v.e.type === 'guest' ? 'run-guest' : ''}`} onClick={() => open({ kind: 'entity', id: v.e.id })}
      aria-label={`${v.e.name}, ${v.e.type}, ${st}${frozen ? ', last known' : ''}: open details`}>
      <StatusIcon level={lv} size={13} />
      <span className="grow trunc">{v.e.type === 'guest' ? <b className="mono">{v.e.name}</b> : <b>{v.e.name}</b>}
        {guest && <span className="muted mono small"> · {guest}</span>}</span>
      <span className={`small ${lv === 'ok' ? 'muted' : `lv-${lv}-txt`}`}>{st}{src ? ` · ${ago(src.last_contact, now)}` : ''}</span>
    </button>
  );
}

function RunsList({ host, guests = true, problemsOnly = false, flat = false }: { host: string; guests?: boolean; problemsOnly?: boolean; flat?: boolean }) {
  const { ix } = useApp();
  const groups = runsOn(ix, host);
  const bad = (v: EntityView) => v.svc?.run_state !== 'running';
  const rows: ReactNode[] = [];
  for (const g of groups) {
    const svcs = problemsOnly ? g.services.filter(bad) : g.services;
    if (g.guest && guests && !flat && (!problemsOnly || svcs.length)) rows.push(<RunLine key={g.guest.e.id} v={g.guest} />);
    for (const sv of svcs) rows.push(<div key={sv.e.id} className={g.guest && guests && !flat ? 'run-indent' : ''}><RunLine v={sv} guest={flat && guests ? g.guest?.e.name : undefined} /></div>);
  }
  if (!rows.length) return <p className="muted small">{problemsOnly ? 'Every service here is running.' : 'Nothing known to run here.'}</p>;
  return <div className="run-list">{rows}</div>;
}

const HW_MEASURES = ['memory.utilization', 'disk.utilization', 'cpu.utilization', 'temperature', 'network.in', 'network.out'];

function HealthTile({ it }: { it: Item }) {
  const { data, ix, open } = useApp();
  const now = useNow();
  const id = it.param ?? '';
  const v = ix.viewOf(id);
  const m = new Set(list(cfgOf(it), 'measures'));
  const keys = useMemo(() => data.catalogue.series.filter((s) => s.entity_id === id && HW_MEASURES.includes(s.measure)).map((s) => ({ measure: s.measure, entity_id: id })), [data.catalogue.series, id]);
  // 30 minutes: an unreachable source keeps showing its last known values, which can be a while old.
  const res = useSeries(keys, 1800);
  if (!v) return <p className="muted">No hardware data for {id || 'this tile'}.</p>;
  if (res.status === 'error') return <TileError message={res.error ?? 'error'} onRetry={res.retry} />;
  if (!m.size) return <p className="muted small">No measure chosen. Open the tile settings in edit mode to pick some.</p>;
  const val = (name: string) => lastValue(res.data.find((s) => s.measure === name));
  const unit = (name: string) => data.catalogue.measures.find((x) => x.name === name)?.unit ?? '1';
  const frozen = v.level === 'frozen';
  const src = v.sources.find((x) => x.state === 'unreachable');
  const mem = val('memory.utilization'), disk = val('disk.utilization'), cpu = val('cpu.utilization'), temp = val('temperature');
  const nin = val('network.in'), nout = val('network.out');
  const cpuPoints = res.data.find((s) => s.measure === 'cpu.utilization')?.points.slice(-240) ?? [];
  const smartBad = v.e.smart.filter((k) => k.status === 'warning' || k.status === 'failed');
  const foot = (['cpuNow', 'temp', 'smart', 'network'] as const).filter((k) => m.has(k));
  const runs = runsOn(ix, id).reduce((a, g) => a + g.services.length + (g.guest ? 1 : 0), 0);
  const loading = res.status === 'loading';
  return (
    <div className={`health ${frozen ? 'is-frozen' : ''}`}>
      <button type="button" className="health-main" onClick={() => open({ kind: 'entity', id })} aria-label={`${v.e.name}: open details`}>
        {frozen && <span className="frozen-line"><StatusIcon level="frozen" size={14} /> unreachable · frozen{src ? `, ${ago(src.last_contact, now)}` : ''}</span>}
        {loading && <Loading lines={3} />}
        {!loading && m.has('memory') && <><span className="hrow"><span>Memory</span><b className="mono">{mem ? formatQuantity(mem.v, unit('memory.utilization')) : 'not provided'}</b></span>{mem && <Meter value={mem.v} frozen={frozen} />}</>}
        {!loading && m.has('disk') && <><span className="hrow"><span>Disk {v.e.disk_label && <span className="muted">{v.e.disk_label}</span>}</span><b className="mono">{disk ? formatQuantity(disk.v, unit('disk.utilization')) : 'not provided'}</b></span>{disk && <Meter value={disk.v} frozen={frozen} />}</>}
        {!loading && m.has('cpuCurve') && <><span className="hrow spark-row"><span>CPU, last 10 min</span></span>
          <Spark points={cpuPoints} label={`CPU of ${v.e.name} over the last 10 minutes`} /></>}
        {!loading && foot.length > 0 && (
          <span className="hfoot">
            {m.has('cpuNow') && <span><span className="lbl">CPU</span>{cpu ? <b className="mono">{formatQuantity(cpu.v, unit('cpu.utilization'))}</b> : <NotProvided />}</span>}
            {m.has('temp') && <span><span className="lbl">Temp</span>{temp ? <b className="mono">{formatQuantity(temp.v, unit('temperature'))}</b> : <NotProvided />}</span>}
            {m.has('smart') && <span><span className="lbl">SMART</span>{smartBad.length
              ? <span className="lv-warn-txt"><StatusIcon level="warn" size={13} /> {smartBad.length} warning</span>
              : !v.e.smart.length || v.e.smart.every((k) => k.status === 'not_provided') ? <NotProvided /> : <span className="lv-ok-txt"><StatusIcon level="ok" size={13} /> passed</span>}</span>}
            {m.has('network') && <span><span className="lbl">Net Mbit/s</span>{nin ? <b className="mono" title="in / out, Mbit/s">{Math.round(nin.v * unitInfo(unit('network.in')).factor)}/{Math.round((nout?.v ?? 0) * unitInfo(unit('network.out')).factor)}</b> : <NotProvided />}</span>}
          </span>
        )}
      </button>
      {m.has('runs') && (
        <div className="health-runs">
          <span className="lbl">Runs here{runs ? ` (${runs})` : ''}</span>
          <RunsList host={id} />
        </div>
      )}
    </div>
  );
}

/** The one time-series tile (Q10): WAN throughput and CPU by host are presets of it. Series come from the catalogue. */
function SeriesTile({ it }: { it: Item }) {
  const { data, ix } = useApp();
  const c = cfgOf(it);
  const range = Number(c.range);
  const chosen = useMemo(() => resolveSeries(it, data), [it, data]);
  const keys = useMemo(() => chosen.map((s) => ({ measure: s.measure, entity_id: s.entity_id })), [chosen]);
  const res = useSeries(keys, range * 60);
  if (!chosen.length) return <p className="muted small">No series chosen. Open the tile settings in edit mode to pick some.</p>;
  if (res.status === 'error') return <TileError message={res.error ?? 'error'} onRetry={res.retry} />;
  if (res.status === 'loading') return <Loading lines={1} h={180} />;
  const label = (s: SeriesData, same: boolean) => {
    const e = ix.byId.get(s.entity_id)?.name ?? s.entity_id;
    return same ? e : `${data.catalogue.measures.find((x) => x.name === s.measure)?.label ?? s.measure} · ${e}`;
  };
  const byUnit = new Map<string, SeriesData[]>();
  for (const s of res.data) byUnit.set(s.unit, [...(byUnit.get(s.unit) ?? []), s]);
  return (
    <div className="chart-tile">
      <div className="kpis">
        {res.data.slice(0, 4).map((s) => {
          const last = lastValue(s);
          return (
            <span key={keyOf(s)} data-series={keyOf(s)}>
              <span className="lbl">{label(s, false)}, now</span>
              <b className="mono kpi-now">{last ? formatQuantity(last.v, s.unit) : 'no data'}</b>
            </span>
          );
        })}
      </div>
      <div className="chart-grid">
        {[...byUnit.entries()].map(([unit, group]) => {
          const same = new Set(group.map((s) => s.measure)).size === 1;
          const u = unitInfo(unit);
          const ks = group.map((_, i) => `k${i}`);
          const rows = buildRows(group, (s) => ks[group.indexOf(s)], u.factor);
          return (
            <div key={unit} className="chart-box" data-unit={u.label}>
              <TimeSeries rows={rows} series={group.map((s, i) => ({ key: ks[i], label: label(s, same) }))} unit={u.label} max={unit === '%' ? 100 : undefined} />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function FreshnessTile({ it }: { it: Item }) {
  const { data, open, go } = useApp();
  const cf = cfgOf(it), lv = list(cf, 'levels');
  const f = data.freshness.filter((x) => lv.includes(x.level) && (cf.entity === 'any' || x.entity_id === cf.entity));
  const c = (s: string) => f.filter((x) => x.status === s).length;
  const worst = f.filter((x) => x.status === 'series_ended' || x.status === 'update_available')
    .sort((a, b) => (b.status === 'series_ended' ? 1 : 0) - (a.status === 'series_ended' ? 1 : 0) || (b.lag_days ?? 0) - (a.lag_days ?? 0));
  return (
    <div className="stack-10">
      <div className="fr-counts">
        <span><StatusIcon level="alert" /><b>{c('series_ended')}</b> series ended</span>
        <span><StatusIcon level="warn" /><b>{c('update_available')}</b> to update</span>
        <span><StatusIcon level="ok" /><b>{c('current') + c('newer_series')}</b> up to date</span>
        <span><StatusIcon level="unknown" /><b>{c('lag_not_computed')}</b> not computed</span>
      </div>
      <div className="mini-list">
        {worst.length ? worst.map((x) => (
          <button key={x.id} type="button" className="mini-row" onClick={() => open({ kind: 'freshness', id: x.id })}>
            <span><b>{x.name}</b> <span className="muted mono">{data.entities.find((e) => e.id === x.entity_id)?.name}</span></span>
            <span className={`mono lv-${levelOf(x.state)}-txt`}>{lagText(x)}</span>
          </button>
        )) : <p className="muted small">{f.length ? `Everything with a known latest version is on it.${c('newer_series') ? ` ${c('newer_series')} items have a newer series available, for information.` : ''}` : 'No version is tracked yet.'}</p>}
      </div>
      <button type="button" className="link-btn" onClick={() => go('versions')}>All versions →</button>
    </div>
  );
}

function DriftTile({ it }: { it: Item }) {
  const { data, open, go } = useApp();
  const c = cfgOf(it), sev = list(c, 'severities');
  const drifts = data.drifts.filter((d) => sev.includes(d.severity) && (c.entity === 'any' || d.entity_id === c.entity));
  if (data.drifts.length && !drifts.length) return <p className="muted small">No drift matches this tile's filter. {data.drifts.length} drift{data.drifts.length > 1 ? 's' : ''} in total, on the Versions &amp; drift page.</p>;
  if (!drifts.length) return (
    <div className="empty-good">
      <StatusIcon level="ok" size={22} />
      <div><b>Declared and observed agree.</b><p className="muted small">{data.checks.length ? `${data.checks.length} drift checks ran: checked, nothing found.` : 'No drift check has run yet.'}</p></div>
    </div>
  );
  return (
    <div className="mini-list">
      {drifts.map((d) => {
        const lv = levelOf(d.severity === 'alert' ? 'alert' : d.severity === 'warning' ? 'warning' : 'information');
        return (
          <button key={d.id} type="button" className="mini-row drift-row" onClick={() => open({ kind: 'drift', id: d.id })}>
            <StatusIcon level={lv} />
            <span className="grow"><b>{d.title}</b><span className="muted small block">{d.subject}{d.projection ? ` · ${d.projection}` : ''}</span></span>
          </button>
        );
      })}
      <button type="button" className="link-btn" onClick={() => go('versions', { tab: 'drift' })}>Declared vs observed →</button>
    </div>
  );
}

function SourcesTile({ it }: { it: Item }) {
  const { data, open } = useApp();
  const now = useNow();
  const order = ['unreachable', 'stale', 'reporting', 'nothing_to_report'];
  const st = list(cfgOf(it), 'states');
  const shown = data.sources.filter((s) => st.includes(s.state));
  if (!data.sources.length) return <p className="muted small">No source yet.</p>;
  if (!shown.length) return <p className="muted small">No source in the chosen states. {data.sources.length} sources in total.</p>;
  return (
    <div className="mini-list">
      {[...shown].sort((a, b) => order.indexOf(a.state) - order.indexOf(b.state)).map((s) => (
        <button key={s.id} type="button" className="mini-row" onClick={() => open({ kind: 'source', id: s.id })}>
          <span className="grow trunc"><StatusIcon level={sourceLevel(s.state)} size={14} /> <b className="mono">{s.target}</b> <span className="muted">{s.module}</span></span>
          <span className={`small ${s.state === 'unreachable' ? 'lv-frozen-txt' : s.state === 'stale' ? 'lv-stale-txt' : 'muted'}`}>
            {s.state === 'reporting' ? ago(s.last_contact, now) : `${SOURCE_WORD[s.state]}${s.state === 'nothing_to_report' ? '' : ' · ' + ago(s.last_contact, now)}`}</span>
        </button>
      ))}
    </div>
  );
}

function InventoryTile({ it }: { it: Item }) {
  const { ix, go } = useApp();
  const c = cfgOf(it);
  const types = ['equipment', 'guest', 'service', 'network', 'unknown'] as const;
  const n = ix.views.length;
  if (!c.types && !c.coverage) return <p className="muted small">Nothing chosen. Open the tile settings in edit mode.</p>;
  return (
    <div className="stack-10">
      {!!c.types && <div className="inv-grid">
        {types.map((t) => (
          <button key={t} type="button" className="inv-cell" onClick={() => go('inventory', { type: t })}>
            <b>{ix.views.filter((v) => kindOf(v.e) === t).length}</b><span>{TYPE_PLURAL[t].toLowerCase()}</span>
          </button>
        ))}
      </div>}
      {!!c.coverage && <div>
        <span className="lbl">Coverage of every entity</span>
        {[...COVERAGE_DEGREES].reverse().map((cv) => {
          const k = ix.views.filter((v) => v.e.coverage === cv).length;
          return (
            <div key={cv} className="cov-bar" title={`degree ${coverageDegree(cv)}`}>
              <span className="small">{COVERAGE_LABEL[cv]}</span>
              <span className="cov-track"><i style={{ width: `${n ? (k / n) * 100 : 0}%` }} /></span>
              <b className="mono small">{k}</b>
            </div>
          );
        })}
      </div>}
    </div>
  );
}

function TopoTile({ it }: { it: Item }) {
  const { isPhone, data } = useApp();
  const layers = list(cfgOf(it), 'layers');
  const hide = LAYERS.map(([k]) => k).filter((k) => !layers.includes(k));
  if (!data.entities.length) return <p className="muted small">Nothing to draw yet: no entity is known.</p>;
  return <div className={`topo-tile ${isPhone ? 'topo-tile-v' : ''}`}><TopoMap compact showServices={layers.includes('service')} hide={hide} vertical={isPhone} /></div>;
}

/** Services by host, with state. Every line opens the service's own modal. */
function ServicesTile({ it }: { it: Item }) {
  const { ix } = useApp();
  const c = cfgOf(it);
  const services = ix.views.filter((v) => v.e.type === 'service');
  const hosts = ix.views.filter((v) => v.e.type === 'equipment' && !v.e.opaque && (c.host === 'any' || v.e.id === c.host) && runsOn(ix, v.e.id).some((g) => g.services.length));
  const notRunning = services.filter((v) => v.svc && v.svc.run_state !== 'running');
  const must = notRunning.filter((v) => v.svc?.must_run).length, other = notRunning.length - must;
  if (!services.length) return <p className="muted small">No service is known yet.</p>;
  return (
    <div className="stack-10">
      <p className="small">{services.length} services · {must > 0 && <span className="lv-alert-txt"><StatusIcon level="alert" size={13} /> {must} that must run stopped</span>}
        {must > 0 && other > 0 && ' · '}{other > 0 && <span className="lv-info-txt"><StatusIcon level="info" size={13} /> {other} stopped, not required</span>}
        {!notRunning.length && <span className="lv-ok-txt">all running</span>}</p>
      {hosts.map((h) => (
        <div key={h.e.id} className="svc-host">
          <span className="svc-host-name"><b className="mono">{h.e.name}</b> <span className="muted small">{h.e.role}</span></span>
          <RunsList host={h.e.id} flat guests={!!c.guests} problemsOnly={!!c.problemsOnly} />
        </div>
      ))}
    </div>
  );
}

export function TileBody({ it }: { it: Item }) {
  const { loading } = useApp();
  const type = it.type;
  if (loading) return type === 'series' || type === 'topology' ? <Loading lines={1} h={180} /> : <Loading lines={4} />;
  switch (type) {
    case 'health': return <HealthTile it={it} />;
    case 'series': return <SeriesTile it={it} />;
    case 'freshness': return <FreshnessTile it={it} />;
    case 'drift': return <DriftTile it={it} />;
    case 'sources': return <SourcesTile it={it} />;
    case 'inventory': return <InventoryTile it={it} />;
    case 'topology': return <TopoTile it={it} />;
    case 'services': return <ServicesTile it={it} />;
  }
}
