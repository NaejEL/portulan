/** The tile types, and the catalogue of tiles that can be added to Home. Sizes in grid units (12 columns, 32 px rows). */
export type TileType = 'health' | 'series' | 'freshness' | 'drift' | 'sources' | 'inventory' | 'topology' | 'services';

export interface TileDef { w: number; h: number; minW: number; minH: number }

export const TILE_DEFS: Record<TileType, TileDef> = {
  health: { w: 3, h: 11, minW: 3, minH: 5 },
  series: { w: 8, h: 9, minW: 4, minH: 7 },
  freshness: { w: 4, h: 9, minW: 3, minH: 7 },
  drift: { w: 5, h: 9, minW: 4, minH: 6 },
  sources: { w: 4, h: 9, minW: 3, minH: 6 },
  inventory: { w: 3, h: 9, minW: 3, minH: 7 },
  topology: { w: 12, h: 8, minW: 5, minH: 8 },
  services: { w: 4, h: 11, minW: 3, minH: 6 },
};

/** An entry of the "Add a tile" catalogue. WAN throughput and CPU by host are presets of the one time-series tile (Q10). */
export interface CatalogueTile {
  key: string;
  type: TileType;
  /** The preset or equipment parameter stored with the tile. */
  param?: string;
  title: string;
  sub: string;
  group: 'Observe' | 'Know';
  needsEquipment?: boolean;
}

export const CATALOGUE_TILES: CatalogueTile[] = [
  { key: 'health', type: 'health', title: 'Hardware health', sub: 'Memory, disk, CPU, temperature, SMART, and what runs on one equipment.', group: 'Observe', needsEquipment: true },
  { key: 'wan', type: 'series', param: 'wan', title: 'WAN throughput', sub: 'Inbound and outbound traffic on the firewall, every sample.', group: 'Observe' },
  { key: 'cpu', type: 'series', param: 'cpu', title: 'CPU by host', sub: 'Processor load per equipment; a gap means no data.', group: 'Observe' },
  { key: 'series', type: 'series', title: 'Time series', sub: 'Any measure the catalogue declares, for the entities you choose.', group: 'Observe' },
  { key: 'freshness', type: 'freshness', title: 'Software versions', sub: 'How far behind installed software is.', group: 'Observe' },
  { key: 'drift', type: 'drift', title: 'Drift', sub: 'Where what you declared and what is observed disagree.', group: 'Know' },
  { key: 'sources', type: 'sources', title: 'Sources', sub: 'Whether each module answers.', group: 'Know' },
  { key: 'inventory', type: 'inventory', title: 'Inventory', sub: 'What is known, and how well.', group: 'Know' },
  { key: 'topology', type: 'topology', title: 'Topology', sub: 'The network map. Select a node for its details.', group: 'Know' },
  { key: 'services', type: 'services', title: 'Services', sub: 'What runs where, by host, with its state.', group: 'Know' },
];

export const SERIES_PRESET_TITLE: Record<string, string> = { wan: 'WAN throughput', cpu: 'CPU by host' };

export function tileTitle(type: TileType, param?: string, name?: string): string {
  if (type === 'health') return name ?? param ?? 'Hardware';
  if (type === 'series') return (param && SERIES_PRESET_TITLE[param]) || 'Time series';
  return CATALOGUE_TILES.find((c) => c.type === type)?.title ?? type;
}
