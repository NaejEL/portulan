import { createContext, useContext } from 'react';
import type { Data } from '../api/store';
import type { Index } from './model';
import type { PageId } from './router';

/** What a detail modal shows. One modal at a time; links inside it replace its subject. */
export type Detail =
  | { kind: 'entity'; id: string }
  | { kind: 'drift'; id: string }
  | { kind: 'freshness'; id: string }
  | { kind: 'source'; id: string };

export interface AppCtx {
  /** Always defined: empty lists while `loading`. */
  data: Data;
  ix: Index;
  /** The first data has not arrived: pages show skeletons. */
  loading: boolean;
  open: (d: Detail) => void;
  go: (page: PageId, params?: Record<string, string>) => void;
  isPhone: boolean;
  palette: string;
  setPalette: (id: string) => void;
}

export const Ctx = createContext<AppCtx>(null as unknown as AppCtx);
export const useApp = () => useContext(Ctx);
