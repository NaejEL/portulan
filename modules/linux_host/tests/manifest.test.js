// Tests of the manifest of linux_host: what it declares, what it touches and what it installs.

const DISK = "^/dev/(sd[a-z]{1,2}|nvme[0-9]{1,2}n[0-9]{1,2})$";
const SMARTCTL = ["sudo", "-n", "/usr/sbin/smartctl", "--json", "-H", "-A", "-i", "-n", "standby", "{disk}"];
const DPKG = ["dpkg-query", "-W", "-f=${Package}\\t${Version}\\t${db:Status-Abbrev}\\n"];
const RPM = ["rpm", "-qa", "--qf", "%{NAME}\\t%{EPOCHNUM}:%{VERSION}-%{RELEASE}\\n"];

// name, kind of request, request, interval (null: request_only), parameter patterns
const COLLECTIONS = [
  ["machine_id", "read_file", "/etc/machine-id", null, []],
  ["hostname", "read_file", "/proc/sys/kernel/hostname", null, []],
  ["memory", "read_file", "/proc/meminfo", "60s", []],
  ["cpu", "read_file", "/proc/stat", "60s", []],
  ["temperature", "read_file", "/sys/class/hwmon/hwmon*/temp*_input", "60s", []],
  ["filesystems", "run", ["df", "-P", "-k"], "5min", []],
  ["block_devices", "read_file", "/sys/block/*/size", "15min", []],
  ["smart", "read_file", "/sys/block/*/size", "6h", []],
  ["packages", "read_file", "/etc/os-release", "6h", []],
  ["loadavg", "read_file", "/proc/loadavg", null, []],
  ["uptime", "read_file", "/proc/uptime", null, []],
  ["pause", "run", ["sleep", "1"], null, []],
  ["cpu_stat_again", "read_file", "/proc/stat", null, []],
  ["hwmon_names", "read_file", "/sys/class/hwmon/hwmon*/name", null, []],
  ["hwmon_labels", "read_file", "/sys/class/hwmon/hwmon*/temp*_label", null, []],
  ["thermal_zones", "read_file", "/sys/class/thermal/thermal_zone*/temp", null, []],
  ["thermal_zone_types", "read_file", "/sys/class/thermal/thermal_zone*/type", null, []],
  ["block_rotational", "read_file", "/sys/block/*/queue/rotational", null, []],
  ["block_removable", "read_file", "/sys/block/*/removable", null, []],
  ["smart_disk", "run", SMARTCTL, null, [DISK]],
  ["packages_dpkg", "run", DPKG, null, []],
  ["packages_rpm", "run", RPM, null, []],
  ["packages_apk", "read_file", "/lib/apk/db/installed", null, []],
  ["packages_pacman", "run", ["pacman", "-Q"], null, []],
  ["upgradable_apt", "run", ["apt", "list", "--upgradable"], null, []],
  ["index_stamp_apt", "run", ["date", "-u", "-r", "/var/lib/apt/lists", "+%s"], null, []],
  ["upgradable_apk", "run", ["apk", "list", "--upgradable"], null, []],
  ["index_stamp_apk", "run", ["date", "-u", "-r", "/var/cache/apk", "+%s"], null, []],
  ["upgradable_pacman", "run", ["pacman", "-Qu"], null, []],
  ["index_stamp_pacman", "run", ["date", "-u", "-r", "/var/lib/pacman/sync", "+%s"], null, []]
];

const INSTALLS = [
  { path: "/etc/sudoers.d/portulan-linux_host", content: "{account} ALL=(root) NOPASSWD: /usr/sbin/smartctl --json -H -A -i -n standby {disk}" }
];

const declared = (m, kind) => [].concat(...m.collections.map((c) => (c.returns[kind] || []).map((x) => x.name))).sort();

test("manifest_is_complete", (t) => {
  const m = t.manifest();
  t.equal(m.name, "linux_host", "name");
  t.equal(m.coverage, { equipment: "module_in_read" }, "coverage");
  t.equal(m.collections.map((c) => c.name).sort(), COLLECTIONS.map((c) => c[0]).sort(), "collections");
  COLLECTIONS.forEach(([name, kind, request, interval, patterns]) => {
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
    t.equal((c.parameters || []).map((p) => p.type + " " + p.pattern), patterns.map((p) => "string " + p), name + ": parameters");
    if (patterns.length > 0) {
      t.equal(c.parameters[0].name, "disk", name + ": parameter name");
    }
  });
  t.equal(m.touches.installs, INSTALLS, "installs");
  t.equal(declared(m, "measures"), [
    "cpu.load_15m", "cpu.load_1m", "cpu.load_5m", "cpu.utilisation", "filesystem.size", "filesystem.used",
    "memory.total", "memory.used", "temperature", "uptime"
  ], "measures");
  t.equal(declared(m, "states"), ["package.manager", "package_index.refreshed_at"], "states");
  t.equal(declared(m, "datasets"), ["disk.device", "disk.health"], "datasets");
  const manager = m.collections.find((c) => c.name === "packages").returns.states.find((s) => s.name === "package.manager");
  t.equal(manager.words, ["dpkg", "rpm", "apk", "pacman", "unknown"], "package managers");
  const health = m.collections.find((c) => c.name === "smart").returns.datasets[0].fields.find((f) => f.name === "health");
  t.equal(health.words, ["passed", "failed", "not_read"], "health words");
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
  const pattern = new RegExp(t.manifest().collections.find((c) => c.name === "smart_disk").parameters[0].pattern);
  ["-x", "../etc/shadow", "/dev/sda;id", "/dev/sda1", "$(id)", "/dev/sda\n", "/dev/sd" + "a".repeat(300)].forEach((value) => {
    t.assert(!pattern.test(value), "refused: " + JSON.stringify(value.slice(0, 20)));
  });
  ["/dev/sda", "/dev/sdab", "/dev/nvme0n1"].forEach((value) => {
    t.assert(pattern.test(value), "accepted: " + value);
  });
});

test("installs_are_exact", (t) => {
  const m = t.manifest();
  t.equal(m.touches.installs, INSTALLS, "the installs of the module");
  const sudoRuns = m.collections.filter((c) => c.request.run !== undefined && c.request.run[0] === "sudo").map((c) => c.request.run);
  const lines = [];
  m.touches.installs.filter((i) => i.path.startsWith("/etc/sudoers.d/")).forEach((i) => i.content.split("\n").forEach((l) => lines.push(l)));
  t.assert(sudoRuns.length > 0 && lines.length > 0, "there is a sudo request and a line");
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
