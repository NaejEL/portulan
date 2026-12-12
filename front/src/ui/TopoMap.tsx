import { memo, useEffect, useMemo, useRef } from 'react';
import {
  ReactFlow, ReactFlowProvider, Handle, Position, useReactFlow, Controls, Background, BackgroundVariant,
  type Node, type Edge as FlowEdge, type NodeProps,
} from '@xyflow/react';
import { useElementSize } from '@mantine/hooks';
import { useApp } from '../app/context';
import { coverageDegree } from '../api/format';
import type { Entity, Edge } from '../api/types';
import type { EntityView, Level } from '../app/model';
import { iconOf, kindOf } from './icons';
import { StatusIcon, TYPE_WORD } from './bits';

type D = { v: EntityView; vertical: boolean; compact: boolean; onOpen: (id: string) => void };
const NW = 150, NH = 52, CNW = 124, CNH = 42;

/**
 * Automatic layered layout (no dependency): depth from the outside world inwards, then each
 * node placed at the mean position of its predecessors, pushed apart to avoid overlap.
 */
function layout(entities: Entity[], allEdges: Edge[], showServices: boolean, vertical: boolean, compact: boolean, hide: string[]) {
  const hidden = (e: Entity) => (e.type === 'service' && !showServices) || (e.opaque ? hide.includes('unknown') : hide.includes(e.type));
  const nodes = entities.filter((n) => !hidden(n));
  const ids = new Set(nodes.map((n) => n.id));
  // A hidden layer is contracted: its neighbours are joined directly, so the map stays connected.
  let all = allEdges.map((e) => ({ ...e }));
  for (const h of entities.filter((n) => !ids.has(n.id))) {
    const ins = all.filter((e) => e.target === h.id), outs = all.filter((e) => e.source === h.id);
    all = all.filter((e) => e.source !== h.id && e.target !== h.id);
    for (const a of ins) for (const b of outs) all.push({ ...b, id: `${a.id}~${b.id}`, source: a.source });
  }
  const seen = new Set<string>();
  const edges = all.filter((e) => ids.has(e.source) && ids.has(e.target) && !seen.has(e.source + '>' + e.target) && seen.add(e.source + '>' + e.target));
  const preds = new Map<string, string[]>();
  for (const e of edges) preds.set(e.target, [...(preds.get(e.target) ?? []), e.source]);
  const depth = new Map<string, number>();
  const roots = nodes.filter((n) => !preds.has(n.id)).map((n) => n.id);
  const q = roots.map((r) => { depth.set(r, 0); return r; });
  while (q.length) {
    const c = q.shift()!;
    for (const e of edges) if (e.source === c && !depth.has(e.target)) { depth.set(e.target, depth.get(c)! + 1); q.push(e.target); }
  }
  for (const n of nodes) if (!depth.has(n.id)) depth.set(n.id, 0);
  const w = compact ? CNW : NW, h = compact ? CNH : NH;
  const along = vertical ? h + 46 : w + (compact ? 30 : 38); // between layers
  const across = vertical ? w + 12 : h + (compact ? 10 : 16); // between siblings
  const pos = new Map<string, number>();
  const maxD = Math.max(0, ...depth.values());
  for (let d = 0; d <= maxD; d++) {
    const layer = nodes.filter((n) => depth.get(n.id) === d).map((n) => {
      const p = (preds.get(n.id) ?? []).filter((x) => pos.has(x));
      return { id: n.id, want: p.length ? p.reduce((a, x) => a + pos.get(x)!, 0) / p.length : 0 };
    });
    layer.sort((a, b) => a.want - b.want);
    const placed: number[] = [];
    layer.forEach((it, k) => { placed[k] = k === 0 ? it.want : Math.max(it.want, placed[k - 1] + across); });
    const shift = (layer.reduce((a, x) => a + x.want, 0) - placed.reduce((a, x) => a + x, 0)) / Math.max(1, layer.length);
    layer.forEach((it, k) => pos.set(it.id, placed[k] + shift));
  }
  return { nodes, edges, depth, pos, along, w, h };
}

const TopoNodeView = memo(function TopoNodeView({ data }: NodeProps<Node<D>>) {
  const { v, vertical, compact, onOpen } = data;
  const e = v.e;
  const I = iconOf(e);
  const kind = kindOf(e);
  const level: Level = v.level;
  const warn = level !== 'ok' && level !== 'quiet' && level !== 'info';
  return (
    <>
      <Handle type="target" position={vertical ? Position.Top : Position.Left} isConnectable={false} />
      <button type="button" className={`tn tn-${kind} tn-lv-${level} ${compact ? 'tn-compact' : ''}`}
        style={{ width: compact ? CNW : NW, height: compact ? CNH : NH }}
        onClick={() => onOpen(e.id)}
        aria-label={`${e.name}, ${TYPE_WORD[kind]}${e.role ? ', ' + e.role : ''}${warn ? ', ' + v.word : ''}. Open details`}>
        <span className="tn-top">
          <I size={compact ? 13 : 15} stroke={1.8} aria-hidden />
          <span className="tn-kind">{kind === 'unknown' ? 'unknown' : e.role ?? TYPE_WORD[kind].toLowerCase()}</span>
          {warn && <StatusIcon level={level} size={compact ? 13 : 15} />}
        </span>
        <span className={`tn-label ${kind === 'service' || kind === 'network' ? '' : 'mono'}`}>{e.name}</span>
        {!compact && (
          <span className="tn-cov" aria-hidden title={`coverage ${coverageDegree(e.coverage)}/4`}>
            {[1, 2, 3, 4].map((i) => <i key={i} className={i <= coverageDegree(e.coverage) ? 'on' : ''} />)}
          </span>
        )}
      </button>
      <Handle type="source" position={vertical ? Position.Bottom : Position.Right} isConnectable={false} />
    </>
  );
});

const nodeTypes = { e: TopoNodeView };

function Canvas({ showServices, vertical, compact, interactive, hide }: { showServices: boolean; vertical: boolean; compact: boolean; interactive: boolean; hide: string[] }) {
  const { data, ix, open } = useApp();
  const { ref, width, height } = useElementSize();
  const rf = useReactFlow();
  // The layout depends on the content, not on object identity: a refresh with the same content must not move the map.
  const sig = [
    data.entities.map((e) => `${e.id}:${e.state}:${e.name}`).join(','),
    data.edges.map((e) => `${e.source}>${e.target}`).join(','),
    showServices, vertical, compact, hide.join(),
  ].join('|');
  const { nodes, edges, bounds } = useMemo(() => {
    const L = layout(data.entities, data.edges, showServices, vertical, compact, hide);
    const onOpen = (id: string) => open({ kind: 'entity', id });
    const nodes: Node<D>[] = L.nodes.map((n) => {
      const a = L.depth.get(n.id)! * L.along, c = L.pos.get(n.id)!;
      return {
        id: n.id, type: 'e', position: vertical ? { x: c, y: a } : { x: a, y: c }, draggable: false, selectable: false,
        data: { v: ix.viewOf(n.id)!, vertical, compact, onOpen },
        width: L.w, height: L.h, style: { pointerEvents: 'all' },
      };
    });
    const edges: FlowEdge[] = L.edges.map((e) => ({
      id: e.id, source: e.source, target: e.target, type: 'step', focusable: false, selectable: false,
      className: `te te-${e.kind}`,
    }));
    const xs = nodes.map((n) => n.position.x), ys = nodes.map((n) => n.position.y);
    const bounds = nodes.length
      ? { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) + L.w - Math.min(...xs), h: Math.max(...ys) + L.h - Math.min(...ys) }
      : { x: 0, y: 0, w: 1, h: 1 };
    return { nodes, edges, bounds };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sig]);
  const fittedFor = useRef('');
  useEffect(() => {
    if (!width || !height || fittedFor.current === sig) return;
    fittedFor.current = sig;
    // Fit by hand from the known layout bounds: deterministic, with a real margin. Done once per layout, so that
    // opening and closing a modal (or a refresh with the same content) never moves the map.
    const fit = () => {
      const pad = compact ? 12 : 28;
      const fitZoom = Math.min((width - 2 * pad) / bounds.w, (height - 2 * pad) / bounds.h, 1.15);
      // phone map: keep labels readable (the list view is the default there); start at the top, pan for the rest
      const zoom = vertical && !compact ? Math.max(fitZoom, 0.62) : fitZoom;
      const y = zoom > fitZoom ? pad - bounds.y * zoom : (height - bounds.h * zoom) / 2 - bounds.y * zoom;
      void rf.setViewport({ x: (width - bounds.w * zoom) / 2 - bounds.x * zoom, y, zoom });
    };
    fit();
  }, [width, height, rf, bounds, compact, vertical, sig]);
  return (
    <div ref={ref} className="topo-canvas">
      <ReactFlow
        nodes={nodes} edges={edges} nodeTypes={nodeTypes}
        nodesDraggable={false} nodesConnectable={false} nodesFocusable={false} edgesFocusable={false} elementsSelectable={false}
        zoomOnScroll={false} zoomOnPinch={interactive} panOnDrag={interactive} preventScrolling={false}
        zoomOnDoubleClick={false} minZoom={0.25} maxZoom={2}
        style={{ background: 'transparent' }}
      >
        {interactive && <Background variant={BackgroundVariant.Dots} gap={20} size={1} color="var(--line)" />}
        {interactive && <Controls showInteractive={false} position="bottom-left" />}
      </ReactFlow>
    </div>
  );
}

export function TopoMap(p: { showServices?: boolean; vertical?: boolean; compact?: boolean; interactive?: boolean; hide?: string[] }) {
  return (
    <ReactFlowProvider>
      <Canvas showServices={p.showServices ?? true} vertical={!!p.vertical} compact={!!p.compact} interactive={!!p.interactive} hide={p.hide ?? []} />
    </ReactFlowProvider>
  );
}
