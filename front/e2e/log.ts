import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** What every test observed, appended as JSON lines and read by the run-wide checks of the last spec file. */
export const LOG_FILE = path.join(os.tmpdir(), 'portulan-e2e-observed.jsonl');

export interface Observation { kind: 'origin' | 'request' | 'api' | 'csp' | 'frame' | 'page'; detail: string }

export function observe(o: Observation) {
  fs.appendFileSync(LOG_FILE, JSON.stringify(o) + '\n');
}

export function observed(): Observation[] {
  return fs.readFileSync(LOG_FILE, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l) as Observation);
}
