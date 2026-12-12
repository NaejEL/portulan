// openwrt: reads an OpenWrt router through the shell executor, from files and a few commands.
// `ubus` is not called, so no access-control file is installed on the router.
// Every device fact here is UNVERIFIED on a real router (see README.md). Every text taken
// from the target is untrusted: it only leaves this script wrapped by host.untrusted.

// Chips whose channels report millivolts, not millidegrees (ADR 0028). The list holds one
// entry, kept for the tests, until a real chip is verified (U16).
const MILLIVOLT_CHIPS = ["portulan_test_millivolt"];

// ---------------------------------------------------------------- helpers

function toItems(list) {
  return (list || []).map(function (item) {
    return { value: item.value.untrusted_text, path: item.path === undefined ? null : item.path.untrusted_text };
  });
}

// A failure that cut or delayed the answer: what came back, if anything, is not the whole
// answer, so it is never read as a complete one (ADR 0036).
const INCOMPLETE = ["answer_truncated", "answer_timed_out", "answer_too_large"];

// Requests a collection. Null when the outcome is not `collected` (refused or failed). With
// `complete`, a truncated or timed-out answer ends the reading instead.
function ask(host, name, parameters, complete) {
  const answer = host.collect(name, parameters === undefined ? {} : parameters);
  if (answer.outcome !== "collected") {
    if (complete === true && answer.outcome === "failed" && INCOMPLETE.indexOf(answer.code) >= 0) {
      throw new Error(name + " is not complete: " + answer.code);
    }
    return null;
  }
  return { items: toItems(answer.items), exitCode: answer.exit_code, json: answer.json };
}

// The items of a read_file request: none when the file is missing or unreadable.
function fileItems(host, name, complete) {
  const answer = ask(host, name, {}, complete);
  return answer === null ? [] : answer.items;
}

// The items of a read_file request, or null when the request is refused or failed.
function askItems(host, name) {
  const answer = ask(host, name);
  return answer === null ? null : answer.items;
}

function fileText(host, name, complete) {
  const list = fileItems(host, name, complete);
  return list.length === 0 ? null : list[0].value;
}

// The output of a run request, when its exit code is one of the accepted ones.
function runText(host, name, parameters, accepted, complete) {
  const answer = ask(host, name, parameters, complete);
  if (answer === null || accepted.indexOf(answer.exitCode) < 0) {
    return null;
  }
  return answer.items.length === 0 ? "" : answer.items[0].value;
}

function ownItems(input) {
  return toItems(input.items);
}

function ownFile(input, what) {
  const list = ownItems(input);
  if (list.length === 0) {
    throw new Error(what + " is not read");
  }
  return list[0].value;
}

function ownRun(input, what) {
  if (input.exit_code !== 0) {
    throw new Error(what + " did not end with exit code 0");
  }
  const list = ownItems(input);
  return list.length === 0 ? "" : list[0].value;
}

function lines(text) {
  return text.split(/\r?\n/);
}

function integer(text) {
  const r = /^\s*(-?\d+)\s*$/.exec(text);
  return r === null ? null : Number(r[1]);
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

// ---------------------------------------------------------------- memory

exports.memory = function (host, input) {
  const entity = identity(host);
  const info = Object.create(null);
  lines(ownFile(input, "/proc/meminfo")).forEach(function (line) {
    const r = /^(\w+):\s+(\d+)(?:\s*kB)?\s*$/.exec(line);
    if (r !== null) {
      info[r[1]] = Number(r[2]);
    }
  });
  const total = info.MemTotal;
  const available = info.MemAvailable;
  if (total !== undefined) {
    entity.measures.push({ name: "memory.total", value: total, unit: "KiBy" });
  } else {
    entity.not_provided.push("measures.memory.total");
  }
  if (total !== undefined && available !== undefined && available <= total) {
    entity.measures.push({ name: "memory.used", value: total - available, unit: "KiBy" });
  } else {
    entity.not_provided.push("measures.memory.used");
  }
  return { entities: [entity] };
};

// ---------------------------------------------------------------- CPU

function cpuTimes(text) {
  const r = /^cpu\s+(\d+(?:\s+\d+){7}(?:\s+\d+)*)\s*$/.exec(lines(text)[0]);
  if (r === null) {
    return null;
  }
  const n = r[1].split(/\s+/).map(Number);
  let total = 0;
  for (let i = 0; i < 8; i++) {
    total += n[i];
  }
  return { total: total, idle: n[3] + n[4] };
}

exports.cpu = function (host, input) {
  const entity = identity(host);
  const first = cpuTimes(ownFile(input, "/proc/stat"));
  const loadText = fileText(host, "loadavg");
  const uptimeText = fileText(host, "uptime");
  const paused = runText(host, "pause", {}, [0]) !== null;
  const secondText = fileText(host, "cpu_stat_again");

  let utilisation = null;
  if (first !== null && paused && secondText !== null) {
    const second = cpuTimes(secondText);
    if (second !== null) {
      const total = second.total - first.total;
      const idle = second.idle - first.idle;
      if (total > 0) {
        const value = Math.round(100 * (1 - idle / total) * 10) / 10;
        if (value >= 0 && value <= 100) {
          utilisation = value;
        }
      }
    }
  }
  if (utilisation !== null) {
    entity.measures.push({ name: "cpu.utilisation", value: utilisation, unit: "%" });
  } else {
    entity.not_provided.push("measures.cpu.utilisation");
  }

  const load = loadText === null ? null : /^(\d+(?:\.\d+)?)\s+(\d+(?:\.\d+)?)\s+(\d+(?:\.\d+)?)(?:\s|$)/.exec(loadText);
  ["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].forEach(function (name, i) {
    if (load !== null) {
      entity.measures.push({ name: name, value: Number(load[i + 1]), unit: "1" });
    } else {
      entity.not_provided.push("measures." + name);
    }
  });

  const up = uptimeText === null ? null : /^(\d+)(?:\.\d+)?(?:\s|$)/.exec(uptimeText);
  if (up !== null) {
    entity.measures.push({ name: "uptime", value: Number(up[1]), unit: "s" });
  } else {
    entity.not_provided.push("measures.uptime");
  }
  return { entities: [entity] };
};

// ---------------------------------------------------------------- temperature

function mapBy(list, pattern, keyOf) {
  const map = Object.create(null);
  list.forEach(function (item) {
    const r = pattern.exec(item.path === null ? "" : item.path);
    if (r !== null) {
      map[keyOf(r)] = item.value.trim();
    }
  });
  return map;
}

function temperatureMeasures(host, entity, hwmonInputs, hwmonNames, hwmonLabels, zoneTemps, zoneTypes) {
  // The chip of a channel tells whether it reports millidegrees. When the chip names are not
  // read, no hwmon channel is reported: a millivolt channel must never pass as a temperature.
  const names = mapBy(hwmonNames || [], /^\/sys\/class\/hwmon\/(hwmon\d+)\/name$/, function (r) { return r[1]; });
  const labels = mapBy(hwmonLabels, /^\/sys\/class\/hwmon\/(hwmon\d+)\/(temp\d+)_label$/, function (r) { return r[1] + "/" + r[2]; });
  const types = mapBy(zoneTypes, /^\/sys\/class\/thermal\/(thermal_zone\d+)\/type$/, function (r) { return r[1]; });

  (hwmonNames === null ? [] : hwmonInputs).forEach(function (item) {
    const r = /^\/sys\/class\/hwmon\/(hwmon\d+)\/(temp\d+)_input$/.exec(item.path === null ? "" : item.path);
    const value = integer(item.value);
    if (r === null || value === null) {
      return;
    }
    const chip = names[r[1]];
    if (chip !== undefined && MILLIVOLT_CHIPS.indexOf(chip) >= 0) {
      return;
    }
    const label = labels[r[1] + "/" + r[2]];
    const parts = [r[1]];
    if (chip !== undefined && chip !== "") {
      parts.push(chip);
    }
    parts.push(label !== undefined && label !== "" ? label : r[2]);
    entity.measures.push({ name: "temperature", value: value, unit: "mCel", component: host.untrusted(parts.join("/")) });
  });

  zoneTemps.forEach(function (item) {
    const r = /^\/sys\/class\/thermal\/(thermal_zone\d+)\/temp$/.exec(item.path === null ? "" : item.path);
    const value = integer(item.value);
    if (r === null || value === null) {
      return;
    }
    const type = types[r[1]];
    const component = type !== undefined && type !== "" ? r[1] + "/" + type : r[1];
    entity.measures.push({ name: "temperature", value: value, unit: "mCel", component: host.untrusted(component) });
  });

  if (entity.measures.length === 0) {
    entity.not_provided.push("measures.temperature");
  }
}

exports.temperature = function (host, input) {
  const entity = identity(host);
  const zoneTemps = ownItems(input);
  const zoneTypes = fileItems(host, "thermal_zone_types");
  const hwmonInputs = fileItems(host, "hwmon_inputs");
  const hwmonNames = askItems(host, "hwmon_names");
  const hwmonLabels = fileItems(host, "hwmon_labels");
  temperatureMeasures(host, entity, hwmonInputs, hwmonNames, hwmonLabels, zoneTemps, zoneTypes);
  return { entities: [entity] };
};

// ---------------------------------------------------------------- file systems

exports.filesystems = function (host, input) {
  const entity = identity(host);
  const seen = Object.create(null);
  lines(ownRun(input, "df")).forEach(function (line) {
    const r = /^(\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%\s+(\/.*)$/.exec(line);
    if (r === null || !(Number(r[2]) > 0) || seen[r[6]] === true) {
      return;
    }
    seen[r[6]] = true;
    const component = host.untrusted(r[6]);
    entity.measures.push({ name: "filesystem.size", value: Number(r[2]), unit: "KiBy", component: component });
    entity.measures.push({ name: "filesystem.used", value: Number(r[3]), unit: "KiBy", component: component });
  });
  if (entity.measures.length === 0) {
    entity.not_provided.push("measures.filesystem.size");
    entity.not_provided.push("measures.filesystem.used");
  }
  return { entities: [entity] };
};

// ---------------------------------------------------------------- board and release

// The paths of a software item that this module never provides, with `latest.version`
// and `channel` added when they are not provided either.
const NEVER_PROVIDED = ["series.name", "series.maintenance", "installed.version_published", "installed.installed_at", "latest.version_published"];

// One software item: `latest` is the version the package manager knows, or null.
function softwareItem(host, level, name, installedVersion, latestVersion, channel) {
  const item = { level: level, name: host.untrusted(name), not_provided: NEVER_PROVIDED.slice() };
  if (installedVersion !== null) {
    item.installed = { version: host.untrusted(installedVersion) };
  } else {
    item.not_provided.push("installed.version");
  }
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

// /etc/openwrt_release holds KEY='value' lines.
function parseRelease(text) {
  const map = Object.create(null);
  lines(text).forEach(function (line) {
    const r = /^([A-Z_][A-Z0-9_]*)=(.*)$/.exec(line);
    if (r !== null) {
      let value = r[2].trim();
      if (value.length >= 2 && (value[0] === "'" || value[0] === "\"") && value[value.length - 1] === value[0]) {
        value = value.slice(1, -1);
      }
      map[r[1]] = value;
    }
  });
  return map;
}

function textState(host, entity, name, value) {
  if (value !== null && value.trim() !== "") {
    entity.states.push({ name: name, type: "text", value: host.untrusted(value.trim()) });
  } else {
    entity.not_provided.push("states." + name);
  }
}

exports.board = function (host, input) {
  const entity = identity(host);
  const release = parseRelease(ownFile(input, "/etc/openwrt_release"));
  const model = fileText(host, "board_model");
  const boardName = fileText(host, "board_name");
  textState(host, entity, "equipment.model", model);
  textState(host, entity, "equipment.board_name", boardName);
  textState(host, entity, "firmware.target", release.DISTRIB_TARGET === undefined ? null : release.DISTRIB_TARGET);
  // No package manager knows the next release of the system, and the module reaches no
  // internet: the latest version is not provided.
  const version = release.DISTRIB_RELEASE !== undefined && release.DISTRIB_RELEASE !== "" ? release.DISTRIB_RELEASE : null;
  entity.software.push(softwareItem(host, "firmware_os", "openwrt", version, null, null));
  return { entities: [entity] };
};

// ---------------------------------------------------------------- packages

function parseOpkg(text) {
  const out = [];
  text.split(/\r?\n\s*\r?\n/).forEach(function (stanza) {
    let name = "";
    let version = "";
    let installed = false;
    lines(stanza).forEach(function (line) {
      if (line.startsWith("Package:")) {
        name = line.slice(8).trim();
      } else if (line.startsWith("Version:")) {
        version = line.slice(8).trim();
      } else if (line.startsWith("Status:")) {
        installed = line.trim().endsWith(" installed");
      }
    });
    if (installed && name !== "" && version !== "") {
      out.push({ name: name, version: version });
    }
  });
  return out;
}

function parseApk(text) {
  const out = [];
  text.split(/\r?\n\s*\r?\n/).forEach(function (stanza) {
    let name = "";
    let version = "";
    lines(stanza).forEach(function (line) {
      if (line.startsWith("P:")) {
        name = line.slice(2);
      } else if (line.startsWith("V:")) {
        version = line.slice(2);
      }
    });
    if (name !== "" && version !== "") {
      out.push({ name: name, version: version });
    }
  });
  return out;
}

function upgradesOpkg(text) {
  const map = Object.create(null);
  lines(text).forEach(function (line) {
    const r = /^(\S+) - \S+ - (\S+)$/.exec(line);
    if (r !== null) {
      map[r[1]] = { version: r[2] };
    }
  });
  return map;
}

// `<name>-<version> ... [upgradable from: ...]`: the name is the longest installed package
// name P such that the first word starts with P- and a digit.
function upgradesApk(text, installed) {
  const map = Object.create(null);
  lines(text).forEach(function (line) {
    if (line.indexOf("[upgradable from:") < 0) {
      return;
    }
    const word = line.split(" ")[0];
    let best = null;
    for (let i = 1; i < word.length - 1; i++) {
      if (word[i] === "-" && word[i + 1] >= "0" && word[i + 1] <= "9") {
        const candidate = word.slice(0, i);
        if (installed[candidate] === true && (best === null || candidate.length > best.length)) {
          best = candidate;
        }
      }
    }
    if (best !== null) {
      map[best] = { version: word.slice(best.length + 1) };
    }
  });
  return map;
}

// The package managers, in the order they are tried.
const MANAGERS = [
  { id: "opkg", packages: "packages_opkg", parse: parseOpkg, upgradable: "upgradable_opkg", stamp: "index_stamp_opkg", upgrades: upgradesOpkg },
  { id: "apk", packages: "packages_apk", parse: parseApk, upgradable: "upgradable_apk", stamp: "index_stamp_apk", upgrades: upgradesApk }
];

function parseStamp(text) {
  const seconds = text === null ? null : integer(text);
  if (seconds === null || seconds < 0 || seconds > 253402300799) {
    return null;
  }
  return new Date(seconds * 1000).toISOString().replace(".000Z", "Z");
}

// Reads the upgradable list and the index stamp of a manager. `upgrades` is null unless
// both were read: then the latest version is not provided. On a router the lists vanish at
// reboot (they live in memory), and the stamp is then not read.
function readIndex(host, manager, installed) {
  const names = Object.create(null);
  installed.forEach(function (p) { names[p.name] = true; });
  const listText = runText(host, manager.upgradable, {}, [0]);
  const upgrades = listText === null ? null : manager.upgrades(listText, names);
  const stamp = parseStamp(runText(host, manager.stamp, {}, [0]));
  return { upgrades: stamp === null ? null : upgrades, stamp: stamp };
}

exports.packages = function (host, input) {
  const entity = identity(host);
  // The answer to this collection's own request is not used: the release is read by `board`.
  let chosen = null;
  let installed = [];
  for (let i = 0; i < MANAGERS.length && chosen === null; i++) {
    const m = MANAGERS[i];
    const text = fileText(host, m.packages, true);
    const list = text === null ? [] : m.parse(text);
    if (list.length > 0) {
      chosen = m;
      installed = list;
    }
  }
  entity.states.push({ name: "package.manager", type: "word", value: chosen === null ? "unknown" : chosen.id });
  const index = chosen === null ? { upgrades: null, stamp: null } : readIndex(host, chosen, installed);
  if (index.stamp !== null) {
    entity.states.push({ name: "package_index.refreshed_at", type: "timestamp", value: index.stamp });
  } else {
    entity.not_provided.push("states.package_index.refreshed_at");
  }
  installed.forEach(function (p) {
    let latest = null;
    if (index.upgrades !== null) {
      const known = index.upgrades[p.name];
      latest = known === undefined ? p.version : known.version;
    }
    entity.software.push(softwareItem(host, "package", p.name, p.version, latest, null));
  });
  return { entities: [entity] };
};
