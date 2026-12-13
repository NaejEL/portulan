// The decoding of the NetFlow version 9 Export Packets (RFC 3954) that an OPNsense firewall
// pushes, and the reading of its capture settings. The receiver hands each datagram over
// undecoded, in Base64; this script reads it. The templates a Data FlowSet needs arrive in
// other datagrams, so they are kept in `state` (at most 64, the one unused for longest is
// dropped first). Every string taken from the firewall or from a datagram is untrusted text
// and is wrapped with host.untrusted. A value that is not provided is left out of the
// record: it is never 0, an empty text or null.

const MAX_TEMPLATES = 64;
const MAX_TEMPLATE_FIELDS = 128;
const NO_ETHERNET_ADDRESS = "00:00:00:00:00:00";

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const present = (v) => (typeof v === "string" && v.length > 0 ? v : null);

// ---- Base64 (RFC 4648 section 4) ------------------------------------------------------

const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
// One entry for each UTF-16 code unit: -1 marks what is not in the alphabet.
const SEXTET = new Int8Array(65536).fill(-1);
for (let i = 0; i < ALPHABET.length; i++) {
  SEXTET[ALPHABET.charCodeAt(i)] = i;
}

// Base64 with padding to a Uint8Array, or null when the text is not Base64. Four characters
// make three octets; a group that holds a character outside the alphabet makes a negative
// number, since -1 has every bit set.
function decodeBase64(text) {
  const padding = text.endsWith("==") ? 2 : text.endsWith("=") ? 1 : 0;
  const length = text.length - padding;
  if (length % 4 === 1) {
    return null;
  }
  const bytes = new Uint8Array(Math.floor((length * 3) / 4));
  const whole = length - (length % 4);
  let at = 0;
  let i = 0;
  for (; i < whole; i += 4) {
    const group =
      (SEXTET[text.charCodeAt(i)] << 18) |
      (SEXTET[text.charCodeAt(i + 1)] << 12) |
      (SEXTET[text.charCodeAt(i + 2)] << 6) |
      SEXTET[text.charCodeAt(i + 3)];
    if (group < 0) {
      return null;
    }
    bytes[at++] = group >> 16;
    bytes[at++] = (group >> 8) & 0xff;
    bytes[at++] = group & 0xff;
  }
  if (length - whole > 1) {
    const rest = (SEXTET[text.charCodeAt(i)] << 6) | SEXTET[text.charCodeAt(i + 1)];
    if (rest < 0) {
      return null;
    }
    if (length - whole === 2) {
      bytes[at++] = rest >> 4;
    } else {
      const third = SEXTET[text.charCodeAt(i + 2)];
      if (third < 0) {
        return null;
      }
      const group = (rest << 6) | third;
      bytes[at++] = group >> 10;
      bytes[at++] = (group >> 2) & 0xff;
    }
  }
  return bytes;
}

// ---- Binary reads ----------------------------------------------------------------------

const u16 = (b, o) => (b[o] << 8) | b[o + 1];
const u32 = (b, o) => b[o] * 16777216 + ((b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]);

// An unsigned big-endian integer of 1 to 8 octets, or null for any other length.
function uint(b, o, n) {
  if (n < 1 || n > 8) return null;
  let v = 0;
  for (let i = 0; i < n; i++) v = v * 256 + b[o + i];
  return v;
}

const ipv4 = (b, o) => b[o] + "." + b[o + 1] + "." + b[o + 2] + "." + b[o + 3];

// Sixteen octets as an IPv6 address written per RFC 5952: lower case, no leading zeros, the
// longest run of two or more zero groups (the first one on a tie) written as `::`.
function ipv6(b, o) {
  const groups = [];
  for (let i = 0; i < 8; i++) groups.push(((b[o + 2 * i] << 8) | b[o + 2 * i + 1]).toString(16));
  let bestAt = -1;
  let bestLength = 0;
  for (let i = 0; i < 8; ) {
    if (groups[i] !== "0") {
      i += 1;
      continue;
    }
    let j = i;
    while (j < 8 && groups[j] === "0") j += 1;
    if (j - i > bestLength) {
      bestAt = i;
      bestLength = j - i;
    }
    i = j;
  }
  if (bestLength < 2) return groups.join(":");
  return groups.slice(0, bestAt).join(":") + "::" + groups.slice(bestAt + bestLength).join(":");
}

// ---- Instants --------------------------------------------------------------------------

const pad = (n, width) => String(n).padStart(width, "0");

// An RFC 3339 UTC text, to the second, of a number of seconds since 1970-01-01.
function isoOfSeconds(seconds) {
  const days = Math.floor(seconds / 86400);
  const rest = seconds - days * 86400;
  const z = days + 719468;
  const era = Math.floor(z / 146097);
  const doe = z - era * 146097;
  const yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const day = doy - Math.floor((153 * mp + 2) / 5) + 1;
  const month = mp < 10 ? mp + 3 : mp - 9;
  const year = yoe + era * 400 + (month <= 2 ? 1 : 0);
  return pad(year, 4) + "-" + pad(month, 2) + "-" + pad(day, 2) + "T" +
    pad(Math.floor(rest / 3600), 2) + ":" + pad(Math.floor((rest % 3600) / 60), 2) + ":" + pad(rest % 60, 2) + "Z";
}

// ---- Templates kept in the state -------------------------------------------------------

// The state is `{clock, t}`: `t` maps "<sender>|<source id>|<template id>" to
// `{u, f}`, where `u` is the clock when the template was last received or used and `f` the
// list of `[type, length]`. A state that is not of this shape is no state.
function loadState(raw) {
  const state = { clock: 0, t: {} };
  if (!isObject(raw) || !isObject(raw.t) || !Number.isInteger(raw.clock)) return state;
  state.clock = raw.clock;
  Object.keys(raw.t).forEach((key) => {
    const entry = raw.t[key];
    if (!isObject(entry) || !Number.isInteger(entry.u) || !Array.isArray(entry.f)) return;
    if (!entry.f.every((p) => Array.isArray(p) && p.length === 2 && Number.isInteger(p[0]) && Number.isInteger(p[1]))) return;
    state.t[key] = { u: entry.u, f: entry.f };
  });
  return state;
}

function putTemplate(state, key, fields) {
  state.clock += 1;
  state.t[key] = { u: state.clock, f: fields };
  let keys = Object.keys(state.t);
  while (keys.length > MAX_TEMPLATES) {
    let oldest = null;
    keys.forEach((k) => {
      if (k !== key && (oldest === null || state.t[k].u < state.t[oldest].u)) oldest = k;
    });
    delete state.t[oldest];
    keys = Object.keys(state.t);
  }
}

// The Template FlowSet between `start` and `end` (RFC 3954 section 5.2): templates, each a
// template id of 256 or more, a field count and that many pairs of Field Type and length.
// A template with no field, with a field of length 0 or with more fields than the module
// keeps is not kept.
function readTemplates(b, start, end, prefix, state) {
  let p = start;
  while (p + 4 <= end) {
    const id = u16(b, p);
    const count = u16(b, p + 2);
    if (id < 256) break;
    p += 4;
    if (p + count * 4 > end) break;
    if (count === 0 || count > MAX_TEMPLATE_FIELDS) {
      p += count * 4;
      continue;
    }
    const fields = [];
    let total = 0;
    let usable = true;
    for (let i = 0; i < count; i++) {
      const type = u16(b, p);
      const length = u16(b, p + 2);
      p += 4;
      if (length === 0) usable = false;
      total += length;
      fields.push([type, length]);
    }
    if (usable && total <= 65535) putTemplate(state, prefix + id, fields);
  }
}

// ---- Values of a record ----------------------------------------------------------------

// Caches of the field objects a batch repeats: the output is the same, the heap smaller, and
// a repeated value costs one lookup, not a new object or a built text.
function makeCaches(host) {
  const cache = { quantity: new Map(), text: new Map(), stamp: new Map(), word: new Map(), v4: new Map() };
  const text = (value) => {
    let field = cache.text.get(value);
    if (field === undefined) {
      field = { type: "text", value: host.untrusted(value) };
      cache.text.set(value, field);
    }
    return field;
  };
  return {
    // One map of numbers for each unit.
    quantity: (value, unit) => {
      let values = cache.quantity.get(unit);
      if (values === undefined) {
        values = new Map();
        cache.quantity.set(unit, values);
      }
      let field = values.get(value);
      if (field === undefined) {
        field = { type: "quantity", value: value, unit: unit };
        values.set(value, field);
      }
      return field;
    },
    text: text,
    // The text field of the IPv4 address at `o`, keyed by its number: the text is built once.
    v4: (b, o) => {
      const key = ((b[o] << 24) | (b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]) >>> 0;
      let field = cache.v4.get(key);
      if (field === undefined) {
        field = text(ipv4(b, o));
        cache.v4.set(key, field);
      }
      return field;
    },
    stamp: (seconds) => {
      let field = cache.stamp.get(seconds);
      if (field === undefined) {
        field = { type: "timestamp", value: isoOfSeconds(seconds) };
        cache.stamp.set(seconds, field);
      }
      return field;
    },
    word: (value) => {
      let field = cache.word.get(value);
      if (field === undefined) {
        field = { type: "word", value: value };
        cache.word.set(value, field);
      }
      return field;
    },
  };
}

// Where each Field Type the module reads is kept while a record is read, and how it is read:
// [slot, kind, length], the kind being 0 an unsigned integer, 1 an IPv4 address, 2 an IPv6
// address.
const SLOT_SRC4 = 0;
const SLOT_DST4 = 1;
const SLOT_SRC6 = 2;
const SLOT_DST6 = 3;
const SLOT_FIRST = 4;
const SLOT_LAST = 5;
const SLOT_SRC_PORT = 6;
const SLOT_DST_PORT = 7;
const SLOT_PROTOCOL = 8;
const SLOT_TCP_FLAGS = 9;
const SLOT_OCTETS = 10;
const SLOT_PACKETS = 11;
const SLOT_IN = 12;
const SLOT_OUT = 13;
const SLOTS = 14;
const READ = {
  8: [SLOT_SRC4, 1, 4],
  12: [SLOT_DST4, 1, 4],
  27: [SLOT_SRC6, 2, 16],
  28: [SLOT_DST6, 2, 16],
  22: [SLOT_FIRST, 0, 0],
  21: [SLOT_LAST, 0, 0],
  7: [SLOT_SRC_PORT, 0, 0],
  11: [SLOT_DST_PORT, 0, 0],
  4: [SLOT_PROTOCOL, 0, 0],
  6: [SLOT_TCP_FLAGS, 0, 0],
  1: [SLOT_OCTETS, 0, 0],
  2: [SLOT_PACKETS, 0, 0],
  10: [SLOT_IN, 0, 0],
  14: [SLOT_OUT, 0, 0],
};

// The Data FlowSet between `start` and `end`, read with the template of its id. The records
// are added to `out` as `{dataset, fields}`.
function readData(b, start, end, key, packet, state, stats, caches, out) {
  const template = state.t[key];
  if (template === undefined) {
    stats.noTemplate += 1;
    return;
  }
  state.clock += 1;
  template.u = state.clock;
  const fields = template.f;
  // The fields the module reads, prepared once for the whole FlowSet. An address field of a
  // length an address cannot have is not read.
  const slots = [];
  const kinds = [];
  const lengths = [];
  const offsets = [];
  let total = 0;
  for (let k = 0; k < fields.length; k++) {
    const length = fields[k][1];
    const read = READ[fields[k][0]];
    if (read !== undefined && (read[1] === 0 || read[2] === length)) {
      slots.push(read[0]);
      kinds.push(read[1]);
      lengths.push(length);
      offsets.push(total);
    }
    total += length;
  }
  if (total === 0) return;
  const count = Math.floor((end - start) / total);
  const wanted = slots.length;
  const v = new Array(SLOTS);
  for (let r = 0; r < count; r++) {
    const base = start + r * total;
    v.fill(null);
    for (let k = 0; k < wanted; k++) {
      const at = base + offsets[k];
      const kind = kinds[k];
      if (kind === 0) v[slots[k]] = uint(b, at, lengths[k]);
      else if (kind === 1) v[slots[k]] = caches.v4(b, at);
      else v[slots[k]] = caches.text(ipv6(b, at));
    }
    const first = v[SLOT_FIRST];
    const last = v[SLOT_LAST];
    if (first === null || last === null) continue;
    let version;
    let src;
    let dst;
    if (v[SLOT_SRC4] !== null && v[SLOT_DST4] !== null) {
      version = 4;
      src = v[SLOT_SRC4];
      dst = v[SLOT_DST4];
    } else if (v[SLOT_SRC6] !== null && v[SLOT_DST6] !== null) {
      version = 6;
      src = v[SLOT_SRC6];
      dst = v[SLOT_DST6];
    } else {
      continue;
    }
    // sysUpTime and the times of the flow are in milliseconds; the instant is to the second.
    const startSeconds = Math.floor((packet.unix * 1000 - (packet.uptime - first)) / 1000);
    const endSeconds = Math.floor((packet.unix * 1000 - (packet.uptime - last)) / 1000);
    if (!(startSeconds >= 0) || !(endSeconds >= 0)) continue;
    const f = {
      flow_start_at: caches.stamp(startSeconds),
      flow_end_at: caches.stamp(endSeconds),
    };
    if (packet.exporter !== null) f.exporter_address = caches.text(packet.exporter);
    f.observation_domain = caches.quantity(packet.sourceId, "1");
    f.ip_version = caches.quantity(version, "1");
    f.src_address = src;
    f.dst_address = dst;
    const srcPort = v[SLOT_SRC_PORT];
    const dstPort = v[SLOT_DST_PORT];
    const protocol = v[SLOT_PROTOCOL];
    const tcpFlags = v[SLOT_TCP_FLAGS];
    const octets = v[SLOT_OCTETS];
    const packets = v[SLOT_PACKETS];
    const inIndex = v[SLOT_IN];
    const outIndex = v[SLOT_OUT];
    if (srcPort !== null && srcPort <= 65535) f.src_port = caches.quantity(srcPort, "1");
    if (dstPort !== null && dstPort <= 65535) f.dst_port = caches.quantity(dstPort, "1");
    if (protocol !== null && protocol <= 255) f.protocol = caches.quantity(protocol, "1");
    if (tcpFlags !== null && tcpFlags <= 255) f.tcp_flags = caches.quantity(tcpFlags, "1");
    if (octets !== null) f.octets = caches.quantity(octets, "By");
    if (packets !== null) f.packets = caches.quantity(packets, "1");
    if (inIndex !== null && inIndex <= 4294967295) f.ingress_interface = caches.quantity(inIndex, "1");
    if (outIndex !== null && outIndex <= 4294967295) f.egress_interface = caches.quantity(outIndex, "1");
    out.push({ dataset: "flow_record", fields: f });
  }
}

// One datagram. A fault in it ends the reading of that datagram and nothing else.
function readPacket(b, sender, state, stats, caches, out) {
  if (b.length < 20) {
    stats.malformed += 1;
    return;
  }
  if (u16(b, 0) !== 9) {
    stats.notVersion9 += 1;
    return;
  }
  const packet = { uptime: u32(b, 4), unix: u32(b, 8), sourceId: u32(b, 16), exporter: present(sender) };
  // The FlowSets: id, then the offsets of what they hold. One whose length is under 4 or runs
  // past the datagram ends the reading; what was read before is kept.
  const sets = [];
  let p = 20;
  while (p + 4 <= b.length) {
    const id = u16(b, p);
    const length = u16(b, p + 2);
    if (length < 4 || p + length > b.length) {
      stats.malformed += 1;
      break;
    }
    sets.push([id, p + 4, p + length]);
    p += length;
  }
  const prefix = sender + "|" + packet.sourceId + "|";
  // The templates of a datagram are read before its Data FlowSets, whatever their order.
  sets.forEach((s) => {
    if (s[0] === 0) readTemplates(b, s[1], s[2], prefix, state);
  });
  sets.forEach((s) => {
    if (s[0] >= 256) readData(b, s[1], s[2], prefix + s[0], packet, state, stats, caches, out);
  });
}

// ---- interfaces_info -------------------------------------------------------------------

// What the firewall says of its interfaces (fact F4): the rows by kernel index and the
// index of the one row that carries the flag `loopback`. null when the request was refused
// or failed, or when no row or more than one carries that flag: the roles that depend on it
// are then not provided.
function interfaceMap(answer) {
  if (!isObject(answer) || answer.outcome !== "collected" || !isObject(answer.json) || !Array.isArray(answer.json.rows)) {
    return null;
  }
  const byIndex = new Map();
  const loopbacks = [];
  answer.json.rows.forEach((row) => {
    if (!isObject(row) || !isObject(row.statistics)) return;
    const raw = row.statistics.index;
    const index = typeof raw === "number" ? raw : typeof raw === "string" && /^\d{1,10}$/.test(raw) ? Number(raw) : null;
    if (!Number.isInteger(index) || index < 0) return;
    if (!byIndex.has(index)) byIndex.set(index, row);
    if (Array.isArray(row.flags) && row.flags.includes("loopback")) loopbacks.push(index);
  });
  if (loopbacks.length !== 1) return null;
  return { byIndex: byIndex, loopback: loopbacks[0] };
}

// The roles of the two indexes of a record, with the identifier and the device of the rows.
function makeRoles(map, caches) {
  // For each side and index, the fields to set, worked out once.
  const memo = { ingress: new Map(), egress: new Map() };
  const describe = (index, prefix, local) => {
    const list = [];
    if (local !== null && index === local) {
      list.push([prefix + "_role", caches.word("local_delivery")]);
      return list;
    }
    const row = map.byIndex.get(index);
    if (row === undefined) {
      list.push([prefix + "_role", caches.word("unmapped")]);
      return list;
    }
    list.push([prefix + "_role", caches.word("interface")]);
    const identifier = present(row.identifier);
    const device = present(row.device);
    if (identifier !== null) list.push([prefix + "_identifier", caches.text(identifier)]);
    if (device !== null) list.push([prefix + "_device", caches.text(device)]);
    return list;
  };
  const apply = (f, index, prefix, local) => {
    let list = memo[prefix].get(index);
    if (list === undefined) {
      list = describe(index, prefix, local);
      memo[prefix].set(index, list);
    }
    for (let i = 0; i < list.length; i++) f[list[i][0]] = list[i][1];
  };
  return (record) => {
    const f = record.fields;
    const ingress = f.ingress_interface === undefined ? null : f.ingress_interface.value;
    const egress = f.egress_interface === undefined ? null : f.egress_interface.value;
    if (ingress === 0) f.ingress_role = caches.word("no_receiving_interface");
    if (map === null) return;
    if (ingress !== 0 && ingress !== null) apply(f, ingress, "ingress", null);
    if (egress !== null) apply(f, egress, "egress", map.loopback);
  };
}

// ---- The collections -------------------------------------------------------------------

exports.flow_records = function (host, input) {
  const state = loadState(input.state);
  const stats = { notVersion9: 0, malformed: 0, noTemplate: 0 };
  const caches = makeCaches(host);
  const records = [];
  for (const item of input.items) {
    let message;
    try {
      message = JSON.parse(item.value);
    } catch (e) {
      continue;
    }
    if (!isObject(message)) continue;
    const bytes = typeof message.data === "string" ? decodeBase64(message.data) : null;
    if (bytes === null) {
      stats.malformed += 1;
      continue;
    }
    readPacket(bytes, typeof message.sender === "string" ? message.sender : "", state, stats, caches, records);
  }
  if (records.length > 0) {
    const map = interfaceMap(host.collect("interfaces_info", {}));
    const addRoles = makeRoles(map, caches);
    for (let i = 0; i < records.length; i++) addRoles(records[i]);
  }
  const entity = {
    type: "equipment",
    key: "target",
    coverage: "module_in_read",
    measures: [
      { name: "netflow.packets_not_version_9", value: stats.notVersion9, unit: "1" },
      { name: "netflow.flowsets_without_template", value: stats.noTemplate, unit: "1" },
      { name: "netflow.packets_malformed", value: stats.malformed, unit: "1" },
    ],
    not_provided: ["name"],
  };
  if (records.length > 0) entity.records = records;
  const output = { entities: [entity] };
  if (Object.keys(state.t).length > 0) output.state = state;
  return output;
};

const selected = (option) => isObject(option) && (option.selected === 1 || option.selected === "1" || option.selected === true);
const selectedKeys = (list) => (isObject(list) ? Object.keys(list).filter((k) => selected(list[k])) : []);

// A whole number of seconds given as a number or as a text of digits.
const seconds = (v) => {
  if (typeof v === "number" && Number.isInteger(v) && v >= 0) return v;
  if (typeof v === "string" && /^\d{1,9}$/.test(v)) return Number(v);
  return null;
};

exports.capture = function (host, input) {
  const config = isObject(input.json) && isObject(input.json.netflow) ? input.json.netflow : {};
  const capture = isObject(config.capture) ? config.capture : {};

  const versions = selectedKeys(capture.version);
  const version = versions.length === 1 && (versions[0] === "v5" || versions[0] === "v9") ? versions[0] : "unknown";

  const entity = {
    type: "equipment",
    key: "target",
    coverage: "module_in_read",
    measures: [],
    states: [{ name: "netflow.version", type: "word", value: version }],
    not_provided: ["name"],
  };
  const active = seconds(config.activeTimeout);
  const inactive = seconds(config.inactiveTimeout);
  if (active !== null) entity.measures.push({ name: "netflow.active_timeout", value: active, unit: "s" });
  else entity.not_provided.push("measures.netflow.active_timeout");
  if (inactive !== null) entity.measures.push({ name: "netflow.inactive_timeout", value: inactive, unit: "s" });
  else entity.not_provided.push("measures.netflow.inactive_timeout");

  const captured = selectedKeys(capture.interfaces).filter((k) => k.length > 0);
  const egressOnly = new Set(selectedKeys(capture.egress_only));
  const records = [];
  if (captured.length > 0) {
    // The rows of interfaces_info by identifier, when the key may read them.
    const answer = host.collect("interfaces_info", {});
    const rows = new Map();
    if (isObject(answer) && answer.outcome === "collected" && isObject(answer.json) && Array.isArray(answer.json.rows)) {
      answer.json.rows.forEach((row) => {
        if (isObject(row) && present(row.identifier) !== null && !rows.has(row.identifier)) rows.set(row.identifier, row);
      });
    }
    const known = rows.size > 0;
    captured.forEach((identifier) => {
      const fields = {
        identifier: { type: "text", value: host.untrusted(identifier) },
        ingress: { type: "boolean", value: !egressOnly.has(identifier) },
        egress: { type: "boolean", value: true },
      };
      const row = known ? rows.get(identifier) : undefined;
      if (row !== undefined) {
        if (typeof row.macaddr === "string" && row.macaddr.length > 0) {
          fields.exported = { type: "boolean", value: row.macaddr !== NO_ETHERNET_ADDRESS };
        }
        if (isObject(row.vlan) && present(row.vlan.parent) !== null) {
          fields.parent_device = { type: "text", value: host.untrusted(row.vlan.parent) };
        }
      }
      records.push({ dataset: "netflow_capture_interface", fields: fields });
    });
  }
  if (records.length > 0) entity.records = records;
  return { entities: [entity] };
};
