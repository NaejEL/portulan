// The decoding of the syslog messages that an OPNsense firewall pushes, and of the filter
// log that travels in them. The receiver hands each message over as it came; this script
// reads the syslog header (RFC 5424 section 6, RFC 3164 section 4.1) and the `filterlog`
// record itself. Every string taken from a message is untrusted text and is wrapped with
// host.untrusted before it is returned. A value that is empty or does not parse is left
// out of the record: it is never 0, an empty text or null.

const RFC3339_UTC = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z$/;
const PRI = /^<(\d{1,3})>/;
const TIMESTAMP_5424 = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(\.\d{1,6})?(Z|[+-]\d{2}:\d{2})$/;
const TIMESTAMP_3164 = /^[A-Z][a-z]{2} [ 123]\d \d{2}:\d{2}:\d{2} /;
const TAG_3164 = /^([^\s:[\]]+)(?:\[([^\]]*)\])?:/;
const RULE_ID = /^[0-9A-Fa-f-]{32,}$/;
const DIGITS = /^\d+$/;
const BOM = "﻿";

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const present = (v) => (typeof v === "string" && v.length > 0 ? v : null);
const pad = (n, width) => String(n).padStart(width, "0");

// ---- Instants -------------------------------------------------------------------------

// The number of days from 1970-01-01 to a civil date (proleptic Gregorian calendar).
function daysFromCivil(year, month, day) {
  const y = month <= 2 ? year - 1 : year;
  const era = Math.floor(y / 400);
  const yoe = y - era * 400;
  const mp = month > 2 ? month - 3 : month + 9;
  const doy = Math.floor((153 * mp + 2) / 5) + day - 1;
  const doe = yoe * 365 + Math.floor(yoe / 4) - Math.floor(yoe / 100) + doy;
  return era * 146097 + doe - 719468;
}

// The civil date of a number of days since 1970-01-01.
function civilFromDays(days) {
  const z = days + 719468;
  const era = Math.floor(z / 146097);
  const doe = z - era * 146097;
  const yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const day = doy - Math.floor((153 * mp + 2) / 5) + 1;
  const month = mp < 10 ? mp + 3 : mp - 9;
  const year = yoe + era * 400 + (month <= 2 ? 1 : 0);
  return { year: year, month: month, day: day };
}

const leap = (y) => y % 4 === 0 && (y % 100 !== 0 || y % 400 === 0);
const daysIn = (y, m) => [31, leap(y) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1];

// An RFC 5424 TIMESTAMP that carries `Z` or an offset, as an RFC 3339 UTC text, or null. The
// fraction is kept as written.
function utcOf(text) {
  const m = TIMESTAMP_5424.exec(text);
  if (m === null) return null;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  const hour = Number(m[4]);
  const minute = Number(m[5]);
  const second = Number(m[6]);
  if (month < 1 || month > 12 || day < 1 || day > daysIn(year, month)) return null;
  if (hour > 23 || minute > 59 || second > 59) return null;
  let offset = 0;
  if (m[8] !== "Z") {
    const oh = Number(m[8].slice(1, 3));
    const om = Number(m[8].slice(4, 6));
    if (oh > 23 || om > 59) return null;
    offset = (oh * 3600 + om * 60) * (m[8][0] === "-" ? -1 : 1);
  }
  const seconds = daysFromCivil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second - offset;
  const days = Math.floor(seconds / 86400);
  const rest = seconds - days * 86400;
  const c = civilFromDays(days);
  if (c.year < 0 || c.year > 9999) return null;
  return pad(c.year, 4) + "-" + pad(c.month, 2) + "-" + pad(c.day, 2) + "T" +
    pad(Math.floor(rest / 3600), 2) + ":" + pad(Math.floor((rest % 3600) / 60), 2) + ":" + pad(rest % 60, 2) +
    (m[7] === undefined ? "" : m[7]) + "Z";
}

// ---- The syslog header ----------------------------------------------------------------

// The end of the STRUCTURED-DATA that starts at `at`: `-`, or one or more elements in
// brackets whose parameter values may hold an escaped `"`, `\` or `]`. Returns the index
// after it, or -1 when it does not parse.
function endOfStructuredData(text, at) {
  if (text[at] === "-") return at + 1;
  let i = at;
  if (text[i] !== "[") return -1;
  while (text[i] === "[") {
    i += 1;
    let quoted = false;
    for (;;) {
      if (i >= text.length) return -1;
      const ch = text[i];
      if (quoted) {
        if (ch === "\\") i += 2;
        else {
          if (ch === '"') quoted = false;
          i += 1;
        }
      } else if (ch === '"') {
        quoted = true;
        i += 1;
      } else if (ch === "]") {
        i += 1;
        break;
      } else {
        i += 1;
      }
    }
  }
  return i;
}

// `rest` is what follows `<PRI>1 `: TIMESTAMP HOSTNAME APP-NAME PROCID MSGID SD [SP MSG].
function parse5424(rest) {
  const tokens = [];
  let at = 0;
  for (let k = 0; k < 5; k++) {
    const space = rest.indexOf(" ", at);
    if (space <= at) return null;
    tokens.push(rest.slice(at, space));
    at = space + 1;
  }
  const end = endOfStructuredData(rest, at);
  if (end < 0) return null;
  let msg = rest.slice(end);
  if (msg.startsWith(" ")) msg = msg.slice(1);
  else if (msg.length > 0) return null;
  if (msg.startsWith(BOM)) msg = msg.slice(BOM.length);
  const value = (t) => (t === "-" || t.length === 0 ? null : t);
  return {
    at: utcOf(tokens[0]),
    hostname: value(tokens[1]),
    app: value(tokens[2]),
    procid: value(tokens[3]),
    msg: msg,
  };
}

// `rest` is what follows `<PRI>`, not read as RFC 5424. Mmm dd hh:mm:ss HOSTNAME TAG[pid]: content.
// When it does not parse, all of it is the message.
function parse3164(rest) {
  const whole = { at: null, hostname: null, app: null, procid: null, msg: rest };
  const stamp = TIMESTAMP_3164.exec(rest);
  if (stamp === null) return whole;
  const afterStamp = rest.slice(stamp[0].length);
  const space = afterStamp.indexOf(" ");
  if (space <= 0) return whole;
  const host = afterStamp.slice(0, space);
  const afterHost = afterStamp.slice(space + 1);
  const tag = TAG_3164.exec(afterHost);
  if (tag === null) return whole;
  let msg = afterHost.slice(tag[0].length);
  if (msg.startsWith(" ")) msg = msg.slice(1);
  return { at: null, hostname: host, app: tag[1], procid: present(tag[2]), msg: msg };
}

// The header of a message, or null when it has no PRI.
function parseHeader(text) {
  const pri = PRI.exec(text);
  if (pri === null) return null;
  const value = Number(pri[1]);
  if (value > 191) return null;
  const rest = text.slice(pri[0].length);
  let parsed = null;
  if (rest.startsWith("1 ")) parsed = parse5424(rest.slice(2));
  if (parsed === null) parsed = parse3164(rest);
  parsed.facility = Math.floor(value / 8);
  parsed.severity = value % 8;
  return parsed;
}

// ---- The filter log -------------------------------------------------------------------

const integer = (text) => (typeof text === "string" && DIGITS.test(text) && text.length <= 16 ? Number(text) : null);
const port = (text) => {
  const n = integer(text);
  return n !== null && n <= 65535 ? n : null;
};

// The fields of a filter-log record (OPNsense scripts/filter/read_log.py), or null when the
// content is not one: fewer than nine fields, an IP version other than 4 or 6, no source or
// no destination address.
function parseFilterLog(content) {
  const f = content.split(",");
  if (f.length < 9) return null;
  const version = f[8];
  let at;
  if (version === "4") at = { id: 12, protoname: 16, protonum: 15, length: 17, src: 18, dst: 19, ports: 20 };
  else if (version === "6") at = { id: -1, protoname: 12, protonum: 13, length: 14, src: 15, dst: 16, ports: 17 };
  else return null;
  const src = present(f[at.src]);
  const dst = present(f[at.dst]);
  if (src === null || dst === null) return null;
  const protonum = integer(f[at.protonum]);
  const record = {
    device: present(f[4]),
    reason: present(f[5]),
    action: f[6],
    dir: f[7],
    version: Number(version),
    protocol: present(f[at.protoname]),
    src: src,
    dst: dst,
    length: integer(f[at.length]),
    ipId: at.id >= 0 ? integer(f[at.id]) : null,
    srcPort: null,
    dstPort: null,
    seq: null,
    rid: present(f[3]),
  };
  if (protonum === 6 || protonum === 17) {
    record.srcPort = port(f[at.ports]);
    record.dstPort = port(f[at.ports + 1]);
    if (protonum === 6) record.seq = integer(f[at.ports + 4]);
  }
  if (record.rid === "0") {
    const last = f[f.length - 1];
    if (f.length > 9 && RULE_ID.test(last)) record.rid = last;
  }
  return record;
}

// ---- Records ---------------------------------------------------------------------------

const quantity = (value, unit) => ({ type: "quantity", value: value, unit: unit });
const word = (value) => ({ type: "word", value: value });

function filterLogRecord(host, log, observedAt, source) {
  const fields = {
    observed_at: { type: "timestamp", value: observedAt },
    time_source: word(source),
  };
  const text = (name, value) => {
    if (value !== null) fields[name] = { type: "text", value: host.untrusted(value) };
  };
  const number = (name, value, unit) => {
    if (value !== null) fields[name] = quantity(value, unit);
  };
  text("device", log.device);
  fields.action = word(log.action === "pass" || log.action === "block" || log.action === "reject" ? log.action : "unknown");
  fields.direction = word(log.dir === "in" || log.dir === "out" ? log.dir : "unknown");
  number("ip_version", log.version, "1");
  text("protocol", log.protocol);
  text("src_address", log.src);
  text("dst_address", log.dst);
  number("src_port", log.srcPort, "1");
  number("dst_port", log.dstPort, "1");
  number("packet_bytes", log.length, "By");
  text("log_reason", log.reason);
  text("rid", log.rid);
  number("ip_id", log.ipId, "1");
  number("tcp_seq", log.seq, "1");
  return { dataset: "filter_log", fields: fields };
}

function messageRecord(host, header, observedAt, source) {
  const fields = {
    observed_at: { type: "timestamp", value: observedAt },
    time_source: word(source),
    facility: quantity(header.facility, "1"),
    severity: quantity(header.severity, "1"),
  };
  const text = (name, value) => {
    if (value !== null && value.length > 0) fields[name] = { type: "text", value: host.untrusted(value) };
  };
  text("hostname", header.hostname);
  text("app_name", header.app);
  text("procid", header.procid);
  text("msg", header.msg);
  return { dataset: "syslog_message", fields: fields };
}

// One entity carries the records of a batch. An empty batch gives the entity with none.
exports.messages = function (host, input) {
  const records = [];
  for (const item of input.items) {
    let message;
    try {
      message = JSON.parse(item.value);
    } catch (e) {
      continue;
    }
    if (!isObject(message) || typeof message.text !== "string") continue;
    const header = parseHeader(message.text);
    if (header === null) continue;
    let observedAt = header.at;
    let source = "message";
    if (observedAt === null) {
      if (typeof message.received_at !== "string" || !RFC3339_UTC.test(message.received_at)) continue;
      observedAt = message.received_at;
      source = "received";
    }
    if (header.app === "filterlog") {
      const log = parseFilterLog(header.msg);
      if (log !== null) records.push(filterLogRecord(host, log, observedAt, source));
    } else {
      records.push(messageRecord(host, header, observedAt, source));
    }
  }
  const entity = { type: "equipment", key: "target", coverage: "module_in_read", not_provided: ["name"] };
  if (records.length > 0) entity.records = records;
  return { entities: [entity] };
};
