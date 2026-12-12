import { useState } from 'react';
import { UnstyledButton, Collapse } from '@mantine/core';
import { IconChevronDown } from '@tabler/icons-react';
import { useApp, type Detail } from '../app/context';
import { isCounted } from '../api/state';
import type { AttentionItem } from '../api/types';
import { levelOf } from '../app/model';
import { StatusIcon, Loading } from '../ui/bits';

const KIND: Record<AttentionItem['kind'], string> = { source: 'Source', freshness: 'Version', drift: 'Drift', entity: 'Hardware', service: 'Service' };

function target(a: AttentionItem): Detail {
  if (a.kind === 'source') return { kind: 'source', id: a.ref };
  if (a.kind === 'freshness') return { kind: 'freshness', id: a.ref };
  if (a.kind === 'drift') return { kind: 'drift', id: a.ref };
  return { kind: 'entity', id: a.ref };
}

function Row({ a }: { a: AttentionItem }) {
  const { open } = useApp();
  return (
    <li>
      <UnstyledButton className={`att-row att-${levelOf(a.state)}`} onClick={() => open(target(a))}>
        <StatusIcon level={levelOf(a.state)} size={17} />
        <span className="att-text"><b>{a.title}</b><span className="muted">{a.detail}</span></span>
        <span className="att-kind">{KIND[a.kind]}</span>
      </UnstyledButton>
    </li>
  );
}

/**
 * First thing on Home, and not a tile: it has no handle, no gear and no remove control (AC23).
 * Never empty: a clean infrastructure says what is watched, and an empty one says nothing is watched yet (Q13).
 */
export function NeedsAttention({ compact = false }: { compact?: boolean }) {
  const { data, loading, go } = useApp();
  const [infoOpen, setInfoOpen] = useState(false);

  if (loading) return <section className="attention att-loading" aria-label="Needs attention"><div className="att-head"><Loading lines={2} h={22} /></div><div className="att-body"><Loading lines={5} /></div></section>;

  const counted = data.attention.filter((a) => isCounted(a.state));
  const infos = data.attention.filter((a) => !isCounted(a.state));
  const alerts = counted.filter((a) => a.state === 'alert' || a.state === 'unreachable').length;
  const warnings = counted.length - alerts;
  const tone = alerts ? 'alert' : warnings ? 'warn' : 'ok';
  const f = data.facts;
  const nothingWatched = f.sources_total === 0 && f.entities_watched === 0;
  const current = data.freshness.filter((x) => x.status === 'current' || x.status === 'newer_series').length;
  const newer = data.freshness.filter((x) => x.status === 'newer_series').length;
  const notComputed = data.freshness.filter((x) => x.status === 'lag_not_computed').length;

  return (
    <section className={`attention att-tone-${tone}`} aria-labelledby="att-title" data-attention>
      <div className="att-head">
        <div className="att-count">
          <StatusIcon level={tone} size={26} />
          <div>
            <h2 id="att-title">{counted.length
              ? <><span className="big-n" data-testid="attention-count">{counted.length}</span> need attention</>
              : nothingWatched ? 'Nothing is watched yet' : 'Nothing needs attention'}</h2>
            <p className="muted">{counted.length
              ? `${alerts} alert${alerts === 1 ? '' : 's'} or unreachable · ${warnings} warning${warnings === 1 ? '' : 's'} or stale. Select one for its details.`
              : nothingWatched ? 'No source is configured and no entity is known. Add a source to start.'
                : 'Every source answered, no drift between declared and observed, nothing behind on its series.'}</p>
            {nothingWatched && <button type="button" className="link-btn" onClick={() => go('sources')}>Go to Sources →</button>}
          </div>
        </div>
        <dl className="att-facts">
          <div><dt>Sources answering</dt><dd className={f.sources_answering < f.sources_total ? 'lv-frozen-txt' : ''}>{f.sources_answering} of {f.sources_total}</dd></div>
          <div><dt>Entities watched</dt><dd>{f.entities_watched}</dd></div>
          <div><dt>Versions tracked</dt><dd>{f.versions_tracked}</dd></div>
          <div><dt>Drift checks</dt><dd>{f.drift_open ? `${f.drift_open} open of ${f.drift_checks}` : f.drift_checks ? `${f.drift_checks}, all clear` : '0'}</dd></div>
        </dl>
      </div>
      {!compact && <div className="att-body">
        {counted.length > 0 && <ul className="att-list">{counted.map((a) => <Row key={a.id} a={a} />)}</ul>}
        {!counted.length && !nothingWatched && (
          <div className="att-healthy">
            <p><b>Still worth knowing:</b> {current} of {f.versions_tracked} versions are current on their series; {newer} have a newer series out while theirs is still maintained; {notComputed} cannot be compared because the latest version is not provided.</p>
            <p className="muted small">{f.entities_watched} entities on the map. <button type="button" className="link-btn inline" onClick={() => go('topology')}>Open the topology</button></p>
          </div>
        )}
        {infos.length > 0 && (
          <div className="att-info">
            <UnstyledButton className="att-info-toggle" onClick={() => setInfoOpen((o) => !o)} aria-expanded={infoOpen}>
              <StatusIcon level="info" size={15} />
              <span>For information, not counted ({infos.length})</span>
              <IconChevronDown size={15} className={infoOpen ? 'rot' : ''} aria-hidden />
            </UnstyledButton>
            <Collapse expanded={infoOpen}><ul className="att-list">{infos.map((a) => <Row key={a.id} a={a} />)}</ul></Collapse>
          </div>
        )}
      </div>}
    </section>
  );
}
