// Tests of the collection `system`, which a declarative mapping serves.

const provenance = { module: "example_appliance", collection: "system" };
const text = (value) => ({ untrusted_text: value, provenance: provenance });

test("system maps a full answer", (t) => {
  const result = t.collect("system", { testdata: "system_full.json" });
  t.equal(result.outcome, "ok", "outcome");
  const entity = result.output.entities[0];
  t.equal(entity.type, "equipment", "type");
  t.equal(entity.coverage, "module_in_read", "coverage");
  t.equal(entity.name, text("unit01.example"), "name");
  t.equal(entity.measures, [{ name: "cpu.load", value: 0.42, unit: "1" }], "measures");
  t.equal(entity.states, [{ name: "power", type: "word", value: "on" }], "states");
  t.equal(entity.software[0].installed.version, text("2.1.0"), "installed version");
  t.equal(entity.software[0].latest.version, text("2.2.0"), "latest version");
  t.assert(entity.not_provided === undefined, "nothing is missing");
});

test("system lists what the answer does not provide", (t) => {
  const result = t.collect("system", { testdata: "system_partial.json" });
  t.equal(result.outcome, "ok", "outcome");
  const entity = result.output.entities[0];
  t.assert(entity.measures === undefined, "no measure");
  t.assert(entity.not_provided.includes("measures.cpu.load"), "the load is not provided");
  t.equal(entity.states, [{ name: "power", type: "word", value: "off" }], "states");
  t.assert(entity.software[0].not_provided.includes("latest.version"), "no latest version");
});

test("system refuses a load that is not a number", (t) => {
  const result = t.collect("system", { json: { hostname: "unit01.example", load: "high" } });
  t.equal(result.outcome, "input_invalid", "outcome");
  t.assert(result.output === null, "no partial output");
});

test("system refuses a power word that the mapping does not know", (t) => {
  const result = t.collect("system", { json: { hostname: "unit01.example", power: 7 } });
  t.equal(result.outcome, "input_invalid", "outcome");
});

test("a mapping never requests another collection", (t) => {
  t.collect("system", { testdata: "system_full.json" });
  t.equal(t.requests(), [], "requests");
});
