// Tests of the manifest of proxmox_ve: what it declares, what it touches, and what its
// typed parameters refuse.

const P = "/api2/json";
const NODE = "^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$";
const NODE_PARAM = [{ name: "node", type: "string", pattern: NODE }];
const NODE_VMID = [NODE_PARAM[0], { name: "vmid", type: "integer" }];

// name, path, interval (null: request_only), parameters
const COLLECTIONS = [
  ["health", "/nodes", "60s", []],
  ["storage", "/nodes", "15min", []],
  ["disks", "/nodes", "6h", []],
  ["guests", "/cluster/resources?type=vm", "15min", []],
  ["guest_identifiers", "/cluster/resources?type=vm", "1h", []],
  ["freshness", "/nodes", "6h", []],
  ["cluster_status", "/cluster/status", null, []],
  ["permissions", "/access/permissions", null, []],
  ["node_status", "/nodes/{node}/status", null, NODE_PARAM],
  ["node_storage", "/nodes/{node}/storage", null, NODE_PARAM],
  ["disks_list", "/nodes/{node}/disks/list", null, NODE_PARAM],
  ["disks_zfs", "/nodes/{node}/disks/zfs", null, NODE_PARAM],
  ["cluster_backup", "/cluster/backup", null, []],
  ["not_backed_up", "/cluster/backup-info/not-backed-up", null, []],
  ["storage_config", "/storage", null, []],
  ["qemu_config", "/nodes/{node}/qemu/{vmid}/config", null, NODE_VMID],
  ["lxc_interfaces", "/nodes/{node}/lxc/{vmid}/interfaces", null, NODE_VMID],
  ["apt_versions", "/nodes/{node}/apt/versions", null, NODE_PARAM],
  ["apt_update", "/nodes/{node}/apt/update", null, NODE_PARAM],
  ["apt_repositories", "/nodes/{node}/apt/repositories", null, NODE_PARAM],
  ["apt_update_tasks", "/nodes/{node}/tasks?typefilter=aptupdate&limit=5", null, NODE_PARAM]
];

const NEVER = ["apt/changelog", "/agent/", "/vncproxy", "/termproxy"];

const unique = (m, kind) => Array.from(new Set([].concat(...m.collections.map((c) => ((c.returns || {})[kind] || []).map((x) => (typeof x === "string" ? x : x.name)))))).sort();

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "proxmox_ve", "name");
  t.equal(m.coverage, { equipment: "module_in_read", guest: "module_in_read", service: "module_in_read" }, "coverage");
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
  t.equal(Array.from(patterns.keys()), ["node"], "the string parameters");
  const refused = ["../x", "%2e%2e", "a;b", "", "a".repeat(300), "a/b"];
  patterns.forEach((pattern, name) => {
    const re = new RegExp(pattern, "u");
    refused.forEach((value) => t.assert(!re.test(value), name + " accepts " + JSON.stringify(value.slice(0, 20))));
  });
  t.assert(new RegExp(patterns.get("node"), "u").test("pve-a"), "node accepts pve-a");
});

test("manifest_touches_declared", (t) => {
  const m = t.manifest();
  t.equal(m.touches.credentials, [{ kind: "api_token", read_only: true, header: { name: "Authorization", prefix: "PVEAPIToken=", form: "value" } }], "credential");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(m.touches.files_read, [], "no file");
  t.equal(m.touches.commands_run, [], "no command");
  t.equal(m.touches.installs, [], "no install");
  t.equal(m.collections.filter((c) => c.request.http.destination !== undefined).length, 0, "no destination");
  t.equal(unique(m, "measures"), [
    "cpu.load_15m", "cpu.load_1m", "cpu.load_5m", "cpu.utilisation", "filesystem.size", "filesystem.used",
    "memory.total", "memory.used", "temperature", "uptime"
  ], "measures");
  t.equal(unique(m, "states"), [
    "backup.job_covered", "guest.kind", "guest.run_state", "guest.template", "inventory.may_be_incomplete", "node.online", "package_index.refreshed_at"
  ], "states");
  t.equal(unique(m, "datasets"), ["backup.target", "disk.health", "hypervisor.storage", "storage.zfs_pool"], "datasets");
  t.equal(unique(m, "links"), ["hosted_on", "runs_on"], "links");
  t.equal(unique(m, "identifier_schemes"), ["smbios_uuid", "vmid"], "identifier schemes");
  t.equal(unique(m, "software"), ["firmware_os"], "software");
  const dataset = (name) => [].concat(...m.collections.map((c) => (c.returns || {}).datasets || [])).find((d) => d.name === name);
  t.equal(dataset("disk.health").fields.map((f) => f.name), ["device", "model", "serial", "size", "health", "wearout"], "disk.health fields");
  t.equal(dataset("backup.target").fields.map((f) => f.name), ["guest_id", "guest_kind", "storage", "server_address", "datastore", "namespace", "fingerprint"], "backup.target fields");
});
