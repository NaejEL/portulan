// Tests of the manifest of openwrt: what it declares and what it touches.

// name, request kind, request value, interval (null: request_only)
const COLLECTIONS = [
  ["machine_id", "read_file", "/etc/machine-id", null],
  ["hostname", "read_file", "/proc/sys/kernel/hostname", null],
  ["memory", "read_file", "/proc/meminfo", "60s"],
  ["cpu", "read_file", "/proc/stat", "60s"],
  ["temperature", "read_file", "/sys/class/thermal/thermal_zone*/temp", "60s"],
  ["filesystems", "run", ["df", "-P", "-k"], "5min"],
  ["board", "read_file", "/etc/openwrt_release", "15min"],
  ["packages", "read_file", "/etc/openwrt_release", "6h"],
  ["loadavg", "read_file", "/proc/loadavg", null],
  ["uptime", "read_file", "/proc/uptime", null],
  ["pause", "run", ["sleep", "1"], null],
  ["cpu_stat_again", "read_file", "/proc/stat", null],
  ["thermal_zone_types", "read_file", "/sys/class/thermal/thermal_zone*/type", null],
  ["hwmon_inputs", "read_file", "/sys/class/hwmon/hwmon*/temp*_input", null],
  ["hwmon_names", "read_file", "/sys/class/hwmon/hwmon*/name", null],
  ["hwmon_labels", "read_file", "/sys/class/hwmon/hwmon*/temp*_label", null],
  ["board_model", "read_file", "/tmp/sysinfo/model", null],
  ["board_name", "read_file", "/tmp/sysinfo/board_name", null],
  ["packages_opkg", "read_file", "/usr/lib/opkg/status", null],
  ["packages_apk", "read_file", "/lib/apk/db/installed", null],
  ["upgradable_opkg", "run", ["opkg", "list-upgradable"], null],
  ["index_stamp_opkg", "run", ["date", "-u", "-r", "/var/opkg-lists", "+%s"], null],
  ["upgradable_apk", "run", ["apk", "list", "--upgradable"], null],
  ["index_stamp_apk", "run", ["date", "-u", "-r", "/var/cache/apk", "+%s"], null]
];

const declared = (m, kind) => [].concat(...m.collections.map((c) => ((c.returns || {})[kind] || []).map((x) => (typeof x === "string" ? x : x.name)))).sort();

test("manifest_is_complete", (t) => {
  const m = t.manifest();
  t.equal(m.name, "openwrt", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, kind, value, interval]) => {
    const c = m.collections.find((x) => x.name === name);
    t.equal(c.request, { [kind]: value }, name + ": request");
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
  t.equal(declared(m, "measures"), [
    "cpu.load_15m", "cpu.load_1m", "cpu.load_5m", "cpu.utilisation", "filesystem.size", "filesystem.used",
    "memory.total", "memory.used", "temperature", "uptime"
  ], "measures");
  t.equal(declared(m, "states"), ["equipment.board_name", "equipment.model", "firmware.target", "package.manager", "package_index.refreshed_at"], "states");
  t.equal(declared(m, "software"), ["firmware_os", "package"], "software");
});

test("manifest_is_base_level", (t) => {
  const m = t.manifest();
  const paths = [];
  const argvs = [];
  m.collections.forEach((c) => {
    t.equal(c.capability, "base", c.name + ": capability");
    if (c.request.read_file !== undefined) {
      t.assert(c.request.read_file.startsWith("/"), c.name + ": an absolute path");
      paths.push(c.request.read_file);
    } else {
      argvs.push(JSON.stringify(c.request.run));
    }
  });
  t.equal(m.touches.http, [], "no http");
  t.equal(m.touches.credentials, [], "no credentials");
  t.equal(m.touches.internet, [], "no internet");
  t.equal(Array.from(new Set(m.touches.files_read)).sort(), Array.from(new Set(paths)).sort(), "files_read holds the request paths only");
  t.equal(Array.from(new Set(m.touches.commands_run.map((a) => JSON.stringify(a)))).sort(), Array.from(new Set(argvs)).sort(), "commands_run holds the run requests only");
  m.touches.commands_run.forEach((argv) => t.assert(argv[0] !== "ubus" && argv[0] !== "sudo", "no ubus and no sudo"));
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
  t.equal(m.touches.installs.length, 1, "one install");
  t.equal(m.touches.installs[0].path, "/etc/sysupgrade.conf", "path");
  t.equal(m.touches.installs[0].content.split("\n"), ["{executor_path}", "{policy_path}", "{account_home}/.ssh/authorized_keys"], "the three lines kept at a firmware upgrade");
  t.assert(!m.touches.installs[0].content.endsWith("\n"), "no trailing newline");
  m.collections.forEach((c) => {
    t.assert(c.request.run === undefined || c.request.run[0] !== "sudo", c.name + ": no sudo");
  });
});
