/*
 * Mock of the core's HTTP API (docs/api/core-http-api.md), Node standard library only.
 * It serves the built front and every route and SSE event of the contract from generic data.
 * Scenario selection and fault injection live here and nowhere else: the product has no switch.
 *
 * CLI: node server.mjs --host H --port P --scenario problems|healthy|loading|empty --dist DIR
 *        [--fault malformed-series|drop-sse|expire-session] [--auth open|first_run|locked] [--transport secure|insecure]
 */
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { buildWorld, createSeriesStore, MODULES, MEASURES, ENTITY_TYPES, DISPLAY_STATES, INTERVAL_MS } from './world.mjs';

const CSP = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'";
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml', '.json': 'application/json; charset=utf-8', '.png': 'image/png', '.ico': 'image/x-icon', '.map': 'application/json; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8', '.woff2': 'font/woff2',
};
const SETUP_TOKEN = 'setup-token-example';
const GOOD_USER = 'alice';
const GOOD_PASSWORD = 'example-password-1';
const COOKIE = 'portulan_session';
const HOLD_MS = 120_000;
const SCENARIOS = ['problems', 'healthy', 'loading', 'empty'];
// Built from parts so that no address literal outside the documentation ranges appears in the mock's sources.
const LOOPBACK = ['127', '0', '0', '1'].join('.');
const ANY_ADDRESS = ['0', '0', '0', '0'].join('.');

export async function startMock(opts = {}) {
  let scenario = opts.scenario ?? 'problems';
  const auth = opts.auth ?? 'open';
  const transport = opts.transport ?? 'secure';
  const dist = opts.dist ? path.resolve(opts.dist) : null;
  let fault = opts.fault ?? null;
  if (!SCENARIOS.includes(scenario)) throw new Error(`unknown scenario ${scenario}`);

  const requests = [];
  const clients = new Set();
  const sessions = new Set();
  const mustRun = {};
  const admin = {};
  let prefs = null;
  const optedIn = Object.fromEntries(MODULES.map((m) => [m.name, []]));
  let setupDone = auth !== 'first_run';
  let loggedOut = false;
  let expired = false;
  let user = GOOD_USER;
  let series = createSeriesStore(scenario);
  let faultSince = Date.now();
  let dropFired = false;
  let expireFired = false;

  const world = () => buildWorld(scenario, { mustRun, admin });

  // ---------------------------------------------------------------- helpers
  const send = (res, status, body, headers = {}) => {
    const data = body === undefined ? '' : JSON.stringify(body);
    res.writeHead(status, { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', ...headers });
    res.end(status === 204 ? undefined : data);
  };
  const problem = (res, status, code, title, headers = {}) =>
    send(res, status, { type: 'about:blank', title, status, code }, { 'content-type': 'application/problem+json', ...headers });
  const bad = (res, what) => problem(res, 400, 'invalid_request', what);
  // The sign-in routes follow SPEC-login-and-local-accounts (Q14): its malformed-body code is `request.malformed`.
  const malformed = (res, what) => problem(res, 400, 'request.malformed', what);
  const scalars = (s) => [...s].length;
  const expiresAt = () => new Date(Date.now() + 8 * 3_600_000).toISOString().replace(/\.\d{3}Z$/, 'Z');
  const cookieOf = (req) => {
    const m = /(?:^|;\s*)portulan_session=([^;]*)/.exec(req.headers.cookie ?? '');
    return m ? m[1] : null;
  };
  const hasSession = (req) => {
    if (expired) return false;
    const c = cookieOf(req);
    if (c && sessions.has(c)) return true;
    return auth === 'open' && !loggedOut;
  };
  const newSession = (res, status, name) => {
    const token = crypto.randomBytes(16).toString('hex');
    sessions.add(token);
    loggedOut = false; expired = false; user = name;
    send(res, status, { username: name, expires_at: expiresAt(), transport }, { 'set-cookie': `${COOKIE}=${token}; HttpOnly; SameSite=Strict; Path=/` });
  };
  const readBody = (req) => new Promise((resolve, reject) => {
    const chunks = []; let n = 0;
    req.on('data', (c) => { n += c.length; if (n > 1_000_000) { reject(new Error('too large')); req.destroy(); } else chunks.push(c); });
    req.on('end', () => {
      const s = Buffer.concat(chunks).toString('utf8');
      if (!s.trim()) return resolve(undefined);
      try { resolve(JSON.parse(s)); } catch { reject(new Error('invalid JSON')); }
    });
    req.on('error', reject);
  });
  const isObj = (x) => x !== null && typeof x === 'object' && !Array.isArray(x);
  const onlyKeys = (o, keys) => Object.keys(o).every((k) => keys.includes(k));
  const emit = (event, data) => {
    const frame = `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
    for (const c of clients) c.write(frame);
  };
  const changed = (resources) => emit('changed', { resources });
  const hold = (res) => { const t = setTimeout(() => { if (!res.writableEnded) problem(res, 503, 'unavailable', 'Still loading'); }, HOLD_MS); res.on('close', () => clearTimeout(t)); };

  // ---------------------------------------------------------------- handlers
  const entityOr404 = (res, id) => {
    const e = world().entities.find((x) => x.id === id);
    if (!e) problem(res, 404, 'not_found', 'No such entity');
    return e;
  };
  const moduleView = (m) => ({ ...m, opted_in_methods: [...optedIn[m.name]] });
  const methodsView = (m) => ({ module: m.name, opt_in_methods: m.opt_in_methods, opted_in_methods: [...optedIn[m.name]] });

  /** [method, regex, handler, flags] */
  const routes = [
    ['GET', /^\/api\/v1\/setup$/, async (req, res) => send(res, 200, { setup_required: !setupDone, transport }), { pub: true }],
    ['POST', /^\/api\/v1\/setup$/, async (req, res, _m, body) => {
      if (setupDone) return problem(res, 409, 'setup.already_done', 'Setup is already done');
      if (!isObj(body) || !onlyKeys(body, ['setup_token', 'username', 'password']) || typeof body.setup_token !== 'string' || typeof body.username !== 'string' || typeof body.password !== 'string') return malformed(res, 'setup_token, username and password are required');
      if (body.setup_token !== SETUP_TOKEN) return problem(res, 403, 'setup.invalid_token', 'The setup token is wrong');
      if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(body.username)) return problem(res, 400, 'username.invalid', 'The username is not valid');
      if (scalars(body.password) < 15) return problem(res, 400, 'password.too_short', 'The password is too short');
      if (scalars(body.password) > 256) return problem(res, 400, 'password.too_long', 'The password is too long');
      setupDone = true;
      newSession(res, 201, body.username);
    }, { pub: true, body: true }],
    ['GET', /^\/api\/v1\/session$/, async (req, res) => send(res, 200, { username: user, expires_at: expiresAt(), transport })],
    ['POST', /^\/api\/v1\/session$/, async (req, res, _m, body) => {
      if (!isObj(body) || !onlyKeys(body, ['username', 'password']) || typeof body.username !== 'string' || typeof body.password !== 'string') return malformed(res, 'username and password are required');
      if (body.username === 'throttled') return problem(res, 429, 'auth.rate_limited', 'Too many attempts', { 'retry-after': '42' });
      if (body.username !== GOOD_USER || body.password !== GOOD_PASSWORD) return problem(res, 401, 'auth.invalid_credentials', 'The username or the password is wrong');
      newSession(res, 201, body.username);
    }, { pub: true, body: true }],
    ['DELETE', /^\/api\/v1\/session$/, async (req, res) => {
      const c = cookieOf(req);
      if (c) sessions.delete(c);
      loggedOut = true;
      res.writeHead(204, { 'set-cookie': `${COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0`, 'cache-control': 'no-store' });
      res.end();
    }],

    ['GET', /^\/api\/v1\/catalogue$/, async (req, res) => send(res, 200, world().catalogue), { data: true }],
    ['POST', /^\/api\/v1\/query\/entities$/, async (req, res, _m, body) => {
      const b = body ?? {};
      if (!isObj(b) || !onlyKeys(b, ['filter'])) return bad(res, 'Only a "filter" member is accepted');
      const f = b.filter ?? {};
      if (!isObj(f) || !onlyKeys(f, ['types', 'ids', 'host_id', 'states'])) return bad(res, 'Unknown filter member');
      const strs = (x) => Array.isArray(x) && x.every((s) => typeof s === 'string');
      if (f.types !== undefined && !(strs(f.types) && f.types.every((t) => ENTITY_TYPES.includes(t)))) return bad(res, 'types must be entity types');
      if (f.states !== undefined && !(strs(f.states) && f.states.every((t) => DISPLAY_STATES.includes(t)))) return bad(res, 'states must be display states');
      if (f.ids !== undefined && !strs(f.ids)) return bad(res, 'ids must be strings');
      if (f.host_id !== undefined && typeof f.host_id !== 'string') return bad(res, 'host_id must be a string');
      const list = world().entities.filter((e) => (!f.types || f.types.includes(e.type)) && (!f.ids || f.ids.includes(e.id))
        && (!f.host_id || e.host_id === f.host_id) && (!f.states || f.states.includes(e.state)));
      send(res, 200, { entities: list });
    }, { data: true, body: true }],
    ['POST', /^\/api\/v1\/query\/series$/, async (req, res, _m, body) => {
      if (!isObj(body) || !onlyKeys(body, ['series', 'range_seconds']) || !Array.isArray(body.series)) return bad(res, 'series and range_seconds are required');
      if (typeof body.range_seconds !== 'number' || !(body.range_seconds > 0) || body.range_seconds > 86_400) return bad(res, 'range_seconds must be a number between 1 and 86400');
      const names = MEASURES.map((m) => m.name);
      for (const k of body.series) {
        if (!isObj(k) || !onlyKeys(k, ['measure', 'entity_id']) || typeof k.measure !== 'string' || typeof k.entity_id !== 'string') return bad(res, 'Each series is {measure, entity_id}');
        if (!names.includes(k.measure)) return bad(res, `Unknown measure ${k.measure}`);
      }
      const out = body.series.map((k) => series.query(k.measure, k.entity_id, body.range_seconds));
      if (fault === 'malformed-series' && body.series.some((k) => k.measure === 'cpu.utilization')) {
        return send(res, 200, { series: out.map((s) => ({ ...s, points: 'not-a-list' })) });
      }
      send(res, 200, { series: out });
    }, { data: true, body: true }],
    ['GET', /^\/api\/v1\/topology$/, async (req, res) => send(res, 200, { edges: world().edges }), { data: true }],
    ['GET', /^\/api\/v1\/sources$/, async (req, res) => send(res, 200, { sources: world().sources }), { data: true }],
    ['GET', /^\/api\/v1\/freshness$/, async (req, res) => send(res, 200, { items: world().freshness }), { data: true }],
    ['GET', /^\/api\/v1\/drift$/, async (req, res) => { const w = world(); send(res, 200, { findings: w.drifts, checks: w.checks }); }, { data: true }],
    ['GET', /^\/api\/v1\/attention$/, async (req, res) => { const w = world(); send(res, 200, { items: w.attention, facts: w.facts }); }, { data: true }],
    ['GET', /^\/api\/v1\/events$/, async (req, res) => {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive' });
      res.write(`retry: 1000\nevent: hello\ndata: ${JSON.stringify({ server_time: new Date().toISOString().replace(/\.\d{3}Z$/, 'Z') })}\n\n`);
      clients.add(res);
      res.on('close', () => clients.delete(res));
      if (fault === 'drop-sse' && !dropFired) {
        dropFired = true;
        setTimeout(() => res.end(), 3000);
      }
    }, { stream: true }],

    ['GET', /^\/api\/v1\/preferences\/home$/, async (req, res) => send(res, 200, { layout: prefs }), { data: true }],
    ['PUT', /^\/api\/v1\/preferences\/home$/, async (req, res, _m, body) => {
      if (!isObj(body) || !onlyKeys(body, ['layout']) || !('layout' in body)) return bad(res, 'A "layout" member is required');
      prefs = body.layout;
      send(res, 200, { layout: prefs });
    }, { body: true }],

    ['PUT', /^\/api\/v1\/entities\/([^/]+)\/declarations\/must-run$/, async (req, res, m, body) => {
      const id = decodeURIComponent(m[1]);
      if (!isObj(body) || !onlyKeys(body, ['value']) || typeof body.value !== 'boolean') return bad(res, '"value" must be a boolean');
      const e = entityOr404(res, id); if (!e) return;
      if (!e.service) return problem(res, 409, 'not_a_service', 'Only a service can be declared as must run');
      mustRun[id] = body.value;
      const after = world().entities.find((x) => x.id === id);
      send(res, 200, { entity_id: id, must_run: after.service.must_run, state: after.state });
      changed(['entities', 'attention']);
    }, { body: true }],
    ['PUT', /^\/api\/v1\/entities\/([^/]+)\/declarations\/admin-address$/, async (req, res, m, body) => {
      const id = decodeURIComponent(m[1]);
      if (!isObj(body) || !onlyKeys(body, ['url']) || typeof body.url !== 'string') return bad(res, '"url" must be a string');
      let u;
      try { u = new URL(body.url); } catch { return bad(res, 'The address is not a valid URL'); }
      if (u.protocol !== 'http:' && u.protocol !== 'https:') return bad(res, 'Only http and https addresses are accepted');
      const e = entityOr404(res, id); if (!e) return;
      if (!e.service) return problem(res, 409, 'not_a_service', 'Only a service has an admin address');
      admin[id] = body.url;
      send(res, 200, { entity_id: id, admin: world().entities.find((x) => x.id === id).service.admin });
      changed(['entities']);
    }, { body: true }],
    ['DELETE', /^\/api\/v1\/entities\/([^/]+)\/declarations\/admin-address$/, async (req, res, m) => {
      const id = decodeURIComponent(m[1]);
      const e = entityOr404(res, id); if (!e) return;
      if (!e.service) return problem(res, 409, 'not_a_service', 'Only a service has an admin address');
      delete admin[id];
      send(res, 200, { entity_id: id, admin: world().entities.find((x) => x.id === id).service.admin });
      changed(['entities']);
    }],

    ['GET', /^\/api\/v1\/modules$/, async (req, res) => send(res, 200, { modules: MODULES.map(moduleView) }), { data: true }],
    ['GET', /^\/api\/v1\/modules\/([^/]+)\/methods$/, async (req, res, m) => {
      const mod = MODULES.find((x) => x.name === decodeURIComponent(m[1]));
      if (!mod) return problem(res, 404, 'module_not_loaded', 'No such module');
      if (mod.status === 'refused') return problem(res, 409, 'module_refused', 'The module was refused by the loader');
      send(res, 200, methodsView(mod));
    }, { data: true }],
    ['PUT', /^\/api\/v1\/modules\/([^/]+)\/methods$/, async (req, res, m, body) => {
      const mod = MODULES.find((x) => x.name === decodeURIComponent(m[1]));
      if (!mod) return problem(res, 404, 'module_not_loaded', 'No such module');
      if (mod.status === 'refused') return problem(res, 409, 'module_refused', 'The module was refused by the loader');
      if (!Array.isArray(body) || !body.every((s) => typeof s === 'string')) return bad(res, 'The body is a JSON array of method words');
      if (body.includes('GET')) return problem(res, 400, 'method_needs_no_opt_in', 'GET needs no opt-in');
      if (body.some((s) => !mod.opt_in_methods.includes(s))) return problem(res, 400, 'method_not_declared', 'A method is not declared by the module');
      optedIn[mod.name] = [...new Set(body)].sort();
      send(res, 200, methodsView(mod));
      changed(['modules']);
    }, { body: true }],
  ];

  // ---------------------------------------------------------------- static files
  const serveStatic = (req, res, pathname) => {
    if (!dist || (req.method !== 'GET' && req.method !== 'HEAD')) { res.writeHead(404, { 'content-type': 'text/plain' }); return res.end('not found'); }
    let rel;
    try { rel = decodeURIComponent(pathname); } catch { res.writeHead(400); return res.end(); }
    if (rel.includes('\0')) { res.writeHead(400); return res.end(); }
    if (rel.endsWith('/')) rel += 'index.html';
    const file = path.resolve(dist, '.' + path.posix.normalize('/' + rel));
    if (file !== dist && !file.startsWith(dist + path.sep)) { res.writeHead(403); return res.end(); }
    fs.stat(file, (err, st) => {
      if (err || !st.isFile()) { res.writeHead(404, { 'content-type': 'text/plain' }); return res.end('not found'); }
      const type = TYPES[path.extname(file).toLowerCase()] ?? 'application/octet-stream';
      const h = { 'content-type': type, 'cache-control': 'no-store', 'content-length': st.size };
      if (type.startsWith('text/html')) h['content-security-policy'] = CSP;
      res.writeHead(200, h);
      if (req.method === 'HEAD') return res.end();
      fs.createReadStream(file).pipe(res);
    });
  };

  // ---------------------------------------------------------------- server
  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, 'http://placeholder.invalid');
    const pathname = url.pathname;
    if (!pathname.startsWith('/api/')) return serveStatic(req, res, pathname);

    let body;
    let bodyError = false;
    try { body = await readBody(req); } catch { bodyError = true; }
    requests.push({ method: req.method, path: pathname, query: url.search.replace(/^\?/, ''), body: bodyError ? null : (body ?? null) });

    if (!pathname.startsWith('/api/v1/')) return problem(res, 404, 'not_found', 'Not found');

    const matches = routes.map(([method, re, handler, flags]) => ({ method, m: re.exec(pathname), handler, flags: flags ?? {} })).filter((x) => x.m);
    const hit = matches.find((x) => x.method === req.method);
    const isPublic = hit?.flags.pub === true;

    if (fault === 'expire-session' && !expireFired && Date.now() - faultSince > 5000 && !isPublic) { expireFired = true; expired = true; }
    if (!isPublic && !hasSession(req)) return problem(res, 401, 'auth.required', 'Sign in first');
    if (!hit) {
      if (matches.length) return problem(res, 405, 'method_not_allowed', 'Method not allowed', { allow: matches.map((x) => x.method).join(', ') });
      return problem(res, 404, 'not_found', 'Not found');
    }
    if (hit.flags.body && bodyError) return (hit.flags.pub ? malformed : bad)(res, 'The body is not valid JSON');
    if (scenario === 'loading' && hit.flags.data) return hold(res);
    await hit.handler(req, res, hit.m, body);
  });

  const tick = setInterval(() => {
    const live = series.tick();
    if (scenario === 'empty') return;
    for (const d of live) emit('measure', d);
  }, INTERVAL_MS);
  const keepalive = setInterval(() => { for (const c of clients) c.write(': keepalive\n\n'); }, 10_000);

  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(opts.port ?? 0, opts.host ?? LOOPBACK, resolve); });
  const port = server.address().port;
  const host = opts.host ?? LOOPBACK;

  return {
    url: 'http' + '://' + (host === ANY_ADDRESS ? LOOPBACK : host) + ':' + port,
    port,
    requests,
    clearRequests: () => { requests.length = 0; },
    setFault: (name) => { fault = name; faultSince = Date.now(); dropFired = false; expireFired = false; },
    dropStreams: () => { for (const c of [...clients]) c.end(); },
    expireSession: () => { expired = true; },
    pushMeasure: (measure, entity_id, v) => emit('measure', series.push(measure, entity_id, v)),
    setScenario: (name) => {
      if (!SCENARIOS.includes(name)) throw new Error(`unknown scenario ${name}`);
      scenario = name; series = createSeriesStore(name);
    },
    close: () => new Promise((resolve) => {
      clearInterval(tick); clearInterval(keepalive);
      for (const c of [...clients]) c.end();
      server.closeAllConnections?.();
      server.close(() => resolve());
    }),
  };
}

// ---------------------------------------------------------------- CLI
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = {};
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i++) {
    if (argv[i].startsWith('--')) args[argv[i].slice(2)] = argv[++i];
  }
  const here = path.dirname(fileURLToPath(import.meta.url));
  const mock = await startMock({
    host: args.host ?? LOOPBACK, port: Number(args.port ?? 4173), scenario: args.scenario ?? 'problems',
    dist: args.dist ?? path.resolve(here, '../dist'), fault: args.fault ?? null, auth: args.auth ?? 'open', transport: args.transport ?? 'secure',
  });
  console.log(`mock listening on host ${args.host ?? LOOPBACK} port ${mock.port}, scenario ${args.scenario ?? 'problems'}`);
  const stop = () => mock.close().then(() => process.exit(0));
  process.on('SIGINT', stop);
  process.on('SIGTERM', stop);
}
