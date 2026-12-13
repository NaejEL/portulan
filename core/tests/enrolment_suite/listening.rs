//! Listening settings and the receiver's policy (SPEC-stream-ingestion-and-event-storage
//! scopes 1 to 3): the core proposes, the user confirms, and only a confirmed setting gives
//! the receiver a listener. Every address is from a documentation range.

use super::common::*;
use portulan_core::collect::{Launcher, LauncherSpec, PersistentLauncher};
use portulan_core::module::manifest::Manifest;
use portulan_core::stream::{ActiveListening, ListenSetting, TransportSettings, receiver_policy as generate_policy};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The address the installer sets as the core's own, in the tests that configure one.
const BIND: &str = "192.0.2.1";
const MODULE: &str = "example_receiver";
const OTHER: &str = "example_receiver_two";

fn make(bind: Option<&str>) -> (Rig, Arc<Restarts>) {
    let restarts = Arc::new(Restarts::default());
    let rig = Rig::receiving(restarts.clone(), |cfg| cfg.listen_bind = bind.map(str::to_owned));
    (rig, restarts)
}

/// A second module with the same collections under another name.
fn add_receiver_copy(rig: &Rig, name: &str) {
    let dir = rig.modules.path().join(name);
    copy_dir(&crate_dir().join("tests/modules/example_receiver"), &dir);
    let manifest = dir.join("manifest.yaml");
    let text = fs::read_to_string(&manifest).expect("the manifest").replace("name: example_receiver", &format!("name: {name}"));
    write(&manifest, &text);
    rig.reload();
}

fn enrolled(rig: &Rig, address: &str, module: &str) -> String {
    let target = rig.appliance(address);
    rig.activate_ok(&target, module);
    target
}

fn path(target: &str, module: &str) -> String {
    format!("/api/v1/targets/{target}/modules/{module}/listening")
}

fn setting(bind: &str, port: u64, senders: &[&str]) -> Value {
    json!({ "bind": bind, "port": port, "senders": senders })
}

/// A `PUT` that echoes the `listens` part of the touches report, as the front end does.
fn store(rig: &Rig, target: &str, module: &str, settings: Value) -> (u16, Value) {
    let listens = rig.touches(module)["listens"].clone();
    rig.put(&path(target, module), &json!({ "settings": settings, "listens": listens }))
}

fn stored_ok(rig: &Rig, target: &str, module: &str, settings: Value) -> Value {
    let answer = store(rig, target, module, settings);
    assert_eq!(answer.0, 200, "{}", answer.1);
    answer.1
}

fn receiver_policy(rig: &Rig) -> Value {
    let (status, body) = rig.get("/api/v1/stream-receiver/policy");
    assert_eq!(status, 200, "{body}");
    body
}

fn policy_file(rig: &Rig) -> String {
    let file = format!("{}{}", rig.root.path().display(), rig.service.config().receiver_policy_path);
    fs::read_to_string(file).expect("the receiver's policy file")
}

/// A port that is free on the loopback address for both tcp and udp.
fn free_port() -> u64 {
    loop {
        let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a free port");
        let port = probe.local_addr().expect("its address").port();
        if std::net::UdpSocket::bind(("127.0.0.1", port)).is_ok() {
            return u64::from(port);
        }
    }
}

fn capability<'a>(policy: &'a Value, name: &str) -> &'a Value {
    policy["policy"]["capabilities"]
        .as_array()
        .and_then(|list| list.iter().find(|c| c["name"] == name))
        .unwrap_or_else(|| panic!("no capability {name} in {policy}"))
}

/// The real receiver, built by the workspace beside the test executables. A test that does
/// not find it fails: it never skips.
pub fn stream_binary() -> PathBuf {
    let exe = std::env::current_exe().expect("the test executable");
    // The directory of the profile (`target/debug`) is an ancestor of the test executable,
    // whatever the layout of the build directory under it.
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join("portulan-executor-stream"))
        .find(|binary| binary.is_file())
        .unwrap_or_else(|| panic!("the real receiver is not built beside {}: `cargo build` runs before `cargo test`", exe.display()))
}

#[test]
fn listening_proposals() {
    // With no configured bind address, none is proposed; the module's port and the target's
    // own address are.
    let (rig, _) = make(None);
    let target = enrolled(&rig, "192.0.2.20", MODULE);
    let (status, view) = rig.get(&path(&target, MODULE));
    assert_eq!(status, 200, "{view}");
    for transport in ["tcp", "udp"] {
        let entry = &view["transports"][transport];
        assert_eq!(entry["in_force"], false, "{view}");
        assert_eq!(entry["proposed"], json!({ "bind": null, "port": 5514, "senders": ["192.0.2.20"] }), "{view}");
        assert!(entry.get("listening").is_none() && entry.get("bind").is_none(), "{view}");
    }

    // A source whose address is a host name has no proposed sender.
    let named = enrolled(&rig, "device.example.com", MODULE);
    let view = rig.get(&path(&named, MODULE)).1;
    assert_eq!(view["transports"]["tcp"]["proposed"]["senders"], json!([]), "{view}");

    // A PUT lacking `port` is refused, and nothing is stored.
    let lacking = store(&rig, &target, MODULE, json!({ "tcp": { "bind": BIND, "senders": ["192.0.2.20"] } }));
    expect(&lacking, 400, "setting_incomplete");
    assert_eq!(rig.get(&path(&target, MODULE)).1["transports"]["tcp"]["in_force"], false);
    assert_eq!(receiver_policy(&rig)["listeners"], json!([]));

    // With a configured bind address, and the module's port taken by another module on the
    // same transport and address, the next free port is proposed.
    let (rig, _) = make(Some(BIND));
    add_receiver_copy(&rig, OTHER);
    let first = enrolled(&rig, "192.0.2.20", MODULE);
    let second = enrolled(&rig, "192.0.2.21", OTHER);
    stored_ok(&rig, &second, OTHER, json!({ "tcp": setting(BIND, 5514, &["192.0.2.21"]) }));
    let view = rig.get(&path(&first, MODULE)).1;
    assert_eq!(view["transports"]["tcp"]["proposed"], json!({ "bind": BIND, "port": 5515, "senders": ["192.0.2.20"] }), "{view}");
    assert_eq!(view["transports"]["udp"]["proposed"]["port"], 5514, "{view}");

    // A PUT carrying the proposed values stores them, and the next policy holds the listener.
    let stored = stored_ok(&rig, &first, MODULE, json!({ "tcp": setting(BIND, 5515, &["192.0.2.20"]) }));
    assert_eq!(stored["transports"]["tcp"]["in_force"], true, "{stored}");
    assert_eq!(stored["transports"]["tcp"]["port"], 5515, "{stored}");
    assert_eq!(stored["transports"]["tcp"]["in_clear"], true, "{stored}");
    let policy = receiver_policy(&rig);
    assert_eq!(policy["listeners"], json!(["tcp-192.0.2.1-5514", "tcp-192.0.2.1-5515"]), "{policy}");
}

#[test]
pub fn listening_settings_validation() {
    let (rig, _) = make(Some(BIND));
    add_receiver_copy(&rig, OTHER);
    let first = enrolled(&rig, "192.0.2.20", MODULE);
    let second = enrolled(&rig, "192.0.2.21", OTHER);
    rig.activate_ok(&second, MODULE);
    let before = receiver_policy(&rig);
    let good = |port: u64| setting(BIND, port, &["192.0.2.20"]);

    // bind
    expect(&store(&rig, &first, MODULE, json!({ "tcp": setting("host.example.com", 5514, &["192.0.2.20"]) })), 400, "bind_invalid");
    expect(&store(&rig, &first, MODULE, json!({ "tcp": setting("192.0.2.1:80", 5514, &["192.0.2.20"]) })), 400, "bind_invalid");
    // port
    for port in [514, 0, 65_536] {
        expect(&store(&rig, &first, MODULE, json!({ "tcp": good(port) })), 400, "port_invalid");
    }
    expect(&store(&rig, &first, MODULE, json!({ "tcp": { "bind": BIND, "port": "5514", "senders": ["192.0.2.20"] } })), 400, "port_invalid");
    // senders
    expect(&store(&rig, &first, MODULE, json!({ "tcp": setting(BIND, 5514, &["host.example.com"]) })), 400, "sender_invalid");
    expect(&store(&rig, &first, MODULE, json!({ "tcp": setting(BIND, 5514, &[]) })), 400, "sender_invalid");
    let nine: Vec<String> = (30..39).map(|n| format!("192.0.2.{n}")).collect();
    let nine: Vec<&str> = nine.iter().map(String::as_str).collect();
    expect(&store(&rig, &first, MODULE, json!({ "tcp": setting(BIND, 5514, &nine) })), 400, "sender_invalid");
    // a value missing from the body
    expect(&store(&rig, &first, MODULE, json!({ "tcp": { "bind": BIND, "port": 5514 } })), 400, "setting_incomplete");
    // a transport the module does not declare
    expect(&store(&rig, &first, MODULE, json!({ "sctp": good(5514) })), 400, "listen_not_declared");
    // the echo of the touches report
    let listens = rig.touches(MODULE)["listens"].clone();
    expect(&rig.put(&path(&first, MODULE), &json!({ "settings": { "tcp": good(5514) } })), 400, "touches_required");
    expect(&rig.put(&path(&first, MODULE), &json!({ "settings": { "tcp": good(5514) }, "listens": [] })), 409, "touches_changed");
    expect(&rig.put(&path(&first, MODULE), &json!({ "settings": { "tcp": good(5514) }, "listens": listens, "extra": 1 })), 400, "invalid_request");
    // a module that is not active, a target that does not exist
    expect(&store(&rig, &first, OTHER, json!({ "tcp": good(5514) })), 409, "module_not_active");
    expect(&rig.put(&path("t99", MODULE), &json!({ "settings": {}, "listens": listens })), 404, "not_found");
    // Nothing was stored by the refused requests.
    assert_eq!(receiver_policy(&rig), before);

    // A setting that passes, and the two conflicts.
    stored_ok(&rig, &first, MODULE, json!({ "tcp": good(5514) }));
    expect(&store(&rig, &second, OTHER, json!({ "tcp": setting(BIND, 5514, &["192.0.2.21"]) })), 409, "listener_conflict");
    expect(&store(&rig, &second, MODULE, json!({ "tcp": setting(BIND, 6000, &["192.0.2.20"]) })), 409, "sender_conflict");
    // The same module on another target may share the listener.
    stored_ok(&rig, &second, MODULE, json!({ "tcp": setting(BIND, 5514, &["192.0.2.21"]) }));
    let policy = receiver_policy(&rig);
    assert_eq!(policy["listeners"], json!(["tcp-192.0.2.1-5514"]), "{policy}");
    assert_eq!(policy["senders"], json!([&first, &second]), "{policy}");

    // A transport set to null is removed.
    let view = stored_ok(&rig, &second, MODULE, json!({ "tcp": null }));
    assert_eq!(view["transports"]["tcp"]["in_force"], false, "{view}");
}

#[test]
fn receiver_policy_generation() {
    let (rig, _) = make(None);
    // The listeners are on the loopback address of this host, on a port that is free for
    // both transports now, so that the real receiver can be given this very policy at the
    // end of the test: it cannot bind an address of a documentation range.
    let bind = "127.0.0.1";
    let port = free_port();
    let tcp = format!("tcp-{bind}-{port}");
    let udp = format!("udp-{bind}-{port}");
    let first = enrolled(&rig, "192.0.2.20", MODULE);
    let second = enrolled(&rig, "192.0.2.21", MODULE);
    stored_ok(&rig, &first, MODULE, json!({ "tcp": setting(bind, port, &["192.0.2.20"]) }));
    stored_ok(&rig, &second, MODULE, json!({ "tcp": setting(bind, port, &["192.0.2.21"]) }));

    // One listener, two senders, and the capabilities that listen on tcp allow both targets.
    let policy = receiver_policy(&rig);
    assert_eq!(policy["listeners"], json!([&tcp]), "{policy}");
    assert_eq!(policy["senders"], json!([&first, &second]), "{policy}");
    assert_eq!(policy["policy"]["listeners"][0]["framing"], "lines", "{policy}");
    let lines = capability(&policy, "example_receiver/log_lines");
    assert_eq!(lines["steps"][0]["listen"]["as"], "text", "{policy}");
    assert_eq!(lines["steps"][0]["listen"]["senders"], json!([&first, &second]), "{policy}");
    assert_eq!(lines["steps"][0]["listen"]["listeners"], json!([&tcp]), "{policy}");
    assert!(policy["capabilities"].as_array().is_some_and(|c| !c.iter().any(|n| *n == "example_receiver/samples")), "{policy}");

    // Two direct generation calls from the same settings give the same bytes, and a setting
    // sent again changes nothing.
    let manifest = Manifest::from_yaml(&fs::read_to_string(crate_dir().join("tests/modules/example_receiver/manifest.yaml")).expect("the manifest"))
        .expect("the manifest loads");
    let tcp_only = |sender: &str| -> TransportSettings {
        TransportSettings::from([(
            "tcp".to_owned(),
            ListenSetting { bind: bind.parse().expect("an address"), port: u16::try_from(port).expect("a port"), senders: vec![sender.parse().expect("an address")] },
        )])
    };
    let (first_settings, second_settings) = (tcp_only("192.0.2.20"), tcp_only("192.0.2.21"));
    let generate = || {
        generate_policy(&[
            ActiveListening { target: &first, manifest: &manifest, settings: &first_settings },
            ActiveListening { target: &second, manifest: &manifest, settings: &second_settings },
        ])
    };
    assert_eq!(generate().text.as_bytes(), generate().text.as_bytes(), "two calls, the same bytes");
    assert_eq!(generate().text, policy_file(&rig), "the file is what a direct call generates");
    let file = policy_file(&rig);
    assert_eq!(receiver_policy(&rig), policy);
    stored_ok(&rig, &second, MODULE, json!({ "tcp": setting(bind, port, &["192.0.2.21"]) }));
    assert_eq!(policy_file(&rig), file);
    assert!(file.ends_with('\n') && file.matches('\n').count() == 1, "compact JSON on one line");

    // Adding `udp` for one target gives a second listener, read as datagrams, and the
    // capability that listens on udp alone allows that target only.
    stored_ok(&rig, &first, MODULE, json!({ "udp": setting(bind, port, &["192.0.2.20"]) }));
    let policy = receiver_policy(&rig);
    assert_eq!(policy["listeners"], json!([&tcp, &udp]), "{policy}");
    assert_eq!(policy["policy"]["listeners"][1]["framing"], "datagram", "{policy}");
    let samples = capability(&policy, "example_receiver/samples");
    assert_eq!(samples["steps"][0]["listen"]["as"], "base64", "{policy}");
    assert_eq!(samples["steps"][0]["listen"]["senders"], json!([&first]), "{policy}");
    assert_eq!(samples["steps"][0]["listen"]["listeners"], json!([&udp]), "{policy}");
    // A capability whose collection listens on both transports allows the union of its
    // listeners for every target confirmed on any of them (scope 3): the second target,
    // confirmed on tcp alone, is accepted on the udp listener of the first.
    let lines = capability(&policy, "example_receiver/log_lines");
    assert_eq!(lines["steps"][0]["listen"]["listeners"], json!([&tcp, &udp]), "{policy}");
    assert_eq!(lines["steps"][0]["listen"]["senders"], json!([&first, &second]), "{policy}");

    // The real receiver accepts this generated policy: the two-target tcp and udp policy,
    // as the core wrote it.
    let file = format!("{}{}", rig.root.path().display(), rig.service.config().receiver_policy_path);
    let mut command = Command::new(stream_binary());
    command.arg("--policy").arg(&file);
    let lines = converse(command, &[]);
    assert_eq!(lines[0]["type"], "hello", "{lines:?}");
    assert_eq!(lines[0]["body"]["policy"]["state"], "ok", "{lines:?}");
    assert!(lines[0]["body"]["capabilities"].as_array().is_some_and(|c| c.iter().any(|n| *n == "streams")), "{lines:?}");
}

#[test]
fn policy_change_restarts_receiver() {
    let (rig, restarts) = make(None);
    // The service wrote the policy of an empty state when it took charge of the receiver,
    // and did not restart it.
    assert_eq!(restarts.count(), 0);
    let empty = policy_file(&rig);
    assert!(empty.contains("\"listeners\":[]"), "{empty}");
    let target = enrolled(&rig, "192.0.2.20", MODULE);
    assert_eq!(restarts.count(), 0, "activating a module opens nothing");
    assert_eq!(policy_file(&rig), empty);

    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting("192.0.2.10", 5514, &["192.0.2.20"]) }));
    assert_eq!(restarts.count(), 1);
    let with_listener = policy_file(&rig);
    assert!(with_listener.contains("tcp-192.0.2.10-5514"), "{with_listener}");

    // The same setting again leaves the content as it was: no restart.
    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting("192.0.2.10", 5514, &["192.0.2.20"]) }));
    assert_eq!(restarts.count(), 1);

    // A change restarts it, and so does a removal.
    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting("192.0.2.10", 5600, &["192.0.2.20"]) }));
    assert_eq!(restarts.count(), 2);
    assert!(policy_file(&rig).contains("tcp-192.0.2.10-5600"));
    stored_ok(&rig, &target, MODULE, json!({ "tcp": null }));
    assert_eq!(restarts.count(), 3);
    assert_eq!(policy_file(&rig), empty);

    // Deactivating a module that has a setting removes the setting and restarts it.
    stored_ok(&rig, &target, MODULE, json!({ "udp": setting("192.0.2.10", 5514, &["192.0.2.20"]) }));
    assert_eq!(restarts.count(), 4);
    let (status, view) = rig.send("DELETE", &format!("/api/v1/targets/{target}/modules/{MODULE}"), None);
    assert_eq!(status, 200, "{view}");
    assert_eq!(restarts.count(), 5);
    assert_eq!(policy_file(&rig), empty);
    // The first revision is the policy of the empty state, written when the service took charge.
    assert_eq!(receiver_policy(&rig)["revision"], 6);

    // The real receiver, kept by a persistent launcher that the restart ends: its epoch
    // changes only when the policy does.
    let (rig, restarts) = make(None);
    let file = format!("{}{}", rig.root.path().display(), rig.service.config().receiver_policy_path);
    let mut spec = LauncherSpec::command(stream_binary().display().to_string());
    spec.args = vec!["--policy".to_owned(), file.clone()];
    let launcher = Arc::new(PersistentLauncher::from_spec(&spec));
    restarts.attach(launcher.clone());
    let target = enrolled(&rig, "192.0.2.20", MODULE);
    let loopback = format!("{}.0.0.1", 127);
    let free = || {
        let probe = std::net::TcpListener::bind((loopback.as_str(), 0)).expect("a free port");
        u64::from(probe.local_addr().expect("its address").port())
    };
    let port = free();
    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting(&loopback, port, &[loopback.as_str()]) }));
    let first = epoch_of(&launcher, &target);
    assert!(!first.is_empty());
    let started = restarts.count();

    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting(&loopback, port, &[loopback.as_str()]) }));
    assert_eq!(restarts.count(), started, "an unchanged policy causes no restart");
    assert_eq!(epoch_of(&launcher, &target), first);

    let other = free();
    stored_ok(&rig, &target, MODULE, json!({ "tcp": setting(&loopback, other, &[loopback.as_str()]) }));
    assert_eq!(restarts.count(), started + 1);
    assert!(policy_file(&rig).contains(&format!("tcp-{loopback}-{other}")));
    assert_ne!(epoch_of(&launcher, &target), first, "the next run sees a new epoch");
    assert!(!std::path::Path::new(&format!("{file}.portulan-new")).exists(), "no temporary file remains");
    let left: Vec<_> = fs::read_dir(std::path::Path::new(&file).parent().expect("a folder"))
        .expect("read the folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.iter().all(|name| !name.contains("portulan-new")), "a temporary file is left: {left:?}");
}

/// The epoch the real receiver reports for a collection, read through a session of the
/// launcher.
fn epoch_of(launcher: &PersistentLauncher, target: &str) -> String {
    let cancel = AtomicBool::new(false);
    let wait = Duration::from_secs(20);
    let mut session = launcher.open().expect("the receiver starts");
    let hello: Value = serde_json::from_str(&session.recv_line(wait, &cancel).expect("a hello")).expect("JSON");
    assert_eq!(hello["type"], "hello", "{hello}");
    assert_eq!(hello["body"]["policy"]["state"], "ok", "{hello}");
    let body = json!({ "collection": format!("{MODULE}/log_lines"), "target": target, "params": { "epoch": "", "after": "0" } });
    session.send_line(&collect_line("c-1", &body)).expect("send a request");
    let answer: Value = serde_json::from_str(&session.recv_line(wait, &cancel).expect("an answer")).expect("JSON");
    session.close();
    answer["body"]["stream"]["epoch"].as_str().unwrap_or_else(|| panic!("no epoch in {answer}")).to_owned()
}
