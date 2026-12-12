// The mapping of the service list of a firewall. Every string that comes from the firewall
// is wrapped with host.untrusted.

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const text = (v) => (typeof v === "string" && v.length > 0 ? v : null);

exports.services = function (host, input) {
  const rows = isObject(input.json) && Array.isArray(input.json.rows) ? input.json.rows : [];
  const entities = [{ type: "equipment", key: "target", coverage: "module_in_read", not_provided: ["name"] }];
  const links = [];
  rows.forEach((row, index) => {
    if (!isObject(row)) return;
    const label = text(row.description) !== null ? row.description : text(row.name);
    const running = row.running === 1 || row.running === true || row.running === "1";
    const service = {
      type: "service",
      key: "service-" + index,
      coverage: "module_in_read",
      states: [{ name: "service.run_state", type: "word", value: running ? "running" : "stopped" }],
      not_provided: [],
    };
    if (label !== null) service.name = host.untrusted(label);
    else service.not_provided.push("name");
    entities.push(service);
    links.push({ type: "runs_on", from: service.key, to: "target" });
  });
  return { entities: entities, links: links };
};
