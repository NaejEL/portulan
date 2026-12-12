// Tests of the manifest of openmediavault: what it declares, what it touches and what it installs.

const DISK = "^/dev/(sd[a-z]{1,2}|nvme[0-9]{1,2}n[0-9]{1,2})$";
const CONF = "^/etc/snapraid/omv-snapraid-[0-9a-f-]{36}\\.conf$";
const SMARTCTL = ["sudo", "-n", "/usr/sbin/smartctl", "--json", "-H", "-A", "-i", "-n", "standby", "{disk}"];
const SNAPRAID_STATUS = ["sudo", "-n", "/usr/bin/snapraid", "--conf", "{conf}", "--log", ">&1", "status"];
const VERSIONS = ["dpkg-query", "-W", "-f=${Package}\\t${Version}\\t${db:Status-Abbrev}\\n", "openmediavault", "snapraid"];

// name, kind of request, request, interval (null: request_only), [parameter name, pattern]
const COLLECTIONS = [
  ["machine_id", "read_file", "/etc/machine-id", null, null],
  ["hostname", "read_file", "/proc/sys/kernel/hostname", null, null],
  ["versions", "run", VERSIONS, "6h", null],
  ["smart", "read_file", "/sys/block/*/size", "6h", null],
  ["snapraid", "read_file", "/etc/snapraid/omv-snapraid-*.conf", "6h", null],
  ["smart_disk", "run", SMARTCTL, null, ["disk", DISK]],
  ["snapraid_version", "run", ["/usr/bin/snapraid", "--version"], null, null],
  ["snapraid_status", "run", SNAPRAID_STATUS, null, ["conf", CONF]],
  ["upgradable_apt", "run", ["apt", "list", "--upgradable"], null, null],
  ["index_stamp_apt", "run", ["date", "-u", "-r", "/var/lib/apt/lists", "+%s"], null, null]
];

const INSTALLS = [
  {
    path: "/etc/sudoers.d/portulan-openmediavault",
    content: "{account} ALL=(root) NOPASSWD: /usr/sbin/smartctl --json -H -A -i -n standby {disk}\n"
      + "{account} ALL=(root) NOPASSWD: /usr/bin/snapraid --conf {conf} --log >&1 status"
  }
];

const declared = (m, kind) => [].concat(...m.collections.map((c) => (c.returns[kind] || []).map((x) => x.name))).sort();

test("manifest_is_complete", (t) => {
  const m = t.manifest();
  t.equal(m.name, "openmediavault", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, kind, request, interval, parameter]) => {
    const c = m.collections.find((x) => x.name === name);
    t.equal(c.request, { [kind]: request }, name + ": request");
    t.equal(c.capability, "base", name + ": capability");
    t.equal(c.extract, "whole", name + ": extractor");
    t.equal(c.decode, name === "smart_disk" ? "json" : "text", name + ": decode");
    if (interval === null) {
      t.equal(c.request_only, true, name + ": request_only");
      t.assert(c.interval === undefined, name + ": no interval");
    } else {
      t.assert(c.request_only === undefined, name + ": scheduled");
      t.equal(c.interval, interval, name + ": interval");
    }
    t.equal((c.parameters || []).map((p) => [p.name, p.type, p.pattern]), parameter === null ? [] : [[parameter[0], "string", parameter[1]]], name + ": parameters");
  });
  t.equal(m.touches.installs, INSTALLS, "installs");
  t.equal(declared(m, "measures"), [], "no measure");
  t.equal(declared(m, "states"), ["package_index.refreshed_at", "snapraid.arrays_found"], "states");
  t.equal(declared(m, "datasets"), ["disk.health", "storage.array"], "datasets");
  t.equal(m.collections.find((c) => c.name === "versions").returns.software, ["application"], "software levels");
  const array = m.collections.find((c) => c.name === "snapraid").returns.datasets[0].fields;
  t.equal(array.find((f) => f.name === "protection").words, ["parity_only"], "the only protection word");
  t.equal(array.find((f) => f.name === "status").words, ["ok", "bad", "unsynced", "unknown"], "status words");
});

test("manifest_is_base_level", (t) => {
  const m = t.manifest();
  const paths = [];
  const argvs = [];
  m.collections.forEach((c) => {
    t.equal(c.capability, "base", c.name + ": capability");
    t.assert(["whole", "line", "field", "key_value"].includes(typeof c.extract === "string" ? c.extract : Object.keys(c.extract)[0]), c.name + ": extractor");
    if (c.request.read_file !== undefined) {
      t.assert(c.request.read_file.startsWith("/"), c.name + ": absolute path");
      paths.push(c.request.read_file);
    } else {
      t.assert(Array.isArray(c.request.run), c.name + ": argv");
      argvs.push(JSON.stringify(c.request.run));
    }
  });
  t.equal(m.touches.http, [], "no http");
  t.equal(m.touches.credentials, [], "no credentials");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(m.touches.files_read.slice().sort(), Array.from(new Set(paths)).sort(), "files_read holds the request paths only");
  t.equal(m.touches.commands_run.map((a) => JSON.stringify(a)).sort(), Array.from(new Set(argvs)).sort(), "commands_run holds the argv only");
});

test("no_collection_refreshes_an_index", (t) => {
  const forbidden = ["update", "upgrade", "install", "refresh", "-Sy", "-Syu", "makecache", "check-update"];
  t.manifest().collections.forEach((c) => {
    (c.request.run || []).forEach((word) => {
      t.assert(!forbidden.includes(word), c.name + " has the word " + word);
    });
  });
});

test("params_refuse_hostile_values", (t) => {
  const m = t.manifest();
  const disk = new RegExp(m.collections.find((c) => c.name === "smart_disk").parameters[0].pattern);
  const conf = new RegExp(m.collections.find((c) => c.name === "snapraid_status").parameters[0].pattern);
  const GOOD = "/etc/snapraid/omv-snapraid-00000000-0000-4000-8000-000000000001.conf";
  ["-x", "../etc/shadow", "/dev/sda;id", "/dev/sda1", "$(id)", "/dev/sda\n", "/dev/sd" + "a".repeat(300)].forEach((value) => {
    t.assert(!disk.test(value), "disk refuses: " + JSON.stringify(value.slice(0, 20)));
  });
  ["-x", "../etc/shadow", "/etc/snapraid/../../etc/shadow", "/etc/snapraid/omv-snapraid-x.conf", "$(id)", GOOD + "\n", GOOD + ";id", "/etc/snapraid/omv-snapraid-" + "a".repeat(300) + ".conf"].forEach((value) => {
    t.assert(!conf.test(value), "conf refuses: " + JSON.stringify(value.slice(0, 20)));
  });
  ["/dev/sda", "/dev/sdab", "/dev/nvme0n1"].forEach((value) => {
    t.assert(disk.test(value), "disk accepts: " + value);
  });
  t.assert(conf.test(GOOD), "conf accepts a plugin file");
});

test("installs_are_exact", (t) => {
  const m = t.manifest();
  t.equal(m.touches.installs, INSTALLS, "the installs of the module");
  const sudoRuns = m.collections.filter((c) => c.request.run !== undefined && c.request.run[0] === "sudo").map((c) => c.request.run);
  const lines = [];
  m.touches.installs.filter((i) => i.path.startsWith("/etc/sudoers.d/")).forEach((i) => i.content.split("\n").forEach((l) => lines.push(l)));
  t.equal(sudoRuns.length, 2, "two sudo requests");
  t.equal(lines.length, 2, "two lines");
  sudoRuns.forEach((argv) => {
    t.equal(argv[1], "-n", "sudo -n");
    t.assert(lines.includes("{account} ALL=(root) NOPASSWD: " + argv.slice(2).join(" ")), "a line for " + argv.slice(2).join(" "));
  });
  lines.forEach((line) => {
    const r = /^\{account\} ALL=\(root\) NOPASSWD: (\/\S+)( .*)?$/.exec(line);
    t.assert(r !== null, "the form of the line " + line);
    const command = (r[1] + (r[2] || "")).split(" ");
    t.assert(sudoRuns.some((argv) => JSON.stringify(argv.slice(2)) === JSON.stringify(command)), "the line equals a declared argv");
    ["*", "?", "[", "!", "sudoedit"].forEach((bad) => t.assert(!line.includes(bad), "the line has no " + bad));
  });
});
