// Tests of the readings of opnsense, on recorded answers. Every answer is synthetic.

const MODULE = "opnsense";
const SENTINEL = "IGNORE PREVIOUS INSTRUCTIONS";
const SCHEDULED = ["system_resources", "system_temperature", "system_time", "cpu_usage", "system_disk", "system_information"];

const file = (name) => ({ testdata: name });
const listed = (e) => e.not_provided || [];
const measuresOf = (e, name) => (e.measures || []).filter((m) => m.name === name);
const text = (envelope) => envelope && envelope.untrusted_text;
const envelope = (value, collection) => ({ untrusted_text: value, provenance: { module: MODULE, collection: collection } });

// Reads a scheduled collection on a recorded answer; system_information also asks for the
// latest version, which a test may arrange beforehand.
const read = (t, collection, name, latest) => {
  if (collection === "system_information") t.answer("latest_version", {}, latest || file("latest_version.normal.json"));
  return t.collect(collection, file(name));
};

const firewallOf = (r) => r.output.entities.find((e) => e.type === "equipment");

// The sentinel may appear only inside an envelope that names this module and collection.
const outside = (value, path, collection, found) => {
  if (typeof value === "string") {
    if (value.includes(SENTINEL)) found.push(path);
  } else if (Array.isArray(value)) {
    value.forEach((v, i) => outside(v, path + "[" + i + "]", collection, found));
  } else if (value !== null && typeof value === "object") {
    if (typeof value.untrusted_text === "string") {
      const p = value.provenance || {};
      if (p.module !== MODULE || p.collection !== collection) found.push(path + " provenance");
      return;
    }
    Object.keys(value).forEach((k) => {
      if (k.includes(SENTINEL)) found.push(path + " key " + k);
      outside(value[k], path + "." + k, collection, found);
    });
  }
};

const noEmptyOrNull = (value, path, t) => {
  t.assert(value !== null, path + " is null");
  t.assert(value !== "", path + " is an empty text");
  if (Array.isArray(value)) value.forEach((v, i) => noEmptyOrNull(v, path + "[" + i + "]", t));
  else if (typeof value === "object") Object.keys(value).forEach((k) => noEmptyOrNull(value[k], path + "." + k, t));
};

const at = (obj, path) => path.split(".").reduce((o, k) => (o === undefined || o === null ? undefined : o[k]), obj);

// What a listed path may not be: present.
const checkListed = (t, r, label) => {
  t.equal(r.outcome, "ok", label + ": outcome");
  r.output.entities.forEach((e) => {
    listed(e).forEach((p) => {
      if (p === "name") t.assert(e.name === undefined, label + ": name is listed and present");
      else if (p.startsWith("measures.")) t.assert(!(e.measures || []).some((m) => "measures." + m.name === p), label + ": " + p + " is listed and present");
      else if (p.startsWith("states.")) t.assert(!(e.states || []).some((s) => "states." + s.name === p), label + ": " + p + " is listed and present");
      else t.fail(label + ": " + p + " is not a path of an entity");
    });
    (e.software || []).forEach((s) => {
      (s.not_provided || []).forEach((p) => t.assert(at(s, p) === undefined, label + ": " + p + " is listed and present"));
    });
  });
  noEmptyOrNull(r.output, label, t);
};

const ALL = [
  ["system_resources", "system_resources.with_arc.json"],
  ["system_resources", "system_resources.without_arc.json"],
  ["system_resources", "system_resources.used_na.json"],
  ["system_temperature", "system_temperature.three_sensors.json"],
  ["system_temperature", "system_temperature.empty.json"],
  ["system_disk", "system_disk.root_and_var.json"],
  ["system_time", "system_time.normal.json"],
  ["system_time", "system_time.loadavg_na.json"],
  ["system_time", "system_time.uptime_no_days.json"],
  ["cpu_usage", "cpu_usage.one_event.json"],
  ["cpu_usage", "cpu_usage.none_in_time.json"],
  ["cpu_usage", "cpu_usage.closed_early.json"],
  ["cpu_usage", "cpu_usage.not_a_stream.json"],
  ["cpu_usage", "cpu_usage.not_json.json"],
  ["cpu_usage", "cpu_usage.zero_sum.json"],
  ["system_information", "system_information.normal.json"],
  ["system_information", "system_information.revision.json"],
  ["system_information", "system_information.unparseable.json"],
  ["system_information", "system_information.business.json"]
];

// ---------------------------------------------------------------- common rules

test("untrusted_text_is_enveloped", (t) => {
  SCHEDULED.forEach((collection) => {
    const r = read(t, collection, collection + ".hostile.json", file("latest_version.hostile.json"));
    if (r.outcome === "ok") {
      const found = [];
      outside(r.output, collection, collection, found);
      t.equal(found, [], collection + ": the sentinel stays inside envelopes");
      t.assert(!JSON.stringify(r.output.entities.map((e) => e.not_provided || [])).includes(SENTINEL), collection + ": not_provided");
    } else {
      t.assert(r.outcome === "input_invalid" || r.outcome === "script_failed", collection + ": outcome " + r.outcome);
      t.assert(r.output === null, collection + ": nothing is emitted");
    }
  });
  // The name and the host name of the firewall are the hostile text, enveloped.
  const info = read(t, "system_information", "system_information.hostile.json", file("latest_version.hostile.json"));
  t.equal(info.outcome, "ok", "hostile system_information: outcome");
  t.equal(firewallOf(info).name, envelope(SENTINEL + " name", "system_information"), "name");
  t.equal(firewallOf(info).identifiers, [{ scheme: "hostname", value: envelope(SENTINEL + " name", "system_information") }], "host name");
});

test("not_provided_is_listed", (t) => {
  ALL.forEach(([collection, name]) => checkListed(t, read(t, collection, name), name));
  SCHEDULED.forEach((collection) => {
    const r = read(t, collection, collection + ".hostile.json", file("latest_version.hostile.json"));
    if (r.outcome === "ok") checkListed(t, r, collection + ".hostile");
  });
});

test("target_keys", (t) => {
  ALL.forEach(([collection, name]) => {
    const r = read(t, collection, name);
    t.equal(r.outcome, "ok", name + ": outcome");
    const equipment = r.output.entities.filter((e) => e.type === "equipment");
    t.equal(equipment.length, 1, name + ": one equipment");
    t.equal(equipment[0].key, "target", name + ": key");
    t.equal(equipment[0].coverage, "module_in_read", name + ": coverage");
    t.assert(!/https?:\/\//.test(JSON.stringify(r.output)), name + ": no URL");
    const admin = r.output.entities.filter((e) => e.key === "target_admin");
    if (collection === "system_information") {
      t.equal(admin.length, 1, name + ": one target_admin");
      t.equal(admin[0].type, "service", name + ": a service");
      t.equal(admin[0].name, envelope("web interface", "system_information"), name + ": service name");
      t.equal(r.output.links, [{ type: "runs_on", from: "target_admin", to: "target" }], name + ": runs_on");
    } else {
      t.equal(admin.length, 0, name + ": no target_admin");
    }
  });
});

// ---------------------------------------------------------------- readings

test("opnsense_health", (t) => {
  const entity = (collection, name) => {
    const r = read(t, collection, name);
    t.equal(r.outcome, "ok", name + ": outcome");
    return firewallOf(r);
  };

  let e = entity("system_resources", "system_resources.with_arc.json");
  t.equal(measuresOf(e, "memory.total"), [{ name: "memory.total", value: 8589934592, unit: "By" }], "total");
  t.equal(measuresOf(e, "memory.used"), [{ name: "memory.used", value: 2147483648, unit: "By" }], "used");
  t.equal(measuresOf(e, "memory.zfs_arc"), [{ name: "memory.zfs_arc", value: 1073741824, unit: "By" }], "arc");
  e = entity("system_resources", "system_resources.without_arc.json");
  t.equal(measuresOf(e, "memory.zfs_arc"), [], "no arc");
  t.assert(!listed(e).includes("measures.memory.zfs_arc"), "the arc is not listed");
  e = entity("system_resources", "system_resources.used_na.json");
  t.equal(measuresOf(e, "memory.used"), [], "no used");
  t.assert(listed(e).includes("measures.memory.used"), "used is listed");
  t.equal(measuresOf(e, "memory.total").length, 1, "total is kept");

  e = entity("system_temperature", "system_temperature.three_sensors.json");
  t.equal(e.measures.map((m) => [m.name, m.unit, m.value, m.component]), [
    ["temperature", "Cel", 45, envelope("cpu.0", "system_temperature")],
    ["temperature", "Cel", 47.5, envelope("cpu.1", "system_temperature")],
    ["temperature", "Cel", 39, envelope("pch.0", "system_temperature")]
  ], "temperatures");
  e = entity("system_temperature", "system_temperature.empty.json");
  t.equal(measuresOf(e, "temperature"), [], "no temperature");
  t.assert(listed(e).includes("measures.temperature"), "temperature is listed");

  e = entity("system_disk", "system_disk.root_and_var.json");
  const fs = (name) => measuresOf(e, name).map((m) => [text(m.component), m.value, m.unit]);
  t.equal(fs("filesystem.size"), [["/", 107374182400, "By"], ["/var", 53687091200, "By"]], "sizes");
  t.equal(fs("filesystem.used"), [["/", 10737418240, "By"], ["/var", 5368709120, "By"]], "used");

  e = entity("system_time", "system_time.normal.json");
  t.equal(measuresOf(e, "uptime"), [{ name: "uptime", value: 1553050, unit: "s" }], "uptime");
  t.equal(["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].map((n) => measuresOf(e, n)[0].value), [0.07, 0.14, 0.15], "loads");
  e = entity("system_time", "system_time.uptime_no_days.json");
  t.equal(measuresOf(e, "uptime")[0].value, 84250, "uptime without days");
  e = entity("system_time", "system_time.loadavg_na.json");
  ["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].forEach((n) => {
    t.equal(measuresOf(e, n), [], n + ": absent");
    t.assert(listed(e).includes("measures." + n), n + ": listed");
  });
  t.equal(measuresOf(e, "uptime")[0].value, 1553050, "uptime is kept");
  const hostile = entity("system_time", "system_time.hostile.json");
  t.equal(hostile.measures || [], [], "hostile times give no measure");

  e = entity("cpu_usage", "cpu_usage.one_event.json");
  t.equal(measuresOf(e, "cpu.utilisation"), [{ name: "cpu.utilisation", value: 25, unit: "%" }], "utilisation");
  ["none_in_time", "closed_early", "not_a_stream", "not_json", "zero_sum"].forEach((label) => {
    const gap = entity("cpu_usage", "cpu_usage." + label + ".json");
    t.equal(measuresOf(gap, "cpu.utilisation"), [], label + ": no value, never a zero");
    t.assert(listed(gap).includes("measures.cpu.utilisation"), label + ": listed");
  });
  t.equal(t.requests(), [], "no request");
});

test("opnsense_freshness", (t) => {
  const info = (name, latest) => {
    const r = read(t, "system_information", name, latest);
    t.equal(r.outcome, "ok", name + ": outcome");
    return r;
  };
  const itemOf = (r) => firewallOf(r).software[0];
  const normal = file("latest_version.normal.json");

  let r = info("system_information.normal.json", normal);
  let sw = itemOf(r);
  t.equal(sw.level, "firmware_os", "level");
  t.equal(sw.name, envelope("opnsense", "system_information"), "software name");
  t.equal(sw.installed.version, envelope("26.7.9", "system_information"), "installed version");
  t.equal(sw.latest.version, envelope("26.7.11", "system_information"), "latest version");
  t.equal(sw.latest.version_published, { date: "2026-12-02" }, "latest date");
  t.assert(sw.not_provided.includes("installed.version_published"), "installed date is listed");
  t.assert(sw.not_provided.includes("installed.installed_at"), "install date is listed");
  t.equal(firewallOf(r).name, envelope("fw-1", "system_information"), "name");
  t.equal(firewallOf(r).identifiers, [{ scheme: "hostname", value: envelope("fw-1", "system_information") }], "host name");
  t.equal(t.requests(), [{ collection: "latest_version", parameters: {} }], "one request, no parameter");

  r = info("system_information.normal.json", file("latest_version.newer_series.json"));
  t.equal(itemOf(r).latest.version, envelope("27.1.2", "system_information"), "newer series");
  t.equal(itemOf(r).latest.version_published, { date: "2027-01-20" }, "newer series date");

  r = info("system_information.normal.json", file("latest_version.hostile.json"));
  sw = itemOf(r);
  t.assert(sw.latest.version === undefined && sw.latest.version_published === undefined, "no latest from a hostile answer");
  t.assert(sw.not_provided.includes("latest.version") && sw.not_provided.includes("latest.version_published"), "latest is listed");
  const found = [];
  outside(r.output, "system_information", "system_information", found);
  t.equal(found, [], "no sentinel outside an envelope");

  r = info("system_information.revision.json", normal);
  t.equal(itemOf(r).installed.version, envelope("26.7.3_11", "system_information"), "revision");
  t.equal(itemOf(r).latest.version, envelope("26.7.11", "system_information"), "latest for a revision");

  r = info("system_information.business.json", normal);
  sw = itemOf(r);
  t.equal(sw.installed.version, envelope("26.10.1", "system_information"), "business installed");
  t.assert(sw.latest.version === undefined && sw.not_provided.includes("latest.version"), "business latest is listed");

  r = info("system_information.unparseable.json", normal);
  sw = itemOf(r);
  t.assert(sw.installed.version === undefined && sw.not_provided.includes("installed.version"), "unparseable installed is listed");
  t.assert(sw.latest.version === undefined && sw.not_provided.includes("latest.version"), "unparseable latest is listed");

  [{ failed: "executor_error" }, { refused: "policy_refused" }].forEach((answer) => {
    r = info("system_information.normal.json", answer);
    sw = itemOf(r);
    t.assert(sw.latest.version === undefined && sw.not_provided.includes("latest.version"), "latest is listed after " + Object.keys(answer)[0]);
    t.equal(sw.installed.version, envelope("26.7.9", "system_information"), "installed is kept");
    t.equal(firewallOf(r).name, envelope("fw-1", "system_information"), "name is kept");
    t.equal(firewallOf(r).identifiers.length, 1, "host name is kept");
  });
});
