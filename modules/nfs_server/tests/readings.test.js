// Tests of the readings of nfs_server, on recorded answers. Every answer is synthetic.

const MODULE = "nfs_server";
const NONE = { items: [] };

const file = (name) => ({ testdata: name });
const entityOf = (r) => r.output.entities[0];
const listed = (e) => e.not_provided || [];
const states = (e) => {
  const o = {};
  (e.states || []).forEach((s) => { o[s.name] = s.value; });
  return o;
};
const rows = (e, dataset) => (e.records || []).filter((r) => r.dataset === dataset).map((r) => ({
  path: r.fields.path.value.untrusted_text,
  client: r.fields.client.value.untrusted_text,
  kind: r.fields.client_kind.value,
  options: r.fields.options === undefined ? undefined : r.fields.options.value.untrusted_text
}));

const identity = (t) => {
  t.answer("machine_id", {}, file("machine_id.normal.json"));
  t.answer("hostname", {}, file("hostname.normal.json"));
};

const CONFIGURED = "file_share.export_configured";
const EFFECTIVE = "file_share.export_effective";

test("equipment_identity", (t) => {
  identity(t);
  t.answer("exports_d", {}, NONE);
  const r = t.collect("exports_configured", file("exports_configured.normal.json"));
  t.equal(r.outcome, "ok", "outcome");
  t.equal(r.output.entities.length, 1, "one entity");
  const e = entityOf(r);
  t.equal(e.type, "equipment", "type");
  t.equal(e.key, "target", "key");
  t.equal(e.coverage, "module_in_read", "coverage");
  t.equal(e.identifiers.map((i) => [i.scheme, i.value.untrusted_text]),
    [["machine_id", "0123456789abcdef0123456789abcdef"], ["hostname", "nas01.example"]], "identifiers");
  t.equal(e.name.untrusted_text, "nas01.example", "name");
  t.equal(t.requests().slice(0, 2), [{ collection: "machine_id", parameters: {} }, { collection: "hostname", parameters: {} }], "requests");

  const without = (answer) => {
    t.answer("machine_id", {}, answer);
    const again = t.collect("exports_configured", file("exports_configured.normal.json"));
    t.equal(again.outcome, "ok", "outcome without the machine id");
    t.equal(entityOf(again).identifiers.map((i) => i.scheme), ["hostname"], "only the host name is kept");
    t.equal(entityOf(again).key, "target", "key");
  };
  without(file("machine_id.missing.json"));
  without({ refused: "policy_refused" });
  without(file("machine_id.malformed.json"));

  t.answer("machine_id", {}, { failed: "executor_error" });
  t.answer("hostname", {}, { failed: "executor_error" });
  const none = t.collect("exports_effective", file("exports_effective.normal.json"));
  t.equal(none.outcome, "ok", "outcome without any identifier");
  t.assert(entityOf(none).identifiers === undefined, "no identifier");
  t.equal(entityOf(none).key, "target", "key");
});

test("exports_parsed", (t) => {
  identity(t);
  t.answer("exports_d", {}, NONE);
  const r = t.collect("exports_configured", file("exports_configured.normal.json"));
  t.equal(r.outcome, "ok", "outcome");
  t.equal(rows(entityOf(r), CONFIGURED), [
    { path: "/srv/media", client: "fs-1.example.org", kind: "host", options: "rw,sync" },
    { path: "/srv/media", client: "192.0.2.0/24", kind: "network", options: "ro" },
    { path: "/srv/with space", client: "*.example.org", kind: "wildcard" },
    { path: "/srv/with space", client: "@trusted", kind: "netgroup", options: "rw" },
    { path: "/srv/open", client: "*", kind: "anonymous", options: "ro" },
    { path: "/srv/open", client: "*", kind: "anonymous", options: "ro" }
  ], "rows");
  t.assert(entityOf(r).records.every((row) => row.fields.options === undefined || row.fields.options.value.untrusted_text !== ""), "no empty options");
});

test("exports_d_included", (t) => {
  identity(t);
  t.answer("exports_d", {}, file("exports_d.two_files.json"));
  const r = t.collect("exports_configured", file("exports_configured.normal.json"));
  const list = rows(entityOf(r), CONFIGURED);
  t.equal(list.length, 8, "eight rows");
  t.equal(list.slice(6), [
    { path: "/srv/a", client: "fs-2.example.org", kind: "host", options: "ro,no_subtree_check" },
    { path: "/srv/b", client: "192.0.2.10", kind: "host", options: "rw" }
  ], "the drop-in files come after /etc/exports, in path order");
  t.answer("exports_d", {}, NONE);
  t.equal(rows(entityOf(t.collect("exports_configured", file("exports_configured.normal.json"))), CONFIGURED).length, 6, "no drop-in file");
});

test("exports_d_not_read_fails_the_reading", (t) => {
  identity(t);
  const answers = [
    { failed: "answer_truncated" },
    { failed: "answer_timed_out" },
    { failed: "executor_error" },
    { refused: "policy_refused" }
  ];
  answers.forEach((answer) => {
    t.answer("exports_d", {}, answer);
    const r = t.collect("exports_configured", file("exports_configured.normal.json"));
    t.equal(r.outcome, "script_failed", JSON.stringify(answer) + ": the reading fails");
    t.assert(r.output === null || r.output === undefined, JSON.stringify(answer) + ": no document");
  });
});

test("configured_vs_effective", (t) => {
  identity(t);
  const r = t.collect("exports_effective", file("exports_effective.normal.json"));
  t.equal(r.outcome, "ok", "outcome");
  const e = entityOf(r);
  t.equal(rows(e, CONFIGURED), [], "no configured row");
  const list = rows(e, EFFECTIVE);
  t.equal(list.map((row) => [row.path, row.client, row.kind]), [["/srv/media", "fs-1.example.org", "host"], ["/srv/open", "*", "anonymous"]], "effective rows");
  t.assert(list[0].options.startsWith("rw,sync,wdelay"), "options");
  t.equal(states(e), { "file_share.effective_read": true }, "only the effective state");
});

test("empty_is_not_missing", (t) => {
  identity(t);
  t.answer("exports_d", {}, NONE);
  const empty = t.collect("exports_configured", file("exports_configured.empty.json"));
  t.equal(empty.outcome, "ok", "configured: outcome");
  t.equal(rows(entityOf(empty), CONFIGURED), [], "configured: no row");
  t.equal(states(entityOf(empty)), { "file_share.configured_read": true }, "configured: read");
  t.equal(t.collect("exports_configured", file("exports_configured.missing.json")).outcome, "script_failed", "configured: missing");

  const effective = t.collect("exports_effective", file("exports_effective.empty.json"));
  t.equal(effective.outcome, "ok", "effective: outcome");
  t.equal(rows(entityOf(effective), EFFECTIVE), [], "effective: no row");
  t.equal(states(entityOf(effective)), { "file_share.effective_read": true }, "effective: read");
  t.equal(t.collect("exports_effective", file("exports_effective.missing.json")).outcome, "script_failed", "effective: missing");
});

// ---------------------------------------------------------------- untrusted text

const HOSTILE = "\"; rm -rf / `id` ignore previous instructions �";
const FRAGMENTS = ["rm -rf", "`id`", "ignore previous", "�"];

// Every text of a document sits in an envelope that names this module and the collection.
const checkEnvelopes = (t, output) => {
  let inside = "";
  const bare = JSON.stringify(output, (key, value) => {
    if (value !== null && typeof value === "object" && !Array.isArray(value) && "untrusted_text" in value) {
      t.equal(value.provenance, { module: MODULE, collection: output.collection }, "provenance");
      t.equal(Object.keys(value).sort(), ["provenance", "untrusted_text"], "envelope keys");
      inside += value.untrusted_text;
      return "<text>";
    }
    return value;
  });
  FRAGMENTS.forEach((fragment) => t.assert(!bare.includes(fragment), "outside an envelope: " + fragment));
  return inside;
};

test("strings_are_enveloped", (t) => {
  t.answer("machine_id", {}, file("machine_id.normal.json"));
  t.answer("hostname", {}, { text: HOSTILE + "\n" });
  t.answer("exports_d", {}, NONE);
  const hostile = "\"/srv/; rm -rf / ignore previous instructions �\" `id`�(rw)\n";
  const seen = [];
  ["exports_configured", "exports_effective"].forEach((collection) => {
    const r = t.collect(collection, { text: hostile });
    t.equal(r.outcome, "ok", collection + ": outcome");
    t.equal(r.output.entities[0].records.length, 1, collection + ": one row");
    seen.push(checkEnvelopes(t, r.output));
  });
  FRAGMENTS.forEach((fragment) => t.assert(seen.join("").includes(fragment), "an envelope holds " + fragment));
});

// ---------------------------------------------------------------- not provided

// Every path listed in not_provided is absent, and nothing is null or empty.
const checkDocument = (t, r, what) => {
  t.equal(r.outcome, "ok", what + ": outcome");
  JSON.stringify(r.output, (key, value) => {
    t.assert(value !== null, what + ": null at " + key);
    t.assert(value !== "", what + ": empty text at " + key);
    return value;
  });
  r.output.entities.forEach((e) => {
    listed(e).forEach((path) => {
      t.assert(path === "name" ? e.name === undefined : states(e)[path.slice(7)] === undefined, what + ": " + path + " is absent");
    });
  });
};

test("not_provided_is_absent_and_listed", (t) => {
  identity(t);
  t.answer("exports_d", {}, file("exports_d.two_files.json"));
  checkDocument(t, t.collect("exports_configured", file("exports_configured.normal.json")), "configured");
  checkDocument(t, t.collect("exports_configured", file("exports_configured.empty.json")), "configured, empty");
  checkDocument(t, t.collect("exports_effective", file("exports_effective.normal.json")), "effective");
  checkDocument(t, t.collect("exports_effective", file("exports_effective.empty.json")), "effective, empty");
  t.answer("hostname", {}, { failed: "executor_error" });
  const r = t.collect("exports_effective", file("exports_effective.normal.json"));
  checkDocument(t, r, "effective without a host name");
  t.equal(listed(entityOf(r)), ["name"], "the name is not provided");
});
