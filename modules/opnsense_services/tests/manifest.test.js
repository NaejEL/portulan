// Tests of the manifest of opnsense_services: one GET path, and a warning in the description.

const NEVER = [
  "/api/core/firmware", "product_info_feed", "saveWidgets", "save_widgets", "restoreDefaults", "restore_defaults",
  "/service/start", "/service/stop", "/service/restart"
];

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "opnsense_services", "name");
  t.equal(m.coverage, { equipment: "module_in_read", service: "module_in_read" }, "coverage");
  t.equal(m.collections.length, 1, "one collection");
  const c = m.collections[0];
  t.equal(c.name, "services", "name");
  t.equal(c.request, { http: { method: "GET", path: "/api/core/service/search" } }, "request");
  t.equal(c.capability, "http", "capability");
  t.equal(c.extract, "whole", "extractor");
  t.equal(c.decode, "json", "decode");
  t.equal(c.interval, "5min", "interval");
  t.assert(c.request_only === undefined, "scheduled");
  t.equal(c.parameters || [], [], "no parameter");
});

test("manifest_requests_are_get_only", (t) => {
  const m = t.manifest();
  m.collections.forEach((c) => {
    t.equal(c.request.http.method, "GET", c.name + ": method");
    NEVER.forEach((word) => t.assert(!c.request.http.path.includes(word), c.name + " reaches " + word));
  });
  t.equal(m.touches.http, [{ method: "GET", path: "/api/core/service/search" }], "touches.http");
});

test("paths_within_privilege", (t) => {
  const m = t.manifest();
  m.collections.forEach((c) => {
    t.assert(c.request.http.path.startsWith("/api/core/service/"), c.name + ": a path of Status: Services");
  });
  t.assert(m.description.includes("start") && m.description.includes("stop"), "the description warns that the privilege can start and stop services");
});

test("manifest_touches_declared", (t) => {
  const m = t.manifest();
  t.equal(m.touches.credentials, [{ kind: "api_key", read_only: true, header: { name: "Authorization", prefix: "Basic ", form: "basic" } }], "credential");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(m.touches.files_read, [], "no file");
  t.equal(m.touches.commands_run, [], "no command");
  t.equal(m.touches.installs, [], "no install");
  const c = m.collections[0];
  t.equal(c.returns.states, [{ name: "service.run_state", type: "word", words: ["running", "stopped"] }], "states");
  t.equal(c.returns.links, ["runs_on"], "links");
});
