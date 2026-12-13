// Tests of the manifest of opnsense_syslog: it listens, sends no request and holds no
// credential, and its recorded answers are generic.

const SYSLOG_DOC_RANGES = [/^192\.0\.2\.\d{1,3}$/, /^198\.51\.100\.\d{1,3}$/, /^203\.0\.113\.\d{1,3}$/];

test("manifest_declares_collections", (t) => {
  const m = t.manifest();
  t.equal(m.name, "opnsense_syslog", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.length, 1, "one collection");
  const c = m.collections[0];
  t.equal(c.name, "messages", "name");
  t.equal(c.capability, "streams", "capability");
  t.equal(c.request, { listen: { transports: ["tcp", "udp"], framing: "lines_or_octet_counted", as: "text", proposed_port: 5514 } }, "request");
  t.equal(c.interval, "10s", "interval");
  t.equal(c.stale_after, "1h", "stale_after");
  t.equal(m.touches.listens, [{ transports: ["tcp", "udp"], framing: "lines_or_octet_counted", as: "text" }], "touches.listens");
  t.equal(
    c.returns.datasets.map((d) => [d.name, d.event]),
    [["filter_log", { time: "observed_at", keep_for: "7d" }], ["syslog_message", { time: "observed_at", keep_for: "7d" }]],
    "event datasets"
  );
});

test("paths_within_privilege", (t) => {
  const m = t.manifest();
  t.equal(m.touches.http || [], [], "no http request");
  t.equal(m.touches.credentials || [], [], "no credential");
  t.equal(m.touches.internet || [], [], "no internet");
  t.equal(m.touches.files_read || [], [], "no file");
  t.equal(m.touches.commands_run || [], [], "no command");
  t.equal(m.touches.installs || [], [], "no install");
  m.collections.forEach((c) => {
    t.assert(c.request.http === undefined, c.name + ": no http request");
    t.assert(c.request.listen !== undefined, c.name + ": a listen request");
    t.equal(c.request.listen.proposed_port, 5514, c.name + ": proposed port");
  });
  t.assert(m.description.includes("Portulan changes nothing"), "the description says that nothing is changed on the firewall");
});

test("manifest_sends_get_only", (t) => {
  const m = t.manifest();
  (m.touches.http || []).forEach((h) => t.equal(h.method, "GET", "method"));
  t.equal(m.opt_in_methods || [], [], "no opt-in method");
});

// Walks a value and reports every address-like literal that is not a documentation address.
const syslogAddresses = (value, found) => {
  if (typeof value === "string") {
    (value.match(/\d{1,3}(?:\.\d{1,3}){3}/g) || []).forEach((a) => {
      if (!SYSLOG_DOC_RANGES.some((re) => re.test(a))) found.push(a);
    });
    (value.match(/[0-9A-Fa-f:]*::[0-9A-Fa-f:]*|(?:[0-9A-Fa-f]{1,4}:){7}[0-9A-Fa-f]{1,4}/g) || []).forEach((a) => {
      if (!/^2001:db8:/i.test(a) && a !== "::") found.push(a);
    });
  } else if (Array.isArray(value)) {
    value.forEach((v) => syslogAddresses(v, found));
  } else if (value !== null && typeof value === "object") {
    Object.keys(value).forEach((k) => syslogAddresses(value[k], found));
  }
};

test("recorded_addresses_are_documentation_addresses", (t) => {
  // What a recorded answer holds comes back in the output: the addresses of a message are
  // wrapped texts, the sender is not returned. The files themselves are checked by the
  // static checks (documentation addresses, and an origin with `synthesised`).
  ["messages.six_lines.json", "messages.mixed.json"].forEach((name) => {
    const r = t.collect("messages", { testdata: name });
    t.equal(r.outcome, "ok", name + ": outcome");
    const found = [];
    syslogAddresses(r.output, found);
    t.equal(found, [], name + ": only documentation addresses");
  });
});
