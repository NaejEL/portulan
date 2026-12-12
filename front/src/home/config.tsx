import { useState, type ReactNode } from 'react';
import { Modal, Checkbox, Select, Switch, Button } from '@mantine/core';
import { useApp } from '../app/context';
import type { Data } from '../api/store';
import { SOFTWARE_LEVELS, type CatalogueSeries } from '../api/types';
import { LEVEL_WORD } from '../ui/bits';
import { tileTitle, type TileType } from './defs';
import type { Item } from './layout';

/**
 * What each tile shows, chosen by the user (ADR 0020: every widget is configurable).
 * Stored with the tile in the Home layout (in the core, per user). Missing keys fall back to the defaults.
 */
export type TileCfg = Record<string, string | number | boolean | string[]>;

export const HEALTH_MEASURES = [
  ['memory', 'Memory'], ['disk', 'Disk'], ['cpuCurve', 'CPU curve, last 10 min'], ['cpuNow', 'CPU now'],
  ['temp', 'Temperature'], ['smart', 'SMART'], ['network', 'Network throughput'], ['runs', 'What runs on it'],
] as const;
export const SEVERITIES = [['alert', 'Alerts'], ['warning', 'Warnings'], ['information', 'Information']] as const;
export const SOURCE_STATES = [['unreachable', 'Unreachable'], ['stale', 'Stale'], ['reporting', 'Reporting'], ['nothing_to_report', 'Nothing to report']] as const;
export const LAYERS = [['network', 'Networks'], ['guest', 'Guests'], ['service', 'Services'], ['unknown', 'Unknown devices']] as const;
export const RANGES = [5, 15, 30] as const;

export const DEFAULTS: Record<TileType, TileCfg> = {
  health: { measures: ['memory', 'disk', 'cpuCurve', 'cpuNow', 'temp', 'smart', 'runs'] },
  series: { range: 30 },
  freshness: { levels: [...SOFTWARE_LEVELS], entity: 'any' },
  drift: { severities: ['alert', 'warning', 'information'], entity: 'any' },
  sources: { states: SOURCE_STATES.map(([k]) => k) },
  inventory: { types: true, coverage: true },
  topology: { layers: ['network', 'guest', 'unknown'] },
  services: { host: 'any', guests: true, problemsOnly: false },
};

export function cfgOf(it: Item): TileCfg { return { ...DEFAULTS[it.type], ...(it.cfg ?? {}) }; }
export const list = (c: TileCfg, k: string) => (Array.isArray(c[k]) ? (c[k] as string[]) : []);

export const seriesKey = (s: { measure: string; entity_id: string }) => `${s.measure}|${s.entity_id}`;

/**
 * The series a time-series tile shows: the user's choice when there is one, else the preset it was added with
 * (WAN throughput, CPU by host), else the first measure of the catalogue. Names come from the catalogue (Q10).
 */
export function resolveSeries(it: Item, data: Data): CatalogueSeries[] {
  const all = data.catalogue.series;
  const chosen = it.cfg?.series;
  if (Array.isArray(chosen)) return all.filter((s) => chosen.includes(seriesKey(s)));
  if (it.param === 'wan') {
    const fw = new Set(data.entities.filter((e) => e.role === 'firewall').map((e) => e.id));
    return all.filter((s) => (s.measure === 'network.in' || s.measure === 'network.out') && fw.has(s.entity_id));
  }
  if (it.param === 'cpu') return all.filter((s) => s.measure === 'cpu.utilization');
  const first = data.catalogue.measures[0]?.name;
  return all.filter((s) => s.measure === first);
}

/** One line saying what the tile currently shows: it replaces the generic explanation under the title. */
export function describe(it: Item, data: Data): string {
  const c = cfgOf(it);
  switch (it.type) {
    case 'health': return `${list(c, 'measures').length} of ${HEALTH_MEASURES.length} measures.`;
    case 'series': {
      const s = resolveSeries(it, data);
      const m = [...new Set(s.map((x) => data.catalogue.measures.find((y) => y.name === x.measure)?.label ?? x.measure))];
      return s.length ? `${s.length} series (${m.join(', ')}), every sample, last ${c.range} min. A gap means no data.` : `No series chosen, last ${c.range} min.`;
    }
    case 'freshness': return `${list(c, 'levels').length === SOFTWARE_LEVELS.length ? 'All levels' : list(c, 'levels').map((l) => LEVEL_WORD[l]).join(', ') || 'No level'}${c.entity !== 'any' ? ` on ${data.entities.find((e) => e.id === c.entity)?.name ?? c.entity}` : ''}.`;
    case 'drift': return `${list(c, 'severities').length === 3 ? 'All severities' : list(c, 'severities').map((x) => (x === 'alert' ? 'alerts' : x === 'warning' ? 'warnings' : 'information')).join(', ') || 'No severity'}${c.entity !== 'any' ? ` on ${data.entities.find((e) => e.id === c.entity)?.name ?? c.entity}` : ''}.`;
    case 'sources': return `${list(c, 'states').length === SOURCE_STATES.length ? 'Every state' : list(c, 'states').join(', ').replace(/_/g, ' ') || 'No state'}.`;
    case 'inventory': return `${c.types ? 'Counts by type' : ''}${c.types && c.coverage ? ' and ' : ''}${c.coverage ? 'coverage degrees' : ''}${!c.types && !c.coverage ? 'Nothing chosen' : ''}.`;
    case 'services': return `${c.host === 'any' ? 'Every host' : data.entities.find((e) => e.id === c.host)?.name ?? String(c.host)}${c.problemsOnly ? ', only those not running' : ''}.`;
    case 'topology': return `Equipment${list(c, 'layers').map((l) => ', ' + LAYERS.find(([k]) => k === l)?.[1].toLowerCase()).join('')}. Select a node for details.`;
  }
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <div className="cfg-field"><span className="lbl">{label}</span>{children}</div>;
}

function Checks({ value, options, onChange }: { value: string[]; options: readonly (readonly [string, string])[]; onChange: (v: string[]) => void }) {
  return (
    <Checkbox.Group value={value} onChange={onChange}>
      <div className="cfg-checks">{options.map(([k, l]) => <Checkbox key={k} value={k} label={l} />)}</div>
    </Checkbox.Group>
  );
}

function Range({ value, onChange }: { value: number; onChange: (v: number) => void }) {
  return (
    <div className="seg seg-text" role="radiogroup" aria-label="Time range">
      {RANGES.map((r) => <button key={r} type="button" role="radio" aria-checked={value === r} className={value === r ? 'on' : ''} onClick={() => onChange(r)}>{r} min</button>)}
    </div>
  );
}

function SeriesPicker({ item, set }: { item: Item; set: (k: string, v: TileCfg[string]) => void }) {
  const { data } = useApp();
  const [measure, setMeasure] = useState('any');
  const chosen = resolveSeries(item, data).map(seriesKey);
  const shown = data.catalogue.series.filter((s) => measure === 'any' || s.measure === measure);
  const opts = shown.map((s) => [seriesKey(s), s.label] as const);
  return (
    <>
      <Field label="Show series of">
        <Select aria-label="Measure" allowDeselect={false} value={measure} onChange={(v) => v && setMeasure(v)}
          data={[{ value: 'any', label: 'Any measure' }, ...data.catalogue.measures.map((m) => ({ value: m.name, label: `${m.label} (${m.unit})` }))]} />
      </Field>
      <Field label="Series">
        <div className="cfg-scroll">
          <Checks value={chosen} options={opts}
            onChange={(v) => set('series', [...chosen.filter((k) => !opts.some(([o]) => o === k)), ...v])} />
        </div>
      </Field>
    </>
  );
}

function SettingsBody({ item, onChange }: { item: Item; onChange: (it: Item) => void }) {
  const { data } = useApp();
  const c = cfgOf(item);
  const set = (k: string, v: TileCfg[string]) => onChange({ ...item, cfg: { ...(item.cfg ?? {}), [k]: v } });
  const equipment = data.entities.filter((n) => n.type === 'equipment' && !n.opaque);
  const anyEntity = (ids: string[]) => [{ value: 'any', label: 'Any entity' }, ...ids.map((id) => ({ value: id, label: data.entities.find((e) => e.id === id)?.name ?? id }))];
  switch (item.type) {
    case 'health': return <>
      <Field label="Equipment"><Select aria-label="Equipment" data={equipment.map((h) => ({ value: h.id, label: h.name }))} value={item.param ?? equipment[0]?.id ?? null} allowDeselect={false} onChange={(v) => v && onChange({ ...item, param: v })} /></Field>
      <Field label="Measures shown"><Checks value={list(c, 'measures')} options={HEALTH_MEASURES} onChange={(v) => set('measures', v)} /></Field>
    </>;
    case 'series': return <>
      <SeriesPicker item={item} set={set} />
      <Field label="Time range"><Range value={Number(c.range)} onChange={(v) => set('range', v)} /></Field>
    </>;
    case 'freshness': return <>
      <Field label="Levels"><Checks value={list(c, 'levels')} options={SOFTWARE_LEVELS.map((l) => [l, LEVEL_WORD[l]] as const)} onChange={(v) => set('levels', v)} /></Field>
      <Field label="Entity"><Select aria-label="Entity" data={anyEntity([...new Set(data.freshness.map((f) => f.entity_id))])} value={String(c.entity)} allowDeselect={false} onChange={(v) => v && set('entity', v)} /></Field>
    </>;
    case 'drift': return <>
      <Field label="Severities"><Checks value={list(c, 'severities')} options={SEVERITIES} onChange={(v) => set('severities', v)} /></Field>
      <Field label="Entity"><Select aria-label="Entity" data={anyEntity([...new Set(data.drifts.map((d) => d.entity_id))])} value={String(c.entity)} allowDeselect={false} onChange={(v) => v && set('entity', v)} /></Field>
    </>;
    case 'sources': return <Field label="States shown"><Checks value={list(c, 'states')} options={SOURCE_STATES} onChange={(v) => set('states', v)} /></Field>;
    case 'inventory': return <>
      <Switch label="Counts by type" checked={!!c.types} onChange={(e) => set('types', e.currentTarget.checked)} />
      <Switch label="Coverage degrees" checked={!!c.coverage} onChange={(e) => set('coverage', e.currentTarget.checked)} />
    </>;
    case 'topology': return <Field label="Layers (equipment is always shown)"><Checks value={list(c, 'layers')} options={LAYERS} onChange={(v) => set('layers', v)} /></Field>;
    case 'services': return <>
      <Field label="Host"><Select aria-label="Host" data={[{ value: 'any', label: 'Every host' }, ...equipment.map((e) => ({ value: e.id, label: e.name }))]} value={String(c.host)} allowDeselect={false} onChange={(v) => v && set('host', v)} /></Field>
      <Switch label="Show the guest each service runs in" checked={!!c.guests} onChange={(e) => set('guests', e.currentTarget.checked)} />
      <Switch label="Only services that are not running" checked={!!c.problemsOnly} onChange={(e) => set('problemsOnly', e.currentTarget.checked)} />
    </>;
  }
}

export function TileSettings({ item, onClose, onChange }: { item: Item | null; onClose: () => void; onChange: (it: Item) => void }) {
  const { ix } = useApp();
  if (!item) return null;
  const title = item.type === 'health' ? `Hardware · ${ix.byId.get(item.param ?? '')?.name ?? item.param}` : tileTitle(item.type, item.param);
  return (
    <Modal opened onClose={onClose} size={440} centered
      title={<div className="mtitle"><span className="kicker">Tile settings</span><span className="mtitle-main">{title}</span></div>}
      classNames={{ content: 'mcontent', header: 'mheader', body: 'mbody' }}>
      <p className="muted small">Choose what this tile shows. Changes apply at once and are saved with the layout.</p>
      <div className="cfg-body"><SettingsBody item={item} onChange={onChange} /></div>
      <div className="mfooter cfg-foot">
        <Button variant="default" onClick={() => onChange({ ...item, cfg: undefined })}>Back to defaults</Button>
        <Button onClick={onClose}>Done</Button>
      </div>
    </Modal>
  );
}
