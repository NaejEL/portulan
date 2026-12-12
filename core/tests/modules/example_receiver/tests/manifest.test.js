// Tests of the declarations: what the module makes the host listen for, and its events.

test("touches.listens lists what the module listens for", (t) => {
  const manifest = t.manifest();
  t.equal(manifest.touches.listens, [
    { transports: ["tcp", "udp"], framing: "lines", as: "text" },
    { transports: ["udp"], as: "base64" },
  ], "listens");
  const requests = manifest.collections.filter((c) => c.request.listen !== undefined);
  t.equal(requests.map((c) => c.name), ["log_lines", "log_lines_strict", "samples"], "collections that listen");
  t.equal(requests[0].request.listen.proposed_port, 5514, "proposed port");
});

test("a pulled collection returns events", (t) => {
  const result = t.collect("recent_events", { testdata: "recent_events.json" });
  t.equal(result.outcome, "ok", "outcome");
  const records = result.output.entities[0].records;
  t.equal(records.length, 2, "two events");
  t.equal(records[1].fields.at, { type: "timestamp", value: "2026-12-10T07:45:30Z" }, "instant");
  const dataset = t.manifest().collections[3].returns.datasets[0];
  t.equal(dataset.event, { time: "at", keep_for: "90d" }, "the dataset is declared as events");
});
