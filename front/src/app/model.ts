import { useMemo } from 'react';
import type { Data } from '../api/store';
import { EMPTY_DATA } from '../api/store';
import { STATE_WORD } from '../api/state';
import type { DisplayState, Drift, Entity, Freshness, ServiceFacts, Source } from '../api/types';

/** The visual level of a display state. Every level is shown as a colour, an icon and a word. */
export type Level = 'alert' | 'warn' | 'info' | 'ok' | 'frozen' | 'unknown' | 'quiet' | 'stale';

export const LEVEL_OF_STATE: Record<DisplayState, Level> = {
  unreachable: 'frozen', alert: 'alert', warning: 'warn', stale: 'stale', unknown: 'unknown',
  information: 'info', nothing_to_report: 'quiet', fine: 'ok',
};
export const levelOf = (s: DisplayState): Level => LEVEL_OF_STATE[s];

export interface EntityView {
  e: Entity;
  parent: Entity | undefined;
  children: Entity[];
  links: Entity[];
  sources: Source[];
  drifts: Drift[];
  freshness: Freshness[];
  level: Level;
  /** The word of the state: "stopped" for a stopped service, otherwise the generic word. */
  word: string;
  svc: ServiceFacts | null;
}

export interface Index {
  data: Data;
  byId: Map<string, Entity>;
  views: EntityView[];
  viewOf: (id: string) => EntityView | undefined;
}

/** Build the entity views once per data change. */
export function buildIndex(data: Data): Index {
  const byId = new Map(data.entities.map((e) => [e.id, e]));
  const srcById = new Map(data.sources.map((s) => [s.id, s]));
  const views = data.entities.map((e): EntityView => ({
    e,
    parent: e.parent_id ? byId.get(e.parent_id) : undefined,
    children: data.entities.filter((c) => c.parent_id === e.id),
    links: e.link_ids.map((id) => byId.get(id)).filter((x): x is Entity => !!x),
    sources: e.source_ids.map((id) => srcById.get(id)).filter((x): x is Source => !!x),
    drifts: data.drifts.filter((d) => d.entity_id === e.id),
    freshness: data.freshness.filter((f) => f.entity_id === e.id),
    level: levelOf(e.state),
    word: e.state_word ?? STATE_WORD[e.state],
    svc: e.service,
  }));
  const byView = new Map(views.map((v) => [v.e.id, v]));
  return { data, byId, views, viewOf: (id) => byView.get(id) };
}

export function useIndex(data: Data | null): Index {
  return useMemo(() => buildIndex(data ?? EMPTY_DATA), [data]);
}

/** What runs on an equipment: its guests (each with its services) and the services that run on it directly. */
export interface RunsGroup { guest?: EntityView; services: EntityView[] }
export function runsOn(ix: Index, id: string): RunsGroup[] {
  const kids = ix.views.filter((v) => v.e.parent_id === id);
  const direct = kids.filter((v) => v.e.type === 'service');
  const groups: RunsGroup[] = direct.length ? [{ services: direct }] : [];
  for (const g of kids.filter((v) => v.e.type === 'guest')) {
    groups.push({ guest: g, services: ix.views.filter((v) => v.e.parent_id === g.e.id && v.e.type === 'service') });
  }
  return groups;
}

/** Level of a service's run state: the state the API supplies (ADR 0020, Q6), shown as is. */
export function runLevel(v: EntityView): Level {
  if (v.level === 'frozen') return 'frozen';
  if (!v.svc) return 'ok';
  return levelOf(v.svc.run_display_state);
}

export const isUnknownDevice = (e: Entity) => e.opaque;
