// Tests of the collection `memory`, which the script serves. The script requests the
// collection `node_role`, so each test arranges the answer to that request.

const arrangeRole = (t) => {
  t.answer("node_role", { node: "unit01" }, { testdata: "node_role_primary.json" });
};

test("memory used is the total minus the available memory", (t) => {
  arrangeRole(t);
  const result = t.collect("memory", { testdata: "memory_full.json" });
  t.equal(result.outcome, "ok", "outcome");
  const entity = result.output.entities[0];
  t.equal(entity.measures[0], { name: "memory.total", value: 8589934592, unit: "By" }, "total");
  t.equal(entity.measures[1], { name: "memory.available", value: 2147483648, unit: "By" }, "available");
  t.equal(entity.measures[2], { name: "memory.used", value: 6442450944, unit: "By" }, "used");
  t.assert(entity.not_provided === undefined, "nothing is missing");
});

test("memory used is not provided without a total", (t) => {
  arrangeRole(t);
  const result = t.collect("memory", { testdata: "memory_no_total.json" });
  t.equal(result.outcome, "ok", "outcome");
  const entity = result.output.entities[0];
  t.assert(entity.not_provided.includes("measures.memory.used"), "used is listed");
  t.assert(entity.not_provided.includes("measures.memory.total"), "total is listed");
  t.equal(entity.measures.length, 1, "only the available memory is reported");
});

test("memory used is not provided without the available memory", (t) => {
  arrangeRole(t);
  const result = t.collect("memory", { testdata: "memory_no_available.json" });
  t.equal(result.outcome, "ok", "outcome");
  const entity = result.output.entities[0];
  t.assert(entity.not_provided.includes("measures.memory.used"), "used is listed");
  t.assert(entity.not_provided.includes("measures.memory.available"), "available is listed");
});

test("the role comes from the requested collection", (t) => {
  arrangeRole(t);
  const result = t.collect("memory", { testdata: "memory_full.json" });
  t.equal(result.output.entities[0].states, [{ name: "role", type: "word", value: "primary" }], "role");
  t.equal(t.requests(), [{ collection: "node_role", parameters: { node: "unit01" } }], "requests");
});

test("a refused request leaves the role not provided", (t) => {
  t.answer("node_role", { node: "unit01" }, { refused: "policy_refused" });
  const result = t.collect("memory", { testdata: "memory_full.json" });
  t.equal(result.outcome, "ok", "a refusal is data, not a failure");
  const entity = result.output.entities[0];
  t.assert(entity.states === undefined, "no role");
  t.assert(entity.not_provided.includes("states.role"), "the role is listed");
  t.equal(entity.measures.length, 3, "the measures are still reported");
});

test("the manifest declares three collections", (t) => {
  const manifest = t.manifest();
  t.equal(manifest.collections.map((c) => c.name), ["system", "memory", "node_role"], "names");
  t.equal(manifest.touches.http.length, 3, "requests");
});
