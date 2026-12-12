// npm audit on the lockfile of the current directory. Any advisory, of any severity,
// is a failure (exit 1) and names the package. An audit that cannot run is a failure
// too (exit 2): a missing answer is never "no advisory". Q19.
import { spawnSync } from 'node:child_process';

const r = spawnSync('npm', ['audit', '--json'], { encoding: 'utf8' });
let j;
try {
  j = JSON.parse(r.stdout);
} catch {
  console.error(`npm audit could not run: ${(r.stderr || r.stdout || 'no output').slice(0, 400)}`);
  process.exit(2);
}
if (j.error) {
  console.error(`npm audit could not run: ${j.error.summary ?? JSON.stringify(j.error)}`);
  process.exit(2);
}
const vulns = j.vulnerabilities ?? {};
const names = Object.keys(vulns);
const total = j.metadata?.vulnerabilities?.total ?? names.length;
if (names.length > 0 || total > 0) {
  for (const n of names) {
    const via = (vulns[n].via ?? []).map((x) => (typeof x === 'string' ? x : x.title ?? x.url ?? '')).filter(Boolean);
    console.error(`ADVISORY package=${n} severity=${vulns[n].severity} ${via.join('; ')}`);
  }
  console.error(`npm audit: ${names.length} package(s) with advisories`);
  process.exit(1);
}
console.log('npm audit: 0 advisories');
