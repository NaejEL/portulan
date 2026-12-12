import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { observed } from './log';

// These checks look at everything the earlier tests of this run did. This file sorts last.

const routes = JSON.parse(fs.readFileSync(path.join(process.cwd(), 'mock', 'routes.json'), 'utf8')) as { routes: { method: string; path: string }[] };
const templates = routes.routes.map((r) => ({ method: r.method, re: new RegExp(`^${r.path.replace(/\{[^}]+\}/g, '[^/]+')}$`) }));

test('only_same_origin_requests', () => {
  const log = observed();
  const origins = new Set(log.filter((o) => o.kind === 'origin').map((o) => o.detail));
  const requests = log.filter((o) => o.kind === 'request');
  expect(origins.size).toBeGreaterThan(0);
  expect(requests.length).toBeGreaterThan(50);
  const foreign = requests.filter((r) => !origins.has(new URL(r.detail).origin)).map((r) => r.detail);
  expect(foreign).toEqual([]);
});

test('no_csp_violation', () => {
  const log = observed();
  // The run did load pages with the policy in force.
  expect(log.filter((o) => o.kind === 'request').length).toBeGreaterThan(50);
  expect(log.filter((o) => o.kind === 'csp').map((o) => o.detail)).toEqual([]);
});

test('no_frame_observed_in_the_run', () => {
  const log = observed();
  // What the run covered: every page of the front, and modals (the fixture records each address and the first modal of each page load).
  const pages = new Set(log.filter((o) => o.kind === 'page').map((o) => o.detail));
  for (const p of ['#/home', '#/inventory', '#/topology', '#/versions', '#/sources', '#/settings', 'dialog']) expect(pages.has(p), `the run visited ${p}`).toBe(true);
  // Every change of the document of every page and modal the run showed was looked at for a frame.
  expect(log.filter((o) => o.kind === 'frame').map((o) => o.detail)).toEqual([]);
});

test('every_request_is_documented', () => {
  const api = observed().filter((o) => o.kind === 'api').map((o) => o.detail);
  expect(api.length).toBeGreaterThan(50);
  const unknown = api.filter((line) => {
    const [method, p] = line.split(' ');
    return !templates.some((t) => t.method === method && t.re.test(p));
  });
  expect([...new Set(unknown)]).toEqual([]);
});
