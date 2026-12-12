// Tests of the binary collection. A width message defines the width of the values that
// the next messages hold; the width is the state that goes from one batch to the next.

test("two batches in order: the second reads the state of the first", (t) => {
  const first = t.collect("samples", { testdata: "samples_width.json" });
  t.equal(first.outcome, "ok", "first outcome");
  t.equal(first.state, { width: 2 }, "the width is kept");
  t.assert(first.output.entities[0].records === undefined, "a width message holds no value");

  const second = t.collect("samples", { testdata: "samples_values.json", state: first.state });
  t.equal(second.outcome, "ok", "second outcome");
  const records = second.output.entities[0].records;
  t.equal(records.length, 1, "one record for the values message");
  t.equal(records[0].dataset, "example_sample", "dataset");
  t.equal(records[0].fields.count, { type: "quantity", value: 3, unit: "1" }, "count");
  t.equal(records[0].fields.first, { type: "quantity", value: 10, unit: "1" }, "first value");
  t.equal(records[0].fields.last, { type: "quantity", value: 30, unit: "1" }, "last value");
  t.equal(second.state, { width: 2 }, "the width is still known");
});

test("values with no known width are skipped", (t) => {
  const result = t.collect("samples", { testdata: "samples_values.json", state: null });
  t.equal(result.outcome, "ok", "outcome");
  t.assert(result.output.entities[0].records === undefined, "nothing can be read");
  t.equal(result.state, null, "no state");
});

test("a width message and a values message in one batch", (t) => {
  const width = t.collect("samples", { testdata: "samples_width.json" });
  const values = t.collect("samples", { testdata: "samples_values.json", state: width.state });
  const both = t.collect("samples", {
    items: [
      { value: JSON.stringify({ data: "AQE=", received_at: "2026-12-10T08:30:00.000Z" }) },
      { value: JSON.stringify({ data: "AgECAw==", received_at: "2026-12-10T08:30:01.000Z" }) },
    ],
  });
  t.equal(both.outcome, "ok", "outcome");
  t.equal(both.output.entities[0].records[0].fields.last, { type: "quantity", value: 3, unit: "1" }, "1, 2 and 3");
  t.equal(both.state, { width: 1 }, "the width of this batch");
  t.equal(values.state, width.state, "the state is passed on");
});

test("a datagram that is not Base64 is skipped", (t) => {
  const result = t.collect("samples", {
    items: [{ value: JSON.stringify({ data: "!!!", received_at: "2026-12-10T08:30:00.000Z" }) }],
    state: { width: 2 },
  });
  t.equal(result.outcome, "ok", "outcome");
  t.equal(result.state, { width: 2 }, "the state is kept");
});
