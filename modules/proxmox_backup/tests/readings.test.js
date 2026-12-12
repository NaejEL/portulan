// Tests of the readings of proxmox_backup, on recorded answers. Every answer is synthetic
// and every device fact is UNVERIFIED on a live device.

const MODULE = "proxmox_backup";
const SENTINEL = "IGNORE PREVIOUS INSTRUCTIONS";
const COLLECTED_AT = "2026-12-10T08:30:00Z";
const L = { node: "localhost" };

const file = (name) => ({ testdata: name });
const env = (value, collection) => ({ untrusted_text: value, provenance: { module: MODULE, collection: collection } });
const listed = (e) => e.not_provided || [];
const measuresOf = (e, name) => (e.measures || []).filter((m) => m.name === name);
const stateOf = (e, name) => ((e.states || []).find((s) => s.name === name) || {}).value;
const rowsOf = (e, dataset) => (e.records || []).filter((r) => r.dataset === dataset).map((r) => r.fields);
const text = (envelope) => envelope && envelope.untrusted_text;
const targetOf = (r) => r.output.entities.find((e) => e.key === "target");

// ---------------------------------------------------------------- arrangements

const SCENARIOS = {
  node_status: () => {},
  identity: () => {},
  services: () => {},
  disks: (t) => t.answer("disks_zfs", L, file("disks_zfs.degraded.json")),
  apt_state: (t) => {
    t.answer("apt_update", L, file("apt_update.one_update.json"));
    t.answer("apt_repositories", L, file("apt_repositories.no_subscription.json"));
    t.answer("apt_history", L, file("apt_history.with_install.json"));
    t.answer("apt_installed_changelog", { node: "localhost", package: "proxmox-backup-server" }, file("apt_installed_changelog.normal.json"));
    t.answer("apt_update_tasks", L, file("apt_update_tasks.one_ok.json"));
  },
  datastores: (t) => {
    t.answer("datastore_usage", {}, file("datastore_usage.with_estimate.json"));
    t.answer("gc_status", {}, file("gc_status.ran_15_days_ago_and_never.json"));
    t.answer("permissions", {}, file("permissions.audit.json"));
  },
  groups: (t) => {
    t.answer("permissions", {}, file("permissions.audit.json"));
    ["store1", "store2"].forEach((store) => {
      t.answer("namespaces", { store: store }, file("namespaces.root_and_nested.json"));
      t.answer("groups_root", { store: store }, file("groups_root.three_groups.json"));
      t.answer("groups_in_namespace", { store: store, ns: "a/b" }, file("groups_in_namespace.one_group.json"));
    });
  }
};
const OWN = {
  node_status: "node_status.normal.json",
  identity: "identity.normal.json",
  services: "services.one_stopped.json",
  disks: "disks.one_failed.json",
  apt_state: "apt_state.normal.json",
  datastores: "datastores.two_stores.json",
  groups: "datastores.two_stores.json"
};
const SCHEDULED = Object.keys(SCENARIOS);
const NODE_LEVEL = ["node_status", "identity", "services", "disks", "apt_state"];

const run = (t, collection, own) => {
  SCENARIOS[collection](t);
  const input = file(own || OWN[collection]);
  if (NODE_LEVEL.includes(collection)) input.parameters = L;
  return t.collect(collection, input);
};

// ---------------------------------------------------------------- generic checks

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

// ---------------------------------------------------------------- common rules

test("untrusted_text_is_enveloped", (t) => {
  SCHEDULED.forEach((collection) => {
    const r = run(t, collection, collection + ".hostile.json");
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
  // A hostile datastore name is kept as text, in an envelope.
  const r = run(t, "datastores", "datastores.hostile.json");
  t.equal(r.outcome, "ok", "hostile datastore: outcome");
  t.equal(rowsOf(targetOf(r), "backup.datastore")[0].name, { type: "text", value: env(SENTINEL + " data.0.name", "datastores") }, "the name is enveloped");
  // A hostile datastore name is not a name to request.
  const mark = t.requests().length;
  const g = run(t, "groups", "groups.hostile.json");
  t.equal(g.outcome, "ok", "hostile groups: outcome");
  t.equal(t.requests().slice(mark).map((q) => q.collection), ["permissions"], "no request names a hostile store");
  t.equal(stateOf(targetOf(g), "inventory.may_be_incomplete"), true, "the inventory may be incomplete");
});

test("not_provided_is_listed", (t) => {
  SCHEDULED.forEach((collection) => {
    checkListed(t, run(t, collection), collection);
    const hostile = run(t, collection, collection + ".hostile.json");
    if (hostile.outcome === "ok") checkListed(t, hostile, collection + ".hostile");
  });
  t.answer("apt_update", L, { failed: "executor_error" });
  t.answer("apt_repositories", L, { failed: "executor_error" });
  t.answer("apt_history", L, { failed: "executor_error" });
  t.answer("apt_installed_changelog", { node: "localhost", package: "proxmox-backup-server" }, { refused: "policy_refused" });
  t.answer("apt_update_tasks", L, { failed: "executor_error" });
  checkListed(t, t.collect("apt_state", { testdata: "apt_state.normal.json", parameters: L }), "apt_state with failures");
  t.answer("datastore_usage", {}, { failed: "executor_error" });
  t.answer("gc_status", {}, { failed: "executor_error" });
  t.answer("permissions", {}, { failed: "executor_error" });
  checkListed(t, t.collect("datastores", file("datastores.two_stores.json")), "datastores with failures");
  const node = (name) => ({ testdata: name, parameters: L });
  checkListed(t, t.collect("node_status", node("node_status.root_85.json")), "node_status.root_85");
});

test("target_keys", (t) => {
  SCHEDULED.forEach((collection) => {
    const r = run(t, collection);
    t.equal(r.outcome, "ok", collection + ": outcome");
    const hosts = r.output.entities.filter((e) => e.type === "equipment");
    t.equal(hosts.length, 1, collection + ": one equipment");
    t.equal(hosts[0].key, "target", collection + ": key");
    t.equal(hosts[0].coverage, "module_in_read", collection + ": coverage");
    t.assert(!/https?:\/\//.test(JSON.stringify(r.output)), collection + ": no URL");
    const admin = r.output.entities.filter((e) => e.key === "target_admin");
    if (collection === "services") {
      t.equal(admin.length, 1, "one administration service");
      t.equal(admin[0].type, "service", "a service");
      t.equal(admin[0].name, env("proxmox-backup-proxy", "services"), "the proxy unit");
      t.assert(r.output.links.some((l) => l.type === "runs_on" && l.from === "target_admin" && l.to === "target"), "runs_on");
    } else {
      t.equal(admin.length, 0, collection + ": no administration service");
    }
  });
});

// ---------------------------------------------------------------- Proxmox Backup Server

test("pbs_node_identity_services", (t) => {
  let r = t.collect("node_status", { testdata: "node_status.normal.json", parameters: L });
  t.equal(r.outcome, "ok", "outcome");
  let e = targetOf(r);
  t.equal(measuresOf(e, "cpu.utilisation"), [{ name: "cpu.utilisation", value: 0.03 * 100, unit: "%" }], "utilisation");
  t.equal(["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].map((n) => measuresOf(e, n)[0].value), [0.1, 0.2, 0.3], "loads");
  t.equal(measuresOf(e, "memory.total")[0].value, 17179869184, "total");
  t.equal(measuresOf(e, "memory.used")[0].value, 4294967296, "used, as the server gives it");
  t.equal(measuresOf(e, "uptime"), [{ name: "uptime", value: 1553050, unit: "s" }], "uptime");
  t.equal(measuresOf(e, "filesystem.size"), [{ name: "filesystem.size", value: 107374182400, unit: "By", component: env("/", "node_status") }], "root size");
  t.equal(measuresOf(e, "filesystem.used")[0].value, 21474836480, "root used");
  t.equal(stateOf(e, "certificate.fingerprint"), env("01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF", "node_status"), "fingerprint");
  t.assert(listed(e).includes("measures.temperature"), "temperature is listed");
  t.assert(listed(e).includes("name"), "the name is listed");
  r = t.collect("node_status", { testdata: "node_status.root_85.json", parameters: L });
  const size = measuresOf(targetOf(r), "filesystem.size")[0].value;
  const used = measuresOf(targetOf(r), "filesystem.used")[0].value;
  t.assert(Math.abs(used / size - 0.85) < 1e-9, "the root file system is 85 per cent full");
  t.equal(t.requests(), [], "no request");

  r = t.collect("identity", { testdata: "identity.normal.json", parameters: L });
  t.equal(r.outcome, "ok", "identity outcome");
  t.equal(targetOf(r).identifiers, [{ scheme: "pbs_instance_id", value: env("7f3c9a1e5b2d4c6f8a0b1c2d3e4f5a6b", "identity") }], "instance id");
  t.assert(!JSON.stringify(r.output).includes("machine_id"), "never emitted as machine_id");

  r = t.collect("services", { testdata: "services.one_stopped.json", parameters: L });
  t.equal(r.outcome, "ok", "services outcome");
  const services = r.output.entities.filter((e) => e.type === "service");
  t.equal(services.map((s) => s.key), ["service-0", "target_admin", "service-2"], "keys");
  t.equal(services.map((s) => text(s.name)), ["postfix", "proxmox-backup-proxy", "proxmox-backup"], "names");
  t.equal(services.map((s) => stateOf(s, "service.run_state")), ["stopped", "running", "running"], "run states");
  t.equal(r.output.links.map((l) => [l.type, l.from, l.to]), [
    ["runs_on", "service-0", "target"], ["runs_on", "target_admin", "target"], ["runs_on", "service-2", "target"]
  ], "links");

  t.answer("disks_zfs", L, file("disks_zfs.degraded.json"));
  r = t.collect("disks", { testdata: "disks.one_failed.json", parameters: L });
  t.equal(r.outcome, "ok", "disks outcome");
  e = targetOf(r);
  const disks = rowsOf(e, "disk.health");
  t.equal(disks.map((d) => d.health.value), ["passed", "failed"], "health words");
  t.equal(disks[0].device, { type: "text", value: env("/dev/sda", "disks") }, "device");
  t.equal(disks[0].wearout, { type: "quantity", value: 97, unit: "%" }, "wearout");
  t.assert(disks[1].wearout === undefined, "no wearout when the server gives none");
  t.equal(rowsOf(e, "storage.zfs_pool").map((p) => p.health.value), ["degraded", "online"], "pool health");
  t.equal(t.requests(), [{ collection: "disks_zfs", parameters: L }], "the pool request");
});

test("pbs_freshness_datastores_groups", (t) => {
  const apt = (update, repos, history, changelog, tasks) => {
    const nodeOnly = L;
    t.answer("apt_update", nodeOnly, update);
    t.answer("apt_repositories", nodeOnly, repos);
    t.answer("apt_history", nodeOnly, history);
    t.answer("apt_installed_changelog", { node: "localhost", package: "proxmox-backup-server" }, changelog);
    t.answer("apt_update_tasks", nodeOnly, tasks);
    const r = t.collect("apt_state", { testdata: "apt_state.normal.json", parameters: L });
    t.equal(r.outcome, "ok", "apt_state outcome");
    return r;
  };
  const sub = file("apt_repositories.no_subscription.json");
  const history = file("apt_history.with_install.json");
  const changelog = file("apt_installed_changelog.normal.json");
  const tasks = file("apt_update_tasks.one_ok.json");
  const item = (r) => targetOf(r).software[0];

  let mark = t.requests().length;
  let r = apt(file("apt_update.one_update.json"), sub, history, changelog, tasks);
  let sw = item(r);
  t.equal(sw.level, "firmware_os", "level");
  t.equal(sw.name, env("proxmox-backup-server", "apt_state"), "name");
  t.equal(sw.installed.version, env("3.2.7-1", "apt_state"), "installed version");
  t.equal(sw.latest.version, env("3.2.9-1", "apt_state"), "latest version from the update");
  t.equal(sw.channel, env("no-subscription", "apt_state"), "channel");
  t.equal(sw.installed.installed_at, { date: new Date(1765000000 * 1000).toISOString().slice(0, 10), label: "package-history install date" }, "install date from the package history");
  t.equal(sw.installed.version_published, { date: "2025-12-02", label: "changelog date" }, "changelog date");
  t.assert(sw.not_provided.includes("latest.version_published"), "latest date is listed");
  t.equal(Date.parse(stateOf(targetOf(r), "package_index.refreshed_at")), 1765100000 * 1000, "the age of the index");
  t.equal(t.requests().slice(mark).map((q) => q.collection), ["apt_update", "apt_repositories", "apt_history", "apt_installed_changelog", "apt_update_tasks"], "requests");
  t.equal(t.requests()[mark + 3], { collection: "apt_installed_changelog", parameters: { node: "localhost", package: "proxmox-backup-server" } }, "the changelog request");

  r = apt(file("apt_update.empty.json"), sub, history, changelog, tasks);
  sw = item(r);
  t.equal(sw.latest.version, env("3.2.7-1", "apt_state"), "no update: the latest version is the installed one");
  t.assert(!sw.not_provided.includes("latest.version"), "latest.version is not listed");
  r = apt({ failed: "executor_error" }, sub, history, changelog, tasks);
  t.assert(item(r).latest.version === undefined && item(r).not_provided.includes("latest.version"), "a failed update list lists the latest version");
  r = apt(file("apt_update.empty.json"), sub, { failed: "executor_error" }, { failed: "executor_error" }, file("apt_update_tasks.one_ok.json"));
  sw = item(r);
  t.assert(sw.not_provided.includes("installed.installed_at") && sw.not_provided.includes("installed.version_published"), "dates are listed without history and changelog");
  t.equal(sw.latest.version, env("3.2.7-1", "apt_state"), "the latest version is unchanged");

  // datastores
  const stores = () => {
    t.answer("datastore_usage", {}, file("datastore_usage.with_estimate.json"));
    t.answer("gc_status", {}, file("gc_status.ran_15_days_ago_and_never.json"));
    t.answer("permissions", {}, file("permissions.audit.json"));
  };
  stores();
  r = t.collect("datastores", file("datastores.two_stores.json"));
  t.equal(r.outcome, "ok", "datastores outcome");
  let rows = rowsOf(targetOf(r), "backup.datastore");
  t.equal(rows.length, 2, "two rows");
  const fifteenDaysAgo = new Date(Date.parse(COLLECTED_AT) - 15 * 86400 * 1000).toISOString().replace(".000Z", "Z");
  t.equal(rows[0], {
    name: { type: "text", value: env("store1", "datastores") },
    total: { type: "quantity", value: 2199023255552, unit: "By" },
    used: { type: "quantity", value: 1099511627776, unit: "By" },
    gc_scheduled: { type: "boolean", value: true },
    gc_ran: { type: "boolean", value: true },
    gc_last_ended: { type: "timestamp", value: fifteenDaysAgo },
    estimated_full: { type: "timestamp", value: new Date(1798000000 * 1000).toISOString().replace(".000Z", "Z") }
  }, "the first store");
  t.equal(rows[1], {
    name: { type: "text", value: env("store2", "datastores") },
    total: { type: "quantity", value: 1099511627776, unit: "By" },
    used: { type: "quantity", value: 549755813888, unit: "By" },
    gc_scheduled: { type: "boolean", value: false },
    gc_ran: { type: "boolean", value: false }
  }, "the second store: GC never ran");
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), false, "complete");
  t.equal(fifteenDaysAgo, "2026-11-25T08:30:00Z", "the recorded last run is 15 days before collected_at");

  t.answer("gc_status", {}, { failed: "executor_error" });
  r = t.collect("datastores", file("datastores.two_stores.json"));
  rows = rowsOf(targetOf(r), "backup.datastore");
  t.equal(rows.length, 2, "two rows without the GC status");
  rows.forEach((row) => {
    t.assert(row.gc_ran === undefined && row.gc_last_ended === undefined, "no GC field without the GC status");
    t.assert(row.total !== undefined && row.used !== undefined && row.gc_scheduled !== undefined, "the other fields stay");
  });
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), true, "incomplete without the GC status");
  stores();
  t.answer("datastore_usage", {}, { refused: "policy_refused" });
  r = t.collect("datastores", file("datastores.two_stores.json"));
  rows = rowsOf(targetOf(r), "backup.datastore");
  t.assert(rows[0].total === undefined && rows[0].used === undefined && rows[0].estimated_full === undefined, "no usage field without the usage");
  t.equal(rows[0].gc_ran, { type: "boolean", value: true }, "the GC fields stay");
  stores();
  t.answer("permissions", {}, file("permissions.narrow.json"));
  r = t.collect("datastores", file("datastores.two_stores.json"));
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), true, "a narrow token");

  // groups
  const one = { json: { data: [{ name: "store1" }] } };
  t.answer("permissions", {}, file("permissions.audit.json"));
  t.answer("namespaces", { store: "store1" }, file("namespaces.root_and_nested.json"));
  t.answer("groups_root", { store: "store1" }, file("groups_root.three_groups.json"));
  t.answer("groups_in_namespace", { store: "store1", ns: "a/b" }, file("groups_in_namespace.one_group.json"));
  mark = t.requests().length;
  r = t.collect("groups", one);
  t.equal(r.outcome, "ok", "groups outcome");
  rows = rowsOf(targetOf(r), "backup.group");
  t.equal(rows.map((g) => [text(g.namespace.value), g.type.value, text(g.id.value)]), [
    ["/", "vm", "100"], ["/", "container", "101"], ["/", "host", "nas-1"], ["a/b", "vm", "200"]
  ], "one row per recorded group");
  t.equal(rows[0].datastore, { type: "text", value: env("store1", "groups") }, "datastore");
  t.equal(rows[0].last_backup, { type: "timestamp", value: new Date(1795000000 * 1000).toISOString().replace(".000Z", "Z") }, "last backup");
  t.assert(r.output.entities.every((e) => e.type !== "guest"), "no guest entity");
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), false, "complete");
  t.equal(t.requests().slice(mark).map((q) => q.collection), ["permissions", "namespaces", "groups_root", "groups_in_namespace"], "requests");

  mark = t.requests().length;
  SCENARIOS.groups(t);
  r = t.collect("groups", file("datastores.two_stores.json"));
  const names = t.requests().slice(mark).map((q) => q.collection);
  t.equal(names.filter((n) => n === "namespaces").length, 2, "one namespaces request per datastore");
  t.equal(names.filter((n) => n === "groups_root").length, 2, "one groups_root request per datastore");
  t.equal(names.filter((n) => n === "groups_in_namespace").length, 2, "one request per nested namespace");
  t.equal(rowsOf(targetOf(r), "backup.group").length, 8, "eight groups");

  t.answer("permissions", {}, file("permissions.narrow.json"));
  r = t.collect("groups", one);
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), true, "a narrow token");

  t.answer("permissions", {}, file("permissions.audit.json"));
  t.answer("namespaces", { store: "store1" }, { failed: "executor_error" });
  t.answer("groups_root", { store: "store1" }, { failed: "executor_error" });
  r = t.collect("groups", one);
  t.equal(r.outcome, "ok", "failed datastore: outcome");
  t.equal(rowsOf(targetOf(r), "backup.group"), [], "a datastore whose requests fail gives no row");
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), true, "and the inventory may be incomplete");

  // The bound of 90 requests.
  const many = { json: { data: Array.from({ length: 50 }, (_, i) => ({ name: "s" + i })) } };
  for (let i = 0; i < 50; i++) {
    t.answer("namespaces", { store: "s" + i }, { json: { data: [] } });
    t.answer("groups_root", { store: "s" + i }, { json: { data: [] } });
  }
  t.answer("permissions", {}, file("permissions.audit.json"));
  mark = t.requests().length;
  r = t.collect("groups", many);
  t.equal(r.outcome, "ok", "many datastores: outcome");
  t.equal(t.requests().length - mark, 90, "at most 90 requests in all");
  t.equal(stateOf(targetOf(r), "inventory.may_be_incomplete"), true, "the bound makes the inventory incomplete");
});
