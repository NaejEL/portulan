import { useState, type ReactNode } from 'react';
import { Modal, Button, Switch } from '@mantine/core';
import { IconArrowRight, IconTable, IconApps, IconBox } from '@tabler/icons-react';
import { useApp, type Detail } from '../app/context';
import { runLevel, runsOn, type EntityView, type RunsGroup } from '../app/model';
import { StatusTag, StateBadge, CoverageMeter, KV, NotProvided, Meter, SOURCE_WORD, sourceLevel, FRESHNESS_WORD, TYPE_WORD, LEVEL_WORD } from '../ui/bits';
import { SourceFacts } from '../ui/SourceFacts';
import { iconOf, kindOf } from '../ui/icons';
import { AdminBox } from './AdminBox';
import { ago, lagText, formatQuantity, COVERAGE_LABEL } from '../api/format';
import { useNow, store } from '../api/store';
import { lastValue, useSeries } from '../api/series';
import type { Drift, Entity, Freshness, Source } from '../api/types';
import { levelOf } from '../app/model';

function EntityLink({ e }: { e: Entity }) {
  const { open } = useApp();
  const I = iconOf(e);
  return (
    <button type="button" className="chip-link" onClick={() => open({ kind: 'entity', id: e.id })}>
      <I size={14} stroke={1.8} aria-hidden />{e.name}<span className="muted"> · {TYPE_WORD[kindOf(e)].toLowerCase()}</span>
    </button>
  );
}

function Section({ title, children, wide }: { title: string; children: ReactNode; wide?: boolean }) {
  return (
    <section className={`msec ${wide ? 'wide' : ''}`}>
      <h3 className="msec-title">{title}</h3>
      {children}
    </section>
  );
}

const driftLevel = (d: Drift) => levelOf(d.severity === 'alert' ? 'alert' : d.severity === 'warning' ? 'warning' : 'information');

function FreshRow({ f }: { f: Freshness }) {
  const { open } = useApp();
  return (
    <button type="button" className="mrow" onClick={() => open({ kind: 'freshness', id: f.id })}>
      <span className="mrow-main">
        <b>{f.name}</b>
        <span className="mono muted">{f.installed} → {f.latest ?? 'not provided'} · {f.channel}</span>
      </span>
      <span className="mrow-side">
        <span className="mono">{lagText(f) ?? 'lag not computed'}</span>
        <StatusTag level={levelOf(f.state)}>{FRESHNESS_WORD[f.status]}</StatusTag>
      </span>
    </button>
  );
}

function DriftRow({ d }: { d: Drift }) {
  const { open } = useApp();
  return (
    <button type="button" className="mrow" onClick={() => open({ kind: 'drift', id: d.id })}>
      <span className="mrow-main"><b>{d.title}</b><span className="muted">{d.subject}</span></span>
      <span className="mrow-side"><StatusTag level={driftLevel(d)}>{d.severity}</StatusTag></span>
    </button>
  );
}

function SourceRow({ s }: { s: Source }) {
  const { open } = useApp();
  const now = useNow();
  return (
    <div className="mrow-block">
      <button type="button" className="mrow" onClick={() => open({ kind: 'source', id: s.id })}>
        <span className="mrow-main"><b>{s.module}</b><span className="muted">{s.detail}</span></span>
        <span className="mrow-side">
          <span className="mono muted">{ago(s.last_contact, now)}</span>
          <StatusTag level={sourceLevel(s.state)}>{SOURCE_WORD[s.state]}</StatusTag>
        </span>
      </button>
      <SourceFacts s={s} />
    </div>
  );
}

/** Run state of a service. A service on an unreachable host shows its last known state, frozen, with its age. */
export function RunTag({ v }: { v: EntityView }) {
  const now = useNow();
  if (!v.svc) return <NotProvided />;
  if (v.level === 'frozen') {
    const src = v.sources.find((x) => x.state === 'unreachable');
    return <StatusTag level="frozen">{v.svc.run_state}, last known{src ? ` ${ago(src.last_contact, now)}` : ''}</StatusTag>;
  }
  return <StatusTag level={runLevel(v)}>{v.svc.run_state}</StatusTag>;
}

/** ADR 0020: the user declares whether a service must run. A stopped service is then an alert, otherwise information. */
export function MustRunSwitch({ id, label, on, withHint = true }: { id: string; label: string; on: boolean; withHint?: boolean }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  return (
    <span className="mustrun">
      <Switch checked={on} disabled={busy} aria-label={`${label} must run`} label={on ? 'yes' : 'no'}
        onChange={(e) => {
          const v = e.currentTarget.checked; setBusy(true); setErr(null);
          store.setMustRun(id, v)
            .catch((x: unknown) => setErr(x instanceof Error ? x.message : 'The setting could not be saved.'))
            .finally(() => setBusy(false));
        }} />
      {withHint && <span className="muted small">{on ? 'if it stops: alert' : 'if it stops: information'}</span>}
      {err && <span className="lv-alert-txt small" role="alert">{err}</span>}
    </span>
  );
}

function RunsSection({ v }: { v: EntityView }) {
  const { ix, open } = useApp();
  const isEq = v.e.type === 'equipment';
  const groups: RunsGroup[] = isEq ? runsOn(ix, v.e.id) : [{ services: v.children.filter((c) => c.type === 'service').map((c) => ix.viewOf(c.id)!) }];
  const total = groups.reduce((a, g) => a + g.services.length + (g.guest ? 1 : 0), 0);
  return (
    <Section title={`${isEq ? 'Runs on this equipment' : 'Runs in this guest'} (${total})`} wide>
      {!total && <p className="muted small">Nothing known to run here.</p>}
      <div className="runs">
        {groups.map((g, i) => {
          const guest = g.guest;
          return (
            <div key={guest?.e.id ?? 'direct' + i} className="runs-group">
              {guest ? (
                <button type="button" className="runs-guest" onClick={() => open({ kind: 'entity', id: guest.e.id })}>
                  <IconBox size={15} stroke={1.8} aria-hidden /><b className="mono">{guest.e.name}</b>
                  <span className="muted small">{guest.e.role}</span>
                  {guest.level !== 'ok' && <StatusTag level={guest.level}>{guest.word}</StatusTag>}
                </button>
              ) : isEq ? <span className="runs-direct lbl">Directly on {v.e.name}</span> : null}
              <ul className="runs-svcs">
                {g.services.map((sv) => (
                  <li key={sv.e.id}>
                    <button type="button" className="mrow" onClick={() => open({ kind: 'entity', id: sv.e.id })}>
                      <span className="mrow-main"><b><IconApps size={14} stroke={1.8} aria-hidden /> {sv.e.name}</b><span className="muted">{sv.e.role}</span></span>
                      <span className="mrow-side"><RunTag v={sv} /></span>
                    </button>
                  </li>
                ))}
                {!g.services.length && <li className="muted small runs-none">No service known in this guest.</li>}
              </ul>
            </div>
          );
        })}
      </div>
    </Section>
  );
}

/** Live resources of an equipment or guest, from the series the catalogue declares for it. */
function Resources({ v, frozen }: { v: EntityView; frozen: boolean }) {
  const { data } = useApp();
  const wanted = ['memory.utilization', 'disk.utilization', 'cpu.utilization', 'temperature', 'network.in', 'network.out'];
  const keys = data.catalogue.series.filter((s) => s.entity_id === v.e.id && wanted.includes(s.measure)).map((s) => ({ measure: s.measure, entity_id: s.entity_id }));
  // 30 minutes: an unreachable source shows its last known values, and the last read can be a while ago.
  const res = useSeries(keys, 1800);
  const val = (m: string) => lastValue(res.data.find((s) => s.measure === m));
  const unit = (m: string) => data.catalogue.measures.find((x) => x.name === m)?.unit ?? '1';
  const mem = val('memory.utilization'), disk = val('disk.utilization'), cpu = val('cpu.utilization'), temp = val('temperature');
  const nin = val('network.in'), nout = val('network.out');
  return (
    <>
      {(mem || disk) && (
        <div className={`hw ${frozen ? 'is-frozen' : ''}`}>
          {mem && <><div className="hw-row"><span>Memory</span><span className="mono">{formatQuantity(mem.v, unit('memory.utilization'))}</span></div><Meter value={mem.v} frozen={frozen} /></>}
          {disk && <><div className="hw-row"><span>Disk{v.e.disk_label ? ` · ${v.e.disk_label}` : ''}</span><span className="mono">{formatQuantity(disk.v, unit('disk.utilization'))}</span></div><Meter value={disk.v} frozen={frozen} /></>}
        </div>
      )}
      <KV rows={[
        ...(cpu ? [['CPU load', <span className="mono">{formatQuantity(cpu.v, unit('cpu.utilization'))}</span>] as [ReactNode, ReactNode]] : []),
        ...(keys.length ? [['Temperature', temp ? <span className="mono">{formatQuantity(temp.v, unit('temperature'))} <span className="muted">· {v.e.temperature_source}</span></span> : <NotProvided what="not provided by any source" />] as [ReactNode, ReactNode]] : []),
        ...(nin ? [['Network in / out', <span className="mono">{formatQuantity(nin.v, unit('network.in'))} / {formatQuantity(nout?.v, unit('network.out'))}</span>] as [ReactNode, ReactNode]] : []),
        ...(v.e.smart.length ? [['SMART', <span className="smart">{v.e.smart.map((k) => (
          <StatusTag key={k.device} level={k.status === 'passed' ? 'ok' : k.status === 'warning' ? 'warn' : k.status === 'failed' ? 'alert' : 'unknown'}>
            {k.device} {k.status.replace('_', ' ')}{k.reallocated ? ` · ${k.reallocated} reallocated` : ''}</StatusTag>))}</span>] as [ReactNode, ReactNode]] : []),
      ]} />
    </>
  );
}

function EntityBody({ v }: { v: EntityView }) {
  const { ix } = useApp();
  const now = useNow();
  const { e } = v;
  const frozen = v.sources.find((s) => s.state === 'unreachable');
  const answering = v.sources.filter((s) => s.state !== 'unreachable').length;
  const host = e.parent_id ? ix.byId.get(e.parent_id) : undefined;
  const equipment = e.host_id ? ix.byId.get(e.host_id) : undefined;
  const hasLive = (e.type === 'equipment' || e.type === 'guest') && !e.opaque;
  return (
    <>
      <div className="mstrip">
        <div><span className="lbl">State</span><StateBadge state={e.state} word={v.word} /></div>
        <div><span className="lbl">Coverage degree</span><CoverageMeter c={e.coverage} /></div>
        <div><span className="lbl">Sources</span><span>{v.sources.length ? `${answering} of ${v.sources.length} answer` : <NotProvided what="no module sees it" />}</span></div>
        <div><span className="lbl">Last read</span>{e.last_read ? <span className={frozen ? 'txt-frozen mono' : 'mono'}>{ago(frozen ? frozen.last_contact : e.last_read, now)}</span> : <NotProvided />}</div>
      </div>

      {frozen && (
        <div className="banner banner-frozen" role="note">
          <StatusTag level="frozen">unreachable · frozen</StatusTag>
          <span>The {frozen.module} has not answered for {ago(frozen.last_contact, now).replace(' ago', '')}. Values below are the last ones read, <b>frozen</b>. This is not "nothing to report".</span>
        </div>
      )}
      {e.opaque && (
        <div className="banner banner-unknown" role="note">
          <StatusTag level="unknown">unknown</StatusTag>
          <span><b>Unknown is a valid answer.</b> {e.note ?? ''} {e.found_by ? `Found through: ${e.found_by}` : ''}</span>
        </div>
      )}

      {e.service && <AdminBox admin={e.service.admin} name={e.name}
        onSet={(url) => store.setAdminAddress(e.id, url)} onClear={() => store.clearAdminAddress(e.id)} />}

      <div className="mgrid">
        {e.service ? (
          <Section title="Service">
            <KV rows={[
              ['Run state', <RunTag v={v} />],
              ...(host?.type === 'guest' ? [['In guest', <EntityLink e={host} />] as [ReactNode, ReactNode]] : []),
              ['On equipment', equipment ? <EntityLink e={equipment} /> : <NotProvided />],
              ['Address and port', e.service.endpoint ? <span className="mono">{e.service.endpoint}</span> : <NotProvided />],
              ['Role', e.role ?? <NotProvided />],
              ['Must run', <MustRunSwitch id={e.id} label={e.name} on={e.service.must_run} />],
              ['Coverage', <CoverageMeter c={e.coverage} />],
              ...(e.found_by ? [['Seen through', e.found_by] as [ReactNode, ReactNode]] : []),
              ['Declared or discovered', e.declared ? 'declared by you' : 'discovered'],
            ]} />
          </Section>
        ) : (
          <Section title={e.type === 'guest' ? 'Resources' : e.type === 'network' ? 'Network' : 'Hardware'}>
            {hasLive && <Resources v={v} frozen={!!frozen} />}
            {!hasLive && !e.hardware.length && <p className="muted small">{e.opaque ? 'Nothing is known about its hardware.' : 'No hardware facts provided.'}</p>}
            <KV rows={[
              ...e.hardware.map((h) => [h.label, h.value] as [ReactNode, ReactNode]),
              ['Address', e.address ? <span className="mono">{e.address}</span> : <NotProvided />],
              ...(e.mac ? [['MAC address', <span className="mono">{e.mac}</span>] as [ReactNode, ReactNode]] : []),
              ...(e.os ? [['Operating system', e.os] as [ReactNode, ReactNode]] : []),
              ['Declared or discovered', e.declared ? 'declared by you' : 'discovered'],
            ]} />
          </Section>
        )}

        <Section title={e.service ? 'Identifiers' : 'Relations'}>
          {!e.service && <div className="rel">
            {v.parent && <div><span className="lbl">Hosted on</span><EntityLink e={v.parent} /></div>}
            {v.links.length > 0 && <div><span className="lbl">Linked to</span><span className="chips">{v.links.map((c) => <EntityLink key={c.id} e={c} />)}</span></div>}
            {!v.parent && !v.links.length && <p className="muted small">No relation known.</p>}
          </div>}
          {e.identifiers.length ? (
            <>
              {!e.service && <h4 className="msub">Identifiers</h4>}
              <KV rows={e.identifiers.map((i) => [i.name, <span><span className="mono">{i.value}</span> <span className="muted">· {i.strength}</span></span>])} />
            </>
          ) : e.service ? <p className="muted small">No identifier known.</p> : null}
        </Section>

        {(e.type === 'equipment' || e.type === 'guest') && !e.opaque && <RunsSection v={v} />}

        <Section title={`Versions (${v.freshness.length})`} wide>
          {v.freshness.length ? <div className="mlist">{v.freshness.map((f) => <FreshRow key={f.id} f={f} />)}</div>
            : <p className="muted small">No version is tracked for this {TYPE_WORD[kindOf(e)].toLowerCase()}.</p>}
        </Section>

        <Section title={`Drift (${v.drifts.length})`} wide>
          {v.drifts.length ? <div className="mlist">{v.drifts.map((d) => <DriftRow key={d.id} d={d} />)}</div>
            : <p className="muted small">Declared and observed agree{v.sources.length ? '' : ' as far as anything is observed'}.</p>}
        </Section>

        <Section title={`Sources (${v.sources.length})`} wide>
          {v.sources.length ? <div className="mlist">{v.sources.map((s) => <SourceRow key={s.id} s={s} />)}</div>
            : <p className="muted small">No module reads this entity. Its coverage degree: {COVERAGE_LABEL[e.coverage]}.</p>}
        </Section>
      </div>
    </>
  );
}

function DriftBody({ d }: { d: Drift }) {
  const { ix } = useApp();
  const e = ix.byId.get(d.entity_id);
  return (
    <>
      <div className="mstrip">
        <div><span className="lbl">Severity</span><StatusTag level={driftLevel(d)}>{d.severity}</StatusTag></div>
        <div><span className="lbl">Since</span><span className="mono">{d.since}</span></div>
        <div><span className="lbl">Projection</span>{d.projection ? <span>{d.projection}</span> : <NotProvided what="none" />}</div>
        <div><span className="lbl">On</span>{e ? <EntityLink e={e} /> : d.entity_id}</div>
      </div>
      <div className="dvo">
        <div><span className="lbl">Declared</span><p>{d.declared}</p></div>
        <div><span className="lbl">Observed</span><p>{d.observed}</p></div>
      </div>
      <p className="muted small">Drift compares what you declared with what the sources observe. Acting on it is a later step: this screen only shows it.</p>
    </>
  );
}

function FreshBody({ f }: { f: Freshness }) {
  const { ix } = useApp();
  const e = ix.byId.get(f.entity_id);
  const d = (x: string | null) => (x ? <span className="mono">{x}</span> : <NotProvided />);
  const explain: Record<Freshness['status'], string> = {
    series_ended: `The installed series is no longer maintained. Moving to ${f.newer_series ?? 'a maintained series'} is needed: this is an alert.`,
    update_available: 'A newer version exists on the same series and channel.',
    newer_series: `Series ${f.newer_series} exists, but the installed series is still maintained: information, not an error.`,
    lag_not_computed: 'The latest version or a date is not provided by any source, so the lag is not computed. It is not shown as up to date.',
    current: 'The latest version on this channel is installed.',
  };
  return (
    <>
      <div className="mstrip">
        <div><span className="lbl">Status</span><StatusTag level={levelOf(f.state)}>{FRESHNESS_WORD[f.status]}</StatusTag></div>
        <div><span className="lbl">Lag</span><span className="big mono">{lagText(f) ?? 'lag not computed'}</span></div>
        <div><span className="lbl">Channel</span><span>{f.channel}</span></div>
        <div><span className="lbl">On</span>{e ? <EntityLink e={e} /> : f.entity_id}</div>
      </div>
      <p>{explain[f.status]} {f.note && f.status !== 'series_ended' && f.status !== 'lag_not_computed' ? f.note : ''}</p>
      <div className="mgrid">
        <Section title="Installed">
          <KV rows={[['Version', <span className="mono">{f.installed}</span>], ['Published', d(f.installed_published)], ['Installed on this device', d(f.installed_on)]]} />
        </Section>
        <Section title="Latest on the same channel">
          <KV rows={[['Version', d(f.latest)], ['Published', d(f.latest_published)], ['Newer series', f.newer_series ? <span className="mono">{f.newer_series}</span> : <NotProvided what="none known" />]]} />
        </Section>
      </div>
    </>
  );
}

function SourceBody({ s }: { s: Source }) {
  const { data, ix } = useApp();
  const now = useNow();
  const fed = data.entities.filter((n) => ix.viewOf(n.id)?.sources.some((x) => x.id === s.id));
  return (
    <>
      <div className="mstrip">
        <div><span className="lbl">State</span><StatusTag level={sourceLevel(s.state)}>{SOURCE_WORD[s.state]}</StatusTag></div>
        <div><span className="lbl">Last contact</span><span className="mono">{ago(s.last_contact, now)}</span></div>
        <div><span className="lbl">Target</span><span className="mono">{s.target}</span></div>
        <div><span className="lbl">Entities fed</span><span>{fed.length}</span></div>
      </div>
      <p>{s.detail}</p>
      {s.state === 'unreachable' && <div className="banner banner-frozen"><StatusTag level="frozen">unreachable · frozen</StatusTag><span>Values from this source are frozen and shown with their age everywhere they appear.</span></div>}
      {s.state === 'nothing_to_report' && <div className="banner"><StatusTag level="quiet">nothing to report</StatusTag><span>The source answered: it has nothing to report. That is different from not answering.</span></div>}
      {s.state === 'stale' && <div className="banner"><StatusTag level="warn">stale</StatusTag><span>The source answered, but not recently enough to trust. A stale source is a warning and still counts as answering.</span></div>}
      <SourceFacts s={s} />
      <Section title="Feeds" wide>
        <div className="chips">{fed.map((n) => <EntityLink key={n.id} e={n} />)}{!fed.length && <span className="muted small">Version data for every tracked item.</span>}</div>
      </Section>
    </>
  );
}

export function DetailModal({ detail, onClose }: { detail: Detail | null; onClose: () => void }) {
  const { data, ix, go, isPhone } = useApp();
  let title: ReactNode = null, body: ReactNode = null, kicker = '', footer: ReactNode = null;
  if (detail?.kind === 'entity') {
    const v = ix.viewOf(detail.id);
    if (v) {
      const I = iconOf(v.e);
      kicker = `${TYPE_WORD[kindOf(v.e)]}${v.e.role ? ' · ' + v.e.role : ''}`;
      title = <><I size={20} stroke={1.7} aria-hidden /><span className={v.e.type === 'service' || v.e.type === 'network' ? '' : 'mono'}>{v.e.name}</span></>;
      body = <EntityBody v={v} />;
      footer = <Button leftSection={<IconTable size={16} />} rightSection={<IconArrowRight size={14} />} onClick={() => { onClose(); go('inventory', { focus: v.e.id }); }}>Open in inventory</Button>;
    }
  } else if (detail?.kind === 'drift') {
    const d = data.drifts.find((x) => x.id === detail.id);
    if (d) { kicker = 'Drift · declared vs observed'; title = d.title; body = <DriftBody d={d} />; }
  } else if (detail?.kind === 'freshness') {
    const f = data.freshness.find((x) => x.id === detail.id);
    if (f) { kicker = `Version · ${LEVEL_WORD[f.level]}`; title = <>{f.name} <span className="mono muted">{f.installed}</span></>; body = <FreshBody f={f} />; }
  } else if (detail?.kind === 'source') {
    const s = data.sources.find((x) => x.id === detail.id);
    if (s) { kicker = 'Source · module'; title = s.module; body = <SourceBody s={s} />; }
  }
  return (
    <Modal opened={!!detail && !!body} onClose={onClose} size={760} centered fullScreen={isPhone}
      title={<div className="mtitle"><span className="kicker">{kicker}</span><span className="mtitle-main">{title}</span></div>}
      classNames={{ content: 'mcontent', header: 'mheader', body: 'mbody' }} closeButtonProps={{ 'aria-label': 'Close details' }}>
      {body}
      {footer && <div className="mfooter">{footer}</div>}
    </Modal>
  );
}
