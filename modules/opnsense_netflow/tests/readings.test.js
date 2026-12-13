// Tests of the decoding of opnsense_netflow. Every datagram is synthetic: written from
// RFC 3954 and fact F3 of the specification, or built below by a helper from a template and
// values, so that the octets and the expected records come from one place.

const NF_MODULE = "opnsense_netflow";

// The two halves of the sample Export Packet, and the whole.
const NF_TEMPLATE_ONLY =
  "AAkAAQABhqBquFyAAAAAAQAAAAAAAABYAQEAFAAIAAQADAAEAA8ABAAKAAIADgACAAIABAABAAQAGAAEABcABAAWAAQAFQAEAAcAAgALAAIABgABAAQAAQAFAAEAEAAEABEABAAJAAEADQAB";
const NF_DATA_ONLY =
  "AAkAAQABhqBquFyAAAAAAQAAAAABAQBAxjNkCssAcRQAAAAAAA0ADgAAAAoAADd4AAAAAAAAAAAAAJxAAAFzGK0hAbsbBgAAAAAAAAAAABgYAAAA";
const NF_SAMPLE =
  "AAkAAgABhqBquFyAAAAAAQAAAAAAAABYAQEAFAAIAAQADAAEAA8ABAAKAAIADgACAAIABAABAAQAGAAEABcABAAWAAQAFQAEAAcAAgALAAIABgABAAQAAQAFAAEAEAAEABEABAAJAAEADQABAQEAQMYzZArLAHEUAAAAAAANAA4AAAAKAAA3eAAAAAAAAAAAAACcQAABcxitIQG7GwYAAAAAAAAAAAAYGAAAAA==";

// ---- Helpers that build datagrams --------------------------------------------------------

const NF_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

function nfToBase64(bytes) {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i];
    const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
    const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
    const n = (a << 16) | (b << 8) | c;
    out += NF_ALPHABET[(n >> 18) & 63] + NF_ALPHABET[(n >> 12) & 63];
    out += i + 1 < bytes.length ? NF_ALPHABET[(n >> 6) & 63] : "=";
    out += i + 2 < bytes.length ? NF_ALPHABET[n & 63] : "=";
  }
  return out;
}

function nfFromBase64(text) {
  const clean = text.replace(/=+$/, "");
  const bytes = [];
  let bits = 0;
  let acc = 0;
  for (let i = 0; i < clean.length; i++) {
    acc = (acc << 6) | NF_ALPHABET.indexOf(clean[i]);
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((acc >> bits) & 0xff);
    }
  }
  return bytes;
}

// `value` as `length` octets, most significant first.
function nfBe(value, length) {
  const out = new Array(length);
  let rest = value;
  for (let i = length - 1; i >= 0; i--) {
    out[i] = rest % 256;
    rest = Math.floor(rest / 256);
  }
  return out;
}

const nfV4 = (text) => text.split(".").map(Number);

// An IPv6 address of 8 groups, with one `::` at most, as 16 octets.
function nfV6(text) {
  const halves = text.split("::");
  const head = halves[0] === "" ? [] : halves[0].split(":");
  const tail = halves.length > 1 && halves[1] !== "" ? halves[1].split(":") : [];
  const groups = halves.length === 1 ? head : head.concat(new Array(8 - head.length - tail.length).fill("0"), tail);
  const out = [];
  groups.forEach((g) => out.push(...nfBe(parseInt(g, 16), 2)));
  return out;
}

const NF_TEMPLATE_V4 = [[8, 4], [12, 4], [15, 4], [10, 2], [14, 2], [2, 4], [1, 4], [24, 4], [23, 4], [22, 4], [21, 4], [7, 2], [11, 2], [6, 1], [4, 1], [5, 1], [16, 4], [17, 4], [9, 1], [13, 1]];
const NF_TEMPLATE_V6 = [[27, 16], [28, 16], [62, 16], [10, 2], [14, 2], [2, 4], [1, 4], [24, 4], [23, 4], [22, 4], [21, 4], [7, 2], [11, 2], [6, 1], [4, 1], [5, 1], [16, 4], [17, 4], [9, 1], [13, 1]];

// One record of a template: `values` maps a Field Type to a number or to a list of octets.
function nfRecord(fields, values) {
  const out = [];
  fields.forEach((f) => {
    const v = values[f[0]];
    const octets = Array.isArray(v) ? v : nfBe(v === undefined ? 0 : v, f[1]);
    for (let i = 0; i < octets.length; i++) out.push(octets[i]);
  });
  return out;
}

// A FlowSet: id, length, body, and padding to a multiple of four octets.
function nfFlowSet(id, body) {
  const padded = body.slice();
  while (padded.length % 4 !== 0) padded.push(0);
  return [].concat(nfBe(id, 2), nfBe(padded.length + 4, 2), padded);
}

// A Template FlowSet that holds the templates `list`, each `[id, fields]`.
function nfTemplates(list) {
  let body = [];
  list.forEach((entry) => {
    body = body.concat(nfBe(entry[0], 2), nfBe(entry[1].length, 2));
    entry[1].forEach((f) => {
      body = body.concat(nfBe(f[0], 2), nfBe(f[1], 2));
    });
  });
  return nfFlowSet(0, body);
}

// An Export Packet of version 9 with the FlowSets `sets`.
function nfPacket(sets, options) {
  const o = Object.assign({ uptime: 100000, unix: 1790467200, sequence: 1, source: 0, version: 9 }, options || {});
  let body = [];
  sets.forEach((s) => {
    body = body.concat(s);
  });
  return [].concat(nfBe(o.version, 2), nfBe(sets.length, 2), nfBe(o.uptime, 4), nfBe(o.unix, 4), nfBe(o.sequence, 4), nfBe(o.source, 4), body);
}

// An item as the receiver hands a datagram over.
const nfItem = (bytes, sender) => ({
  value: JSON.stringify({
    data: typeof bytes === "string" ? bytes : nfToBase64(bytes),
    listener: "push-udp",
    transport: "udp",
    sender: sender === undefined ? "192.0.2.1" : sender,
    received_at: "2026-09-27T00:00:01.000Z",
  }),
});

const NF_FLOW = { 8: nfV4("198.51.100.10"), 12: nfV4("203.0.113.20"), 10: 13, 14: 14, 2: 10, 1: 14200, 22: 40000, 21: 95000, 7: 44321, 11: 443, 6: 27, 4: 6 };

// ---- Helpers that read results ------------------------------------------------------------

const nfEnvelope = (value) => ({ untrusted_text: value, provenance: { module: NF_MODULE, collection: "flow_records" } });
const nfText = (value) => ({ type: "text", value: nfEnvelope(value) });
const nfQuantity = (value, unit) => ({ type: "quantity", value: value, unit: unit });
const nfWord = (value) => ({ type: "word", value: value });
const nfStamp = (value) => ({ type: "timestamp", value: value });

const nfRecords = (r) => (r.output.entities[0].records === undefined ? [] : r.output.entities[0].records);
const nfMeasure = (r, name) => {
  const m = r.output.entities[0].measures.find((x) => x.name === name);
  return m === undefined ? undefined : m.value;
};
const nfMap = (t, answer) => t.answer("interfaces_info", {}, answer || { testdata: "interfaces_info.three_rows.json" });

// ---- Tests ---------------------------------------------------------------------------------

test("flow_record_from_sample", (t) => {
  nfMap(t);
  const r = t.collect("flow_records", { testdata: "flow_records.template_and_record.json" });
  t.equal(r.outcome, "ok", "outcome");
  const records = nfRecords(r);
  t.equal(records.length, 1, "one record");
  t.equal(records[0].dataset, "flow_record", "dataset");
  t.equal(records[0].fields, {
    flow_start_at: nfStamp("2026-09-26T23:59:00Z"),
    flow_end_at: nfStamp("2026-09-26T23:59:55Z"),
    exporter_address: nfText("192.0.2.1"),
    observation_domain: nfQuantity(0, "1"),
    ip_version: nfQuantity(4, "1"),
    src_address: nfText("198.51.100.10"),
    dst_address: nfText("203.0.113.20"),
    src_port: nfQuantity(44321, "1"),
    dst_port: nfQuantity(443, "1"),
    protocol: nfQuantity(6, "1"),
    tcp_flags: nfQuantity(27, "1"),
    octets: nfQuantity(14200, "By"),
    packets: nfQuantity(10, "1"),
    ingress_interface: nfQuantity(13, "1"),
    egress_interface: nfQuantity(14, "1"),
    ingress_role: nfWord("interface"),
    egress_role: nfWord("interface"),
    ingress_identifier: nfText("lan"),
    ingress_device: nfText("exdev0"),
    egress_identifier: nfText("wan"),
    egress_device: nfText("exdev1"),
  }, "the record");
  t.equal(nfMeasure(r, "netflow.packets_not_version_9"), 0, "no packet of another version");
  t.equal(nfMeasure(r, "netflow.flowsets_without_template"), 0, "no FlowSet without template");
  t.equal(nfMeasure(r, "netflow.packets_malformed"), 0, "no malformed packet");
  t.equal(t.requests(), [{ collection: "interfaces_info", parameters: {} }], "interfaces_info is requested once");
  t.assert(r.state !== null && r.state !== undefined, "a state is returned");
  const keys = Object.keys(r.state.t);
  t.equal(keys, ["192.0.2.1|0|257"], "the template of that sender, Source ID and id");
  t.equal(r.state.t["192.0.2.1|0|257"].f.length, 20, "its 20 fields");
});

test("templates_across_batches", (t) => {
  const first = t.collect("flow_records", { testdata: "flow_records.template_only.json" });
  t.equal(first.outcome, "ok", "first outcome");
  t.equal(nfRecords(first), [], "the template alone gives no record");
  t.equal(t.requests(), [], "nothing is requested");
  t.assert(first.state !== null && first.state !== undefined, "a state is returned");

  nfMap(t);
  const second = t.collect("flow_records", { testdata: "flow_records.data_only.json", state: first.state });
  t.equal(second.outcome, "ok", "second outcome");
  const records = nfRecords(second);
  t.equal(records.length, 1, "the data is read with the template of the first batch");
  t.equal(records[0].fields.flow_start_at, nfStamp("2026-09-26T23:59:00Z"), "start");
  t.equal(records[0].fields.octets, nfQuantity(14200, "By"), "octets");
  t.equal(nfMeasure(second, "netflow.flowsets_without_template"), 0, "the template is known");

  const lost = t.collect("flow_records", { testdata: "flow_records.data_only.json", state: null });
  t.equal(lost.outcome, "ok", "with no state: outcome");
  t.equal(nfRecords(lost), [], "with no state: no record");
  t.equal(nfMeasure(lost, "netflow.flowsets_without_template"), 1, "with no state: the loss is counted");

  // The data first, then the template, in one batch: the template of a later datagram does
  // not serve an earlier one. The next batch decodes the data again.
  const reversed = t.collect("flow_records", { items: [nfItem(NF_DATA_ONLY), nfItem(NF_TEMPLATE_ONLY)] });
  t.equal(reversed.outcome, "ok", "reversed order: outcome");
  t.equal(nfRecords(reversed), [], "reversed order: the data is not decoded");
  t.equal(nfMeasure(reversed, "netflow.flowsets_without_template"), 1, "reversed order: counted");
  const again = t.collect("flow_records", { items: [nfItem(NF_DATA_ONLY)], state: reversed.state });
  t.equal(nfRecords(again).length, 1, "the next batch decodes the data");

  // Another sender does not use the first sender's template.
  const other = t.collect("flow_records", { items: [nfItem(NF_DATA_ONLY, "192.0.2.2")], state: first.state });
  t.equal(nfRecords(other), [], "another sender: no record");
  t.equal(nfMeasure(other, "netflow.flowsets_without_template"), 1, "another sender: counted");

  // 65 distinct templates leave 64.
  const many = [];
  for (let id = 256; id < 321; id++) many.push([id, [[1, 4]]]);
  const full = t.collect("flow_records", { items: [nfItem(nfPacket([nfTemplates(many)]))] });
  t.equal(full.outcome, "ok", "65 templates: outcome");
  t.equal(Object.keys(full.state.t).length, 64, "65 templates: the state holds 64");
  t.assert(full.state.t["192.0.2.1|0|256"] === undefined, "the oldest is dropped");
  t.assert(full.state.t["192.0.2.1|0|320"] !== undefined, "the newest is kept");
});

test("netflow_rejects_what_it_does_not_read", (t) => {
  nfMap(t);
  const zeros = (n) => new Array(n).fill(0);
  const v5 = [0, 5].concat(zeros(22));
  const v10 = [0, 10].concat(zeros(18));
  const short = [0, 9].concat(zeros(8));
  const r = t.collect("flow_records", { items: [nfItem(v5), nfItem(v10), nfItem(short)] });
  t.equal(r.outcome, "ok", "outcome");
  t.equal(nfRecords(r), [], "no record");
  t.equal(nfMeasure(r, "netflow.packets_not_version_9"), 2, "versions 5 and 10");
  t.equal(nfMeasure(r, "netflow.packets_malformed"), 1, "10 octets");

  const sample = nfFromBase64(NF_SAMPLE);
  t.equal(sample.length, 172, "the sample is 172 octets");
  for (let n = 0; n <= 171; n++) {
    const cut = t.collect("flow_records", { items: [nfItem(sample.slice(0, n))] });
    t.equal(cut.outcome, "ok", "cut at " + n + ": outcome");
  }

  const garbage = t.collect("flow_records", { items: [nfItem("!!!"), { value: "not json" }] });
  t.equal(garbage.outcome, "ok", "garbage: outcome");
  t.equal(nfRecords(garbage), [], "garbage: no record");

  // A template whose field has length 0 is not kept; a Data FlowSet shorter than one record
  // gives no record. Neither loops.
  const odd = nfPacket([
    nfTemplates([[300, [[1, 0], [2, 4]]], [301, [[1, 8]]]]),
    nfFlowSet(300, [0, 0, 0, 0]),
    nfFlowSet(301, [0, 0, 0, 0]),
  ]);
  const o = t.collect("flow_records", { items: [nfItem(odd)] });
  t.equal(o.outcome, "ok", "odd templates: outcome");
  t.equal(nfRecords(o), [], "odd templates: no record");
  t.equal(nfMeasure(o, "netflow.flowsets_without_template"), 1, "the template of length 0 is not kept");
  t.equal(Object.keys(o.state.t), ["192.0.2.1|0|301"], "the usable template is kept");
});

// The recorded answer `flow_records.ipv6_and_icmp` of the specification: built here from a
// template and values, not stored as a file, so that the octets and the expected records
// come from one place. A datagram with an IPv6 record and three IPv4 ICMP records, two of
// them equal.
function nfRoleBatch() {
  const v6 = nfRecord(NF_TEMPLATE_V6, {
    27: nfV6("2001:db8::10"), 28: nfV6("2001:db8:0:0:1:0:0:20"), 62: nfV6("2001:db8::1"),
    10: 13, 14: 27, 2: 5, 1: 700, 22: 40000, 21: 95000, 7: 51515, 11: 53, 4: 17,
  });
  const icmp = (inIndex, outIndex) => nfRecord(NF_TEMPLATE_V4, {
    8: nfV4("198.51.100.12"), 12: nfV4("203.0.113.22"), 10: inIndex, 14: outIndex, 2: 1, 1: 84, 22: 50000, 21: 50000, 7: 0, 11: 0, 4: 1,
  });
  const v4 = [].concat(icmp(0, 99), icmp(0, 99), icmp(13, 14));
  return [nfItem(nfPacket([
    nfTemplates([[257, NF_TEMPLATE_V4], [259, NF_TEMPLATE_V6]]),
    nfFlowSet(259, v6),
    nfFlowSet(257, v4),
  ]))];
}

test("flow_record_roles", (t) => {
  const none = t.collect("flow_records", { items: [] });
  t.equal(none.outcome, "ok", "no item: outcome");
  t.equal(nfRecords(none), [], "no item: no record");
  t.equal(t.requests(), [], "no item: no request");

  nfMap(t);
  const r = t.collect("flow_records", { items: nfRoleBatch() });
  t.equal(r.outcome, "ok", "outcome");
  const records = nfRecords(r);
  t.equal(records.length, 4, "four records, the two equal ones kept");
  const v6 = records[0].fields;
  t.equal(v6.ip_version, nfQuantity(6, "1"), "IPv6");
  t.equal(v6.src_address, nfText("2001:db8::10"), "source address");
  t.equal(v6.dst_address, nfText("2001:db8::1:0:0:20"), "RFC 5952: the first of two runs of zero groups");
  t.equal(v6.protocol, nfQuantity(17, "1"), "protocol");
  t.equal(v6.ingress_role, nfWord("interface"), "ingress role");
  t.equal(v6.ingress_identifier, nfText("lan"), "ingress identifier");
  t.equal(v6.egress_role, nfWord("local_delivery"), "output index 27 is the loopback row");
  t.assert(v6.egress_identifier === undefined && v6.egress_device === undefined, "no identifier for a local delivery");
  const icmp = records[1].fields;
  t.equal(icmp.src_port, nfQuantity(0, "1"), "an ICMP record has port 0");
  t.equal(icmp.dst_port, nfQuantity(0, "1"), "an ICMP record has port 0");
  t.equal(icmp.protocol, nfQuantity(1, "1"), "ICMP");
  t.equal(icmp.ingress_interface, nfQuantity(0, "1"), "raw input index");
  t.equal(icmp.ingress_role, nfWord("no_receiving_interface"), "input index 0");
  t.assert(icmp.ingress_identifier === undefined && icmp.ingress_device === undefined, "no identifier for index 0");
  t.equal(icmp.egress_role, nfWord("unmapped"), "an index no row holds");
  t.equal(records[2].fields, records[1].fields, "two equal records stay two records");
  t.equal(records[3].fields.egress_identifier, nfText("wan"), "a mapped output index");
  t.equal(t.requests().length, 1, "interfaces_info is requested once");
});

// The roles that depend on the map are absent when the map cannot be used; index 0 on input
// is still known.
const nfRolesWithoutMap = (t, answer, label) => {
  nfMap(t, answer);
  const r = t.collect("flow_records", { items: nfRoleBatch() });
  t.equal(r.outcome, "ok", label + ": outcome");
  const records = nfRecords(r);
  t.equal(records.length, 4, label + ": every record is returned");
  t.equal(records[0].fields.ingress_interface, nfQuantity(13, "1"), label + ": raw index");
  t.equal(records[0].fields.egress_interface, nfQuantity(27, "1"), label + ": raw index");
  t.equal(records[1].fields.ingress_role, nfWord("no_receiving_interface"), label + ": input index 0");
  records.forEach((record, i) => {
    const f = record.fields;
    t.assert(f.egress_role === undefined && f.egress_identifier === undefined && f.egress_device === undefined, label + ": egress " + i);
    t.assert(f.ingress_identifier === undefined && f.ingress_device === undefined, label + ": ingress identifier " + i);
    if (i === 0 || i === 3) t.assert(f.ingress_role === undefined, label + ": ingress role " + i);
  });
};

test("flow_record_roles_when_the_map_is_refused", (t) => {
  nfRolesWithoutMap(t, { refused: "policy.action_not_permitted" }, "refused");
});

test("flow_record_roles_when_the_map_fails", (t) => {
  nfRolesWithoutMap(t, { failed: "answer_timed_out" }, "failed");
});

test("flow_record_roles_with_two_loopback_rows", (t) => {
  const row = (identifier, device, index, flags) => ({ identifier: identifier, device: device, flags: flags, statistics: { index: index } });
  nfRolesWithoutMap(t, {
    json: { rows: [row("lan", "exdev0", "13", ["up"]), row("loopback", "exloop0", "27", ["loopback"]), row("loopback2", "exloop1", "28", ["loopback"])] },
  }, "two loopbacks");
});

// An extra test, not an acceptance criterion: 100 datagrams (2 400 records) read back whole. The
// test's own heap holds the answer of `t.collect`: 105 datagrams are read back, 110 are not.
test("full_batch_records_returned", (t) => {
  const template = t.collect("flow_records", { items: [nfItem(nfPacket([nfTemplates([[257, NF_TEMPLATE_V4]])]))] });
  t.equal(template.outcome, "ok", "template: outcome");
  const items = [];
  for (let m = 0; m < 100; m++) {
    let body = [];
    for (let r = 0; r < 24; r++) {
      body = body.concat(nfRecord(NF_TEMPLATE_V4, Object.assign({}, NF_FLOW, { 1: 1000 + m * 24 + r, 7: 10000 + r })));
    }
    items.push(nfItem(nfPacket([nfFlowSet(257, body)], { sequence: m })));
  }
  nfMap(t);
  const r = t.collect("flow_records", { items: items, state: template.state });
  t.equal(r.outcome, "ok", "outcome");
  t.equal(nfRecords(r).length, 2400, "2 400 records");
});

// AC7d: 500 datagrams of about 1 400 octets, 24 records of template 257 each, the template in
// `state`: 12 000 records under the engine's bounds (32 MiB, 2 s).
test("full_batch_within_bounds", (t) => {
  const template = t.collect("flow_records", { items: [nfItem(nfPacket([nfTemplates([[257, NF_TEMPLATE_V4]])]))] });
  t.equal(template.outcome, "ok", "template: outcome");
  const items = [];
  for (let m = 0; m < 500; m++) {
    let body = [];
    for (let r = 0; r < 24; r++) {
      body = body.concat(nfRecord(NF_TEMPLATE_V4, Object.assign({}, NF_FLOW, { 1: 1000 + m * 24 + r, 7: 10000 + r })));
    }
    items.push(nfItem(nfPacket([nfFlowSet(257, body)], { sequence: m })));
  }
  nfMap(t);
  const r = t.collect("flow_records", { items: items, state: template.state });
  t.equal(r.outcome, "ok", "outcome");
  t.equal(nfRecords(r).length, 12000, "12 000 records");
});
