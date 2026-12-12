// The script of the fictional appliance that pushes messages. Every message reaches a
// function of a collection that listens as the receiver gave it: a JSON text. The function
// parses it and decodes what is in it. Every string taken from a message is untrusted
// text: it is wrapped with host.untrusted before it is returned (ADR 0028).

const LEVELS = ["info", "warning", "error"];
const RFC3339 = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z$/;

// One entity carries the records of a batch. An empty batch gives the entity with none.
function batch(records) {
  const entity = { type: "equipment", coverage: "module_in_read", not_provided: ["name"] };
  if (records.length > 0) {
    entity.records = records;
  }
  return { entities: [entity] };
}

// A line of the invented form "<level> <text>" is an event. A line whose first word is
// not a level is kept whole, at the level "other".
function eventOf(host, message) {
  if (message === null || typeof message !== "object") {
    return null;
  }
  if (typeof message.text !== "string" || typeof message.received_at !== "string") {
    return null;
  }
  if (!RFC3339.test(message.received_at)) {
    return null;
  }
  const space = message.text.indexOf(" ");
  const first = space < 0 ? message.text : message.text.slice(0, space);
  const known = LEVELS.includes(first) && space >= 0;
  return {
    dataset: "example_event",
    fields: {
      time: { type: "timestamp", value: message.received_at },
      text: { type: "text", value: host.untrusted(known ? message.text.slice(space + 1) : message.text) },
      level: { type: "word", value: known ? first : "other" },
    },
  };
}

// A message that is not JSON, or not what was expected, is skipped.
exports.log_lines = function (host, input) {
  const records = [];
  for (const item of input.items) {
    let message;
    try {
      message = JSON.parse(item.value);
    } catch (e) {
      continue;
    }
    const event = eventOf(host, message);
    if (event !== null) {
      records.push(event);
    }
  }
  return batch(records);
};

// The same, with no guard: a message that is not JSON ends the call in script_failed.
exports.log_lines_strict = function (host, input) {
  const records = [];
  for (const item of input.items) {
    records.push(eventOf(host, JSON.parse(item.value)));
  }
  return batch(records.filter((r) => r !== null));
};

const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
// One entry for each UTF-16 code unit, so that no character needs a test of its own: -1
// marks what is not in the alphabet.
const SEXTET = new Int8Array(65536).fill(-1);
for (let i = 0; i < ALPHABET.length; i++) {
  SEXTET[ALPHABET.charCodeAt(i)] = i;
}

// Base64 (RFC 4648 section 4) to a Uint8Array, or null when the text is not Base64. Four
// characters make three octets; a group that holds a character outside the alphabet makes
// a negative number, since -1 has every bit set.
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

// An unsigned integer of `width` octets at `offset`, most significant octet first.
function readValue(bytes, offset, width) {
  let value = 0;
  for (let j = 0; j < width; j++) {
    value = value * 256 + bytes[offset + j];
  }
  return value;
}

// An invented binary format. A message that starts with the octet 0x01 defines a width
// (its second octet, 1 to 4). A message that starts with 0x02 holds values of that width,
// each an unsigned integer, most significant octet first. The width is what the function
// keeps between two batches: it returns it as `state` and gets it back as `input.state`.
// A values message that arrives while no width is known cannot be read and is skipped.
exports.samples = function (host, input) {
  let width = null;
  if (input.state !== null && typeof input.state === "object" && Number.isInteger(input.state.width)) {
    width = input.state.width;
  }
  const records = [];
  for (const item of input.items) {
    let message;
    try {
      message = JSON.parse(item.value);
    } catch (e) {
      continue;
    }
    if (message === null || typeof message !== "object" || typeof message.data !== "string") {
      continue;
    }
    if (typeof message.received_at !== "string" || !RFC3339.test(message.received_at)) {
      continue;
    }
    const bytes = decodeBase64(message.data);
    if (bytes === null || bytes.length === 0) {
      continue;
    }
    if (bytes[0] === 1) {
      if (bytes.length >= 2 && bytes[1] >= 1 && bytes[1] <= 4) {
        width = bytes[1];
      }
    } else if (bytes[0] === 2 && width !== null) {
      const count = Math.floor((bytes.length - 1) / width);
      if (count > 0) {
        records.push({
          dataset: "example_sample",
          fields: {
            time: { type: "timestamp", value: message.received_at },
            count: { type: "quantity", value: count, unit: "1" },
            first: { type: "quantity", value: readValue(bytes, 1, width), unit: "1" },
            last: { type: "quantity", value: readValue(bytes, 1 + (count - 1) * width, width), unit: "1" },
          },
        });
      }
    }
  }
  const output = batch(records);
  if (width !== null) {
    output.state = { width: width };
  }
  return output;
};

// A pulled collection may return events too.
exports.recent_events = function (host, input) {
  const records = [];
  const events = Array.isArray(input.json.events) ? input.json.events : [];
  for (const event of events) {
    if (event === null || typeof event !== "object") {
      continue;
    }
    if (typeof event.at !== "string" || !RFC3339.test(event.at) || typeof event.text !== "string") {
      continue;
    }
    records.push({
      dataset: "example_pulled_event",
      fields: {
        at: { type: "timestamp", value: event.at },
        text: { type: "text", value: host.untrusted(event.text) },
      },
    });
  }
  return batch(records);
};
