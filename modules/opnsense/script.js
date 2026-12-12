// The mapping of the OPNsense collections. Every string that comes from the firewall or
// from the site of the latest version is wrapped with host.untrusted. A value the source
// does not give, gives as "N/A" or gives in another form is left out and listed in
// not_provided: it is never 0, an empty text or null.

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const text = (v) => (typeof v === "string" && v.length > 0 ? v : null);

// A number, or a text that holds only a number. Anything else is not a number.
const number = (v) => {
  if (typeof v === "number" && Number.isFinite(v) && v >= 0) return v;
  if (typeof v === "string" && /^\d+(\.\d+)?$/.test(v)) return Number(v);
  return null;
};

const firewall = () => ({ type: "equipment", key: "target", coverage: "module_in_read", measures: [], states: [], not_provided: [] });

// Lists the measures that were not emitted, and the name when it is absent.
const finish = (e, names) => {
  names.forEach((n) => {
    if (!e.measures.some((m) => m.name === n)) e.not_provided.push("measures." + n);
  });
  if (e.name === undefined) e.not_provided.push("name");
  return { entities: [e] };
};

exports.system_resources = function (host, input) {
  const e = firewall();
  const memory = isObject(input.json) && isObject(input.json.memory) ? input.json.memory : {};
  const add = (name, v) => {
    const value = number(v);
    if (value !== null) e.measures.push({ name: name, value: value, unit: "By" });
  };
  add("memory.total", memory.total);
  add("memory.used", memory.used);
  add("memory.zfs_arc", memory.arc);
  return finish(e, ["memory.total", "memory.used"]);
};

exports.system_temperature = function (host, input) {
  const e = firewall();
  const rows = Array.isArray(input.json) ? input.json : [];
  rows.forEach((row) => {
    if (!isObject(row)) return;
    const device = text(row.device);
    const raw = row.temperature;
    const value = typeof raw === "number" && Number.isFinite(raw) ? raw
      : typeof raw === "string" && /^-?\d+(\.\d+)?$/.test(raw) ? Number(raw) : null;
    if (device !== null && value !== null) {
      e.measures.push({ name: "temperature", value: value, unit: "Cel", component: host.untrusted(device) });
    }
  });
  return finish(e, ["temperature"]);
};

const UPTIME = /^(?:(\d+) days?, )?(\d{1,2}):(\d{2}):(\d{2})$/;

// "0.07, 0.14, 0.15" gives three numbers; anything else gives none.
const loadsOf = (v) => {
  if (typeof v !== "string") return null;
  const parts = v.split(",").map((p) => p.trim());
  if (parts.length !== 3 || !parts.every((p) => /^\d+(\.\d+)?$/.test(p))) return null;
  return parts.map(Number);
};

exports.system_time = function (host, input) {
  const e = firewall();
  const data = isObject(input.json) ? input.json : {};
  const loads = loadsOf(data.loadavg);
  if (loads !== null) {
    e.measures.push({ name: "cpu.load_1m", value: loads[0], unit: "1" });
    e.measures.push({ name: "cpu.load_5m", value: loads[1], unit: "1" });
    e.measures.push({ name: "cpu.load_15m", value: loads[2], unit: "1" });
  }
  const m = typeof data.uptime === "string" ? UPTIME.exec(data.uptime) : null;
  if (m !== null) {
    const days = m[1] === undefined ? 0 : Number(m[1]);
    e.measures.push({ name: "uptime", value: days * 86400 + Number(m[2]) * 3600 + Number(m[3]) * 60 + Number(m[4]), unit: "s" });
  }
  return finish(e, ["cpu.load_1m", "cpu.load_5m", "cpu.load_15m", "uptime"]);
};

// The executor dropped the average since boot and kept the next event. No item is a gap,
// never a zero.
exports.cpu_usage = function (host, input) {
  const e = firewall();
  const item = Array.isArray(input.items) && input.items.length > 0 ? input.items[0] : null;
  let reading = null;
  if (isObject(item) && isObject(item.value) && typeof item.value.untrusted_text === "string") {
    try {
      reading = JSON.parse(item.value.untrusted_text);
    } catch (err) {
      reading = null;
    }
  }
  if (isObject(reading)) {
    const total = reading.total;
    const idle = reading.idle;
    if (typeof total === "number" && typeof idle === "number" && Number.isFinite(total) && Number.isFinite(idle)
      && total >= 0 && idle >= 0 && total + idle > 0) {
      e.measures.push({ name: "cpu.utilisation", value: Math.round(1000 * total / (total + idle)) / 10, unit: "%" });
    }
  }
  return finish(e, ["cpu.utilisation"]);
};

exports.system_disk = function (host, input) {
  const e = firewall();
  const devices = isObject(input.json) && Array.isArray(input.json.devices) ? input.json.devices : [];
  devices.forEach((d) => {
    if (!isObject(d)) return;
    const mount = text(d.mountpoint);
    if (mount === null) return;
    const size = number(d.total_bytes);
    const used = number(d.used_bytes);
    if (size !== null) e.measures.push({ name: "filesystem.size", value: size, unit: "By", component: host.untrusted(mount) });
    if (used !== null) e.measures.push({ name: "filesystem.used", value: used, unit: "By", component: host.untrusted(mount) });
  });
  return finish(e, ["filesystem.size", "filesystem.used"]);
};

const VERSION = /^\d+\.\d+(\.\d+)?(_\d+)?$/;

const compare = (a, b) => {
  const x = a.split(/[._]/).map(Number);
  const y = b.split(/[._]/).map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] || 0) - (y[i] || 0);
    if (d !== 0) return d;
  }
  return 0;
};

const validDate = (s) => {
  const m = typeof s === "string" ? /^(\d{4})-(\d{2})-(\d{2})$/.exec(s) : null;
  if (m === null) return false;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return month >= 1 && month <= 12 && day >= 1 && day <= days[month - 1];
};

// The latest version of the installed series' site entry, or null. The installed edition
// must be one the site describes: its series must be the name of an entry.
const latestOf = (answer, installed) => {
  if (!isObject(answer) || answer.outcome !== "collected" || !isObject(answer.json)) return null;
  const result = answer.json.result;
  if (!isObject(result) || !Array.isArray(result.releases)) return null;
  const series = installed.split(".").slice(0, 2).join(".");
  const rows = result.releases.filter((r) => isObject(r) && isObject(r.latest) && typeof r.latest.name === "string" && VERSION.test(r.latest.name));
  if (!rows.some((r) => r.name === series)) return null;
  let best = null;
  rows.forEach((r) => {
    if (best === null || compare(r.latest.name, best.latest.name) > 0) best = r;
  });
  return { version: best.latest.name, date: validDate(best.latest.date) ? best.latest.date : null };
};

exports.system_information = function (host, input) {
  const data = isObject(input.json) ? input.json : {};
  const e = firewall();
  const name = text(data.name);
  if (name !== null) {
    e.name = host.untrusted(name);
    e.identifiers = [{ scheme: "hostname", value: host.untrusted(name) }];
  } else {
    e.not_provided.push("name");
  }

  const first = Array.isArray(data.versions) && typeof data.versions[0] === "string" ? data.versions[0] : null;
  const m = first === null ? null : /^OPNsense (\d+\.\d+(?:\.\d+)?(?:_\d+)?)-\S+$/.exec(first);
  const installed = m === null ? null : m[1];

  const answer = host.collect("latest_version", {});
  const latest = installed === null ? null : latestOf(answer, installed);

  const sw = {
    level: "firmware_os",
    name: host.untrusted("opnsense"),
    installed: {},
    latest: {},
    not_provided: ["channel", "series.name", "series.maintenance", "installed.version_published", "installed.installed_at"],
  };
  if (installed !== null) sw.installed.version = host.untrusted(installed);
  else sw.not_provided.push("installed.version");
  if (latest !== null) {
    sw.latest.version = host.untrusted(latest.version);
    if (latest.date !== null) sw.latest.version_published = { date: latest.date };
    else sw.not_provided.push("latest.version_published");
  } else {
    sw.not_provided.push("latest.version", "latest.version_published");
  }
  e.software = [sw];

  const admin = { type: "service", key: "target_admin", name: host.untrusted("web interface"), coverage: "module_in_read" };
  return { entities: [e, admin], links: [{ type: "runs_on", from: "target_admin", to: "target" }] };
};
