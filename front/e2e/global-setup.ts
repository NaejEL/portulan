import fs from 'node:fs';
import { LOG_FILE } from './log';

// The run-wide observations (requests, origins, policy violations, frames) start empty.
export default function globalSetup() {
  fs.rmSync(LOG_FILE, { force: true });
  fs.writeFileSync(LOG_FILE, '');
}
