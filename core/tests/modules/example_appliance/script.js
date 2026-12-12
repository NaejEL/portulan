// The script of the fictional appliance. It serves the collection `memory`: the memory
// used is the total minus the available memory (ADR 0028), and the role of the node comes
// from another collection that the manifest declares, requested through the host.

exports.memory = function (host, input) {
  const data = input.json;
  const entity = {
    type: "equipment",
    coverage: "module_in_read",
    measures: [],
    states: [],
    not_provided: [],
  };

  const node = typeof data.node === "string" ? data.node : null;
  if (node !== null) {
    entity.name = host.untrusted(node);
  } else {
    entity.not_provided.push("name");
  }

  const total = typeof data.total === "number" ? data.total : null;
  const available = typeof data.available === "number" ? data.available : null;
  if (total !== null) {
    entity.measures.push({ name: "memory.total", value: total, unit: "By" });
  } else {
    entity.not_provided.push("measures.memory.total");
  }
  if (available !== null) {
    entity.measures.push({ name: "memory.available", value: available, unit: "By" });
  } else {
    entity.not_provided.push("measures.memory.available");
  }
  if (total !== null && available !== null) {
    entity.measures.push({ name: "memory.used", value: total - available, unit: "By" });
  } else {
    entity.not_provided.push("measures.memory.used");
  }

  // The parameter is taken from the script's own input. The runtime checks it against
  // the declared pattern before anything is sent.
  let role = null;
  if (node !== null) {
    const answer = host.collect("node_role", { node: node });
    if (answer.outcome === "collected" && answer.json && typeof answer.json.role === "string") {
      role = answer.json.role;
    }
  }
  if (role === "primary" || role === "secondary") {
    entity.states.push({ name: "role", type: "word", value: role });
  } else {
    entity.not_provided.push("states.role");
  }

  return { entities: [entity] };
};
