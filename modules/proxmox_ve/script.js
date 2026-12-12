// The mapping of the Proxmox VE collections. Every string that comes from the node is
// wrapped with host.untrusted. A value the node does not give, or gives in another form,
// is left out and listed in not_provided: it is never 0, an empty text or null.
// Every device fact here is UNVERIFIED on a live device.

const NODE = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/;
const MAC = /^[0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){5}$/;
const GUEST_LIMIT = 90;

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const text = (v) => (typeof v === "string" && v.length > 0 ? v : null);
const number = (v) => {
  if (typeof v === "number" && Number.isFinite(v) && v >= 0) return v;
  if (typeof v === "string" && /^\d+(\.\d+)?$/.test(v)) return Number(v);
  return null;
};
const isTrue = (v) => v === 1 || v === true || v === "1" || v === "true";
const flag = (v) => (isTrue(v) ? true : v === 0 || v === false || v === "0" || v === "false" ? false : null);

// The `data` member of a collected answer, or undefined.
const dataOf = (answer) => (isObject(answer) && answer.outcome === "collected" && isObject(answer.json) ? answer.json.data : undefined);
// The list a collected answer holds, or null when the answer was not read.
const listOf = (answer) => {
  const d = dataOf(answer);
  return Array.isArray(d) ? d : null;
};

// Seconds since the epoch to an RFC 3339 timestamp in UTC, or null.
const timestamp = (seconds) => {
  const n = number(seconds);
  if (n === null || n <= 0 || n > 4e9) return null;
  return new Date(Math.floor(n) * 1000).toISOString().replace(/\.\d+Z$/, "Z");
};

const finish = (e, names) => {
  names.forEach((n) => {
    if (!e.measures.some((m) => m.name === n)) e.not_provided.push("measures." + n);
  });
};

const field = {
  text: (host, v) => ({ type: "text", value: host.untrusted(v) }),
  bytes: (v) => ({ type: "quantity", value: v, unit: "By" }),
  bool: (v) => ({ type: "boolean", value: v }),
  word: (v) => ({ type: "word", value: v }),
};

// ---------------------------------------------------------------- nodes

// The names of the nodes of a `/nodes` answer that can be requested and keyed.
const nodesOf = (input) => {
  const rows = isObject(input.json) && Array.isArray(input.json.data) ? input.json.data : [];
  const seen = new Set();
  const out = [];
  rows.forEach((r) => {
    if (!isObject(r) || typeof r.node !== "string" || !NODE.test(r.node) || ("node-" + r.node).length > 64) return;
    if (seen.has(r.node)) return;
    seen.add(r.node);
    out.push({ name: r.node, online: r.status === "online" });
  });
  return out;
};

// What `cluster_status` says: the local node, and the address of each node.
const clusterStatus = (host) => {
  const rows = listOf(host.collect("cluster_status", {}));
  const info = { local: null, ips: new Map() };
  (rows || []).forEach((r) => {
    if (!isObject(r) || r.type !== "node" || typeof r.name !== "string") return;
    if (info.local === null && isTrue(r.local)) info.local = r.name;
    if (text(r.ip) !== null) info.ips.set(r.name, r.ip);
  });
  return info;
};

const keyOf = (cs, name) => (cs.local === name ? "target" : "node-" + name);

const nodeEntity = (host, name, cs, online) => {
  const e = {
    type: "equipment",
    key: keyOf(cs, name),
    name: host.untrusted(name),
    identifiers: [{ scheme: "hostname", value: host.untrusted(name) }],
    coverage: "module_in_read",
    measures: [],
    states: [],
    records: [],
    not_provided: [],
  };
  if (cs.ips.has(name)) e.identifiers.push({ scheme: "ip_address", value: host.untrusted(cs.ips.get(name)) });
  if (online !== undefined) e.states.push({ name: "node.online", type: "boolean", value: online });
  return e;
};

// `inventory.may_be_incomplete` goes on the target; with no target, on every node.
const placeIncomplete = (entities, value) => {
  const hosts = entities.filter((e) => e.type === "equipment");
  const target = hosts.filter((e) => e.key === "target");
  (target.length > 0 ? target : hosts).forEach((e) => {
    e.states.push({ name: "inventory.may_be_incomplete", type: "boolean", value: value });
  });
};

// Whether the permissions of the token on a path hold every named privilege.
const holds = (answer, path, names) => {
  const d = dataOf(answer);
  if (!isObject(d) || !isObject(d[path])) return false;
  return names.every((n) => isTrue(d[path][n]));
};

// ---------------------------------------------------------------- health

exports.health = function (host, input) {
  const nodes = nodesOf(input);
  const cs = clusterStatus(host);
  const entities = [];
  const links = [];
  nodes.forEach((n) => {
    const e = nodeEntity(host, n.name, cs, n.online);
    if (n.online) {
      const d = dataOf(host.collect("node_status", { node: n.name }));
      if (isObject(d)) {
        const cpu = number(d.cpu);
        if (cpu !== null) e.measures.push({ name: "cpu.utilisation", value: cpu * 100, unit: "%" });
        const memory = isObject(d.memory) ? d.memory : {};
        const total = number(memory.total);
        const available = number(memory.available);
        const used = total !== null && available !== null ? total - available : number(memory.used);
        if (total !== null) e.measures.push({ name: "memory.total", value: total, unit: "By" });
        if (used !== null && used >= 0) e.measures.push({ name: "memory.used", value: used, unit: "By" });
        const root = isObject(d.rootfs) ? d.rootfs : {};
        if (number(root.total) !== null) e.measures.push({ name: "filesystem.size", value: number(root.total), unit: "By", component: host.untrusted("/") });
        if (number(root.used) !== null) e.measures.push({ name: "filesystem.used", value: number(root.used), unit: "By", component: host.untrusted("/") });
        if (number(d.uptime) !== null) e.measures.push({ name: "uptime", value: number(d.uptime), unit: "s" });
        const load = Array.isArray(d.loadavg) ? d.loadavg : [];
        ["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].forEach((name, i) => {
          if (number(load[i]) !== null) e.measures.push({ name: name, value: number(load[i]), unit: "1" });
        });
      }
    }
    // The API gives no temperature (a gap, never a zero).
    finish(e, ["cpu.utilisation", "cpu.load_1m", "cpu.load_5m", "cpu.load_15m", "memory.total", "memory.used", "filesystem.size", "filesystem.used", "uptime", "temperature"]);
    entities.push(e);
  });
  if (nodes.some((n) => n.name === cs.local)) {
    entities.push({ type: "service", key: "target_admin", name: host.untrusted("web interface"), coverage: "module_in_read" });
    links.push({ type: "runs_on", from: "target_admin", to: "target" });
  }
  return { entities: entities, links: links };
};

// ---------------------------------------------------------------- storage and disks

exports.storage = function (host, input) {
  const nodes = nodesOf(input);
  const cs = clusterStatus(host);
  const complete = holds(host.collect("permissions", {}), "/", ["VM.Audit", "Datastore.Audit"]);
  const entities = nodes.map((n) => {
    const e = nodeEntity(host, n.name, cs, n.online);
    if (!n.online) return e;
    (listOf(host.collect("node_storage", { node: n.name })) || []).forEach((row) => {
      if (!isObject(row) || text(row.storage) === null) return;
      const fields = { name: field.text(host, row.storage) };
      if (text(row.type) !== null) fields.type = field.text(host, row.type);
      if (number(row.total) !== null) fields.total = field.bytes(number(row.total));
      if (number(row.used) !== null) fields.used = field.bytes(number(row.used));
      if (flag(row.shared) !== null) fields.shared = field.bool(flag(row.shared));
      if (flag(row.active) !== null) fields.active = field.bool(flag(row.active));
      e.records.push({ dataset: "hypervisor.storage", fields: fields });
    });
    return e;
  });
  placeIncomplete(entities, !complete);
  return { entities: entities };
};

const diskHealth = (v) => {
  const w = typeof v === "string" ? v.toUpperCase() : "";
  return w === "PASSED" || w === "OK" ? "passed" : w === "FAILED" ? "failed" : "unknown";
};

const POOL_HEALTH = { ONLINE: "online", DEGRADED: "degraded", FAULTED: "faulted", OFFLINE: "offline", UNAVAIL: "unavailable", UNAVAILABLE: "unavailable", REMOVED: "removed" };
const poolHealth = (v) => {
  const w = typeof v === "string" ? v.toUpperCase() : "";
  return Object.prototype.hasOwnProperty.call(POOL_HEALTH, w) ? POOL_HEALTH[w] : "unknown";
};

// The two datasets of a node's disks. `statusKey` is the member that holds the SMART verdict.
const diskRecords = (host, disks, pools, statusKey) => {
  const records = [];
  (disks || []).forEach((d) => {
    if (!isObject(d)) return;
    const fields = {};
    if (text(d.devpath) !== null) fields.device = field.text(host, d.devpath);
    if (text(d.model) !== null) fields.model = field.text(host, d.model);
    if (text(d.serial) !== null) fields.serial = field.text(host, d.serial);
    if (number(d.size) !== null) fields.size = field.bytes(number(d.size));
    fields.health = field.word(diskHealth(d[statusKey]));
    if (number(d.wearout) !== null) fields.wearout = { type: "quantity", value: number(d.wearout), unit: "%" };
    records.push({ dataset: "disk.health", fields: fields });
  });
  (pools || []).forEach((p) => {
    if (!isObject(p)) return;
    const fields = {};
    if (text(p.name) !== null) fields.name = field.text(host, p.name);
    if (number(p.size) !== null) fields.size = field.bytes(number(p.size));
    if (number(p.alloc) !== null) fields.allocated = field.bytes(number(p.alloc));
    if (number(p.free) !== null) fields.free = field.bytes(number(p.free));
    fields.health = field.word(poolHealth(p.health));
    records.push({ dataset: "storage.zfs_pool", fields: fields });
  });
  return records;
};

exports.disks = function (host, input) {
  const nodes = nodesOf(input);
  const cs = clusterStatus(host);
  const entities = nodes.map((n) => {
    const e = nodeEntity(host, n.name, cs, n.online);
    if (n.online) {
      const disks = listOf(host.collect("disks_list", { node: n.name }));
      const pools = listOf(host.collect("disks_zfs", { node: n.name }));
      e.records = diskRecords(host, disks, pools, "health");
    }
    return e;
  });
  return { entities: entities };
};

// ---------------------------------------------------------------- guests

// The guests of a `cluster/resources` answer: a virtual machine or a container with a VMID.
const guestRows = (input) => {
  const rows = isObject(input.json) && Array.isArray(input.json.data) ? input.json.data : [];
  const seen = new Set();
  const out = [];
  rows.forEach((r) => {
    if (!isObject(r) || (r.type !== "qemu" && r.type !== "lxc")) return;
    if (!Number.isSafeInteger(r.vmid) || r.vmid <= 0 || seen.has(r.vmid)) return;
    seen.add(r.vmid);
    out.push({
      vmid: r.vmid,
      type: r.type,
      name: text(r.name),
      node: typeof r.node === "string" && NODE.test(r.node) && ("node-" + r.node).length <= 64 ? r.node : null,
      status: r.status,
      template: isTrue(r.template),
      pool: text(r.pool),
    });
  });
  return out;
};

const guestEntity = (host, g) => {
  const e = {
    type: "guest",
    key: "guest-" + g.vmid,
    identifiers: [{ scheme: "vmid", value: host.untrusted(String(g.vmid)) }],
    coverage: "module_in_read",
    states: [],
    records: [],
    not_provided: [],
  };
  if (g.name !== null) e.name = host.untrusted(g.name);
  else e.not_provided.push("name");
  return e;
};

// The nodes the guests run on, and the local node, as entities.
const nodeEntities = (host, guests, cs) => {
  const names = [];
  guests.forEach((g) => {
    if (g.node !== null && !names.includes(g.node)) names.push(g.node);
  });
  if (cs.local !== null && NODE.test(cs.local) && !names.includes(cs.local)) names.push(cs.local);
  return names.map((n) => nodeEntity(host, n, cs, undefined));
};

const ids = (v) => (typeof v === "string" || typeof v === "number" ? String(v).split(",").map((s) => s.trim()).filter((s) => s.length > 0) : []);

// A job is active unless its `enabled` is 0 or false. It resolves to a guest by `all`
// less `exclude`, by the `vmid` list or by the pool.
const resolves = (job, g) => {
  if (!isObject(job) || job.enabled === 0 || job.enabled === false || job.enabled === "0") return false;
  if (typeof job.node === "string" && job.node.length > 0 && job.node !== g.node) return false;
  const id = String(g.vmid);
  if (isTrue(job.all) && !ids(job.exclude).includes(id)) return true;
  if (ids(job.vmid).includes(id)) return true;
  return text(job.pool) !== null && g.pool !== null && job.pool === g.pool;
};

exports.guests = function (host, input) {
  const guests = guestRows(input);
  const cs = clusterStatus(host);
  const complete = holds(host.collect("permissions", {}), "/", ["VM.Audit", "Datastore.Audit"]);
  const jobs = listOf(host.collect("cluster_backup", {}));
  const missed = listOf(host.collect("not_backed_up", {}));
  const storages = listOf(host.collect("storage_config", {})) || [];

  const nodes = nodeEntities(host, guests, cs);
  const entities = nodes.slice();
  const links = [];
  guests.forEach((g) => {
    const e = guestEntity(host, g);
    e.states.push({ name: "guest.kind", type: "word", value: g.type === "qemu" ? "vm" : "container" });
    e.states.push({ name: "guest.run_state", type: "word", value: g.status === "running" ? "running" : g.status === "stopped" ? "stopped" : "other" });
    e.states.push({ name: "guest.template", type: "boolean", value: g.template });

    const matching = jobs === null ? [] : jobs.filter((j) => resolves(j, g));
    const listed = missed !== null && missed.some((r) => isObject(r) && Number(r.vmid) === g.vmid);
    if (listed && matching.length === 0) e.states.push({ name: "backup.job_covered", type: "boolean", value: false });
    else if (!listed && matching.length > 0) e.states.push({ name: "backup.job_covered", type: "boolean", value: true });
    else e.not_provided.push("states.backup.job_covered");

    matching.forEach((job) => {
      const fields = { guest_id: field.text(host, String(g.vmid)), guest_kind: field.word(g.type === "qemu" ? "vm" : "container") };
      if (text(job.storage) !== null) {
        fields.storage = field.text(host, job.storage);
        const config = storages.find((s) => isObject(s) && s.storage === job.storage && s.type === "pbs");
        if (config !== undefined) {
          if (text(config.server) !== null) fields.server_address = field.text(host, config.server);
          if (text(config.datastore) !== null) fields.datastore = field.text(host, config.datastore);
          fields.namespace = field.text(host, text(config.namespace) !== null ? config.namespace : "/");
          if (text(config.fingerprint) !== null) fields.fingerprint = field.text(host, config.fingerprint);
        }
      }
      e.records.push({ dataset: "backup.target", fields: fields });
    });

    entities.push(e);
    if (g.node !== null) links.push({ type: "hosted_on", from: e.key, to: keyOf(cs, g.node) });
  });
  placeIncomplete(nodes, !complete);
  return { entities: entities, links: links };
};

const SMBIOS_UUID = /(?:^|,)uuid=([0-9A-Fa-f-]{8,64})(?:,|$)/;
const NET_MAC = /(?:^|,)[A-Za-z0-9_]+=((?:[0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2})(?:,|$)/;

exports.guest_identifiers = function (host, input) {
  const guests = guestRows(input).sort((a, b) => a.vmid - b.vmid);
  const cs = clusterStatus(host);
  const entities = nodeEntities(host, guests, cs);
  guests.forEach((g, index) => {
    const e = guestEntity(host, g);
    if (index < GUEST_LIMIT && g.node !== null) {
      const answer = g.type === "qemu"
        ? host.collect("qemu_config", { node: g.node, vmid: g.vmid })
        : host.collect("lxc_interfaces", { node: g.node, vmid: g.vmid });
      const d = dataOf(answer);
      if (g.type === "qemu" && isObject(d)) {
        const uuid = typeof d.smbios1 === "string" ? SMBIOS_UUID.exec(d.smbios1) : null;
        if (uuid !== null) e.identifiers.push({ scheme: "smbios_uuid", value: host.untrusted(uuid[1]) });
        Object.keys(d).sort().forEach((k) => {
          const mac = /^net\d+$/.test(k) && typeof d[k] === "string" ? NET_MAC.exec(d[k]) : null;
          if (mac !== null) e.identifiers.push({ scheme: "mac_address", value: host.untrusted(mac[1]) });
        });
      } else if (g.type === "lxc" && Array.isArray(d)) {
        d.forEach((nic) => {
          if (!isObject(nic) || nic.name === "lo") return;
          if (typeof nic.hwaddr === "string" && MAC.test(nic.hwaddr)) e.identifiers.push({ scheme: "mac_address", value: host.untrusted(nic.hwaddr) });
          ["inet", "inet6"].forEach((k) => {
            const address = typeof nic[k] === "string" ? nic[k].replace(/\/\d+$/, "") : "";
            if (address.length > 0) e.identifiers.push({ scheme: "ip_address", value: host.untrusted(address) });
          });
        });
      }
    }
    entities.push(e);
  });
  if (guests.length > GUEST_LIMIT) placeIncomplete(entities.filter((e) => e.type === "equipment"), true);
  return { entities: entities };
};

// ---------------------------------------------------------------- freshness

// The newest successful `aptupdate` task, as a timestamp, or null.
const refreshedAt = (answer) => {
  const tasks = listOf(answer);
  let best = null;
  (tasks || []).forEach((t) => {
    if (isObject(t) && t.status === "OK" && number(t.endtime) !== null && (best === null || number(t.endtime) > best)) best = number(t.endtime);
  });
  return best === null ? null : timestamp(best);
};

exports.freshness = function (host, input) {
  const nodes = nodesOf(input);
  const cs = clusterStatus(host);
  const entities = nodes.map((n) => {
    const e = nodeEntity(host, n.name, cs, n.online);
    if (!n.online) return e;
    const versions = listOf(host.collect("apt_versions", { node: n.name }));
    const update = listOf(host.collect("apt_update", { node: n.name }));
    const repos = dataOf(host.collect("apt_repositories", { node: n.name }));
    const stamp = refreshedAt(host.collect("apt_update_tasks", { node: n.name }));

    const sw = {
      level: "firmware_os",
      name: host.untrusted("proxmox-ve"),
      installed: {},
      latest: {},
      not_provided: ["series.name", "series.maintenance", "installed.version_published", "installed.installed_at", "latest.version_published"],
    };
    let installed = null;
    if (versions !== null) {
      const row = versions.find((r) => isObject(r) && r.Package === "pve-manager");
      if (row !== undefined) installed = text(row.OldVersion) !== null ? row.OldVersion : text(row.Version);
    }
    if (installed !== null) sw.installed.version = host.untrusted(installed);
    else sw.not_provided.push("installed.version");

    let latest = null;
    if (update !== null && versions !== null) {
      const row = update.find((r) => isObject(r) && r.Package === "pve-manager");
      if (row !== undefined) latest = text(row.Version);
      else latest = installed;
    }
    if (latest !== null) sw.latest.version = host.untrusted(latest);
    else sw.not_provided.push("latest.version");

    let channel = null;
    if (isObject(repos) && Array.isArray(repos["standard-repos"])) {
      const row = repos["standard-repos"].find((r) => isObject(r) && isTrue(r.status) && typeof r.handle === "string" && /enterprise|no-subscription|test/.test(r.handle));
      if (row !== undefined) channel = row.handle;
    }
    if (channel !== null) sw.channel = host.untrusted(channel);
    else sw.not_provided.push("channel");
    e.software = [sw];

    if (stamp !== null) e.states.push({ name: "package_index.refreshed_at", type: "timestamp", value: stamp });
    else e.not_provided.push("states.package_index.refreshed_at");
    return e;
  });
  return { entities: entities };
};
