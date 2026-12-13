// The mapping of the traffic samples of an OPNsense firewall (GET traffic/interface to list
// the interface identifiers, GET traffic/top/<identifier> for one capture of two seconds of
// each). Every string that comes from the firewall is wrapped with host.untrusted. What was
// not sampled is left out: a record is never made of a zero that was not measured, and a
// sample is never extrapolated beyond its two seconds.

const IDENTIFIER = /^[a-z0-9_]{1,32}$/;
const MAX_INTERFACES = 16;
const SAMPLE_SECONDS = 2;

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const text = (v) => (typeof v === "string" && v.length > 0 ? v : null);

// A number, or a text that holds only a number, that is not negative. Anything else is not
// a number.
const number = (v) => {
  if (typeof v === "number" && Number.isFinite(v) && v >= 0) return v;
  if (typeof v === "string" && /^\d+(\.\d+)?$/.test(v)) return Number(v);
  return null;
};

// The records of one interface: one for each entry of `records`, one for each detail whose
// address differs from the entry's.
function recordsOf(host, identifier, entries, out) {
  const sampledAt = host.collected_at;
  const common = (local) => ({
    sampled_at: { type: "timestamp", value: sampledAt },
    sample_duration: { type: "quantity", value: SAMPLE_SECONDS, unit: "s" },
    interface: { type: "text", value: host.untrusted(identifier) },
    local_address: { type: "text", value: host.untrusted(local) },
  });
  const put = (fields, name, value, unit) => {
    if (value !== null) fields[name] = { type: "quantity", value: value, unit: unit };
  };
  const bits = (v) => {
    const n = number(v);
    return n === null ? null : n / 8;
  };
  entries.forEach((entry) => {
    if (!isObject(entry)) return;
    const local = text(entry.address);
    if (local === null) return;
    const rateIn = bits(entry.rate_bits_in);
    const rateOut = bits(entry.rate_bits_out);
    const bytesIn = number(entry.cumulative_bytes_in);
    const bytesOut = number(entry.cumulative_bytes_out);
    if (rateIn !== null || rateOut !== null || bytesIn !== null || bytesOut !== null) {
      const fields = common(local);
      put(fields, "rate_in", rateIn, "By/s");
      put(fields, "rate_out", rateOut, "By/s");
      put(fields, "bytes_in", bytesIn, "By");
      put(fields, "bytes_out", bytesOut, "By");
      out.push({ dataset: "interface_endpoint_sample", fields: fields });
    }
    const details = Array.isArray(entry.details) ? entry.details.filter(isObject) : [];
    details.forEach((detail) => {
      const peer = text(detail.address);
      if (peer === null || peer === local) return;
      const rate = bits(detail.rate_bits);
      const bytes = number(detail.cumulative_bytes);
      if (rate === null && bytes === null) return;
      const fields = common(local);
      fields.peer_address = { type: "text", value: host.untrusted(peer) };
      put(fields, "rate_in", rate, "By/s");
      put(fields, "bytes_in", bytes, "By");
      // The outbound figures of the record are a total over its peers: they describe one
      // peer only when the record has exactly one.
      if (details.length === 1) {
        put(fields, "rate_out", rateOut, "By/s");
        put(fields, "bytes_out", bytesOut, "By");
      }
      out.push({ dataset: "interface_endpoint_pair_sample", fields: fields });
    });
  });
}

// The `records` of one answer of traffic/top, or null when the interface was not sampled: the
// request failed, the answer is `[]` or lacks the identifier's key, or its status is not ok.
function sampledEntries(answer, identifier) {
  if (!isObject(answer) || answer.outcome !== "collected" || !isObject(answer.json)) return null;
  const entry = answer.json[identifier];
  if (!isObject(entry) || entry.status !== "ok" || !Array.isArray(entry.records)) return null;
  return entry.records;
}

exports.pair_samples = function (host, input) {
  const interfaces = isObject(input.json) && isObject(input.json.interfaces) ? input.json.interfaces : {};
  // The identifiers are the keys of `interfaces`, sorted. A key that is not an identifier
  // (a slash, a comma, too long) is never requested: the parameter cannot leave its segment.
  const identifiers = Object.keys(interfaces)
    .sort()
    .filter((k) => IDENTIFIER.test(k))
    .slice(0, MAX_INTERFACES);
  const records = [];
  let sampled = 0;
  identifiers.forEach((identifier) => {
    const entries = sampledEntries(host.collect("traffic_top", { interface: identifier }), identifier);
    if (entries === null) return;
    sampled += 1;
    recordsOf(host, identifier, entries, records);
  });
  // When no identifier at all could be sampled (every one refused, failed, timed out, was
  // empty or keyed by another name, or there is none), the dataset is told as not provided.
  // A sampled interface with no traffic gives no record and is not listed.
  const entity = { type: "equipment", key: "target", coverage: "module_in_read", not_provided: ["name"] };
  if (sampled === 0) {
    entity.not_provided.push("records.interface_endpoint_pair_sample");
  }
  if (records.length > 0) entity.records = records;
  return { entities: [entity] };
};
