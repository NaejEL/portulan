// Tests of the manifest of opnsense_traffic: GET only, paths of the privilege Reporting:
// Traffic, and generic recorded answers.

const TRM_FORBIDDEN = ["set", "reconfigure", "reload", "add", "del", "toggle"];
const TRM_DOC_RANGES = [/^192\.0\.2\.\d{1,3}$/, /^198\.51\.100\.\d{1,3}$/, /^203\.0\.113\.\d{1,3}$/];

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "opnsense_traffic", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name), ["pair_samples", "traffic_top"], "collections");
  const pairs = m.collections[0];
  t.equal(pairs.request, { http: { method: "GET", path: "/api/diagnostics/traffic/interface" } }, "request");
  t.equal(pairs.interval, "60s", "interval");
  t.equal(pairs.returns.datasets.map((d) => [d.name, d.event]), [
    ["interface_endpoint_pair_sample", { time: "sampled_at", keep_for: "7d" }],
    ["interface_endpoint_sample", { time: "sampled_at", keep_for: "7d" }],
  ], "event datasets");
  const top = m.collections[1];
  t.assert(top.request_only === true, "traffic_top is requested by the script only");
  t.equal(top.request, { http: { method: "GET", path: "/api/diagnostics/traffic/top/{interface}" } }, "request");
  t.equal(top.parameters, [{ name: "interface", type: "string", pattern: "^[a-z0-9_]{1,32}$" }], "one identifier for each request");
});

test("paths_within_privilege", (t) => {
  const m = t.manifest();
  m.collections.forEach((c) => {
    t.equal(c.request.http.method, "GET", c.name + ": method");
    t.assert(c.request.http.path.startsWith("/api/diagnostics/traffic/"), c.name + ": a path of Reporting: Traffic");
  });
  t.equal(m.touches.http, [
    { method: "GET", path: "/api/diagnostics/traffic/interface" },
    { method: "GET", path: "/api/diagnostics/traffic/top/{interface}" },
  ], "touches.http");
  m.touches.http.forEach((h) => {
    const after = h.path.slice("/api/".length);
    TRM_FORBIDDEN.forEach((word) => t.assert(!after.includes(word), h.path + " holds " + word));
  });
  t.equal(m.opt_in_methods || [], [], "no opt-in method");
  t.equal(m.touches.internet || [], [], "no internet");
  t.assert(m.description.includes("Reporting: Traffic"), "the description names the privilege");
});

const trmAddresses = (value, found) => {
  if (typeof value === "string") {
    (value.match(/\d{1,3}(?:\.\d{1,3}){3}/g) || []).forEach((a) => {
      if (!TRM_DOC_RANGES.some((re) => re.test(a))) found.push(a);
    });
    (value.match(/[0-9A-Fa-f:]*::[0-9A-Fa-f:]*/g) || []).forEach((a) => {
      if (!/^2001:db8:/i.test(a) && a !== "::") found.push(a);
    });
  } else if (Array.isArray(value)) {
    value.forEach((v) => trmAddresses(v, found));
  } else if (value !== null && typeof value === "object") {
    Object.keys(value).forEach((k) => trmAddresses(value[k], found));
  }
};

test("recorded_addresses_are_documentation_addresses", (t) => {
  // The files are checked by the static checks (documentation addresses, an origin with
  // `synthesised`). Here, what the recorded answers give back in the output.
  t.answer("traffic_top", { interface: "lan" }, { testdata: "traffic_top.two_peers.json" });
  t.answer("traffic_top", { interface: "wan" }, { testdata: "traffic_top.one_peer_ipv6.json" });
  const r = t.collect("pair_samples", { testdata: "pair_samples.two_interfaces.json" });
  t.equal(r.outcome, "ok", "outcome");
  const found = [];
  trmAddresses(r.output, found);
  t.equal(found, [], "only documentation addresses");
  ["traffic_top.empty_list.json", "traffic_top.timeout.json"].forEach((name) => {
    t.answer("traffic_top", { interface: "lan" }, { testdata: name });
    t.answer("traffic_top", { interface: "wan" }, { testdata: name });
    const empty = t.collect("pair_samples", { testdata: "pair_samples.two_interfaces.json" });
    t.equal(empty.outcome, "ok", name + ": outcome");
  });
});
