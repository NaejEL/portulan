// Tests of the capture settings and of the manifest of opnsense_netflow.

const NFC_MODULE = "opnsense_netflow";
const NFC_ALLOWED_PATHS = [/^\/api\/interfaces\/overview\/interfaces_info\/1$/, /^\/api\/diagnostics\/netflow\/getconfig$/];
const NFC_FORBIDDEN = ["set", "reconfigure", "reload", "add", "del", "toggle"];
const NFC_DOC_RANGES = [/^192\.0\.2\.\d{1,3}$/, /^198\.51\.100\.\d{1,3}$/, /^203\.0\.113\.\d{1,3}$/];

const nfcText = (value) => ({ type: "text", value: { untrusted_text: value, provenance: { module: NFC_MODULE, collection: "capture" } } });
const nfcRows = (r) => (r.output.entities[0].records === undefined ? [] : r.output.entities[0].records);
const nfcMeasures = (r) => r.output.entities[0].measures || [];
const nfcVersion = (r) => r.output.entities[0].states.find((s) => s.name === "netflow.version").value;
const nfcMap = (t, answer) => t.answer("interfaces_info", {}, answer || { testdata: "interfaces_info.three_rows.json" });

test("capture_settings", (t) => {
  nfcMap(t);
  const one = t.collect("capture", { testdata: "capture.one_interface_v9.json" });
  t.equal(one.outcome, "ok", "outcome");
  t.equal(nfcVersion(one), "v9", "version");
  t.equal(nfcMeasures(one), [
    { name: "netflow.active_timeout", value: 1800, unit: "s" },
    { name: "netflow.inactive_timeout", value: 15, unit: "s" },
  ], "timeouts");
  t.equal(nfcRows(one).length, 1, "one interface: wan is not selected");
  t.equal(nfcRows(one)[0].dataset, "netflow_capture_interface", "dataset");
  t.equal(nfcRows(one)[0].fields.identifier, nfcText("lan"), "identifier");
  t.equal(nfcRows(one)[0].fields.ingress, { type: "boolean", value: true }, "ingress");
  t.equal(nfcRows(one)[0].fields.egress, { type: "boolean", value: true }, "egress");
  t.equal(nfcRows(one)[0].fields.exported, { type: "boolean", value: true }, "exported: a row with an Ethernet address");
  t.assert(nfcRows(one)[0].fields.parent_device === undefined, "no parent for a plain interface");

  const egress = t.collect("capture", { testdata: "capture.egress_only.json" });
  t.equal(egress.outcome, "ok", "egress only: outcome");
  t.equal(nfcRows(egress)[0].fields.ingress, { type: "boolean", value: false }, "egress only: no ingress");
  t.equal(nfcRows(egress)[0].fields.egress, { type: "boolean", value: true }, "egress only: egress");

  const v5 = t.collect("capture", { testdata: "capture.v5.json" });
  t.equal(v5.outcome, "ok", "v5: outcome");
  t.equal(nfcVersion(v5), "v5", "v5 is reported as it is");

  // An interface without Ethernet address exports nothing of its own; a VLAN has a parent.
  const config = {
    json: {
      netflow: {
        capture: {
          interfaces: {
            lan: { value: "LAN", selected: 1 },
            opt1: { value: "VLAN", selected: 1 },
            opt2: { value: "TUN", selected: 1 },
            opt3: { value: "Other", selected: 0 },
          },
          egress_only: {},
          version: { v9: { value: "v9", selected: 1 } },
        },
        activeTimeout: "1800",
        inactiveTimeout: "15",
      },
    },
  };
  // The all-zero Ethernet address is given inline: the recorded answers hold only addresses under
  // 00:00:5e:00:53:, which the generic-data check accepts.
  const row = (identifier, device, extra) => Object.assign({ identifier: identifier, device: device, flags: ["up"], statistics: { index: "1" } }, extra);
  nfcMap(t, {
    json: {
      rows: [
        row("lan", "exdev0", { macaddr: "00:00:5e:00:53:01" }),
        row("opt1", "exdev0.100", { macaddr: "00:00:5e:00:53:03", vlan: { parent: "exdev0", tag: "100" } }),
        row("opt2", "extun0", { macaddr: "00:00:00:00:00:00" }),
      ],
    },
  });
  const rows = t.collect("capture", config);
  t.equal(rows.outcome, "ok", "three interfaces: outcome");
  const by = {};
  nfcRows(rows).forEach((row) => {
    by[row.fields.identifier.value.untrusted_text] = row.fields;
  });
  t.equal(Object.keys(by).sort(), ["lan", "opt1", "opt2"], "an interface listed with selected 0 gives no row");
  t.equal(by.opt2.exported, { type: "boolean", value: false }, "no Ethernet address: nothing exported of its own");
  t.equal(by.opt1.parent_device, nfcText("exdev0"), "the parent of a VLAN");
  t.equal(by.opt1.exported, { type: "boolean", value: true }, "the VLAN exports");

  // Without the privilege, the rows have no `exported` and no `parent_device`.
  nfcMap(t, { refused: "policy.action_not_permitted" });
  const refused = t.collect("capture", config);
  t.equal(refused.outcome, "ok", "refused map: outcome");
  t.equal(nfcRows(refused).length, 3, "refused map: the rows stay");
  nfcRows(refused).forEach((row) => {
    t.assert(row.fields.exported === undefined && row.fields.parent_device === undefined, "refused map: nothing about the map");
  });
  nfcMap(t, { failed: "answer_timed_out" });
  const failed = t.collect("capture", config);
  t.equal(failed.outcome, "ok", "failed map: outcome");
  nfcRows(failed).forEach((row) => {
    t.assert(row.fields.exported === undefined && row.fields.parent_device === undefined, "failed map: nothing about the map");
  });

  // No timeout and no version selected: not provided, never 0.
  const bare = t.collect("capture", { json: { netflow: { capture: {} } } });
  t.equal(bare.outcome, "ok", "bare: outcome");
  t.equal(nfcVersion(bare), "unknown", "bare: unknown version");
  t.equal(nfcMeasures(bare), [], "bare: no measure");
  t.equal(bare.output.entities[0].not_provided, ["name", "measures.netflow.active_timeout", "measures.netflow.inactive_timeout"], "bare: listed");
});

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "opnsense_netflow", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name), ["flow_records", "interfaces_info", "capture"], "collections");
  const flows = m.collections[0];
  t.equal(flows.capability, "streams", "capability");
  t.equal(flows.request, { listen: { transports: ["udp"], as: "base64", proposed_port: 2055 } }, "request");
  t.equal(flows.interval, "60s", "interval");
  t.equal(flows.stale_after, "1h", "stale_after");
  t.equal(m.touches.listens, [{ transports: ["udp"], as: "base64" }], "touches.listens");
  t.equal(flows.returns.datasets[0].event, { time: "flow_start_at", keep_for: "7d" }, "events");
  t.assert(m.collections[1].request_only === true, "interfaces_info is requested by the script only");
  t.equal(m.collections[2].interval, "5min", "capture interval");
});

test("paths_within_privilege", (t) => {
  const m = t.manifest();
  const flows = m.collections.find((c) => c.name === "flow_records");
  t.equal(flows.request.listen.proposed_port, 2055, "proposed port");
  m.collections.filter((c) => c.request.http !== undefined).forEach((c) => {
    t.equal(c.request.http.method, "GET", c.name + ": method");
    t.assert(NFC_ALLOWED_PATHS.some((re) => re.test(c.request.http.path)), c.name + ": " + c.request.http.path + " is not an expected path");
  });
  (m.touches.http || []).forEach((h) => {
    t.equal(h.method, "GET", "touches: method");
    t.assert(NFC_ALLOWED_PATHS.some((re) => re.test(h.path)), "touches: " + h.path + " is not an expected path");
    const after = h.path.slice("/api/".length);
    NFC_FORBIDDEN.forEach((word) => t.assert(!after.includes(word), h.path + " holds " + word));
  });
  t.equal(m.opt_in_methods || [], [], "no opt-in method");
  ["Status: Interfaces", "Diagnostics: Netflow configuration", "reloadInterface", "setconfig", "reconfigure", "GET"].forEach((word) => {
    t.assert(m.description.includes(word), "the description names " + word);
  });
});

const nfcAddresses = (value, found) => {
  if (typeof value === "string") {
    (value.match(/\d{1,3}(?:\.\d{1,3}){3}/g) || []).forEach((a) => {
      if (!NFC_DOC_RANGES.some((re) => re.test(a))) found.push(a);
    });
    (value.match(/[0-9A-Fa-f:]*::[0-9A-Fa-f:]*/g) || []).forEach((a) => {
      if (!/^2001:db8:/i.test(a) && a !== "::") found.push(a);
    });
  } else if (Array.isArray(value)) {
    value.forEach((v) => nfcAddresses(v, found));
  } else if (value !== null && typeof value === "object") {
    Object.keys(value).forEach((k) => nfcAddresses(value[k], found));
  }
};

test("recorded_addresses_are_documentation_addresses", (t) => {
  // The files are checked by the static checks (documentation addresses, an origin with
  // `synthesised`). Here, what the recorded answers give back in the output.
  nfcMap(t);
  ["flow_records.template_and_record.json", "flow_records.template_only.json", "flow_records.data_only.json"].forEach((name) => {
    const r = t.collect("flow_records", { testdata: name, state: name === "flow_records.data_only.json" ? undefined : null });
    t.equal(r.outcome, "ok", name + ": outcome");
    const found = [];
    nfcAddresses(r.output, found);
    t.equal(found, [], name + ": only documentation addresses");
  });
  ["capture.one_interface_v9.json", "capture.egress_only.json", "capture.v5.json"].forEach((name) => {
    const r = t.collect("capture", { testdata: name });
    t.equal(r.outcome, "ok", name + ": outcome");
    const found = [];
    nfcAddresses(r.output, found);
    t.equal(found, [], name + ": only documentation addresses");
  });
  // The recorded answer of `interfaces_info`, read by a capture that selects its five interfaces.
  const selected = {};
  ["lan", "wan", "loopback", "opt1", "opt2"].forEach((id) => {
    selected[id] = { value: id, selected: 1 };
  });
  const mapped = t.collect("capture", {
    json: { netflow: { capture: { interfaces: selected, egress_only: {}, version: { v9: { value: "v9", selected: 1 } } }, activeTimeout: "1800", inactiveTimeout: "15" } },
  });
  t.equal(mapped.outcome, "ok", "interfaces_info.three_rows.json: outcome");
  t.equal(nfcRows(mapped).length, 5, "interfaces_info.three_rows.json: its five rows are read");
  const mappedFound = [];
  nfcAddresses(mapped.output, mappedFound);
  t.equal(mappedFound, [], "interfaces_info.three_rows.json: only documentation addresses");
});
