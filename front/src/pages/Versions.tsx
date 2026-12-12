import { useState } from 'react';
import { Table, Tabs } from '@mantine/core';
import { useApp } from '../app/context';
import { PageHeader, StatusTag, StatusIcon, NotProvided, Loading, FRESHNESS_WORD, LEVEL_WORD, type Level } from '../ui/bits';
import { levelOf } from '../app/model';
import { lagText, humanDuration, ago } from '../api/format';
import { useNow } from '../api/store';
import { SOFTWARE_LEVELS, type Drift, type Freshness as Fresh } from '../api/types';

const ORDER: Fresh['status'][] = ['series_ended', 'update_available', 'lag_not_computed', 'newer_series', 'current'];

function Freshness() {
  const { data, ix, open, isPhone } = useApp();
  const [lvl, setLvl] = useState<string>('all');
  const rows = data.freshness.filter((f) => lvl === 'all' || f.level === lvl)
    .sort((a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || (b.lag_days ?? 0) - (a.lag_days ?? 0));
  const date = (d: string | null) => (d ? <span className="mono muted small">{d}</span> : <NotProvided />);
  const host = (f: Fresh) => ix.byId.get(f.entity_id)?.name ?? f.entity_id;
  const lag = (f: Fresh) => lagText(f) ?? 'lag not computed';
  const flag = (f: Fresh) => (f.status === 'newer_series' || f.status === 'series_ended') && f.newer_series ? ` · ${f.newer_series}` : '';
  return (
    <>
      <div className="filter-row">
        <span className="lbl">Level</span>
        <div className="seg seg-text seg-wrap" role="radiogroup" aria-label="Level">
          {(['all', ...SOFTWARE_LEVELS] as const).map((l) => (
            <button key={l} type="button" role="radio" aria-checked={lvl === l} className={lvl === l ? 'on' : ''} onClick={() => setLvl(l)}>
              {l === 'all' ? 'All' : LEVEL_WORD[l]}<span className="seg-n">{l === 'all' ? data.freshness.length : data.freshness.filter((f) => f.level === l).length}</span>
            </button>
          ))}
        </div>
      </div>
      <section className="card">
        {isPhone ? (
          <ul className="inv-cards">{rows.map((f) => (
            <li key={f.id}><button type="button" className="inv-card" onClick={() => open({ kind: 'freshness', id: f.id })}>
              <span className="inv-card-top"><b>{f.name}</b><span className="mono small muted">{host(f)}</span></span>
              <span className="mono small">{f.installed} → {f.latest ?? 'not provided'}</span>
              <span className="inv-card-meta"><StatusTag level={levelOf(f.state)}>{FRESHNESS_WORD[f.status]}</StatusTag><b className="mono small">{lag(f)}</b></span>
            </button></li>))}
          </ul>
        ) : (
          <Table className="tbl" highlightOnHover verticalSpacing={10} horizontalSpacing="md">
            <Table.Thead><Table.Tr>
              <Table.Th>Software</Table.Th><Table.Th>Level · channel</Table.Th><Table.Th>Installed</Table.Th><Table.Th>Latest on this channel</Table.Th><Table.Th>Lag</Table.Th><Table.Th>Status</Table.Th>
            </Table.Tr></Table.Thead>
            <Table.Tbody>{rows.map((f) => (
              <Table.Tr key={f.id} className="click-row" onClick={() => open({ kind: 'freshness', id: f.id })}>
                <Table.Td><button type="button" className="cell-btn" onClick={(e) => { e.stopPropagation(); open({ kind: 'freshness', id: f.id }); }}>{f.name}</button><span className="mono muted small block">{host(f)}</span></Table.Td>
                <Table.Td>{LEVEL_WORD[f.level]}<span className="muted small block">{f.channel}</span></Table.Td>
                <Table.Td><span className="mono">{f.installed}</span><span className="block">{date(f.installed_published)}</span></Table.Td>
                <Table.Td>{f.latest ? <span className="mono">{f.latest}</span> : <NotProvided />}<span className="block">{f.latest ? date(f.latest_published) : null}</span></Table.Td>
                <Table.Td><b className={`mono lag ${f.status === 'current' || f.status === 'newer_series' ? '' : `lv-${levelOf(f.state)}-txt`}`}>{lag(f)}</b></Table.Td>
                <Table.Td><StatusTag level={levelOf(f.state)}>{FRESHNESS_WORD[f.status]}{flag(f)}</StatusTag></Table.Td>
              </Table.Tr>))}
            </Table.Tbody>
          </Table>
        )}
      </section>
      <p className="muted small foot-note">Lag is the time between the publication of the installed version and of the latest one on the same channel. A newer series is information while the installed one is maintained, and an alert once it is not. When a date or the latest version is not provided, the lag is not computed rather than guessed.</p>
    </>
  );
}

const driftLv = (d: Drift): Level => (d.severity === 'alert' ? 'alert' : d.severity === 'warning' ? 'warn' : 'info');

function DriftTab() {
  const { data, open } = useApp();
  const now = useNow();
  const unreachable = data.sources.filter((s) => s.state === 'unreachable');
  return (
    <div className="drift-layout">
      <div className="stack-12">
        {data.drifts.length === 0 && (
          <section className="card"><div className="card-body empty-good"><StatusIcon level="ok" size={22} /><div><b>No drift.</b><p className="muted small">What you declared matches what every answering source observes.</p></div></div></section>
        )}
        {data.drifts.map((d) => (
          <section key={d.id} className={`card drift-card card-tone-${driftLv(d)}`}>
            <button type="button" className="drift-hit" onClick={() => open({ kind: 'drift', id: d.id })}>
              <span className="drift-top"><StatusTag level={driftLv(d)}>{d.severity}</StatusTag><span className="muted small">since {ago(d.since, now)}{d.projection ? ` · ${d.projection}` : ''}</span></span>
              <b className="drift-title">{d.title}</b>
              <span className="mono small muted">{d.subject}</span>
              <span className="dvo">
                <span><span className="lbl">Declared</span>{d.declared}</span>
                <span><span className="lbl">Observed</span>{d.observed}</span>
              </span>
            </button>
          </section>
        ))}
      </div>
      <aside className="card checks">
        <header className="card-head"><div className="card-titles"><h3 className="card-title">Checks that always run</h3><p className="card-sub">The drift rules evaluated, and their result now.</p></div></header>
        <ul className="card-body check-list">
          {data.checks.map((c) => {
            const d = data.drifts.find((x) => x.id === c.finding_id);
            return <li key={c.id}>{d ? <StatusIcon level={driftLv(d)} /> : <StatusIcon level="ok" />}<span>{c.label}<span className="muted small block">{d ? `found: ${d.subject}` : 'checked, nothing found'}</span></span></li>;
          })}
          {!data.checks.length && <li className="muted small">No drift rule has been evaluated yet.</li>}
        </ul>
        {unreachable.length > 0 && <p className="card-body muted small checks-note"><StatusIcon level="frozen" size={14} /> {unreachable.map((s) => s.target).join(', ')} did not answer: checks on it use values from {unreachable.length === 1 ? 'its' : 'their'} last read.</p>}
      </aside>
    </div>
  );
}

export function VersionsPage({ tab }: { tab: string | null }) {
  const { data, loading, go } = useApp();
  const t = tab === 'drift' ? 'drift' : 'freshness';
  const c = (s: Fresh['status']) => data.freshness.filter((f) => f.status === s).length;
  const oldest = Math.max(0, ...data.freshness.map((f) => f.lag_days ?? 0));
  return (
    <>
      <PageHeader title="Versions & drift" sub="How far behind installed software is, and where what you declared differs from what is observed." />
      {loading ? <section className="card"><div className="card-body"><Loading lines={6} /></div></section> : <>
        <div className="kpi-row">
          <div className="kpi"><span className="lbl">Series ended</span><b className={c('series_ended') ? 'lv-alert-txt' : ''}>{c('series_ended')}</b><span className="muted small">alert: move to a maintained series</span></div>
          <div className="kpi"><span className="lbl">To update</span><b className={c('update_available') ? 'lv-warn-txt' : ''}>{c('update_available')}</b><span className="muted small">newer version on the same series</span></div>
          <div className="kpi"><span className="lbl">Largest lag</span><b>{oldest ? humanDuration(oldest) : 'none'}</b><span className="muted small">among computable lags</span></div>
          <div className="kpi"><span className="lbl">Open drift</span><b className={data.drifts.length ? 'lv-warn-txt' : ''}>{data.drifts.length}</b><span className="muted small">declared vs observed</span></div>
        </div>
        <Tabs value={t} onChange={(v) => go('versions', v === 'drift' ? { tab: 'drift' } : {})} className="ptabs" keepMounted={false}>
          <Tabs.List>
            <Tabs.Tab value="freshness">Software freshness <span className="tab-n">{data.freshness.length}</span></Tabs.Tab>
            <Tabs.Tab value="drift">Drift <span className="tab-n">{data.drifts.length}</span></Tabs.Tab>
          </Tabs.List>
          <Tabs.Panel value="freshness"><Freshness /></Tabs.Panel>
          <Tabs.Panel value="drift"><DriftTab /></Tabs.Panel>
        </Tabs>
      </>}
    </>
  );
}
