import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';

// Relative base: the built files work from any path the core chooses to serve them from (Q11).
export default defineConfig({
  base: './',
  // The sources are mounted read-only in the build container: the cache goes to a scratch directory.
  cacheDir: '/tmp/portulan-vite',
  plugins: [react()],
  build: { sourcemap: false, chunkSizeWarningLimit: 2000 },
  test: {
    environment: 'jsdom',
    setupFiles: ['src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    css: false,
  },
});
