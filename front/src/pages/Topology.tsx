import { useState } from 'react';
import { Switch } from '@mantine/core';
import { IconMap, IconList } from '@tabler/icons-react';
import { useApp } from '../app/context';
import { PageHeader, StatusIcon, StatusTag, CoverageMeter, TYPE_PLURAL, Loading } from '../ui/bits';
import { TopoMap } from '../ui/TopoMap';
import { TYPE_ICON, kindOf } from '../ui/icons';

function Legend() {
  return (
    <div className="legend" aria-label="Legend">
      <span><i className="lg lg-equipment" />equipment</span>
      <span><i className="lg lg-guest" />guest</span>
      <span><i className="lg lg-service" />service</span>
      <span><i className="lg lg-network" />network</span>
      <span><i className="lg lg-unknown" />unknown (opaque)</span>
      <span><i className="lg-line lg-path" />path through an opaque device</span>
      <span><span className="tn-cov static"><i className="on" /><i className="on" /><i className="on" /><i /></span>coverage degree</span>
      <span><StatusIcon level="alert" size={13} /><StatusIcon level="warn" size={13} /><StatusIcon level="frozen" size={13} />state</span>
    </div>
  );
}

function EntityList() {
  const { ix, open } = useApp();
  const types = ['network', 'equipment', 'guest', 'service', 'unknown'] as const;
  return (
    <div className="topo-list">
      {types.map((t) => {
        const I = TYPE_ICON[t];
        const rows = ix.views.filter((v) => kindOf(v.e) === t);
        if (!rows.length) return null;
        return (
          <section key={t} className="card">
            <header className="card-head"><div className="card-titles"><h3 className="card-title"><I size={16} aria-hidden />{TYPE_PLURAL[t]}</h3></div></header>
            <ul className="tl-rows">
              {rows.map((v) => (
                <li key={v.e.id}>
                  <button type="button" className="mini-row" onClick={() => open({ kind: 'entity', id: v.e.id })}>
                    <span className="grow"><b className={t === 'service' || t === 'network' ? '' : 'mono'}>{v.e.name}</b>
                      <span className="muted small block">{v.e.role ?? ''}{v.parent ? ` on ${v.parent.name}` : ''}{v.links.length ? ` · linked to ${v.links.map((l) => l.name).join(', ')}` : ''}</span></span>
                    <CoverageMeter c={v.e.coverage} label={false} />
                    {v.level !== 'ok' && <StatusTag level={v.level}>{v.word}</StatusTag>}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}

export function TopologyPage() {
  const { isPhone, loading, ix } = useApp();
  const [services, setServices] = useState(true);
  const [view, setView] = useState<'map' | 'list'>(isPhone ? 'list' : 'map');
  const unknown = ix.views.filter((v) => v.e.opaque).length;
  return (
    <div className="topo-page">
      <PageHeader title="Topology" sub={`How the ${ix.views.length} known entities connect, from the internet inwards. ${unknown} sit on the map as unknown: opaque devices are shown, not guessed. Select a node for its details.`}>
        {view === 'map' && <Switch label="Show services" checked={services} onChange={(e) => setServices(e.currentTarget.checked)} />}
        <div className="seg seg-text" role="radiogroup" aria-label="View">
          <button type="button" role="radio" aria-checked={view === 'map'} className={view === 'map' ? 'on' : ''} onClick={() => setView('map')}><IconMap size={15} />Map</button>
          <button type="button" role="radio" aria-checked={view === 'list'} className={view === 'list' ? 'on' : ''} onClick={() => setView('list')}><IconList size={15} />List</button>
        </div>
      </PageHeader>
      {loading ? <section className="card"><div className="card-body"><Loading lines={1} h={400} /></div></section>
        : view === 'map' ? (
          <section className="card topo-card">
            <TopoMap showServices={services} vertical={isPhone} interactive />
            <Legend />
          </section>
        ) : <EntityList />}
    </div>
  );
}
