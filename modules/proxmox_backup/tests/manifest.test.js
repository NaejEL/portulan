// Tests of the manifest of proxmox_backup: what it declares, what it touches, and what its
// typed parameters refuse.

const P = "/api2/json";
const NODE = "^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$";
const STORE = "^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$";
const NS = "^[A-Za-z0-9][A-Za-z0-9_-]{0,31}(/[A-Za-z0-9][A-Za-z0-9_-]{0,31}){0,6}$";
const PACKAGE = "^[a-z0-9][a-z0-9+.-]{1,63}$";
const node = { name: "node", type: "string", pattern: NODE };
const store = { name: "store", type: "string", pattern: STORE };

// name, path, interval (null: request_only), parameters
const COLLECTIONS = [
  ["node_status", "/nodes/{node}/status", "60s", [node]],
  ["identity", "/nodes/{node}/identity", "15min", [node]],
  ["services", "/nodes/{node}/services", "5min", [node]],
  ["disks", "/nodes/{node}/disks/list", "6h", [node]],
  ["apt_state", "/nodes/{node}/apt/versions", "6h", [node]],
  ["datastores", "/config/datastore", "15min", []],
  ["groups", "/config/datastore", "1h", []],
  ["disks_zfs", "/nodes/{node}/disks/zfs", null, [node]],
  ["apt_update", "/nodes/{node}/apt/update", null, [node]],
  ["apt_repositories", "/nodes/{node}/apt/repositories", null, [node]],
  ["apt_history", "/nodes/{node}/apt/history", null, [node]],
  ["apt_installed_changelog", "/nodes/{node}/apt/installed-changelog?name={package}", null, [node, { name: "package", type: "string", pattern: PACKAGE }]],
  ["apt_update_tasks", "/nodes/{node}/tasks?typefilter=aptupdate&limit=5", null, [node]],
  ["datastore_usage", "/status/datastore-usage", null, []],
  ["gc_status", "/admin/gc", null, []],
  ["permissions", "/access/permissions", null, []],
  ["namespaces", "/admin/datastore/{store}/namespace", null, [store]],
  ["groups_root", "/admin/datastore/{store}/groups", null, [store]],
  ["groups_in_namespace", "/admin/datastore/{store}/groups?ns={ns}", null, [store, { name: "ns", type: "string", pattern: NS }]]
];

const NEVER = ["apt/changelog", "apt/update-changelogs", "download", "catalog", "pxar-file-download", "/reader", "/backup/"];

const unique = (m, kind) => Array.from(new Set([].concat(...m.collections.map((c) => ((c.returns || {})[kind] || []).map((x) => (typeof x === "string" ? x : x.name)))))).sort();

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "proxmox_backup", "name");
  t.equal(m.coverage, { equipment: "module_in_read", service: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, path, interval, parameters]) => {
    const c = m.collections.find((x) => x.name === name);
    t.equal(c.request, { http: { method: "GET", path: P + path } }, name + ": request");
    t.equal(c.capability, "http", name + ": capability");
    t.equal(c.extract, "whole", name + ": extractor");
    t.equal(c.decode, "json", name + ": decode");
    t.equal(c.parameters || [], parameters, name + ": parameters");
    if (interval === null) {
      t.equal(c.request_only, true, name + ": request_only");
      t.assert(c.interval === undefined, name + ": no interval");
    } else {
      t.assert(c.request_only === undefined, name + ": scheduled");
      t.equal(c.interval, interval, name + ": interval");
    }
  });
});

test("manifest_requests_are_get_only", (t) => {
  const m = t.manifest();
  m.collections.forEach((c) => {
    t.equal(c.request.http.method, "GET", c.name + ": method");
    NEVER.forEach((word) => t.assert(!c.request.http.path.includes(word), c.name + " reaches " + word));
  });
  t.assert(m.touches.http.length > 0, "touches.http is not empty");
  m.touches.http.forEach((h) => {
    t.equal(h.method, "GET", h.path + ": method");
    NEVER.forEach((word) => t.assert(!h.path.includes(word), h.path + " reaches " + word));
  });
});

test("params_reject_hostile_values", (t) => {
  const m = t.manifest();
  const patterns = new Map();
  m.collections.forEach((c) => (c.parameters || []).forEach((p) => {
    if (p.type === "string") patterns.set(p.name, p.pattern);
  }));
  t.equal(Array.from(patterns.keys()).sort(), ["node", "ns", "package", "store"], "the string parameters");
  const refused = ["../x", "%2e%2e", "a;b", "", "a".repeat(300)];
  patterns.forEach((pattern, name) => {
    const re = new RegExp(pattern, "u");
    refused.forEach((value) => t.assert(!re.test(value), name + " accepts " + JSON.stringify(value.slice(0, 20))));
    if (name !== "ns") t.assert(!re.test("a/b"), name + " accepts a/b");
  });
  const ns = new RegExp(patterns.get("ns"), "u");
  t.assert(ns.test("a/b"), "ns accepts a/b");
  ["a//b", "/a", "a/"].forEach((value) => t.assert(!ns.test(value), "ns accepts " + value));
  t.assert(new RegExp(patterns.get("node"), "u").test("pve-a"), "node accepts pve-a");
  t.assert(new RegExp(patterns.get("node"), "u").test("localhost"), "node accepts localhost");
  t.assert(new RegExp(patterns.get("store"), "u").test("store1"), "store accepts store1");
  t.assert(new RegExp(patterns.get("package"), "u").test("proxmox-backup-server"), "package accepts proxmox-backup-server");
});

test("manifest_touches_declared", (t) => {
  const m = t.manifest();
  t.equal(m.touches.credentials, [{ kind: "api_token", read_only: true, header: { name: "Authorization", prefix: "PBSAPIToken=", form: "value" } }], "credential");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(m.touches.files_read, [], "no file");
  t.equal(m.touches.commands_run, [], "no command");
  t.equal(m.touches.installs, [], "no install");
  t.equal(m.collections.filter((c) => c.request.http.destination !== undefined).length, 0, "no destination");
  t.equal(unique(m, "measures"), [
    "cpu.load_15m", "cpu.load_1m", "cpu.load_5m", "cpu.utilisation", "filesystem.size", "filesystem.used",
    "memory.total", "memory.used", "temperature", "uptime"
  ], "measures");
  t.equal(unique(m, "states"), ["certificate.fingerprint", "inventory.may_be_incomplete", "package_index.refreshed_at", "service.run_state"], "states");
  t.equal(unique(m, "datasets"), ["backup.datastore", "backup.group", "disk.health", "storage.zfs_pool"], "datasets");
  t.equal(unique(m, "links"), ["runs_on"], "links");
  t.equal(unique(m, "identifier_schemes"), ["pbs_instance_id"], "identifier schemes");
  t.equal(unique(m, "software"), ["firmware_os"], "software");
  const dataset = (name) => [].concat(...m.collections.map((c) => (c.returns || {}).datasets || [])).find((d) => d.name === name);
  t.equal(dataset("backup.datastore").fields.map((f) => f.name), ["name", "total", "used", "gc_scheduled", "gc_ran", "gc_last_ended", "estimated_full"], "backup.datastore fields");
  t.equal(dataset("backup.group").fields.map((f) => f.name), ["datastore", "namespace", "type", "id", "last_backup"], "backup.group fields");
});
