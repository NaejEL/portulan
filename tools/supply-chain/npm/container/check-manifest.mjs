// Static checks of the manifest, the lockfile and the documentation (AC1, AC2, AC8).
//   node check-manifest.mjs ac1|ac2doc|ac8     (the repository is mounted read-only at /repo)
import fs from 'node:fs';

const root = '/repo';
const read = (p) => fs.readFileSync(`${root}/${p}`, 'utf8');
const mode = process.argv[2];
const errors = [];
const pkg = JSON.parse(read('front/package.json'));
const lock = JSON.parse(read('front/package-lock.json'));
const direct = { ...(pkg.dependencies ?? {}), ...(pkg.devDependencies ?? {}) };

if (mode === 'ac1') {
  for (const [n, v] of Object.entries(direct)) if (!/^\d+\.\d+\.\d+$/.test(v)) errors.push(`${n}: version "${v}" is not exact`);
  if (pkg.private !== true) errors.push('package.json lacks "private": true');
  if (pkg.license !== 'AGPL-3.0-or-later') errors.push('package.json license is not AGPL-3.0-or-later');
  if (lock.lockfileVersion !== 3) errors.push('lockfileVersion is not 3');
  const bad = /^(file:|git|github:|http:|https?:\/\/.*\.git|link:)/;
  const badSpec = (s) => bad.test(s) || /^http/.test(s);
  for (const [k, e] of Object.entries(lock.packages ?? {})) {
    if (k === '') continue;
    if (!String(e.resolved ?? '').startsWith('https://registry.npmjs.org/')) errors.push(`${k}: resolved is "${e.resolved}"`);
    if (!String(e.integrity ?? '').startsWith('sha512-')) errors.push(`${k}: integrity is missing or not sha512`);
    if (e.link === true) errors.push(`${k}: link: true`);
    for (const f of ['dependencies', 'optionalDependencies', 'peerDependencies', 'devDependencies'])
      for (const [dn, ds] of Object.entries(e[f] ?? {})) if (badSpec(String(ds))) errors.push(`${k}: ${f} ${dn} uses "${ds}"`);
  }
  for (const [n, v] of Object.entries(direct)) if (badSpec(v)) errors.push(`${n}: spec "${v}"`);
} else if (mode === 'ac2doc') {
  const doc = read('docs/supply-chain-npm.md');
  const withScripts = Object.entries(lock.packages ?? {}).filter(([k, e]) => k && e.hasInstallScript).map(([k]) => k.replace(/^.*node_modules\//, ''));
  if (withScripts.length === 0) {
    if (!/no lockfile entry has `?hasInstallScript/i.test(doc)) errors.push('doc does not say that no entry has hasInstallScript');
  } else {
    for (const n of withScripts) if (!doc.includes(`\`${n}\``)) errors.push(`doc does not list ${n} (hasInstallScript: true)`);
  }
} else if (mode === 'ac8') {
  const doc = read('docs/supply-chain-npm.md');
  const sec = /## Direct dependencies\n([\s\S]*?)(\n## |$)/.exec(doc);
  if (!sec) errors.push('doc has no "## Direct dependencies" section');
  else {
    const rows = {};
    for (const line of sec[1].split('\n')) {
      const c = line.split('|').map((x) => x.trim().replace(/`/g, ''));
      if (c.length >= 5 && /^\d+\.\d+\.\d+$/.test(c[2])) rows[c[1]] = c[2];
    }
    for (const [n, v] of Object.entries(direct)) {
      if (!(n in rows)) errors.push(`${n} is in package.json but not in the table`);
      else if (rows[n] !== v) errors.push(`${n}: table ${rows[n]} != manifest ${v}`);
    }
    for (const n of Object.keys(rows)) if (!(n in direct)) errors.push(`${n} is in the table but not in package.json`);
  }
} else {
  errors.push(`unknown mode ${mode}`);
}
if (errors.length) { for (const e of errors) console.error(e); process.exit(1); }
console.log(`${mode}: ok`);
