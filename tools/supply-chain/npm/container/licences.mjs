// Offline licence check of an installed node_modules directory against the ADR 0016
// allow-list, read from deny.toml.
//   node licences.mjs PACKAGES_DIR [--policy /policy/deny.toml]
// `A OR B` passes if one branch is allowed. `A AND B` passes only if every part is.
// A missing licence is refused. Exit 0 when every package passes, 1 otherwise.
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const dir = args[0];
const pi = args.indexOf('--policy');
const policyFile = pi >= 0 ? args[pi + 1] : '/policy/deny.toml';

const toml = fs.readFileSync(policyFile, 'utf8');
const block = /allow\s*=\s*\[([\s\S]*?)\]/.exec(toml.slice(toml.indexOf('[licenses]')));
if (!block) { console.error('no licence allow-list in the policy'); process.exit(2); }
const allowed = new Set([...block[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]));

function tokenize(s) {
  return s.match(/\(|\)|[^\s()]+/g) ?? [];
}
// grammar: or := and ('OR' and)* ; and := atom ('AND' atom)* ; atom := '(' or ')' | id ['WITH' exc]
function evaluate(expr) {
  const t = tokenize(expr);
  let i = 0;
  const peek = () => t[i];
  const orE = () => { let v = andE(); while (peek() === 'OR') { i++; const r = andE(); v = v || r; } return v; };
  const andE = () => { let v = atom(); while (peek() === 'AND') { i++; const r = atom(); v = v && r; } return v; };
  const atom = () => {
    const x = t[i++];
    if (x === undefined) throw new Error('unexpected end');
    if (x === '(') { const v = orE(); if (t[i++] !== ')') throw new Error('missing )'); return v; }
    if (x === 'OR' || x === 'AND' || x === ')' || x === 'WITH') throw new Error(`unexpected ${x}`);
    let id = x;
    if (peek() === 'WITH') { i++; id = `${x} WITH ${t[i++]}`; }
    return allowed.has(id);
  };
  const v = orE();
  if (i !== t.length) throw new Error('trailing tokens');
  return v;
}

function licenceOf(pkg) {
  if (typeof pkg.license === 'string') return pkg.license;
  if (pkg.license && typeof pkg.license.type === 'string') return pkg.license.type;
  if (Array.isArray(pkg.licenses) && pkg.licenses.length) {
    return pkg.licenses.map((l) => (typeof l === 'string' ? l : l.type)).filter(Boolean).map((l) => `(${l})`).join(' AND ') || null;
  }
  return null;
}

const found = [];
function scan(root) {
  for (const name of fs.readdirSync(root)) {
    if (name.startsWith('.')) continue;
    const p = path.join(root, name);
    if (!fs.statSync(p).isDirectory()) continue;
    if (name.startsWith('@')) { scan(p); continue; }
    const pj = path.join(p, 'package.json');
    if (fs.existsSync(pj)) {
      const pkg = JSON.parse(fs.readFileSync(pj, 'utf8'));
      found.push({ name: pkg.name ?? name, version: pkg.version ?? '?', licence: licenceOf(pkg) });
    }
    const nested = path.join(p, 'node_modules');
    if (fs.existsSync(nested)) scan(nested);
  }
}
scan(dir);

let bad = 0;
for (const f of found) {
  let ok = false;
  let why = '';
  if (!f.licence) why = 'no licence declared';
  else {
    try { ok = evaluate(f.licence); if (!ok) why = `licence not allowed: ${f.licence}`; } catch (e) { why = `licence expression not understood (${f.licence}): ${e.message}`; }
  }
  if (!ok) { bad++; console.error(`REFUSED ${f.name}@${f.version}: ${why}`); }
}
if (bad) { console.error(`licence check: ${bad} of ${found.length} package(s) refused`); process.exit(1); }
console.log(`licence check: PASS (${found.length} packages)`);
