// Tests of the manifest of opnsense: what it declares, what it touches, which privilege
// its paths need. The patterns of the privilege are written here, not read from the module.

const DIAG = "/api/diagnostics/system/";
const STREAM = "/api/diagnostics/cpu_usage/stream";
const LATEST = "/api/v1/products/opnsense/";

// name, path, interval (null: request_only)
const COLLECTIONS = [
  ["system_resources", DIAG + "system_resources", "60s"],
  ["system_temperature", DIAG + "system_temperature", "60s"],
  ["system_time", DIAG + "system_time", "60s"],
  ["cpu_usage", STREAM, "60s"],
  ["system_disk", DIAG + "system_disk", "5min"],
  ["system_information", DIAG + "system_information", "6h"],
  ["latest_version", LATEST, null]
];

const NEVER = [
  "/api/core/firmware", "product_info_feed", "saveWidgets", "save_widgets", "restoreDefaults", "restore_defaults",
  "/service/start", "/service/stop", "/service/restart"
];

const names = (m, kind) => [].concat(...m.collections.map((c) => ((c.returns || {})[kind] || []).map((x) => (typeof x === "string" ? x : x.name)))).sort();

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "opnsense", "name");
  t.equal(m.coverage, { equipment: "module_in_read", service: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, path, interval]) => {
    const c = m.collections.find((x) => x.name === name);
    const http = { method: "GET", path: path };
    if (name === "cpu_usage") http.stream = { events: 1, within_seconds: 5, discard: 1 };
    if (name === "latest_version") http.destination = "endoflife_date";
    t.equal(c.request, { http: http }, name + ": request");
    t.equal(c.capability, "http", name + ": capability");
    t.equal(c.extract, "whole", name + ": extractor");
    t.equal(c.decode, name === "cpu_usage" ? "text" : "json", name + ": decode");
    t.equal(c.parameters || [], [], name + ": no parameter");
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

test("paths_within_privilege", (t) => {
  const m = t.manifest();
  const streams = [];
  m.collections.forEach((c) => {
    const http = c.request.http;
    if (http.destination !== undefined) return;
    const covered = http.path.startsWith("/api/diagnostics/system/system_") || http.path === STREAM;
    t.assert(covered, c.name + ": " + http.path + " is covered by Lobby: Dashboard");
    t.assert(!http.path.startsWith("/api/core/service/"), c.name + ": no service path");
    if (http.stream !== undefined) streams.push(c.name);
  });
  t.equal(streams, ["cpu_usage"], "only cpu_usage reads a stream");
  const cpu = m.collections.find((c) => c.name === "cpu_usage").request.http.stream;
  t.equal(cpu, { events: 1, within_seconds: 5, discard: 1 }, "the stream sample");
});

test("manifest_touches_declared", (t) => {
  const m = t.manifest();
  t.equal(m.touches.credentials, [{ kind: "api_key", read_only: true, header: { name: "Authorization", prefix: "Basic ", form: "basic" } }], "credential");
  t.equal(m.touches.internet, [{ name: "endoflife_date", base_url: "https://endoflife.date" }], "internet");
  t.equal(m.touches.files_read, [], "no file");
  t.equal(m.touches.commands_run, [], "no command");
  t.equal(m.touches.installs, [], "no install");
  const withDestination = m.collections.filter((c) => c.request.http.destination !== undefined).map((c) => c.name);
  t.equal(withDestination, ["latest_version"], "only latest_version has a destination");
  t.equal(m.touches.http.filter((h) => h.destination !== undefined).map((h) => h.path), [LATEST], "the touch of the destination");
  t.equal(names(m, "measures"), [
    "cpu.load_15m", "cpu.load_1m", "cpu.load_5m", "cpu.utilisation", "filesystem.size", "filesystem.used",
    "memory.total", "memory.used", "memory.zfs_arc", "temperature", "uptime"
  ], "measures");
  t.equal(names(m, "software"), ["firmware_os"], "software");
  t.equal(names(m, "links"), ["runs_on"], "links");
});
