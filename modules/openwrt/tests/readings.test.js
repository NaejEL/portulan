// Tests of the readings of openwrt, on recorded answers. Every answer is synthetic.

const MODULE = "openwrt";
const NONE = { items: [] };
const FAILED_127 = { text: "", exit_code: 127 };

const file = (name) => ({ testdata: name });
const entityOf = (r) => r.output.entities[0];
const listed = (e) => e.not_provided || [];
const measures = (e, name) => (e.measures || []).filter((m) => m.name === name);
const states = (e) => {
  const o = {};
  (e.states || []).forEach((s) => { o[s.name] = s.value; });
  return o;
};

const identity = (t) => {
  t.answer("machine_id", {}, file("machine_id.normal.json"));
  t.answer("hostname", {}, file("hostname.normal.json"));
};

const arrange = (t, answers) => {
  Object.keys(answers).forEach((name) => t.answer(name, {}, answers[name]));
};

const cpuAnswers = (t) => {
  arrange(t, {
    loadavg: file("loadavg.normal.json"),
    uptime: file("uptime.normal.json"),
    pause: file("pause.normal.json"),
    cpu_stat_again: file("cpu_stat_again.second.json")
  });
};

// ---------------------------------------------------------------- identity

test("equipment_identity", (t) => {
  identity(t);
  const r = t.collect("memory", { testdata: "memory.normal.json" });
  t.equal(r.outcome, "ok", "outcome");
  t.equal(r.output.entities.length, 1, "one entity");
  const e = entityOf(r);
  t.equal(e.type, "equipment", "type");
  t.equal(e.key, "target", "key");
  t.equal(e.coverage, "module_in_read", "coverage");
  t.equal(e.identifiers.map((i) => [i.scheme, i.value.untrusted_text]),
    [["machine_id", "0123456789abcdef0123456789abcdef"], ["hostname", "router01.example"]], "identifiers");
  t.equal(e.name.untrusted_text, "router01.example", "name");
  t.equal(t.requests().slice(0, 2), [{ collection: "machine_id", parameters: {} }, { collection: "hostname", parameters: {} }], "requests");

  // A router often has no machine id: the host name is then the only identifier.
  const without = (answer) => {
    t.answer("machine_id", {}, answer);
    const again = t.collect("memory", { testdata: "memory.normal.json" });
    t.equal(again.outcome, "ok", "outcome without the machine id");
    const entity = entityOf(again);
    t.equal(entity.identifiers.map((i) => i.scheme), ["hostname"], "only the host name is kept");
    t.equal(entity.key, "target", "key");
  };
  without(file("machine_id.missing.json"));
  without({ refused: "policy_refused" });
  without(file("machine_id.malformed.json"));

  t.answer("machine_id", {}, { failed: "executor_error" });
  t.answer("hostname", {}, { failed: "executor_error" });
  const none = t.collect("memory", { testdata: "memory.normal.json" });
  t.equal(none.outcome, "ok", "outcome without any identifier");
  t.assert(entityOf(none).identifiers === undefined, "no identifier");
  t.equal(entityOf(none).key, "target", "key");
  t.equal(listed(entityOf(none)).includes("name"), true, "the name is not provided");
});

// ---------------------------------------------------------------- memory, CPU, file systems

test("memory_used_is_total_minus_available", (t) => {
  identity(t);
  const e = entityOf(t.collect("memory", { testdata: "memory.normal.json" }));
  t.equal(measures(e, "memory.total").map((m) => [m.value, m.unit]), [[8000000, "KiBy"]], "total");
  t.equal(measures(e, "memory.used").map((m) => [m.value, m.unit]), [[2000000, "KiBy"]], "used");
  const old = entityOf(t.collect("memory", { testdata: "memory.no_available.json" }));
  t.equal(listed(old), ["measures.memory.used"], "used is not provided");
  t.equal(measures(old, "memory.total").length, 1, "the total is still there");
});

test("cpu_utilisation_from_two_samples", (t) => {
  identity(t);
  cpuAnswers(t);
  const r = t.collect("cpu", { testdata: "cpu.first.json" });
  t.equal(r.outcome, "ok", "outcome");
  const e = entityOf(r);
  t.equal(measures(e, "cpu.utilisation").map((m) => [m.value, m.unit]), [[30, "%"]], "utilisation");
  t.equal(t.requests().slice(2).map((x) => x.collection), ["loadavg", "uptime", "pause", "cpu_stat_again"], "requests");
  t.equal(["cpu.load_1m", "cpu.load_5m", "cpu.load_15m"].map((n) => measures(e, n)[0].value), [0.07, 0.14, 0.15], "loads");
  t.equal(measures(e, "cpu.load_1m")[0].unit, "1", "the unit of a load");
  t.equal(measures(e, "uptime").map((m) => [m.value, m.unit]), [[1553050, "s"]], "uptime");
  t.equal(listed(e), [], "nothing is missing");
});

test("cpu_utilisation_not_provided", (t) => {
  identity(t);
  const check = (what) => {
    const e = entityOf(t.collect("cpu", { testdata: "cpu.first.json" }));
    t.equal(listed(e), ["measures.cpu.utilisation"], what + ": utilisation is not provided");
    t.equal(measures(e, "cpu.utilisation").length, 0, what + ": no utilisation");
    t.equal(measures(e, "cpu.load_5m").length, 1, what + ": the loads are still there");
  };
  cpuAnswers(t);
  t.answer("pause", {}, FAILED_127);
  check("pause is missing");
  cpuAnswers(t);
  t.answer("cpu_stat_again", {}, { failed: "executor_error" });
  check("the second sample is not read");
  cpuAnswers(t);
  t.answer("cpu_stat_again", {}, { text: "cpu  1000 0 500 8000 500 0 0 0 0 0\n" });
  check("the two samples are equal");
});

test("filesystems_from_df", (t) => {
  identity(t);
  const r = t.collect("filesystems", { testdata: "filesystems.normal.json" });
  t.equal(r.outcome, "ok", "outcome");
  const e = entityOf(r);
  const pairs = (name) => measures(e, name).map((m) => [m.component.untrusted_text, m.value, m.unit]);
  t.equal(pairs("filesystem.size"), [["/rom", 4096, "KiBy"], ["/tmp", 120000, "KiBy"], ["/overlay", 8192, "KiBy"], ["/", 8192, "KiBy"], ["/mnt/my disk", 1000000, "KiBy"]], "sizes");
  t.equal(pairs("filesystem.used"), [["/rom", 4096, "KiBy"], ["/tmp", 1200, "KiBy"], ["/overlay", 800, "KiBy"], ["/", 800, "KiBy"], ["/mnt/my disk", 1000, "KiBy"]], "used");
  t.equal(t.collect("filesystems", { testdata: "filesystems.exit_1.json" }).outcome, "script_failed", "exit code 1");
});

// ---------------------------------------------------------------- temperature

test("temperature_channels", (t) => {
  identity(t);
  arrange(t, {
    hwmon_inputs: file("hwmon_inputs.coretemp.json"),
    hwmon_names: file("hwmon_names.coretemp.json"),
    hwmon_labels: file("hwmon_labels.coretemp.json"),
    thermal_zone_types: file("thermal_zone_types.cpu.json")
  });
  const both = entityOf(t.collect("temperature", { testdata: "temperature.zone.json" }));
  t.equal(measures(both, "temperature").map((m) => [m.component.untrusted_text, m.value, m.unit]),
    [["hwmon0/coretemp/Package id 0", 47500, "mCel"], ["hwmon0/coretemp/temp2", 45000, "mCel"], ["thermal_zone0/cpu-thermal", 52000, "mCel"]], "channels");
  measures(both, "temperature").forEach((m) => {
    t.equal(m.component.provenance, { module: MODULE, collection: "temperature" }, "the component is enveloped");
  });
  t.equal(t.requests().slice(2).map((x) => x.collection), ["thermal_zone_types", "hwmon_inputs", "hwmon_names", "hwmon_labels"], "requests");

  arrange(t, { hwmon_inputs: NONE, hwmon_names: NONE, hwmon_labels: NONE, thermal_zone_types: NONE });
  const bare = entityOf(t.collect("temperature", { testdata: "temperature.zone.json" }));
  t.equal(measures(bare, "temperature").map((m) => m.component.untrusted_text), ["thermal_zone0"], "a zone without a type");

  arrange(t, {
    hwmon_inputs: { items: [{ path: "/sys/class/hwmon/hwmon1/temp1_input", value: "3300\n" }] },
    hwmon_names: { items: [{ path: "/sys/class/hwmon/hwmon1/name", value: "portulan_test_millivolt\n" }] }
  });
  const volts = t.collect("temperature", NONE);
  t.equal(volts.outcome, "ok", "outcome without any channel");
  t.equal(measures(entityOf(volts), "temperature").length, 0, "a millivolt chip gives no measure");
  t.equal(listed(entityOf(volts)), ["measures.temperature"], "temperature is not provided");
});

// ---------------------------------------------------------------- board and release

test("board_and_release", (t) => {
  identity(t);
  arrange(t, { board_model: file("board_model.normal.json"), board_name: file("board_name.normal.json") });
  const r = t.collect("board", { testdata: "board.normal.json" });
  t.equal(r.outcome, "ok", "outcome");
  const e = entityOf(r);
  const s = states(e);
  t.equal([s["equipment.model"].untrusted_text, s["equipment.board_name"].untrusted_text, s["firmware.target"].untrusted_text],
    ["Example Vendor RT-1", "example,rt-1", "ath79/generic"], "states");
  const os = e.software.filter((x) => x.level === "firmware_os");
  t.equal(os.length, 1, "one system item");
  t.equal([os[0].name.untrusted_text, os[0].installed.version.untrusted_text], ["openwrt", "23.05.5"], "name and version");
  t.assert(os[0].latest === undefined, "no latest version");
  t.assert(os[0].not_provided.includes("latest.version"), "latest.version is listed");
  t.equal(listed(e), [], "nothing is missing");

  arrange(t, { board_model: NONE, board_name: { failed: "executor_error" } });
  const bare = entityOf(t.collect("board", { testdata: "board.normal.json" }));
  t.equal(listed(bare), ["states.equipment.model", "states.equipment.board_name"], "the two board files are not read");
  t.assert(states(bare)["equipment.model"] === undefined && states(bare)["equipment.board_name"] === undefined, "no board state");
  t.equal(states(bare)["firmware.target"].untrusted_text, "ath79/generic", "the target is still there");

  const nothing = t.collect("board", { text: "DISTRIB_ID='OpenWrt'\n" });
  t.equal(nothing.outcome, "ok", "outcome without a release");
  t.assert(listed(entityOf(nothing)).includes("states.firmware.target"), "the target is not provided");
  t.assert(entityOf(nothing).software[0].not_provided.includes("installed.version"), "the installed version is not provided");
  t.equal(t.collect("board", NONE).outcome, "script_failed", "own file is not read");
});

// ---------------------------------------------------------------- packages

const packagesOf = (e) => {
  const o = {};
  (e.software || []).filter((s) => s.level === "package").forEach((s) => { o[s.name.untrusted_text] = s; });
  return o;
};
const installedOf = (s) => s.installed.version.untrusted_text;
const latestOf = (s) => (s.latest === undefined ? null : s.latest.version.untrusted_text);

const managers = (t, answers) => {
  arrange(t, Object.assign({ packages_opkg: NONE, packages_apk: NONE }, answers));
};

// The upgradable lists and the index stamps, all of them failed until a test arranges one.
const indexes = (t) => {
  ["opkg", "apk"].forEach((manager) => {
    arrange(t, { ["upgradable_" + manager]: { failed: "executor_error" }, ["index_stamp_" + manager]: { failed: "executor_error" } });
  });
};

const collectPackages = (t) => t.collect("packages", { testdata: "packages.release.json" });

test("packages_opkg_and_apk", (t) => {
  identity(t);
  indexes(t);
  managers(t, { packages_opkg: file("packages_opkg.normal.json") });
  let r = collectPackages(t);
  t.equal(r.outcome, "ok", "outcome");
  let e = entityOf(r);
  t.equal(states(e)["package.manager"], "opkg", "opkg");
  t.equal(Object.keys(packagesOf(e)).sort(), ["base-files", "busybox"], "installed packages only");
  t.equal([installedOf(packagesOf(e).busybox), installedOf(packagesOf(e)["base-files"])], ["1.36.1-1", "1534-r23497-1234abcd"], "versions");
  t.assert(!t.requests().some((x) => x.collection === "packages_apk"), "apk is not requested once opkg answered");

  managers(t, { packages_apk: file("packages_apk.normal.json") });
  e = entityOf(collectPackages(t));
  t.equal(states(e)["package.manager"], "apk", "apk");
  t.equal(Object.keys(packagesOf(e)).sort().map((n) => n + " " + installedOf(packagesOf(e)[n])), ["base-files 1534-r1", "busybox 1.36.1-r2"], "apk versions");

  managers(t, {});
  r = collectPackages(t);
  t.equal(r.outcome, "ok", "outcome with no package manager");
  e = entityOf(r);
  t.equal(states(e)["package.manager"], "unknown", "unknown");
  t.equal(Object.keys(packagesOf(e)).length, 0, "no package item");
  t.assert(listed(e).includes("states.package_index.refreshed_at"), "the stamp is not provided");
});

test("package_list_cut_fails_the_reading", (t) => {
  identity(t);
  indexes(t);
  ["answer_truncated", "answer_timed_out"].forEach((code) => {
    managers(t, { packages_opkg: { failed: code } });
    let r = collectPackages(t);
    t.equal(r.outcome, "script_failed", "opkg " + code + ": the reading fails");
    t.assert(r.output === null || r.output === undefined, "opkg " + code + ": no document");
    managers(t, { packages_opkg: NONE, packages_apk: { failed: code } });
    r = collectPackages(t);
    t.equal(r.outcome, "script_failed", "apk " + code + ": the reading fails");
  });
  managers(t, { packages_opkg: { failed: "executor_error" } });
  t.equal(collectPackages(t).outcome, "ok", "another failure is only a manager not read");
});

test("temperature_chip_names_not_read", (t) => {
  identity(t);
  arrange(t, {
    hwmon_inputs: { items: [{ path: "/sys/class/hwmon/hwmon1/temp1_input", value: "3300\n" }] },
    hwmon_labels: NONE,
    thermal_zone_types: NONE
  });
  ["failed", "refused"].forEach((kind) => {
    t.answer("hwmon_names", {}, { [kind]: "x" });
    const r = t.collect("temperature", NONE);
    t.equal(r.outcome, "ok", kind + ": outcome");
    t.equal(measures(entityOf(r), "temperature").length, 0, kind + ": no channel of an unidentified chip is a temperature");
    t.equal(listed(entityOf(r)), ["measures.temperature"], kind + ": temperature is not provided");
  });
});

test("latest_from_the_router_lists", (t) => {
  identity(t);
  arrange(t, { upgradable_opkg: file("upgradable_opkg.one.json"), index_stamp_opkg: file("index_stamp_opkg.normal.json") });
  managers(t, { packages_opkg: file("packages_opkg.normal.json") });
  let e = entityOf(collectPackages(t));
  let p = packagesOf(e);
  t.equal([latestOf(p.busybox), latestOf(p["base-files"]), installedOf(p["base-files"])], ["1.36.1-2", "1534-r23497-1234abcd", "1534-r23497-1234abcd"], "opkg: the listed version, else the installed one");
  t.assert(!p["base-files"].not_provided.includes("latest.version"), "latest is provided");
  t.equal(states(e)["package_index.refreshed_at"], "2025-12-08T08:00:00Z", "age of the index");

  arrange(t, { upgradable_apk: file("upgradable_apk.one.json"), index_stamp_apk: file("index_stamp_apk.normal.json") });
  managers(t, { packages_apk: file("packages_apk.normal.json") });
  e = entityOf(collectPackages(t));
  p = packagesOf(e);
  t.equal([latestOf(p.busybox), latestOf(p["base-files"])], ["1.36.1-r3", "1534-r1"], "apk");
  t.equal(states(e)["package_index.refreshed_at"], "2025-12-08T08:00:00Z", "apk index");

  // The lists vanish at reboot: without them the latest version is not provided.
  const unknown = (what, stampListed) => {
    const r = collectPackages(t);
    t.equal(r.outcome, "ok", what + ": outcome");
    const entity = entityOf(r);
    const list = packagesOf(entity);
    t.equal(Object.keys(list).length, 2, what + ": two packages");
    Object.keys(list).forEach((n) => {
      t.assert(list[n].not_provided.includes("latest.version"), what + ": " + n + " lists latest.version");
      t.assert(list[n].latest === undefined, what + ": " + n + " has no latest");
    });
    t.equal(listed(entity).includes("states.package_index.refreshed_at"), stampListed, what + ": the stamp");
  };
  t.answer("upgradable_apk", {}, { text: "", exit_code: 127 });
  unknown("upgradable list at 127", false);
  t.answer("upgradable_apk", {}, { failed: "executor_error" });
  unknown("upgradable list failed", false);
  t.answer("upgradable_apk", {}, { refused: "policy_refused" });
  unknown("upgradable list refused", false);
  t.answer("upgradable_apk", {}, file("upgradable_apk.one.json"));
  t.answer("index_stamp_apk", {}, { text: "not a number\n", exit_code: 0 });
  unknown("stamp that is not an integer", true);

  managers(t, { packages_opkg: file("packages_opkg.normal.json") });
  t.answer("index_stamp_opkg", {}, file("index_stamp_opkg.normal.json"));
  t.answer("upgradable_opkg", {}, { text: "", exit_code: 127 });
  unknown("opkg upgradable list at 127", false);
  t.answer("upgradable_opkg", {}, { failed: "executor_error" });
  unknown("opkg upgradable list failed", false);
  t.answer("upgradable_opkg", {}, { refused: "policy_refused" });
  unknown("opkg upgradable list refused", false);
  t.answer("upgradable_opkg", {}, file("upgradable_opkg.one.json"));
  t.answer("index_stamp_opkg", {}, { text: "", exit_code: 1 });
  e = entityOf(collectPackages(t));
  t.equal(states(e)["package.manager"], "opkg", "opkg again");
  Object.keys(packagesOf(e)).forEach((n) => {
    t.assert(packagesOf(e)[n].not_provided.includes("latest.version"), "stamp at exit code 1: " + n + " lists latest.version");
  });
  t.assert(listed(e).includes("states.package_index.refreshed_at"), "stamp at exit code 1: the stamp is listed");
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
  const seen = [];
  const run = (collection, input) => {
    const r = t.collect(collection, input);
    t.equal(r.outcome, "ok", collection + ": outcome");
    seen.push(checkEnvelopes(t, r.output));
    return r;
  };
  run("memory", file("memory.normal.json"));

  arrange(t, {
    thermal_zone_types: { items: [{ path: "/sys/class/thermal/thermal_zone0/type", value: HOSTILE + "\n" }] },
    hwmon_inputs: { items: [{ path: "/sys/class/hwmon/hwmon0/temp1_input", value: "1000\n" }] },
    hwmon_names: { items: [{ path: "/sys/class/hwmon/hwmon0/name", value: HOSTILE + "\n" }] },
    hwmon_labels: { items: [{ path: "/sys/class/hwmon/hwmon0/temp1_label", value: HOSTILE + "\n" }] }
  });
  run("temperature", { items: [{ path: "/sys/class/thermal/thermal_zone0/temp", value: "1000\n" }] });

  run("filesystems", { text: "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 1000 1 999 1% /mnt/" + HOSTILE + "\n", exit_code: 0 });

  arrange(t, { board_model: { text: HOSTILE + "\n" }, board_name: { text: HOSTILE + "\n" } });
  run("board", { text: "DISTRIB_RELEASE='" + HOSTILE + "'\nDISTRIB_TARGET='" + HOSTILE + "'\n" });

  arrange(t, { upgradable_opkg: { text: "", exit_code: 0 }, index_stamp_opkg: file("index_stamp_opkg.normal.json") });
  managers(t, { packages_opkg: { text: "Package: " + HOSTILE + "\nVersion: " + HOSTILE + "\nStatus: install ok installed\n\n" } });
  run("packages", file("packages.release.json"));

  FRAGMENTS.forEach((fragment) => t.assert(seen.join("").includes(fragment), "an envelope holds " + fragment));
});

// ---------------------------------------------------------------- not provided

const lookup = (item, path) => path.split(".").reduce((o, k) => (o === undefined || o === null ? undefined : o[k]), item);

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
      if (path === "name") {
        t.assert(e.name === undefined, what + ": name is absent");
      } else if (path.startsWith("measures.")) {
        t.equal(measures(e, path.slice(9)).length, 0, what + ": " + path + " is absent");
      } else {
        t.assert(states(e)[path.slice(7)] === undefined, what + ": " + path + " is absent");
      }
    });
    (e.software || []).forEach((s) => {
      (s.not_provided || []).forEach((path) => t.assert(lookup(s, path) === undefined, what + ": " + path + " is absent from the item"));
    });
  });
};

test("not_provided_is_absent_and_listed", (t) => {
  identity(t);
  cpuAnswers(t);
  arrange(t, {
    thermal_zone_types: NONE, hwmon_inputs: NONE, hwmon_names: NONE, hwmon_labels: NONE,
    board_model: file("board_model.normal.json"), board_name: file("board_name.normal.json"),
    upgradable_opkg: file("upgradable_opkg.one.json"), index_stamp_opkg: file("index_stamp_opkg.normal.json")
  });
  managers(t, { packages_opkg: file("packages_opkg.normal.json") });
  checkDocument(t, t.collect("memory", { testdata: "memory.normal.json" }), "memory");
  checkDocument(t, t.collect("memory", { testdata: "memory.no_available.json" }), "memory without MemAvailable");
  checkDocument(t, t.collect("cpu", { testdata: "cpu.first.json" }), "cpu");
  checkDocument(t, t.collect("temperature", NONE), "temperature without sensor");
  checkDocument(t, t.collect("temperature", { testdata: "temperature.zone.json" }), "temperature");
  checkDocument(t, t.collect("filesystems", { testdata: "filesystems.normal.json" }), "filesystems");
  checkDocument(t, t.collect("board", { testdata: "board.normal.json" }), "board");
  arrange(t, { board_model: NONE, board_name: NONE });
  checkDocument(t, t.collect("board", { testdata: "board.normal.json" }), "board without the sysinfo files");
  checkDocument(t, collectPackages(t), "packages with opkg");
  t.answer("index_stamp_opkg", {}, { failed: "executor_error" });
  checkDocument(t, collectPackages(t), "packages without a stamp");
  managers(t, {});
  checkDocument(t, collectPackages(t), "packages without a manager");
  t.answer("hostname", {}, { failed: "executor_error" });
  checkDocument(t, t.collect("memory", { testdata: "memory.normal.json" }), "memory without a host name");
});
