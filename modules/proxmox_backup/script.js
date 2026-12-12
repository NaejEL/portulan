// The mapping of the Proxmox Backup Server collections. Every string that comes from the
// server is wrapped with host.untrusted. A value the server does not give, or gives in
// another form, is left out and listed in not_provided: it is never 0, an empty text or
// null. Every device fact here is UNVERIFIED on a live device.

const PACKAGE = "proxmox-backup-server";
const STORE = /^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$/;
const NAMESPACE = /^[A-Za-z0-9][A-Za-z0-9_-]{0,31}(\/[A-Za-z0-9][A-Za-z0-9_-]{0,31}){0,6}$/;
const REQUEST_BOUND = 90;
const MONTHS = { jan: 1, feb: 2, mar: 3, apr: 4, may: 5, jun: 6, jul: 7, aug: 8, sep: 9, oct: 10, nov: 11, dec: 12 };

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const text = (v) => (typeof v === "string" && v.length > 0 ? v : null);
const number = (v) => {
  if (typeof v === "number" && Number.isFinite(v) && v >= 0) return v;
  if (typeof v === "string" && /^\d+(\.\d+)?$/.test(v)) return Number(v);
  return null;
};
const isTrue = (v) => v === 1 || v === true || v === "1" || v === "true";

const dataOf = (answer) => (isObject(answer) && answer.outcome === "collected" && isObject(answer.json) ? answer.json.data : undefined);
const listOf = (answer) => {
  const d = dataOf(answer);
  return Array.isArray(d) ? d : null;
};
const ownList = (input) => (isObject(input.json) && Array.isArray(input.json.data) ? input.json.data : []);

const timestamp = (seconds) => {
  const n = number(seconds);
  if (n === null || n <= 0 || n > 4e9) return null;
  return new Date(Math.floor(n) * 1000).toISOString().replace(/\.\d+Z$/, "Z");
};

const host_ = () => ({ type: "equipment", key: "target", coverage: "module_in_read", measures: [], states: [], records: [], not_provided: ["name"] });

const field = {
  text: (host, v) => ({ type: "text", value: host.untrusted(v) }),
  bytes: (v) => ({ type: "quantity", value: v, unit: "By" }),
  bool: (v) => ({ type: "boolean", value: v }),
  word: (v) => ({ type: "word", value: v }),
  time: (v) => ({ type: "timestamp", value: v }),
};

// Whether the permissions of the token on a path hold every named privilege.
const holds = (answer, path, names) => {
  const d = dataOf(answer);
  if (!isObject(d) || !isObject(d[path])) return false;
  return names.every((n) => isTrue(d[path][n]));
};

// ---------------------------------------------------------------- node

exports.node_status = function (host, input) {
  const e = host_();
  const d = isObject(input.json) && isObject(input.json.data) ? input.json.data : {};
  const add = (name, v, unit, component) => {
    if (v === null) return;
    const m = { name: name, value: v, unit: unit };
    if (component !== undefined) m.component = host.untrusted(component);
    e.measures.push(m);
  };
  const cpu = number(d.cpu);
  add("cpu.utilisation", cpu === null ? null : cpu * 100, "%");
  const load = Array.isArray(d.loadavg) ? d.loadavg : [];
  add("cpu.load_1m", number(load[0]), "1");
  add("cpu.load_5m", number(load[1]), "1");
  add("cpu.load_15m", number(load[2]), "1");
  const memory = isObject(d.memory) ? d.memory : {};
  add("memory.total", number(memory.total), "By");
  add("memory.used", number(memory.used), "By");
  const root = isObject(d.root) ? d.root : {};
  add("filesystem.size", number(root.total), "By", "/");
  add("filesystem.used", number(root.used), "By", "/");
  add("uptime", number(d.uptime), "s");
  ["cpu.utilisation", "cpu.load_1m", "cpu.load_5m", "cpu.load_15m", "memory.total", "memory.used", "filesystem.size", "filesystem.used", "uptime", "temperature"].forEach((n) => {
    if (!e.measures.some((m) => m.name === n)) e.not_provided.push("measures." + n);
  });
  const fingerprint = isObject(d.info) ? text(d.info.fingerprint) : null;
  if (fingerprint !== null) e.states.push({ name: "certificate.fingerprint", type: "text", value: host.untrusted(fingerprint) });
  else e.not_provided.push("states.certificate.fingerprint");
  return { entities: [e] };
};

exports.identity = function (host, input) {
  const e = host_();
  const d = isObject(input.json) && isObject(input.json.data) ? input.json.data : {};
  const id = text(d["pbs-instance-id"]);
  if (id !== null) e.identifiers = [{ scheme: "pbs_instance_id", value: host.untrusted(id) }];
  return { entities: [e] };
};

exports.services = function (host, input) {
  const entities = [host_()];
  const links = [];
  let proxy = false;
  ownList(input).forEach((row, index) => {
    if (!isObject(row)) return;
    const isProxy = !proxy && row.service === "proxmox-backup-proxy";
    if (isProxy) proxy = true;
    const label = text(row.name) !== null ? row.name : text(row.service);
    const s = {
      type: "service",
      key: isProxy ? "target_admin" : "service-" + index,
      coverage: "module_in_read",
      states: [{ name: "service.run_state", type: "word", value: row.state === "running" ? "running" : "stopped" }],
      not_provided: [],
    };
    if (label !== null) s.name = host.untrusted(label);
    else s.not_provided.push("name");
    entities.push(s);
    links.push({ type: "runs_on", from: s.key, to: "target" });
  });
  return { entities: entities, links: links };
};

// ---------------------------------------------------------------- disks

const diskHealth = (v) => {
  const w = typeof v === "string" ? v.toUpperCase() : "";
  return w === "PASSED" || w === "OK" ? "passed" : w === "FAILED" ? "failed" : "unknown";
};
const POOL_HEALTH = { ONLINE: "online", DEGRADED: "degraded", FAULTED: "faulted", OFFLINE: "offline", UNAVAIL: "unavailable", UNAVAILABLE: "unavailable", REMOVED: "removed" };
const poolHealth = (v) => {
  const w = typeof v === "string" ? v.toUpperCase() : "";
  return Object.prototype.hasOwnProperty.call(POOL_HEALTH, w) ? POOL_HEALTH[w] : "unknown";
};

exports.disks = function (host, input) {
  const e = host_();
  const node = input.parameters.node;
  const pools = listOf(host.collect("disks_zfs", { node: node }));
  ownList(input).forEach((d) => {
    if (!isObject(d)) return;
    const fields = {};
    if (text(d.devpath) !== null) fields.device = field.text(host, d.devpath);
    if (text(d.model) !== null) fields.model = field.text(host, d.model);
    if (text(d.serial) !== null) fields.serial = field.text(host, d.serial);
    if (number(d.size) !== null) fields.size = field.bytes(number(d.size));
    fields.health = field.word(diskHealth(d.status));
    if (number(d.wearout) !== null) fields.wearout = { type: "quantity", value: number(d.wearout), unit: "%" };
    e.records.push({ dataset: "disk.health", fields: fields });
  });
  (pools || []).forEach((p) => {
    if (!isObject(p)) return;
    const fields = {};
    if (text(p.name) !== null) fields.name = field.text(host, p.name);
    if (number(p.size) !== null) fields.size = field.bytes(number(p.size));
    if (number(p.alloc) !== null) fields.allocated = field.bytes(number(p.alloc));
    if (number(p.free) !== null) fields.free = field.bytes(number(p.free));
    fields.health = field.word(poolHealth(p.health));
    e.records.push({ dataset: "storage.zfs_pool", fields: fields });
  });
  return { entities: [e] };
};

// ---------------------------------------------------------------- apt

// A date (YYYY-MM-DD) from an epoch, an ISO date or an RFC 2822 date, or null.
const dateOf = (v) => {
  let y;
  let m;
  let d;
  if (typeof v === "number") {
    const s = timestamp(v);
    return s === null ? null : s.slice(0, 10);
  }
  if (typeof v !== "string") return null;
  let match = /^(\d{4})-(\d{2})-(\d{2})(?:$|[T ])/.exec(v);
  if (match !== null) {
    y = Number(match[1]);
    m = Number(match[2]);
    d = Number(match[3]);
  } else {
    match = /^(?:[A-Za-z]{3}, )?(\d{1,2}) ([A-Za-z]{3}) (\d{4})\b/.exec(v);
    if (match === null || MONTHS[match[2].toLowerCase()] === undefined) return null;
    d = Number(match[1]);
    m = MONTHS[match[2].toLowerCase()];
    y = Number(match[3]);
  }
  const leap = y % 4 === 0 && (y % 100 !== 0 || y % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  if (m < 1 || m > 12 || d < 1 || d > days[m - 1]) return null;
  return String(y).padStart(4, "0") + "-" + String(m).padStart(2, "0") + "-" + String(d).padStart(2, "0");
};

exports.apt_state = function (host, input) {
  const e = host_();
  const node = input.parameters.node;
  const versions = ownList(input);
  const update = listOf(host.collect("apt_update", { node: node }));
  const repos = dataOf(host.collect("apt_repositories", { node: node }));
  const history = listOf(host.collect("apt_history", { node: node }));
  const changelog = listOf(host.collect("apt_installed_changelog", { node: node, package: PACKAGE }));
  const tasks = listOf(host.collect("apt_update_tasks", { node: node }));

  const sw = {
    level: "firmware_os",
    name: host.untrusted(PACKAGE),
    installed: {},
    latest: {},
    not_provided: ["series.name", "series.maintenance", "latest.version_published"],
  };
  const read = isObject(input.json) && Array.isArray(input.json.data);
  const row = versions.find((r) => isObject(r) && r.Package === PACKAGE);
  const installed = row === undefined ? null : text(row.OldVersion) !== null ? row.OldVersion : text(row.Version);
  if (installed !== null) sw.installed.version = host.untrusted(installed);
  else sw.not_provided.push("installed.version");

  let latest = null;
  if (update !== null && read) {
    const pending = update.find((r) => isObject(r) && r.Package === PACKAGE);
    latest = pending === undefined ? installed : text(pending.Version);
  }
  if (latest !== null) sw.latest.version = host.untrusted(latest);
  else sw.not_provided.push("latest.version");

  let channel = null;
  if (isObject(repos) && Array.isArray(repos["standard-repos"])) {
    const found = repos["standard-repos"].find((r) => isObject(r) && isTrue(r.status) && typeof r.handle === "string" && /enterprise|no-subscription|test/.test(r.handle));
    if (found !== undefined) channel = found.handle;
  }
  if (channel !== null) sw.channel = host.untrusted(channel);
  else sw.not_provided.push("channel");

  // The last transaction that installed the installed version.
  let installedAt = null;
  if (installed !== null && history !== null) {
    let best = null;
    history.forEach((t) => {
      if (!isObject(t) || !Array.isArray(t.packages) || number(t["end-time"]) === null) return;
      if (t.packages.some((p) => isObject(p) && p.package === PACKAGE && p["new-version"] === installed) && (best === null || number(t["end-time"]) > best)) {
        best = number(t["end-time"]);
      }
    });
    installedAt = best === null ? null : dateOf(best);
  }
  if (installedAt !== null) sw.installed.installed_at = { date: installedAt, label: "package-history install date" };
  else sw.not_provided.push("installed.installed_at");

  let published = null;
  if (installed !== null && changelog !== null) {
    const entry = changelog.find((c) => isObject(c) && c.version === installed);
    if (entry !== undefined) published = dateOf(entry.date);
  }
  if (published !== null) sw.installed.version_published = { date: published, label: "changelog date" };
  else sw.not_provided.push("installed.version_published");
  e.software = [sw];

  let refreshed = null;
  (tasks || []).forEach((t) => {
    if (isObject(t) && t.status === "OK" && number(t.endtime) !== null && (refreshed === null || number(t.endtime) > refreshed)) refreshed = number(t.endtime);
  });
  const stamp = refreshed === null ? null : timestamp(refreshed);
  if (stamp !== null) e.states.push({ name: "package_index.refreshed_at", type: "timestamp", value: stamp });
  else e.not_provided.push("states.package_index.refreshed_at");
  return { entities: [e] };
};

// ---------------------------------------------------------------- datastores and groups

exports.datastores = function (host, input) {
  const e = host_();
  const usageAnswer = host.collect("datastore_usage", {});
  const gcAnswer = host.collect("gc_status", {});
  const permissions = host.collect("permissions", {});
  const usage = listOf(usageAnswer);
  const gc = listOf(gcAnswer);
  const complete = usage !== null && gc !== null && holds(permissions, "/datastore", ["Datastore.Audit"]);
  ownList(input).forEach((config) => {
    if (!isObject(config) || text(config.name) === null) return;
    const fields = { name: field.text(host, config.name) };
    const used = usage === null ? undefined : usage.find((u) => isObject(u) && u.store === config.name);
    if (used !== undefined) {
      if (number(used.total) !== null) fields.total = field.bytes(number(used.total));
      if (number(used.used) !== null) fields.used = field.bytes(number(used.used));
      const full = timestamp(used["estimated-full-date"]);
      if (full !== null) fields.estimated_full = field.time(full);
    }
    fields.gc_scheduled = field.bool(config["gc-schedule"] !== undefined && config["gc-schedule"] !== null);
    const status = gc === null ? undefined : gc.find((g) => isObject(g) && g.store === config.name);
    if (status !== undefined) {
      const ended = status["last-run-endtime"];
      if (ended === undefined) {
        // The explicit "GC never ran".
        fields.gc_ran = field.bool(false);
      } else if (timestamp(ended) !== null) {
        fields.gc_ran = field.bool(true);
        fields.gc_last_ended = field.time(timestamp(ended));
      }
    }
    e.records.push({ dataset: "backup.datastore", fields: fields });
  });
  e.states.push({ name: "inventory.may_be_incomplete", type: "boolean", value: !complete });
  return { entities: [e] };
};

const GROUP_TYPES = { vm: "vm", ct: "container", host: "host" };

exports.groups = function (host, input) {
  const e = host_();
  let count = 0;
  let complete = true;
  const ask = (name, parameters) => {
    if (count >= REQUEST_BOUND) {
      complete = false;
      return null;
    }
    count += 1;
    return host.collect(name, parameters);
  };
  const rowsOf = (answer, store, namespace) => {
    const list = listOf(answer);
    if (list === null) {
      complete = false;
      return;
    }
    list.forEach((g) => {
      const kind = isObject(g) && typeof g["backup-type"] === "string" && Object.prototype.hasOwnProperty.call(GROUP_TYPES, g["backup-type"]) ? GROUP_TYPES[g["backup-type"]] : null;
      if (kind === null || text(g["backup-id"]) === null) return;
      const fields = {
        datastore: field.text(host, store),
        namespace: field.text(host, namespace),
        type: field.word(kind),
        id: field.text(host, g["backup-id"]),
      };
      const last = timestamp(g["last-backup"]);
      if (last !== null) fields.last_backup = field.time(last);
      e.records.push({ dataset: "backup.group", fields: fields });
    });
  };

  if (!holds(ask("permissions", {}), "/datastore", ["Datastore.Audit"])) complete = false;
  ownList(input).forEach((config) => {
    if (!isObject(config) || typeof config.name !== "string" || !STORE.test(config.name)) {
      complete = false;
      return;
    }
    const store = config.name;
    const namespaces = ask("namespaces", { store: store });
    const nested = [];
    const known = namespaces === null ? null : listOf(namespaces);
    if (known === null) complete = false;
    (known || []).forEach((n) => {
      const ns = isObject(n) ? n.ns : undefined;
      if (ns === undefined || ns === "" || ns === "/") return;
      if (typeof ns !== "string" || !NAMESPACE.test(ns)) {
        complete = false;
        return;
      }
      if (!nested.includes(ns)) nested.push(ns);
    });
    const root = ask("groups_root", { store: store });
    if (root === null) complete = false;
    else rowsOf(root, store, "/");
    nested.forEach((ns) => {
      const answer = ask("groups_in_namespace", { store: store, ns: ns });
      if (answer === null) complete = false;
      else rowsOf(answer, store, ns);
    });
  });
  e.states.push({ name: "inventory.may_be_incomplete", type: "boolean", value: !complete });
  return { entities: [e] };
};
