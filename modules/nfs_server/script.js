// nfs_server: reads the exports of an NFS server through the shell executor.
// Every device fact here is UNVERIFIED on a real machine (see README.md). Every text taken
// from the target is untrusted: it only leaves this script wrapped by host.untrusted.
// NFSv4 client state is not read, and `exportfs` is not run (ADR 0027).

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

function fileItems(host, name) {
  const answer = ask(host, name);
  return answer === null ? [] : answer.items;
}

function fileText(host, name) {
  const list = fileItems(host, name);
  return list.length === 0 ? null : list[0].value;
}

function ownFile(input, what) {
  const list = toItems(input.items);
  if (list.length === 0) {
    throw new Error(what + " is not read");
  }
  return list[0].value;
}

function lines(text) {
  return text.split(/\r?\n/);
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

// ---------------------------------------------------------------- exports(5)

// First match: `*` is anonymous, `@` starts a netgroup, a `/` makes a network, a wildcard
// character makes a wildcard, anything else is a host.
function clientKind(client) {
  if (client === "*") {
    return "anonymous";
  }
  if (client.startsWith("@")) {
    return "netgroup";
  }
  if (client.indexOf("/") >= 0) {
    return "network";
  }
  if (/[*?\[]/.test(client)) {
    return "wildcard";
  }
  return "host";
}

// One line of exports, or of etab: the exported path, then `client`, `client(options)` or
// `(options)` words. A word that starts with `-` holds default options: it is skipped,
// and default options are not merged into the options of a client.
function parseEntry(logical, rows) {
  const entry = logical.trim();
  if (entry === "") {
    return;
  }
  let path;
  let rest;
  if (entry[0] === "\"") {
    const end = entry.indexOf("\"", 1);
    if (end < 0) {
      return;
    }
    path = entry.slice(1, end);
    rest = entry.slice(end + 1);
  } else {
    const r = /^(\S+)(.*)$/.exec(entry);
    path = r[1];
    rest = r[2];
  }
  if (path === "") {
    return;
  }
  rest.split(/\s+/).forEach(function (word) {
    if (word === "" || word[0] === "-") {
      return;
    }
    const r = /^([^()]*)(?:\((.*)\))?$/.exec(word);
    if (r === null || (r[1] === "" && r[2] === undefined)) {
      return;
    }
    const client = r[1] === "" ? "*" : r[1];
    rows.push({ path: path, client: client, options: r[2] === undefined || r[2] === "" ? null : r[2] });
  });
}

// `#` starts a comment, and a line that ends with a backslash continues on the next.
function parseExports(text) {
  const rows = [];
  let pending = "";
  lines(text).forEach(function (physical) {
    const line = physical.replace(/#.*$/, "").replace(/\s+$/, "");
    if (line.endsWith("\\")) {
      pending += line.slice(0, -1) + " ";
      return;
    }
    parseEntry(pending + line, rows);
    pending = "";
  });
  if (pending !== "") {
    parseEntry(pending, rows);
  }
  return rows;
}

function record(host, dataset, row) {
  const fields = {
    path: { type: "text", value: host.untrusted(row.path) },
    client: { type: "text", value: host.untrusted(row.client) },
    client_kind: { type: "word", value: clientKind(row.client) }
  };
  if (row.options !== null) {
    fields.options = { type: "text", value: host.untrusted(row.options) };
  }
  return { dataset: dataset, fields: fields };
}

function reading(host, entity, text, dataset, state) {
  entity.states.push({ name: state, type: "boolean", value: true });
  parseExports(text).forEach(function (row) {
    entity.records.push(record(host, dataset, row));
  });
  return { entities: [entity] };
}

exports.exports_configured = function (host, input) {
  const entity = identity(host);
  const own = ownFile(input, "/etc/exports");
  // /etc/exports.d may hold nothing: that is normal. A request that is refused, failed,
  // truncated (more than 64 files) or timed out is not nothing: the configured list would be
  // presented as complete while drop-in exports are missing, so the reading ends.
  const dropAnswer = ask(host, "exports_d");
  if (dropAnswer === null) {
    throw new Error("/etc/exports.d is not read");
  }
  const dropIns = dropAnswer.items.slice().sort(function (a, b) {
    const x = a.path === null ? "" : a.path;
    const y = b.path === null ? "" : b.path;
    return x < y ? -1 : x > y ? 1 : 0;
  });
  const all = [own].concat(dropIns.map(function (item) { return item.value; })).join("\n");
  return reading(host, entity, all, "file_share.export_configured", "file_share.configured_read");
};

exports.exports_effective = function (host, input) {
  const entity = identity(host);
  return reading(host, entity, ownFile(input, "/var/lib/nfs/etab"), "file_share.export_effective", "file_share.effective_read");
};
