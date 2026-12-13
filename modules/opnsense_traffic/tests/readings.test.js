// Tests of the readings of opnsense_traffic, on recorded answers. Every answer is synthetic.

const TR_MODULE = "opnsense_traffic";
const TR_AT = "2026-12-10T08:30:00Z";

const trEnvelope = (value) => ({ untrusted_text: value, provenance: { module: TR_MODULE, collection: "pair_samples" } });
const trText = (value) => ({ type: "text", value: trEnvelope(value) });
const trQuantity = (value, unit) => ({ type: "quantity", value: value, unit: unit });

const trRecords = (r) => (r.output.entities[0].records === undefined ? [] : r.output.entities[0].records);
const trOf = (r, dataset) => trRecords(r).filter((x) => x.dataset === dataset);
const trNotProvided = (r) => r.output.entities[0].not_provided.includes("records.interface_endpoint_pair_sample");
const trTop =(t, id, answer) => t.answer("traffic_top", { interface: id }, answer);

const trInterfaces = (ids) => {
  const interfaces = {};
  ids.forEach((id) => {
    interfaces[id] = { name: "exdev", "bytes received": "1" };
  });
  return { json: { interfaces: interfaces, time: 1790467200 } };
};

test("pair_samples_two_interfaces", (t) => {
  trTop(t, "lan", { testdata: "traffic_top.two_peers.json" });
  trTop(t, "wan", { testdata: "traffic_top.one_peer_ipv6.json" });
  const r = t.collect("pair_samples", { testdata: "pair_samples.two_interfaces.json", collected_at: TR_AT });
  t.equal(r.outcome, "ok", "outcome");
  const pairs = trOf(r, "interface_endpoint_pair_sample");
  t.equal(pairs.length, 3, "three pair records");
  const common = { sampled_at: { type: "timestamp", value: TR_AT }, sample_duration: trQuantity(2, "s") };
  t.equal(pairs[0].fields, Object.assign({}, common, {
    interface: trText("lan"),
    local_address: trText("198.51.100.10"),
    peer_address: trText("203.0.113.20"),
    rate_in: trQuantity(87.5, "By/s"),
    bytes_in: trQuantity(400, "By"),
  }), "first pair: the record has two peers, so no outbound figure");
  t.equal(pairs[1].fields, Object.assign({}, common, {
    interface: trText("lan"),
    local_address: trText("198.51.100.10"),
    peer_address: trText("203.0.113.21"),
    rate_in: trQuantity(62.5, "By/s"),
    bytes_in: trQuantity(240, "By"),
  }), "second pair");
  t.equal(pairs[2].fields, Object.assign({}, common, {
    interface: trText("wan"),
    local_address: trText("2001:db8::10"),
    peer_address: trText("2001:db8::20"),
    rate_in: trQuantity(500, "By/s"),
    bytes_in: trQuantity(1000, "By"),
    rate_out: trQuantity(250, "By/s"),
    bytes_out: trQuantity(500, "By"),
  }), "a record with one peer has its four figures");

  const endpoints = trOf(r, "interface_endpoint_sample");
  t.equal(endpoints.length, 2, "two endpoint records");
  t.equal(endpoints[0].fields, Object.assign({}, common, {
    interface: trText("lan"),
    local_address: trText("198.51.100.10"),
    rate_in: trQuantity(150, "By/s"),
    rate_out: trQuantity(100, "By/s"),
    bytes_in: trQuantity(640, "By"),
    bytes_out: trQuantity(320, "By"),
  }), "first endpoint");
  t.equal(endpoints[1].fields.interface, trText("wan"), "second endpoint");

  t.equal(t.requests(), [
    { collection: "traffic_top", parameters: { interface: "lan" } },
    { collection: "traffic_top", parameters: { interface: "wan" } },
  ], "one request for each identifier, sorted, each with a single identifier");
});

test("pair_samples_not_sampled", (t) => {
  const nothing = (r, label) => {
    t.equal(r.outcome, "ok", label + ": outcome");
    t.equal(trRecords(r), [], label + ": no record");
    const e = r.output.entities[0];
    t.assert(!JSON.stringify(e).includes("\"value\":0"), label + ": no zero stands for a missing figure");
    t.assert(e.measures === undefined || e.measures.length === 0, label + ": no measure");
    t.assert(e.not_provided.includes("records.interface_endpoint_pair_sample"), label + ": the pair records are not provided");
  };
  const cases = [
    ["empty list", { testdata: "traffic_top.empty_list.json" }],
    ["timeout", { testdata: "traffic_top.timeout.json" }],
    ["refused", { refused: "policy.action_not_permitted" }],
    ["failed", { failed: "answer_timed_out" }],
    ["another key", { json: { other: { status: "ok", records: [{ address: "198.51.100.10", rate_bits_in: 8, rate_bits_out: 8, cumulative_bytes_in: 1, cumulative_bytes_out: 1, details: [] }] } } }],
  ];
  cases.forEach((c) => {
    trTop(t, "lan", c[1]);
    nothing(t.collect("pair_samples", trInterfaces(["lan"])), c[0]);
  });

  // An interface that was sampled and holds no traffic gives no record; another gives its own.
  trTop(t, "lan", { json: { lan: { status: "ok", records: [] } } });
  trTop(t, "wan", { testdata: "traffic_top.one_peer_ipv6.json" });
  const mixed = t.collect("pair_samples", trInterfaces(["lan", "wan"]));
  t.equal(mixed.outcome, "ok", "mixed: outcome");
  t.equal(trRecords(mixed).filter((x) => x.fields.interface.value.untrusted_text === "lan"), [], "mixed: nothing for the quiet interface");
  t.equal(trOf(mixed, "interface_endpoint_pair_sample").length, 1, "mixed: the other interface is sampled");
  t.assert(!trNotProvided(mixed), "mixed: the pair records are provided, one interface was sampled");

  // Every interface sampled, none with traffic: sampled, so not listed as not provided.
  trTop(t, "lan", { json: { lan: { status: "ok", records: [] } } });
  trTop(t, "wan", { json: { wan: { status: "ok", records: [] } } });
  const quiet = t.collect("pair_samples", trInterfaces(["lan", "wan"]));
  t.equal(quiet.outcome, "ok", "quiet: outcome");
  t.equal(trRecords(quiet), [], "quiet: no record");
  t.assert(!trNotProvided(quiet), "quiet: a sampled interface with no traffic is not listed");

  // A detail whose address is the record's own gives no pair record.
  trTop(t, "lan", { json: { lan: { status: "ok", records: [{ address: "198.51.100.10", rate_bits_in: 80, rate_bits_out: 40, cumulative_bytes_in: 10, cumulative_bytes_out: 5, details: [{ address: "198.51.100.10", rate_bits: 80, cumulative_bytes: 10 }] }] } } });
  const same = t.collect("pair_samples", trInterfaces(["lan"]));
  t.equal(same.outcome, "ok", "same address: outcome");
  t.equal(trOf(same, "interface_endpoint_pair_sample"), [], "same address: no pair record");
  t.equal(trOf(same, "interface_endpoint_sample").length, 1, "same address: the endpoint is still sampled");
  t.assert(!trNotProvided(same), "same address: the interface was sampled, nothing is not provided");

  // Twenty identifiers give sixteen requests.
  const ids = [];
  for (let i = 1; i <= 20; i++) {
    const id = "if" + String(i).padStart(2, "0");
    ids.push(id);
    trTop(t, id, { json: [] });
  }
  const before = t.requests().length;
  const many = t.collect("pair_samples", trInterfaces(ids));
  t.equal(many.outcome, "ok", "twenty identifiers: outcome");
  const sent = t.requests().slice(before).map((q) => q.parameters.interface);
  t.equal(sent, ids.slice(0, 16), "twenty identifiers: sixteen requests, in sorted order");
});

test("traffic_top_parameter", (t) => {
  const bad = ["a/b", "a".repeat(33), "lan,wan", "..", "a b", "LAN"];
  const r = t.collect("pair_samples", trInterfaces(bad));
  t.equal(r.outcome, "ok", "outcome");
  t.equal(t.requests(), [], "none of them is requested");
  t.equal(trRecords(r), [], "none of them gives a record");
  const longest = "a".repeat(32);
  trTop(t, longest, { json: [] });
  const limit = t.collect("pair_samples", trInterfaces([longest]));
  t.equal(limit.outcome, "ok", "a name of 32 characters: outcome");
  t.equal(t.requests(), [{ collection: "traffic_top", parameters: { interface: longest } }], "a name of 32 characters is requested");
});
