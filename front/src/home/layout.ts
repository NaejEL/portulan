import { cloneLayout, moveElement, verticalCompactor, type LayoutItem, type Layout } from 'react-grid-layout';
import { api } from '../api/client';
import { TILE_DEFS, type TileType } from './defs';
import type { TileCfg } from './config';

export const BREAKPOINTS = { lg: 960, md: 560 } as const; // container widths; below md the section stacks
export const COLS = { lg: 12, md: 6 } as const;
export type Bp = keyof typeof COLS;

export interface Item { i: string; type: TileType; param?: string; cfg?: TileCfg }
export interface Section { id: string; title: string; collapsed: boolean; items: Item[]; layouts: Record<Bp, LayoutItem[]> }
/** The Home layout, with each tile's settings. Stored per user in the core (Q4, option a). */
export interface Saved { v: 1; sections: Section[] }

type Seed = [TileType, string | undefined, number, number, number, number];

const lim = (t: TileType, cols: number) => ({ minW: Math.min(cols, TILE_DEFS[t].minW), minH: TILE_DEFS[t].minH });

/** Flow-pack a 12-column layout into 6 columns, in reading order. */
function derive(items: Item[], lg: LayoutItem[]): LayoutItem[] {
  const order = [...lg].sort((a, b) => a.y - b.y || a.x - b.x);
  const out: LayoutItem[] = [];
  let x = 0, y = 0, rowH = 0;
  for (const l of order) {
    const it = items.find((i) => i.i === l.i); if (!it) continue;
    const w = Math.min(6, Math.max(3, Math.round(l.w / 2)));
    if (x + w > 6) { x = 0; y += rowH; rowH = 0; }
    out.push({ i: l.i, x, y, w, h: l.h, ...lim(it.type, 6) });
    x += w; rowH = Math.max(rowH, l.h);
  }
  return out;
}

/** The default Home (ADR 0020): "Observe" then "Know". `equipment` lists the equipment that get a hardware tile. */
export function defaultLayout(equipment: string[]): Saved {
  const hw: Seed[] = equipment.slice(0, 4).map((id, k) => ['health', id, k * 3, 9, 3, 11]);
  const seed: { id: string; title: string; tiles: Seed[] }[] = [
    { id: 'observe', title: 'Observe', tiles: [
      ['series', 'wan', 0, 0, 8, 9], ['freshness', undefined, 8, 0, 4, 9],
      ...hw,
      ['series', 'cpu', 0, hw.length ? 20 : 9, 12, 9],
    ] },
    { id: 'know', title: 'Know', tiles: [
      ['topology', undefined, 0, 0, 8, 9], ['sources', undefined, 8, 0, 4, 9],
      ['services', undefined, 0, 9, 4, 11], ['drift', undefined, 4, 9, 5, 11], ['inventory', undefined, 9, 9, 3, 11],
    ] },
  ];
  return { v: 1, sections: seed.map((s) => {
    const items: Item[] = s.tiles.map(([type, param]) => ({ i: `${s.id}-${type}${param ? '-' + param : ''}`, type, param }));
    const lg = s.tiles.map(([type, , x, y, w, h], k) => ({ i: items[k].i, x, y, w, h, ...lim(type, 12) }));
    return { id: s.id, title: s.title, collapsed: false, items, layouts: { lg, md: derive(items, lg) } };
  }) };
}

function valid(s: unknown): s is Saved {
  const x = s as Saved;
  return !!x && x.v === 1 && Array.isArray(x.sections)
    && x.sections.every((c) => Array.isArray(c.items) && c.items.every((i) => i.type in TILE_DEFS) && c.layouts && Array.isArray(c.layouts.lg) && Array.isArray(c.layouts.md));
}

/** The saved layout of this user, or null when there is none (or when it is not readable). */
export async function loadHome(): Promise<Saved | null> {
  const r = await api<{ layout: unknown }>('GET', '/api/v1/preferences/home');
  return valid(r.layout) ? r.layout : null;
}
export async function saveHome(s: Saved): Promise<void> {
  await api('PUT', '/api/v1/preferences/home', { layout: s });
}

export function addTile(sec: Section, type: TileType, param?: string): Section {
  const it: Item = { i: `${type}-${Date.now().toString(36)}${Math.floor(Math.random() * 36).toString(36)}`, type, param };
  const d = TILE_DEFS[type];
  const layouts = { ...sec.layouts };
  for (const bp of Object.keys(COLS) as Bp[]) {
    const cols = COLS[bp];
    const cur = sec.layouts[bp] ?? [];
    const bottom = cur.reduce((m, l) => Math.max(m, l.y + l.h), 0);
    const w = bp === 'lg' ? d.w : Math.min(6, Math.max(3, Math.round(d.w / 2)));
    layouts[bp] = [...cur, { i: it.i, x: 0, y: bottom, w, h: d.h, ...lim(type, cols) }];
  }
  return { ...sec, items: [...sec.items, it], layouts };
}

export function removeTile(sec: Section, i: string): Section {
  return { ...sec, items: sec.items.filter((x) => x.i !== i),
    layouts: { lg: sec.layouts.lg.filter((l) => l.i !== i), md: sec.layouts.md.filter((l) => l.i !== i) } };
}

/** Reading order for the stacked (phone) view. */
export function readingOrder(sec: Section): Item[] {
  const lg = sec.layouts.lg;
  const pos = (i: string) => lg.find((l) => l.i === i) ?? { x: 0, y: 1e9 };
  return [...sec.items].sort((a, b) => pos(a.i).y - pos(b.i).y || pos(a.i).x - pos(b.i).x);
}

/** Move a tile one step earlier/later in reading order (phone, keyboard): swap positions with its neighbour. */
export function swapInOrder(sec: Section, i: string, dir: -1 | 1): Section {
  const order = readingOrder(sec);
  const k = order.findIndex((x) => x.i === i);
  const j = k + dir;
  if (k < 0 || j < 0 || j >= order.length) return sec;
  const a = order[k].i, b = order[j].i;
  const swap = (l: LayoutItem[]) => {
    const la = l.find((x) => x.i === a)!, lb = l.find((x) => x.i === b)!;
    return l.map((x) => (x.i === a ? { ...x, x: lb.x, y: lb.y } : x.i === b ? { ...x, x: la.x, y: la.y } : x));
  };
  return { ...sec, layouts: { lg: [...verticalCompactor.compact(swap(sec.layouts.lg), 12)] as LayoutItem[], md: [...verticalCompactor.compact(swap(sec.layouts.md), 6)] as LayoutItem[] } };
}

export type NudgeKey = 'ArrowUp' | 'ArrowDown' | 'ArrowLeft' | 'ArrowRight';

/** Keyboard move / resize on top of react-grid-layout's own helpers. */
export function nudge(layout: Layout, i: string, key: NudgeKey, resize: boolean, cols: number): LayoutItem[] {
  const l = cloneLayout(layout) as LayoutItem[];
  const it = l.find((x) => x.i === i);
  if (!it) return l;
  if (resize) {
    if (key === 'ArrowRight') it.w = Math.min(cols - it.x, it.w + 1);
    if (key === 'ArrowLeft') it.w = Math.max(it.minW ?? 1, it.w - 1);
    if (key === 'ArrowDown') it.h = it.h + 1;
    if (key === 'ArrowUp') it.h = Math.max(it.minH ?? 1, it.h - 1);
    return [...verticalCompactor.compact(l, cols)] as LayoutItem[];
  }
  const overlapX = (o: LayoutItem) => o.i !== i && o.x < it.x + it.w && it.x < o.x + o.w;
  if (key === 'ArrowUp') {
    const above = l.filter((o) => overlapX(o) && o.y + o.h <= it.y).sort((a, b) => b.y + b.h - (a.y + a.h))[0];
    if (!above) return l;
    const top = above.y;
    for (const o of l) if (o !== it && overlapX(o) && o.y >= top) o.y += it.h;
    it.y = top;
    return [...verticalCompactor.compact(l, cols)] as LayoutItem[];
  }
  if (key === 'ArrowDown') {
    const below = l.filter((o) => overlapX(o) && o.y >= it.y + it.h).sort((a, b) => a.y - b.y)[0];
    if (!below) return l;
    it.y = below.y + 1;
    return [...verticalCompactor.compact(l, cols)] as LayoutItem[];
  }
  const x = key === 'ArrowLeft' ? Math.max(0, it.x - 1) : Math.min(cols - it.w, it.x + 1);
  const moved = moveElement(l, it, x, it.y, true, false, 'vertical', cols);
  return [...verticalCompactor.compact(moved, cols)] as LayoutItem[];
}
