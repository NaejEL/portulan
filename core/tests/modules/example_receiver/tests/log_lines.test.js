// Tests of the collections that listen for text lines. A message is given to the function
// as the receiver hands it over: a JSON text.

const message = (text, at) =>
  JSON.stringify({ text: text, listener: "push-udp", transport: "udp", sender: "192.0.2.1", received_at: at });

test("each line of a recorded batch is an event", (t) => {
  const result = t.collect("log_lines", { testdata: "log_lines.json" });
  t.equal(result.outcome, "ok", "outcome");
  const records = result.output.entities[0].records;
  t.equal(records.length, 3, "three events");
  t.equal(records[0].dataset, "example_event", "dataset");
  t.equal(records[0].fields.time, { type: "timestamp", value: "2026-12-10T08:30:00.123Z" }, "the instant of the message");
  t.equal(records[0].fields.level, { type: "word", value: "info" }, "level");
  t.equal(records[0].fields.text.value.untrusted_text, "link is up", "text");
  t.equal(records[0].fields.text.value.provenance, { module: "example_receiver", collection: "log_lines" }, "provenance");
  t.equal(result.state, null, "no state");
});

test("a line that starts with no level is kept whole", (t) => {
  const result = t.collect("log_lines", { testdata: "log_lines.json" });
  const last = result.output.entities[0].records[2];
  t.equal(last.fields.level, { type: "word", value: "other" }, "level");
  t.equal(last.fields.text.value.untrusted_text, "restarting now", "the whole line");
});

test("a message that is not JSON is skipped", (t) => {
  const result = t.collect("log_lines", {
    items: [{ value: "not json" }, { value: message("error disk is full", "2026-12-10T08:30:00Z") }],
  });
  t.equal(result.outcome, "ok", "outcome");
  t.equal(result.output.entities[0].records.length, 1, "only the readable message");
});

test("a message whose instant is not a timestamp is skipped", (t) => {
  const result = t.collect("log_lines", { items: [{ value: message("info x", "yesterday") }] });
  t.equal(result.outcome, "ok", "outcome");
  t.assert(result.output.entities[0].records === undefined, "no record");
});

test("an empty batch still runs", (t) => {
  const result = t.collect("log_lines", { items: [] });
  t.equal(result.outcome, "ok", "outcome");
  t.equal(result.output.entities.length, 1, "the entity");
  t.assert(result.output.entities[0].records === undefined, "no record");
});

test("a function that does not guard its input fails on a message that is not JSON", (t) => {
  const result = t.collect("log_lines_strict", { items: [{ value: "not json" }] });
  t.equal(result.outcome, "script_failed", "outcome");
  const fine = t.collect("log_lines_strict", { testdata: "log_lines_strict.json" });
  t.equal(fine.outcome, "ok", "a readable message");
  t.equal(fine.output.entities[0].records[0].fields.level, { type: "word", value: "error" }, "level");
});
