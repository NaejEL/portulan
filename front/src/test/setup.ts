// jsdom has no matchMedia, ResizeObserver or scrollIntoView: Mantine and the grid need them.
if (typeof window !== 'undefined') {
  if (!window.matchMedia) {
    window.matchMedia = ((query: string) => ({
      matches: false, media: query, onchange: null,
      addListener: () => undefined, removeListener: () => undefined,
      addEventListener: () => undefined, removeEventListener: () => undefined, dispatchEvent: () => false,
    })) as unknown as typeof window.matchMedia;
  }
  if (!('ResizeObserver' in window)) {
    class RO { observe() { /* none */ } unobserve() { /* none */ } disconnect() { /* none */ } }
    (window as unknown as { ResizeObserver: typeof RO }).ResizeObserver = RO;
    (globalThis as unknown as { ResizeObserver: typeof RO }).ResizeObserver = RO;
  }
  Element.prototype.scrollIntoView = Element.prototype.scrollIntoView ?? (() => undefined);
}
