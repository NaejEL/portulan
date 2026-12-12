import { expect, test } from 'vitest';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { COVERAGE_DEGREES, DISPLAY_STATES, ENTITY_TYPES, MAINTENANCE, SOFTWARE_LEVELS } from '../api/types';
import { STATE_RANK, COUNTED_STATES } from '../api/state';
import { PALETTES, contrast, surfaces, textTokens, type Mode } from '../app/palettes';

// Vitest runs from the front's directory; the repository's schemas and docs are copied next to it.
const front = process.cwd();
const repoFile = (...p: string[]) => join(front, '..', ...p);

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, out);
    else out.push(full);
  }
  return out;
}

const mockFiles = () => walk(join(front, 'mock')).filter((f) => /\.(mjs|json|js)$/.test(f));
const srcFiles = () => walk(join(front, 'src')).filter((f) => /\.(tsx?|css)$/.test(f));

test('wire_enums_match_core_schema', () => {
  const schema = JSON.parse(readFileSync(repoFile('schemas', 'collector-output.schema.json'), 'utf8')) as { $defs: Record<string, { enum: string[] }> };
  expect([...ENTITY_TYPES]).toEqual(schema.$defs.entity_type.enum);
  expect([...COVERAGE_DEGREES]).toEqual(schema.$defs.coverage.enum);
  expect([...SOFTWARE_LEVELS]).toEqual(schema.$defs.software_level.enum);
  expect([...MAINTENANCE]).toEqual(schema.$defs.maintenance.enum);
});

test('state_rank_matches_adr_0020', () => {
  const r = STATE_RANK;
  expect(r.unreachable).toBeLessThan(r.alert);
  expect(r.alert).toBeLessThan(r.warning);
  expect(r.warning).toBe(r.stale);
  expect(r.stale).toBeLessThan(r.unknown);
  expect(r.unknown).toBeLessThan(r.information);
  expect(r.information).toBeLessThan(r.nothing_to_report);
  expect(r.nothing_to_report).toBeLessThan(r.fine);
  expect(Object.keys(r).sort()).toEqual([...DISPLAY_STATES].sort());
  expect([...COUNTED_STATES].sort()).toEqual(['alert', 'stale', 'unreachable', 'warning']);
});

test('routes_doc_matches_mock', () => {
  const doc = readFileSync(repoFile('docs', 'api', 'core-http-api.md'), 'utf8');
  expect(doc.split('\n')[0]).toContain('Proposed');
  expect(doc.split('\n')[0]).toContain('not implemented by the core');
  const fromDoc = [...doc.matchAll(/^\| `(GET|POST|PUT|DELETE)` \| `([^`]+)` \|/gm)].map((m) => `${m[1]} ${m[2]}`).sort();
  const routes = JSON.parse(readFileSync(join(front, 'mock', 'routes.json'), 'utf8')) as { routes: { method: string; path: string }[] };
  const fromMock = routes.routes.map((r) => `${r.method} ${r.path}`).sort();
  expect(fromDoc.length).toBeGreaterThan(0);
  expect(fromDoc).toEqual(fromMock);
  for (const r of routes.routes) expect(r.path.startsWith('/api/v1/')).toBe(true);
});

const inRange4 = (ip: string) => /^(192\.0\.2|198\.51\.100|203\.0\.113)\.\d{1,3}$/.test(ip);
const reservedHost = (h: string) => /\.(example|test|invalid)$/.test(h) || h === 'example' || inRange4(h) || /^\[?2001:db8:/i.test(h);

test('mock_data_is_generic', () => {
  for (const f of mockFiles()) {
    const text = readFileSync(f, 'utf8');
    for (const m of text.matchAll(/\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b/g)) expect(inRange4(m[0]), `${f}: IPv4 ${m[0]}`).toBe(true);
    // An IPv6 literal has eight groups or a "::". Times such as 10:00:00 are not matched.
    const v6 = /\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b|\b(?:[0-9a-f]{1,4}:){1,7}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})?/gi;
    for (const m of text.matchAll(v6)) {
      expect(/^2001:db8:/i.test(m[0]), `${f}: IPv6 ${m[0]}`).toBe(true);
    }
    for (const m of text.matchAll(/\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\b/gi)) {
      expect(/^00[:-]00[:-]5e[:-]00[:-]53[:-][0-9a-f]{2}$/i.test(m[0]), `${f}: MAC ${m[0]}`).toBe(true);
    }
    // Host names: any name that ends in a real top-level domain is refused; the rest must be reserved.
    for (const m of text.matchAll(/\b([a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|net|org|io|dev|fr|de|uk|eu|info|local|lan|home|internal|corp|app|cloud))\b/gi)) {
      expect(reservedHost(m[1].toLowerCase()), `${f}: host ${m[1]}`).toBe(true);
    }
    for (const m of text.matchAll(/:\/\/([^\s/'"`:?#]+)/g)) {
      expect(reservedHost(m[1].toLowerCase()) || m[1] === 'localhost', `${f}: URL host ${m[1]}`).toBe(true);
    }
  }
});

test('no_external_url', () => {
  const scheme = /https?:\/\/([^\s/'"`:?#)\]]+)/g;
  let seen = 0;
  for (const f of [...srcFiles(), ...mockFiles()]) {
    const text = readFileSync(f, 'utf8');
    for (const m of text.matchAll(scheme)) {
      seen++;
      expect(reservedHost(m[1].toLowerCase()) || m[1] === 'localhost', `${f}: ${m[0]}`).toBe(true);
    }
  }
  expect(seen).toBeGreaterThan(0);
});

test('contrast_all_palettes', () => {
  let combos = 0;
  for (const p of PALETTES) {
    for (const mode of ['light', 'dark'] as Mode[]) {
      const t = p[mode];
      const s = surfaces(t);
      const text = textTokens(t, mode);
      for (const [tn, fg] of Object.entries(text)) {
        for (const [sn, bg] of Object.entries(s)) {
          expect(contrast(fg, bg), `${p.id} ${mode}: ${tn} on ${sn}`).toBeGreaterThanOrEqual(4.5);
        }
      }
      combos++;
    }
  }
  expect(combos).toBe(12);
});
