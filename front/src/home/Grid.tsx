import { useState, type KeyboardEvent } from 'react';
import { Responsive, useContainerWidth, type LayoutItem, type ResponsiveLayouts } from 'react-grid-layout';
import { ActionIcon, Tooltip } from '@mantine/core';
import { IconGripVertical, IconX, IconArrowUp, IconArrowDown, IconSettings } from '@tabler/icons-react';
import { describe, TileSettings } from './config';
import { useApp } from '../app/context';
import { tileTitle } from './defs';
import { TileBody, TileBoundary } from './tiles';
import { BREAKPOINTS, COLS, nudge, readingOrder, swapInOrder, type Bp, type Item, type Section, type NudgeKey } from './layout';

const ROW = 32, GAP = 16;

function TileFrame({ item, editing, onRemove, onKey, stacked, onUp, onDown, onSettings }: {
  item: Item; editing: boolean; onRemove: () => void; onKey?: (k: NudgeKey, resize: boolean) => void;
  stacked: boolean; onUp?: () => void; onDown?: () => void; onSettings: () => void;
}) {
  const { data, ix } = useApp();
  const title = tileTitle(item.type, item.param, ix.byId.get(item.param ?? '')?.name);
  const sub = describe(item, data);
  const keys = (e: KeyboardEvent) => {
    if (!onKey || !['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key)) return;
    e.preventDefault(); onKey(e.key as NudgeKey, e.shiftKey);
  };
  return (
    <section className={`card tile ${editing ? 'tile-editing' : ''}`} aria-label={title} data-tile={item.type}>
      <header className="card-head">
        {editing && !stacked && (
          <Tooltip label="Drag to move · arrows move · Shift+arrows resize">
            <button type="button" className="grip tile-handle" aria-label={`Move ${title}. Arrow keys move, Shift and arrow keys resize`} onKeyDown={keys}>
              <IconGripVertical size={16} />
            </button>
          </Tooltip>
        )}
        <div className="card-titles">
          <h3 className={`card-title ${item.type === 'health' ? 'mono' : ''}`}>{title}{item.type === 'health' && <span className="card-title-kind">hardware</span>}</h3>
          <p className="card-sub">{sub}</p>
        </div>
        {editing && (
          <div className="card-actions">
            {stacked && <>
              <ActionIcon variant="default" size="sm" onClick={onUp} aria-label={`Move ${title} up`} disabled={!onUp}><IconArrowUp size={14} /></ActionIcon>
              <ActionIcon variant="default" size="sm" onClick={onDown} aria-label={`Move ${title} down`} disabled={!onDown}><IconArrowDown size={14} /></ActionIcon>
            </>}
            <Tooltip label="Choose what this tile shows">
              <ActionIcon variant="default" size="sm" onClick={onSettings} aria-label={`Settings of ${title}: choose what it shows`}><IconSettings size={14} /></ActionIcon>
            </Tooltip>
            <ActionIcon variant="default" size="sm" onClick={onRemove} aria-label={`Remove ${title}`}><IconX size={14} /></ActionIcon>
          </div>
        )}
      </header>
      <div className="card-body tile-body">
        <TileBoundary><TileBody it={item} /></TileBoundary>
      </div>
    </section>
  );
}

export function SectionGrid({ sec, editing, onChange, onRemoveTile }: {
  sec: Section; editing: boolean; onChange: (s: Section) => void; onRemoveTile: (i: string) => void;
}) {
  const { loading } = useApp();
  const { width, containerRef, mounted } = useContainerWidth();
  const [cfgFor, setCfgFor] = useState<string | null>(null);
  const cfgItem = sec.items.find((x) => x.i === cfgFor) ?? null;
  const settings = <TileSettings item={cfgItem} onClose={() => setCfgFor(null)}
    onChange={(it) => onChange({ ...sec, items: sec.items.map((x) => (x.i === it.i ? it : x)) })} />;
  const stacked = width > 0 && width < BREAKPOINTS.md;
  const bp: Bp = width >= BREAKPOINTS.lg ? 'lg' : 'md';

  if (mounted && stacked) {
    const order = readingOrder(sec);
    return (
      <div ref={containerRef} className="stacked">
        {order.map((it, k) => (
          <div key={it.i} className={`stack-item h-${it.type}`}>
            <TileFrame item={it} editing={editing} stacked onRemove={() => onRemoveTile(it.i)} onSettings={() => setCfgFor(it.i)}
              onUp={k > 0 ? () => onChange(swapInOrder(sec, it.i, -1)) : undefined}
              onDown={k < order.length - 1 ? () => onChange(swapInOrder(sec, it.i, 1)) : undefined} />
          </div>
        ))}
        {settings}
      </div>
    );
  }
  return (
    <div ref={containerRef}>
      {mounted && (
        <Responsive
          className={editing ? 'rgl editing' : 'rgl'}
          style={{ ['--col-w' as string]: `${(width - GAP * (COLS[bp] - 1)) / COLS[bp] + GAP}px`, ['--row-h' as string]: `${ROW + GAP}px` }}
          width={width}
          breakpoints={BREAKPOINTS}
          cols={COLS}
          layouts={sec.layouts as ResponsiveLayouts<Bp>}
          rowHeight={ROW}
          margin={[GAP, GAP]}
          containerPadding={[0, 0]}
          dragConfig={{ enabled: editing, handle: '.tile-handle' }}
          resizeConfig={{ enabled: editing, handles: ['se'] }}
          onLayoutChange={(_: unknown, all: ResponsiveLayouts<string>) => {
            if (loading) return;
            const next = { ...sec.layouts };
            for (const b of Object.keys(COLS) as Bp[]) if (all[b]) next[b] = all[b]!.map((l: LayoutItem) => ({ ...l }));
            if (JSON.stringify(next) !== JSON.stringify(sec.layouts)) onChange({ ...sec, layouts: next });
          }}
        >
          {sec.items.map((it) => (
            <div key={it.i}>
              <TileFrame item={it} editing={editing} stacked={false} onRemove={() => onRemoveTile(it.i)} onSettings={() => setCfgFor(it.i)}
                onKey={(k, resize) => onChange({ ...sec, layouts: { ...sec.layouts, [bp]: nudge(sec.layouts[bp], it.i, k, resize, COLS[bp]) } })} />
            </div>
          ))}
        </Responsive>
      )}
      {settings}
    </div>
  );
}
