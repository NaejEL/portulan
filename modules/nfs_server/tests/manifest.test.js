// Tests of the manifest of nfs_server: what it declares and what it touches.

// name, path, interval (null: request_only)
const COLLECTIONS = [
  ["machine_id", "/etc/machine-id", null],
  ["hostname", "/proc/sys/kernel/hostname", null],
  ["exports_configured", "/etc/exports", "15min"],
  ["exports_effective", "/var/lib/nfs/etab", "15min"],
  ["exports_d", "/etc/exports.d/*.exports", null]
];

const declared = (m, kind) => [].concat(...m.collections.map((c) => (c.returns[kind] || []).map((x) => x.name))).sort();

test("manifest_is_complete", (t) => {
  const m = t.manifest();
  t.equal(m.name, "nfs_server", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, path, interval]) => {
    const c = m.collections.find((x) => x.name === name);
    t.equal(c.request, { read_file: path }, name + ": request");
    t.equal(c.capability, "base", name + ": capability");
    t.equal(c.extract, "whole", name + ": extractor");
    t.equal(c.decode, "text", name + ": decode");
    t.equal(c.parameters || [], [], name + ": no parameter");
    if (interval === null) {
      t.equal(c.request_only, true, name + ": request_only");
      t.assert(c.interval === undefined, name + ": no interval");
    } else {
      t.assert(c.request_only === undefined, name + ": scheduled");
      t.equal(c.interval, interval, name + ": interval");
    }
  });
  t.equal(m.touches.installs, [], "no install");
  t.equal(declared(m, "measures"), [], "no measure");
  t.equal(declared(m, "states"), ["file_share.configured_read", "file_share.effective_read"], "states");
  t.equal(declared(m, "datasets"), ["file_share.export_configured", "file_share.export_effective"], "datasets");
  m.collections.filter((c) => c.name.startsWith("exports_") && c.name !== "exports_d").forEach((c) => {
    const fields = c.returns.datasets[0].fields;
    t.equal(fields.map((f) => f.name), ["path", "client", "client_kind", "options"], c.name + ": fields");
    t.equal(fields[2].words, ["anonymous", "netgroup", "network", "wildcard", "host"], c.name + ": client kinds");
  });
});

test("manifest_is_base_level", (t) => {
  const m = t.manifest();
  const paths = [];
  m.collections.forEach((c) => {
    t.equal(c.capability, "base", c.name + ": capability");
    t.assert(["whole", "line", "field", "key_value"].includes(typeof c.extract === "string" ? c.extract : Object.keys(c.extract)[0]), c.name + ": extractor");
    t.assert(c.request.read_file !== undefined && c.request.read_file.startsWith("/"), c.name + ": an absolute path");
    paths.push(c.request.read_file);
  });
  t.equal(m.touches.http, [], "no http");
  t.equal(m.touches.credentials, [], "no credentials");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(m.touches.commands_run, [], "no command");
  t.equal(m.touches.files_read.slice().sort(), paths.slice().sort(), "files_read holds the request paths only");
});

test("no_collection_refreshes_an_index", (t) => {
  const forbidden = ["update", "upgrade", "install", "refresh", "-Sy", "-Syu", "makecache", "check-update"];
  t.manifest().collections.forEach((c) => {
    (c.request.run || []).forEach((word) => {
      t.assert(!forbidden.includes(word), c.name + " has the word " + word);
    });
  });
});

test("installs_are_exact", (t) => {
  const m = t.manifest();
  t.equal(m.touches.installs, [], "nfs_server installs nothing");
  t.equal(m.collections.filter((c) => c.request.run !== undefined).length, 0, "no command, so no sudo line");
});

test("no_nfsv4_client_read", (t) => {
  const m = t.manifest();
  m.collections.forEach((c) => {
    t.assert(c.request.read_file === undefined || !c.request.read_file.startsWith("/proc/fs/nfsd"), c.name + ": no /proc/fs/nfsd path");
  });
  m.touches.files_read.forEach((p) => t.assert(!p.startsWith("/proc/fs/nfsd"), "no /proc/fs/nfsd entry in files_read"));
  m.touches.commands_run.forEach((argv) => t.assert(!argv.includes("exportfs"), "exportfs is not run"));
});
