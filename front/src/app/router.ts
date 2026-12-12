import { useEffect, useState, useCallback } from 'react';

/** Hash routing without a dependency: #/inventory?host=hv-1 (Q11: how the core serves files is undecided). */
export type PageId = 'home' | 'inventory' | 'topology' | 'versions' | 'sources' | 'settings';
export const PAGES: PageId[] = ['home', 'inventory', 'topology', 'versions', 'sources', 'settings'];

export interface Route { page: PageId; params: URLSearchParams }

function parse(): Route {
  const h = window.location.hash.replace(/^#\/?/, '');
  const [path, q] = h.split('?');
  const page = (PAGES as string[]).includes(path) ? (path as PageId) : 'home';
  return { page, params: new URLSearchParams(q ?? '') };
}

export function useRoute(): [Route, (page: PageId, params?: Record<string, string>) => void] {
  const [r, setR] = useState<Route>(parse);
  useEffect(() => {
    const on = () => setR(parse());
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  const go = useCallback((page: PageId, params?: Record<string, string>) => {
    const q = params && Object.keys(params).length ? '?' + new URLSearchParams(params).toString() : '';
    window.location.hash = `/${page}${q}`;
  }, []);
  return [r, go];
}
