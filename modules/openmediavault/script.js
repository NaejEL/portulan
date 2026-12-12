// openmediavault: reads an OpenMediaVault NAS and the SnapRAID arrays of its plugin through
// the shell executor. SnapRAID is parity only, not a backup: no value here says that a pool
// is backed up. Every device fact is UNVERIFIED on a real machine (see README.md). Every text
// taken from the target is untrusted: it only leaves this script wrapped by host.untrusted.

const DISK_PATTERN = /^\/dev\/(sd[a-z]{1,2}|nvme[0-9]{1,2}n[0-9]{1,2})$/;
const CONF_PATTERN = /^\/etc\/snapraid\/omv-snapraid-[0-9a-f-]{36}\.conf$/;
const MAX_DISKS = 32;
// ADR 0027: a SnapRAID older than this version reports its status as `unknown`.
const FIRST_TAGGED_MAJOR = 14;

// ---------------------------------------------------------------- helpers

function toItems(list) {
  return (list || []).map(function (item) {
    return { value: item.value.untrusted_text, path: item.path === undefined ? null : item.path.untrusted_text };
  });
}

// Requests a collection. Null when the outcome is not `collected` (refused or failed).
function ask(host, name, parameters) {
  const answer = host.collect(name, parameters === undefined ? {} : parameters);
  if (answer.outcome !== "collected") {
    return null;
  }
  return { items: toItems(answer.items), exitCode: answer.exit_code, json: answer.json };
}

function fileText(host, name) {
  const answer = ask(host, name);
  return answer === null || answer.items.length === 0 ? null : answer.items[0].value;
}

// The output of a run request, when its exit code is one of the accepted ones.
function runText(host, name, parameters, accepted) {
  const answer = ask(host, name, parameters);
  if (answer === null || accepted.indexOf(answer.exitCode) < 0) {
    return null;
  }
  return answer.items.length === 0 ? "" : answer.items[0].value;
}

function lines(text) {
  return text.split(/\r?\n/);
}

function integer(text) {
  const r = /^\s*(-?\d+)\s*$/.exec(text);
  return r === null ? null : Number(r[1]);
}

function textField(host, value) {
  return { type: "text", value: host.untrusted(value) };
}

function quantity(value, unit) {
  return { type: "quantity", value: value, unit: unit };
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function nonNegative(value) {
  return typeof value === "number" && isFinite(value) && value >= 0;
}

// The equipment of the document: one entity keyed `target`, with the identifiers that
// could be read. An identifier that cannot be read is left out, never invented.
function identity(host) {
  const entity = {
    type: "equipment",
    key: "target",
    coverage: "module_in_read",
    identifiers: [],
    measures: [],
    states: [],
    records: [],
    software: [],
    not_provided: []
  };
  const machineId = fileText(host, "machine_id");
  if (machineId !== null && /^[0-9a-f]{32}$/.test(machineId.trim())) {
    entity.identifiers.push({ scheme: "machine_id", value: host.untrusted(machineId.trim()) });
  }
  const hostname = fileText(host, "hostname");
  if (hostname !== null && hostname.trim() !== "") {
    entity.identifiers.push({ scheme: "hostname", value: host.untrusted(hostname.trim()) });
    entity.name = host.untrusted(hostname.trim());
  } else {
    entity.not_provided.push("name");
  }
  return entity;
}

// ---------------------------------------------------------------- versions

function parseStamp(text) {
  const seconds = text === null ? null : integer(text);
  if (seconds === null || seconds < 0 || seconds > 253402300799) {
    return null;
  }
  return new Date(seconds * 1000).toISOString().replace(".000Z", "Z");
}

function upgradesApt(text) {
  const map = Object.create(null);
  lines(text).forEach(function (line) {
    const r = /^([^\s\/]+)\/(\S+) (\S+) \S+ \[upgradable from: \S+\]$/.exec(line);
    if (r !== null) {
      map[r[1]] = { version: r[3], channel: r[2] };
    }
  });
  return map;
}

// The paths of a software item that this module never provides, with `latest.version`
// and `channel` added when they are not provided either.
const NEVER_PROVIDED = ["series.name", "series.maintenance", "installed.version_published", "installed.installed_at", "latest.version_published"];

function softwareItem(host, level, name, installedVersion, latestVersion, channel) {
  const item = { level: level, name: host.untrusted(name), not_provided: NEVER_PROVIDED.slice() };
  item.installed = { version: host.untrusted(installedVersion) };
  if (latestVersion !== null) {
    item.latest = { version: host.untrusted(latestVersion) };
  } else {
    item.not_provided.push("latest.version");
  }
  if (channel !== null) {
    item.channel = host.untrusted(channel);
  } else {
    item.not_provided.push("channel");
  }
  return item;
}

exports.versions = function (host, input) {
  const entity = identity(host);
  // dpkg-query exits with 1 when one of the two names is not installed.
  if (input.exit_code !== 0 && input.exit_code !== 1) {
    throw new Error("dpkg-query did not end with exit code 0 or 1");
  }
  const own = toItems(input.items);
  const installed = Object.create(null);
  lines(own.length === 0 ? "" : own[0].value).forEach(function (line) {
    const p = line.split("\t");
    if (p.length >= 3 && p[2].startsWith("ii") && p[0] !== "" && p[1] !== "") {
      installed[p[0]] = p[1];
    }
  });

  const snapraidText = runText(host, "snapraid_version", {}, [0]);
  const listText = runText(host, "upgradable_apt", {}, [0]);
  const stamp = parseStamp(runText(host, "index_stamp_apt", {}, [0]));
  const upgrades = listText !== null && stamp !== null ? upgradesApt(listText) : null;
  if (stamp !== null) {
    entity.states.push({ name: "package_index.refreshed_at", type: "timestamp", value: stamp });
  } else {
    entity.not_provided.push("states.package_index.refreshed_at");
  }

  ["openmediavault", "snapraid"].forEach(function (name) {
    const version = installed[name];
    if (version !== undefined) {
      let latest = null;
      let channel = null;
      if (upgrades !== null) {
        const known = upgrades[name];
        latest = known === undefined ? version : known.version;
        channel = known === undefined ? null : known.channel;
      }
      entity.software.push(softwareItem(host, "application", name, version, latest, channel));
    } else if (name === "snapraid" && snapraidText !== null) {
      const r = /^snapraid v(\d+(?:\.\d+)*)/.exec(snapraidText.trim());
      if (r !== null) {
        entity.software.push(softwareItem(host, "application", "snapraid", r[1], null, null));
      }
    }
  });
  return { entities: [entity] };
};

// ---------------------------------------------------------------- SMART

// One row of disk.health. A disk is `failed` only when smart_status.passed is false.
function smartRow(host, device) {
  const fields = { device: textField(host, device), health: { type: "word", value: "not_read" } };
  const answer = ask(host, "smart_disk", { disk: device });
  const j = answer === null ? null : answer.json;
  if (!isObject(j)) {
    return { dataset: "disk.health", fields: fields };
  }
  if (isObject(j.smart_status) && typeof j.smart_status.passed === "boolean") {
    fields.health = { type: "word", value: j.smart_status.passed ? "passed" : "failed" };
  }
  if (typeof j.model_name === "string" && j.model_name !== "") {
    fields.model = textField(host, j.model_name);
  }
  if (typeof j.serial_number === "string" && j.serial_number !== "") {
    fields.serial = textField(host, j.serial_number);
  }
  if (isObject(j.user_capacity) && nonNegative(j.user_capacity.bytes)) {
    fields.size = quantity(j.user_capacity.bytes, "By");
  }
  if (isObject(j.temperature) && typeof j.temperature.current === "number" && isFinite(j.temperature.current)) {
    fields.temperature = quantity(j.temperature.current, "Cel");
  }
  if (isObject(j.power_on_time) && nonNegative(j.power_on_time.hours)) {
    fields.power_on_time = quantity(j.power_on_time.hours, "h");
  }
  const log = j.nvme_smart_health_information_log;
  if (isObject(log) && nonNegative(log.percentage_used)) {
    fields.wearout = quantity(log.percentage_used, "%");
  }
  return { dataset: "disk.health", fields: fields };
}

exports.smart = function (host, input) {
  const entity = identity(host);
  const sizes = toItems(input.items);
  if (sizes.length === 0) {
    throw new Error("/sys/block/*/size is not read");
  }
  const disks = [];
  sizes.forEach(function (item) {
    const r = /^\/sys\/block\/([^\/]+)\/size$/.exec(item.path === null ? "" : item.path);
    if (r !== null && DISK_PATTERN.test("/dev/" + r[1]) && disks.indexOf("/dev/" + r[1]) < 0) {
      disks.push("/dev/" + r[1]);
    }
  });
  disks.sort();
  disks.slice(0, MAX_DISKS).forEach(function (device) {
    entity.records.push(smartRow(host, device));
  });
  return { entities: [entity] };
};

// ---------------------------------------------------------------- SnapRAID

// One row of storage.array. The protection is always parity only (ADR 0026). The tagged
// log of `snapraid status` is read only from version 14 (ADR 0027): before that, or when
// the request is refused or fails, or when the line is missing, the status is unknown.
function arrayRow(host, conf, tagged) {
  const fields = {
    name: textField(host, conf),
    protection: { type: "word", value: "parity_only" },
    status: { type: "word", value: "unknown" }
  };
  if (!tagged) {
    return { dataset: "storage.array", fields: fields };
  }
  const answer = ask(host, "snapraid_status", { conf: conf });
  if (answer === null || answer.items.length === 0) {
    return { dataset: "storage.array", fields: fields };
  }
  const tags = Object.create(null);
  lines(answer.items[0].value).forEach(function (line) {
    const r = /^(summary:exit|content_info:block_unsynced|content_info:block_bad|summary:scrub_oldest_days):(\S+)$/.exec(line.trim());
    if (r !== null) {
      tags[r[1]] = r[2];
    }
  });
  const status = tags["summary:exit"];
  if (["ok", "bad", "unsynced"].indexOf(status) < 0) {
    return { dataset: "storage.array", fields: fields };
  }
  fields.status = { type: "word", value: status };
  [
    ["content_info:block_unsynced", "unsynced_blocks", "1"],
    ["content_info:block_bad", "bad_blocks", "1"],
    ["summary:scrub_oldest_days", "scrub_oldest", "d"]
  ].forEach(function (tag) {
    const value = tags[tag[0]];
    if (value !== undefined && /^\d+$/.test(value)) {
      fields[tag[1]] = quantity(Number(value), tag[2]);
    }
  });
  return { dataset: "storage.array", fields: fields };
}

exports.snapraid = function (host, input) {
  const entity = identity(host);
  // The glob cannot tell "no array" from "an unreadable directory": both give no item.
  const confs = toItems(input.items)
    .map(function (item) { return item.path; })
    .filter(function (path) { return path !== null && CONF_PATTERN.test(path); });
  entity.states.push({ name: "snapraid.arrays_found", type: "boolean", value: confs.length > 0 });
  const versionText = runText(host, "snapraid_version", {}, [0]);
  const v = versionText === null ? null : /^snapraid v(\d+)(?:\.(\d+))?/.exec(versionText.trim());
  const tagged = v !== null && Number(v[1]) >= FIRST_TAGGED_MAJOR;
  confs.forEach(function (conf) {
    entity.records.push(arrayRow(host, conf, tagged));
  });
  return { entities: [entity] };
};
