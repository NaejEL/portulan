//! Helpers shared by the storage tests: documents, a module built by a test, and a rig
//! that wires the scheduler to a virtual clock, a store and fake executors.

use super::fakes::{Factory, Fake};
use super::server;
use portulan_core::availability::{RunOutcome, Status};
use portulan_core::clock::{Moment, VirtualClock};
use portulan_core::collect::{
    CredentialProvider, LauncherSpec, ModuleRegistry, NewSource, RunResult, Scheduler, SchedulerConfig, SourceId,
    SourceRecord, drive_virtual,
};
use portulan_core::module::run::{ParamValue, Parameters};
use portulan_core::module::{Module, load_dir};
use portulan_core::store::Store;
use portulan_core::CollectorOutput;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// The module, and the collection, that the documents of the store-level tests claim.
pub const MODULE: &str = "gizmo_probe";

/// A module that the loader refused: the registry lists it as such.
pub const REFUSED_MODULE: &str = "refused_probe";

/// The values of the parameters of the `needs` collection.
pub fn needs_parameters() -> Parameters {
    Parameters::from([("node".to_owned(), ParamValue::Text("n1".to_owned())), ("count".to_owned(), ParamValue::Integer(3))])
}

/// The origin of the virtual clock.
pub fn t0() -> Moment {
    Moment::parse("2026-12-12T08:00:00Z").expect("a valid instant")
}

/// The instant this many seconds after the origin.
pub fn at(seconds: u64) -> Moment {
    t0().plus(std::time::Duration::from_secs(seconds))
}

/// A directory that is removed when it goes out of scope.
pub struct Temp(PathBuf);

static COUNTER: AtomicUsize = AtomicUsize::new(0);

impl Temp {
    pub fn new() -> Temp {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("portulan-storage-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).expect("create a temporary directory");
        Temp(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Builds documents with the provenance of one module and collection.
#[derive(Clone, Copy)]
pub struct Doc {
    pub module: &'static str,
    pub collection: &'static str,
}

impl Doc {
    pub fn new(module: &'static str, collection: &'static str) -> Doc {
        Doc { module, collection }
    }

    /// An untrusted-text envelope.
    pub fn env(&self, text: &str) -> Value {
        json!({ "untrusted_text": text, "provenance": { "module": self.module, "collection": self.collection } })
    }

    /// An entity with a name (or none, listed as not provided), identifiers and a coverage.
    pub fn entity(&self, kind: &str, key: Option<&str>, name: Option<&str>, ids: &[(&str, &str)], coverage: &str) -> Value {
        let mut e = json!({ "type": kind, "coverage": coverage });
        if let Some(key) = key {
            e["key"] = json!(key);
        }
        match name {
            Some(name) => e["name"] = self.env(name),
            None => e["not_provided"] = json!(["name"]),
        }
        if !ids.is_empty() {
            e["identifiers"] = ids.iter().map(|(s, v)| json!({ "scheme": s, "value": self.env(v) })).collect::<Vec<_>>().into();
        }
        e
    }

    /// A document of entities and links, collected at this instant.
    pub fn output(&self, at: &str, entities: Vec<Value>, links: Vec<Value>) -> CollectorOutput {
        let mut d = json!({ "module": self.module, "collection": self.collection, "collected_at": at, "entities": entities });
        if !links.is_empty() {
            d["links"] = json!(links);
        }
        portulan_core::from_str(&d.to_string()).expect("a valid collector output")
    }
}

/// A document member set to a value.
pub fn with(mut object: Value, member: &str, value: Value) -> Value {
    object[member] = value;
    object
}

/// The current view of an entity, as of the origin.
pub fn view(store: &Store, id: i64) -> portulan_core::store::EntityView {
    store.entity(id, t0()).expect("read the entity").expect("the entity exists")
}

/// A source stored directly in the store, with no module behind it.
pub fn make_source(store: &Store, module: &str, target: &str, address: Option<&str>, base_url: Option<&str>) -> SourceRecord {
    let mut new = NewSource::new(module, target, LauncherSpec::command("/nonexistent/launcher"));
    new.address = address.map(str::to_owned);
    new.base_url = base_url.map(str::to_owned);
    let id = store.create_source(&new, t0()).expect("create a source");
    store.source(id).expect("read the source").expect("the source exists")
}

/// A successful run that produced this document, at this instant.
pub fn ok_run(output: CollectorOutput, at: Moment) -> RunResult {
    RunResult {
        outcome: RunOutcome::Ok,
        code: None,
        http_status: None,
        status: Status::Available,
        started_at: at,
        finished_at: at,
        executor: None,
        output: Some(output),
        collected_at: Some(at),
        cancelled: false,
    }
}

/// Records a successful run of a document.
pub fn put(store: &Store, source: &SourceRecord, collection: &str, at: Moment, output: CollectorOutput) {
    store.record_run(source, collection, &ok_run(output, at)).expect("record a run");
}

fn manifest() -> Value {
    json!({
        "manifest_version": 1,
        "name": MODULE,
        "version": "1",
        "description": "A fictional module built by a test.",
        "script": "script.js",
        "coverage": { "equipment": "module_in_read" },
        "touches": {
            "files_read": ["/etc/example"],
            "http": [{ "method": "GET", "path": "/api/example" }]
        },
        "collections": [
            {
                "name": "served",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "interval": "60s",
                "stale_after": "24h",
                "returns": {
                    "measures": [{ "name": "gizmo.heat", "unit": "Cel" }],
                    "states": [{ "name": "gizmo.mode", "type": "word", "words": ["calm", "busy"] }],
                    "datasets": [{ "name": "gizmo.rows", "fields": [{ "name": "label", "type": "text" }] }]
                }
            },
            {
                "name": "slow",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "interval": "15min",
                "returns": { "measures": [{ "name": "gizmo.heat", "unit": "Cel" }] }
            },
            {
                "name": "plain",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "returns": { "measures": [{ "name": "gizmo.heat", "unit": "Cel" }] }
            },
            {
                "name": "needs",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "interval": "60s",
                "parameters": [
                    { "name": "node", "type": "string", "pattern": "^[a-z0-9]{1,8}$" },
                    { "name": "count", "type": "integer" }
                ],
                "returns": { "measures": [{ "name": "gizmo.heat", "unit": "Cel" }] }
            },
            {
                "name": "web",
                "capability": "http",
                "request": { "http": { "method": "GET", "path": "/api/example" } },
                "decode": "json",
                "interval": "60s",
                "returns": { "measures": [{ "name": "gizmo.heat", "unit": "Cel" }] }
            },
            {
                "name": "asked",
                "capability": "base",
                "request": { "read_file": "/etc/example" },
                "decode": "text",
                "request_only": true,
                "parameters": [{ "name": "node", "type": "string", "pattern": "^[a-z0-9]{1,8}$" }]
            }
        ]
    })
}

/// A script whose functions read the text they get as a JSON description of what to
/// return: `heat`, `unit`, `mode`, `rows`, `name`, `data_time`, and `calls` requests of the
/// request-only collection.
const SCRIPT: &str = r#"
function make(host, input) {
  const d = JSON.parse(input.text.untrusted_text);
  if (d.spin) { for (;;) {} }
  if (d.invalid) { return { entities: [{ type: "nope" }] }; }
  const e = { type: "equipment", coverage: "module_in_read", name: host.untrusted(d.name === undefined ? "box" : d.name) };
  if (d.heat !== undefined) {
    e.measures = [{ name: "gizmo.heat", value: d.heat, unit: d.unit === undefined ? "Cel" : d.unit }];
  } else {
    e.not_provided = ["measures.gizmo.heat"];
  }
  if (d.mode !== undefined) {
    e.states = [{ name: "gizmo.mode", type: "word", value: d.mode }];
  }
  if (d.rows !== undefined) {
    e.records = [];
    for (let i = 0; i < d.rows; i++) {
      e.records.push({ dataset: "gizmo.rows", fields: { label: { type: "text", value: host.untrusted("row" + i) } } });
    }
  }
  const out = { entities: [e] };
  if (d.data_time !== undefined) { out.data_time = d.data_time; }
  for (let i = 0; i < (d.calls === undefined ? 0 : d.calls); i++) { host.collect("asked", { node: "n" + i }); }
  return out;
}
exports.served = make;
exports.slow = make;
exports.plain = make;
exports.needs = make;
exports.web = make;
"#;

/// Loads the module of the scheduler tests from a temporary folder.
pub fn load_module(temp: &Temp) -> Module {
    let dir = temp.path().join(MODULE);
    fs::create_dir_all(&dir).expect("create the module folder");
    fs::write(dir.join("manifest.json"), manifest().to_string()).expect("write the manifest");
    fs::write(dir.join("script.js"), SCRIPT).expect("write the script");
    load_dir(&dir).unwrap_or_else(|e| panic!("the module must load: {e}"))
}

/// A scheduler on a virtual clock, with a store of its own and fake executors.
pub struct Rig {
    pub clock: Arc<VirtualClock>,
    pub store: Arc<Store>,
    pub schema: String,
    pub scheduler: Arc<Scheduler>,
    pub factory: Arc<Factory>,
    pub logs: Arc<Mutex<Vec<String>>>,
    _temp: Temp,
}

impl Rig {
    pub fn new() -> Rig {
        Rig::with(Arc::new(portulan_core::collect::NoCredentials), SchedulerConfig::default())
    }

    pub fn with(credentials: Arc<dyn CredentialProvider>, config: SchedulerConfig) -> Rig {
        let temp = Temp::new();
        let mut registry = ModuleRegistry::new();
        registry.add(load_module(&temp));
        registry.add_refused(REFUSED_MODULE);
        let (store, schema) = server::fresh();
        let store = Arc::new(store);
        let clock = VirtualClock::new(t0());
        let factory = Arc::new(Factory::default());
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = logs.clone();
        let scheduler = Scheduler::new(store.clone(), clock.clone(), registry, factory.clone(), credentials, config)
            .with_logger(Arc::new(move |line| sink.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(line.to_owned())));
        Rig { clock, store, schema, scheduler: Arc::new(scheduler), factory, logs, _temp: temp }
    }

    /// A fake executor on the rig's clock.
    pub fn fake(&self) -> Fake {
        Fake::new(self.clock.clone())
    }

    /// An enabled source of the test module, read through this fake executor.
    pub fn source(&self, target: &str, fake: &Fake) -> SourceId {
        self.source_with(target, fake, |_| {})
    }

    /// Like [`Rig::source`], with the new source adjusted first.
    pub fn source_with(&self, target: &str, fake: &Fake, adjust: impl FnOnce(&mut NewSource)) -> SourceId {
        self.factory.add(target, Arc::new(fake.clone()));
        let mut new = NewSource::new(MODULE, target, LauncherSpec::command("/nonexistent/launcher"));
        adjust(&mut new);
        self.scheduler.add_source(&new).expect("add a source")
    }

    /// Runs the scheduler up to this many seconds after the origin.
    pub fn run_to(&self, seconds: u64) {
        drive_virtual(&self.scheduler, &self.clock, at(seconds));
    }

    /// The runs of a source, as `(collection, seconds after the origin, outcome, status)`.
    pub fn runs(&self, source: SourceId) -> Vec<(String, i64, RunOutcome, Status)> {
        self.store
            .runs(source)
            .expect("read the runs")
            .into_iter()
            .map(|r| (r.collection, (r.started_at.millis() - t0().millis()) / 1000, r.outcome, r.status))
            .collect()
    }

    /// The captured log, joined.
    pub fn log(&self) -> String {
        self.logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n")
    }
}
