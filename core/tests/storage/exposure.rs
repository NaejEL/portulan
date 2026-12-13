//! What the user confirms, what is in force, and what the core reads back (SPEC-stream-
//! ingestion-and-event-storage AC3, AC7 and AC20): the enrolment API, the scheduler, the
//! store and the receiver together.

use super::helpers::{Temp, at};
use super::server;
use super::streams::{EXAMPLE, SENDER, Stream, message, registry};
use portulan_core::availability::Status;
use portulan_core::clock::{Clock, SystemClock};
use portulan_core::collect::{LauncherSpec, NewSource, NoCredentials, PersistentLauncher, Scheduler, SchedulerConfig, StreamLaunchers};
use portulan_core::enrolment::{Config, FixedCatalog, KeyPair, KeySource, MemoryStore, MemoryVault, Service};
use portulan_core::store::{EventQuery, Store};
use portulan_core::stream::ReceiverRestart;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The address the installer sets as the core's own.
const BIND: &str = "192.0.2.1";

struct NoKeys;

impl KeySource for NoKeys {
    fn generate(&self, comment: &str) -> Result<KeyPair, String> {
        Ok(KeyPair { public_key: format!("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGdlbmVyaWM {comment}"), private_key: "unused".to_owned() })
    }
}

/// A receiver that nobody has to end.
struct Quiet;

impl ReceiverRestart for Quiet {
    fn restart(&self) {}
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create a folder");
    for entry in fs::read_dir(from).expect("read a folder").flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

/// The enrolment API over the example module, with the store as the source of what the
/// receiver said.
struct Api {
    service: Arc<Service>,
    _root: Temp,
    _modules: Temp,
}

impl Api {
    fn new(store: &Arc<Store>, restart: Arc<dyn ReceiverRestart>, bind: Option<&str>, root: Temp) -> Api {
        let modules = Temp::new();
        copy_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/modules").join(EXAMPLE), &modules.path().join(EXAMPLE));
        let cfg = Config {
            root_prefix: root.path().to_string_lossy().into_owned(),
            listen_bind: bind.map(str::to_owned),
            ..Config::default()
        };
        let catalog = Arc::new(FixedCatalog::from_roots(None, Some(modules.path())));
        let service = Service::new(cfg, catalog, Box::new(MemoryStore::new()), Arc::new(MemoryVault::new()), Arc::new(NoKeys))
            .with_receiver(restart)
            .with_states(store.clone());
        Api { service: Arc::new(service), _root: root, _modules: modules }
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let answer = self.service.handle(method, path, &bytes, "tester");
        let value = if answer.body.is_empty() { Value::Null } else { serde_json::from_slice(&answer.body).expect("a JSON body") };
        (answer.status, value)
    }

    /// An appliance target, with the example module active on it. Returns its id.
    fn enrolled(&self, address: &str) -> String {
        let (status, view) = self.send("POST", "/api/v1/targets", Some(&json!({ "kind": "appliance", "label": "Appliance", "address": address })));
        assert_eq!(status, 201, "{view}");
        let target = view["id"].as_str().expect("an id").to_owned();
        let (status, touches) = self.send("GET", &format!("/api/v1/modules/{EXAMPLE}/touches"), None);
        assert_eq!(status, 200, "{touches}");
        let body = json!({ "module": EXAMPLE, "touches": touches });
        let (status, view) = self.send("POST", &format!("/api/v1/targets/{target}/modules"), Some(&body));
        assert!(status == 200 || status == 201, "{status} {view}");
        target
    }

    fn listening(&self, target: &str) -> Value {
        let (status, view) = self.send("GET", &format!("/api/v1/targets/{target}/modules/{EXAMPLE}/listening"), None);
        assert_eq!(status, 200, "{view}");
        view
    }

    /// Confirms settings, echoing the `listens` part of the report the user saw.
    fn confirm(&self, target: &str, settings: Value) {
        let (status, touches) = self.send("GET", &format!("/api/v1/modules/{EXAMPLE}/touches"), None);
        assert_eq!(status, 200, "{touches}");
        let body = json!({ "settings": settings, "listens": touches["listens"] });
        let (status, view) = self.send("PUT", &format!("/api/v1/targets/{target}/modules/{EXAMPLE}/listening"), Some(&body));
        assert_eq!(status, 200, "{view}");
    }

    fn policy(&self) -> Value {
        let (status, policy) = self.send("GET", "/api/v1/stream-receiver/policy", None);
        assert_eq!(status, 200, "{policy}");
        policy
    }
}

fn setting(bind: &str, port: u16, senders: &[&str]) -> Value {
    json!({ "bind": bind, "port": port, "senders": senders })
}

#[test]
fn no_setting_means_no_listener() {
    let (store, schema) = server::fresh();
    let store = Arc::new(store);
    let api = Api::new(&store, Arc::new(Quiet), Some(BIND), Temp::new());
    let target = api.enrolled(SENDER);
    let s = Stream::serving(store.clone(), schema, api.service.clone());
    let id = s.source_on(EXAMPLE, &target);

    // The proposal: the configured bind address, the module's port, the target's address.
    let view = api.listening(&target);
    for transport in ["tcp", "udp"] {
        let entry = &view["transports"][transport];
        assert_eq!(entry["in_force"], false, "{view}");
        assert_eq!(entry["proposed"], json!({ "bind": BIND, "port": 5514, "senders": [SENDER] }), "{view}");
    }

    // After that read, still nothing is in force: no listener, no sender, no capability.
    let policy = api.policy();
    assert_eq!(policy["listeners"], json!([]), "{policy}");
    assert_eq!(policy["senders"], json!([]), "{policy}");
    assert_eq!(policy["capabilities"], json!([]), "{policy}");
    assert_eq!(policy["policy"]["listeners"], json!([]), "{policy}");
    assert_eq!(policy["policy"]["senders"], json!([]), "{policy}");
    assert_eq!(policy["policy"]["capabilities"], json!([]), "{policy}");

    // The collections that listen are disabled and the receiver is never asked.
    s.run_to(120);
    for collection in ["log_lines", "log_lines_strict", "samples"] {
        let state = s.availability(id, collection);
        assert_eq!(state.status, Status::Disabled, "{collection}");
        assert_eq!(state.last_code.as_deref(), Some("listening_not_enabled"), "{collection}");
        assert!(s.runs_of(id, collection).is_empty(), "{collection} ran");
    }
    assert!(s.receiver.collect_bodies().is_empty());
    assert_eq!(s.receiver.opens(), 0);

    // Once the user confirms a setting, the collections of that transport are asked for.
    api.confirm(&target, json!({ "tcp": setting(BIND, 5514, &[SENDER]) }));
    s.run_to(240);
    let asked: Vec<Value> = s.receiver.collect_bodies();
    assert!(asked.iter().any(|b| b["collection"] == format!("{EXAMPLE}/log_lines") && b["target"] == target.as_str()), "{asked:?}");
    assert!(asked.iter().all(|b| b["collection"] != format!("{EXAMPLE}/samples")), "samples listens on udp, which is not confirmed");
    assert_eq!(s.availability(id, "samples").status, Status::Disabled);
    assert_eq!(s.availability(id, "log_lines").status, Status::Available);
}

#[test]
fn listening_state_shape() {
    let (store, schema) = server::fresh();
    let store = Arc::new(store);
    let api = Api::new(&store, Arc::new(Quiet), Some(BIND), Temp::new());
    let target = api.enrolled(SENDER);
    let s = Stream::serving(store.clone(), schema, api.service.clone());
    s.source_on(EXAMPLE, &target);
    api.confirm(&target, json!({ "tcp": setting(BIND, 5514, &[SENDER]) }));

    let lines = format!("{EXAMPLE}/log_lines");
    s.arranged.push(&lines, &message("info a private message", 1));
    s.arranged.refuse(&lines, "198.51.100.7", 3);
    s.arranged.set_full(&lines, 2);
    s.run_to(60);

    let view = api.listening(&target);
    let tcp = view["transports"]["tcp"].as_object().expect("an object");
    let mut keys: Vec<&str> = tcp.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["bind", "in_clear", "in_force", "last_record_at", "listening", "loss_detectable", "port", "refused_senders", "senders", "since"],
        "{view}"
    );
    assert_eq!(tcp["bind"], BIND);
    assert_eq!(tcp["port"], 5514);
    assert_eq!(tcp["senders"], json!([SENDER]));
    assert_eq!(tcp["in_clear"], true);
    assert_eq!(tcp["in_force"], true);
    assert_eq!(tcp["listening"], true);
    assert_eq!(tcp["loss_detectable"], true);
    assert_eq!(tcp["refused_senders"], json!(["198.51.100.7"]));
    assert_eq!(tcp["last_record_at"], at(0).to_rfc3339());
    assert!(tcp["since"].is_string(), "{view}");

    // A transport with no stored setting returns a proposal and none of that.
    let udp = view["transports"]["udp"].as_object().expect("an object");
    let mut proposed: Vec<&str> = udp.keys().map(String::as_str).collect();
    proposed.sort_unstable();
    assert_eq!(proposed, ["in_force", "proposed"], "{view}");

    // Nothing returned holds a message, a stored state or a counter.
    let text = view.to_string();
    for forbidden in ["private message", "buffer_full", "counters", "received", "state"] {
        assert!(!text.contains(forbidden), "{forbidden} is in {text}");
    }

    // Stored as a datagram transport, the loss is not visible to the receiver.
    api.confirm(&target, json!({ "tcp": setting(BIND, 5514, &[SENDER]), "udp": setting(BIND, 5514, &[SENDER]) }));
    s.run_to(120);
    let view = api.listening(&target);
    assert_eq!(view["transports"]["udp"]["loss_detectable"], false, "{view}");
    // The loss is told per collection (scope 8): `log_lines` listens on both transports and a
    // datagram transport is stored for it, so its tcp entry is false too.
    assert_eq!(view["transports"]["tcp"]["loss_detectable"], false, "{view}");
}

fn free_port(address: &str) -> u16 {
    TcpListener::bind((address, 0)).expect("a free port").local_addr().expect("its address").port()
}

fn free_udp_port(address: &str) -> u16 {
    UdpSocket::bind((address, 0)).expect("a free port").local_addr().expect("its address").port()
}

/// The real receiver, built by the workspace beside the test programs. A test that does not
/// find it fails: it never skips.
fn stream_binary() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of this program");
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join("portulan-executor-stream"))
        .find(|program| program.is_file())
        .unwrap_or_else(|| panic!("portulan-executor-stream is not near {}: build the workspace first", exe.display()))
}

#[test]
fn stream_end_to_end() {
    let loopback = format!("{}.0.0.1", 127);
    let other = format!("{}.0.0.2", 127);
    let (tcp_port, udp_port) = (free_port(&loopback), free_udp_port(&loopback));

    // The real receiver, kept by a persistent launcher, with the policy the core writes.
    let (store, _) = server::fresh();
    let store = Arc::new(store);
    let root = Temp::new();
    let policy = format!("{}{}", root.path().display(), Config::default().receiver_policy_path);
    let mut spec = LauncherSpec::command(stream_binary().display().to_string());
    spec.args = vec!["--policy".to_owned(), policy];
    let receiver = Arc::new(PersistentLauncher::from_spec(&spec));
    let api = Api::new(&store, receiver.clone(), Some(&loopback), root);
    let target = api.enrolled(SENDER);
    api.confirm(
        &target,
        json!({ "tcp": setting(&loopback, tcp_port, &[loopback.as_str()]), "udp": setting(&loopback, udp_port, &[loopback.as_str()]) }),
    );

    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let temp = Temp::new();
    let scheduler = Arc::new(
        Scheduler::new(
            store.clone(),
            clock.clone(),
            registry(&temp),
            Arc::new(StreamLaunchers::new(receiver.clone())),
            Arc::new(NoCredentials),
            SchedulerConfig::default(),
        )
        .with_listening(api.service.clone()),
    );
    let id = scheduler.add_source(&NewSource::new(EXAMPLE, &target, LauncherSpec::command("/nonexistent/launcher"))).expect("add a source");
    store.set_interval(id, "log_lines", "10s").expect("an interval");
    let driver = scheduler.start().expect("start the driver");

    // The first run starts the receiver and finds nothing.
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let begun = Instant::now();
        while !done() {
            assert!(begun.elapsed() < Duration::from_secs(60), "{what}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let ran = || store.runs(id).expect("runs").iter().any(|r| r.collection == "log_lines");
    wait("no run of log_lines within 60 s", &ran);
    let first = store.runs(id).expect("runs").into_iter().find(|r| r.collection == "log_lines").expect("a run");
    assert_eq!((first.outcome.as_str(), first.status), ("ok", Status::Available), "{first:?}");

    // Three lines over TCP, and one message from another address of this host.
    let sent = clock.now();
    let mut stream = TcpStream::connect((loopback.as_str(), tcp_port)).expect("connect to the receiver");
    stream.write_all(b"info link is up\nwarning fan is slow\nerror disk failed\n").expect("send the lines");
    stream.flush().expect("flush");
    let stranger = UdpSocket::bind((other.as_str(), 0)).expect("bind another address of this host");
    stranger.send_to(b"info a stranger speaks\n", (loopback.as_str(), udp_port)).expect("send a datagram");

    let query = || EventQuery {
        source: Some(id),
        entity: None,
        dataset: "example_event".to_owned(),
        from: sent.minus(Duration::from_secs(60)),
        to: clock.now().plus(Duration::from_secs(3600)),
        limit: 100,
        after: None,
    };
    let lines = || -> Vec<_> { store.events(&query()).expect("events").events.into_iter().filter(|e| e.collection == "log_lines").collect() };
    wait("three events within 60 s", &|| lines().len() >= 3);
    let refused_seen = || {
        store
            .stream_state(id, "log_lines")
            .expect("state")
            .is_some_and(|s| s.refused_senders.iter().any(|a| a.to_string() == other))
    };
    wait("the refused sender is named within 60 s", &refused_seen);
    driver.stop();

    let stored = lines();
    assert_eq!(stored.len(), 3, "{stored:?}");
    let mut texts: Vec<String> = stored.iter().map(|e| super::streams::text_of(e, "text")).collect();
    texts.sort();
    assert_eq!(texts, ["disk failed", "fan is slow", "link is up"]);
    assert!(stored.iter().all(|e| e.at >= sent.minus(Duration::from_secs(1)) && e.at <= clock.now() && !e.time_in_future), "each has its own time");
    // The stranger's message is stored nowhere.
    let everything = store.events(&query()).expect("events").events;
    assert!(everything.iter().all(|e| !super::streams::text_of(e, "text").contains("stranger")));
    let state = store.stream_state(id, "log_lines").expect("state").expect("a state");
    assert!(state.refused_senders.iter().any(|a| a.to_string() == other), "{state:?}");
    assert_eq!(state.listening, Some(true));
    receiver.restart();
}
