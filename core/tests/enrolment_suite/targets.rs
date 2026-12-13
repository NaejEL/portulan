//! What the user enters for a target: grant values, parameters, host keys, the TLS pin and
//! the credential of an appliance (AC17 to AC19, AC23).

use super::common::*;
use portulan_core::enrolment::model::{credential_name, ssh_key_name};
use portulan_core::enrolment::{HostKeyCheck, Vault, verify_host_key};
use serde_json::{Value, json};

const DISK_RULE: &str = "portulan ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read";

fn install<'a>(proposal: &'a Value, path: &str) -> &'a Value {
    proposal["diff"]["installs"]["added"]
        .as_array()
        .expect("installs")
        .iter()
        .find(|i| i["path"] == path)
        .unwrap_or_else(|| panic!("no install {path}"))
}

fn lines_of(install: &Value) -> Vec<String> {
    install["lines"].as_array().expect("lines").iter().filter_map(|l| l.as_str().map(str::to_owned)).collect()
}

// ---------------------------------------------------------------- AC17

#[test]
pub(crate) fn grant_values_expand_install_lines() {
    let rig = Rig::new();
    let target = rig.executor();
    rig.activate_ok(&target, "demo_privileged");
    let sudoers = "/etc/sudoers.d/portulan-demo_privileged";
    let url = format!("/api/v1/targets/{target}/grant-values");

    // No value: no line, and the collection is listed.
    let view = rig.get(&format!("/api/v1/targets/{target}")).1;
    assert_eq!(view["grant_values_missing"], json!(["demo_privileged/read_disk"]));
    let proposal = rig.policy(&target);
    assert_eq!(proposal["grant_values_missing"], json!(["demo_privileged/read_disk"]));
    assert_eq!(lines_of(install(&proposal, sudoers)), Vec::<String>::new());

    // Two values: two lines, in order.
    let (status, view) = rig.put(&url, &json!({ "values": { "disk": ["/dev/sdb", "/dev/sda", "/dev/sda"] } }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["grant_values"], json!({ "disk": ["/dev/sda", "/dev/sdb"] }));
    assert_eq!(view["grant_values_missing"], json!([]));
    let proposal = rig.policy(&target);
    assert_eq!(
        lines_of(install(&proposal, sudoers)),
        [format!("{DISK_RULE} /dev/sda"), format!("{DISK_RULE} /dev/sdb")]
    );
    let command = proposal["command"].as_str().expect("a command");
    assert_eq!(command.lines().filter(|l| l.starts_with(DISK_RULE)).count(), 2);

    // A value that fails the pattern, a name no module declares, a value that is not text.
    expect(&rig.put(&url, &json!({ "values": { "disk": ["/dev/hda"] } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "nodisk": ["/dev/sda"] } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "disk": [1] } })), 400, "invalid_request");
    expect(&rig.put("/api/v1/targets/t99/grant-values", &json!({ "values": {} })), 404, "not_found");
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["grant_values"], json!({ "disk": ["/dev/sda", "/dev/sdb"] }));

    // An empty list gives no value again.
    let (_, view) = rig.put(&url, &json!({ "values": { "disk": [] } }));
    assert_eq!(view["grant_values_missing"], json!(["demo_privileged/read_disk"]));

    // Grant values belong to executor targets.
    let appliance = rig.appliance("192.0.2.20");
    expect(&rig.put(&format!("/api/v1/targets/{appliance}/grant-values"), &json!({ "values": {} })), 400, "invalid_request");
}

fn one_install_module(name: &str, parameters: &[&str], content: &str) -> Value {
    let argv: Vec<Value> = std::iter::once(json!("echo")).chain(parameters.iter().map(|p| json!(format!("{{{p}}}")))).collect();
    let declared: Vec<Value> = parameters.iter().map(|p| json!({ "name": p, "type": "string", "pattern": "^[a-z]{1,8}$" })).collect();
    let mut collection = json!({ "name": "one", "capability": "base", "request": { "run": argv }, "extract": "whole", "decode": "text", "request_only": true });
    if !declared.is_empty() {
        collection["parameters"] = json!(declared);
    }
    json!({
        "manifest_version": 1, "name": name, "version": "1",
        "description": "A fictional module built by a test.",
        "coverage": { "equipment": "module_in_read" },
        "touches": { "commands_run": [argv], "installs": [ { "path": "/etc/zqx/known.conf", "content": content } ] },
        "collections": [collection]
    })
}

#[test]
pub(crate) fn reserved_placeholders_expand_from_the_target() {
    let rig = Rig::new();
    let target = rig.executor_as("192.0.2.11", Some("collector"));
    rig.activate_ok(&target, "demo_privileged");
    rig.put(&format!("/api/v1/targets/{target}/grant-values"), &json!({ "values": { "disk": ["/dev/sda"] } }));
    let proposal = rig.policy(&target);
    assert_eq!(
        lines_of(install(&proposal, "/etc/sudoers.d/portulan-demo_privileged")),
        ["collector ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sda"]
    );
    assert_eq!(
        lines_of(install(&proposal, "/etc/demo-tool/known.conf")),
        ["/usr/lib/portulan/executor.sh", "/etc/portulan/policy.json"]
    );
    let command = proposal["command"].as_str().expect("a command");
    assert!(command.lines().any(|l| l == "collector ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sda"));
    assert!(command.contains("/home/collector/.ssh/authorized_keys") && command.contains("portulan-t1"));

    // The account home and the paths come from the target.
    add_module(&rig, "zqx_paths", &one_install_module("zqx_paths", &[], "{executor_path}\n{policy_path}\n{account_home}/.ssh/authorized_keys\n"));
    let other = rig.executor_as("192.0.2.12", Some("collector"));
    rig.activate_ok(&other, "zqx_paths");
    let proposal = rig.policy(&other);
    assert_eq!(
        lines_of(install(&proposal, "/etc/zqx/known.conf")),
        ["/usr/lib/portulan/executor.sh", "/etc/portulan/policy.json", "/home/collector/.ssh/authorized_keys"]
    );

    // What the module may not do.
    add_module(&rig, "zqx_named", &one_install_module("zqx_named", &["account"], "plain\n"));
    expect(&rig.activate(&other, "zqx_named"), 409, "install_not_allowed");
    add_module(&rig, "zqx_two", &one_install_module("zqx_two", &["one", "two"], "{one} {two}\n"));
    expect(&rig.activate(&other, "zqx_two"), 409, "install_not_allowed");
    add_module(&rig, "zqx_unknown", &one_install_module("zqx_unknown", &[], "{unknown}\n"));
    expect(&rig.activate(&other, "zqx_unknown"), 409, "install_not_allowed");
    // The refused activations left the target as it was.
    assert_eq!(rig.get(&format!("/api/v1/targets/{other}")).1["modules"].as_array().map(Vec::len), Some(1));
}

// ---------------------------------------------------------------- AC18

fn block(lines: &[(&str, char)]) -> String {
    let mut text = String::from("some noise before\n");
    for (kind, fill) in lines {
        text.push_str(&format!("portulan-host-key: {kind} SHA256:{}\n", fill.to_string().repeat(43)));
    }
    text.push_str("some noise after\n");
    text
}

#[test]
pub(crate) fn host_key_pinning() {
    let rig = Rig::new();
    let target = rig.executor();
    let fresh = rig.executor_as("192.0.2.11", None);
    let url = format!("/api/v1/targets/{target}/host-keys");
    assert_eq!(rig.service.target(&target).map(|t| verify_host_key(&t, "ed25519", &format!("SHA256:{}", "A".repeat(43)))), Some(HostKeyCheck::NotPinned));

    let (status, view) = rig.post(&url, &json!({ "block": block(&[("ed25519", 'A'), ("rsa", 'B')]) }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(
        view["host_keys"],
        json!([
            { "fingerprint": format!("SHA256:{}", "A".repeat(43)), "type": "ed25519" },
            { "fingerprint": format!("SHA256:{}", "B".repeat(43)), "type": "rsa" }
        ])
    );

    // A block with no valid line, and one with a malformed fingerprint.
    let fresh_url = format!("/api/v1/targets/{fresh}/host-keys");
    expect(&rig.post(&fresh_url, &json!({ "block": "nothing useful here\n" })), 400, "fingerprint_invalid");
    expect(&rig.post(&fresh_url, &json!({ "block": "portulan-host-key: ed25519 SHA256:short\n" })), 400, "fingerprint_invalid");
    expect(&rig.post(&fresh_url, &json!({ "block": "portulan-host-key: ed25519 MD5:aa:bb\n" })), 400, "fingerprint_invalid");
    let bad = format!("{}portulan-host-key: ed25519 SHA256:{}\n", block(&[("rsa", 'B')]), "A".repeat(42));
    expect(&rig.post(&fresh_url, &json!({ "block": bad })), 400, "fingerprint_invalid");
    assert_eq!(rig.get(&format!("/api/v1/targets/{fresh}")).1["host_keys"], json!([]));
    assert_eq!(rig.service.target(&fresh).map(|t| verify_host_key(&t, "rsa", &format!("SHA256:{}", "B".repeat(43)))), Some(HostKeyCheck::NotPinned));

    // The same block again changes nothing; another one needs `replace`.
    let (status, _) = rig.post(&url, &json!({ "block": block(&[("rsa", 'B'), ("ed25519", 'A')]) }));
    assert_eq!(status, 200);
    let other = json!({ "block": block(&[("ed25519", 'C')]) });
    expect(&rig.post(&url, &other), 409, "pin_already_set");
    let still = rig.get(&format!("/api/v1/targets/{target}")).1;
    assert_eq!(still["host_keys"].as_array().map(Vec::len), Some(2));
    assert_eq!(still["host_key_history"], json!([]));
    let (status, replaced) = rig.post(&url, &json!({ "block": block(&[("ed25519", 'C')]), "replace": true }));
    assert_eq!(status, 200, "{replaced}");
    assert_eq!(replaced["host_keys"], json!([{ "fingerprint": format!("SHA256:{}", "C".repeat(43)), "type": "ed25519" }]));
    assert_eq!(replaced["host_key_history"].as_array().map(Vec::len), Some(1));
    assert_eq!(replaced["host_key_history"][0].as_array().map(Vec::len), Some(2));

    // `verify_host_key`.
    let record = rig.service.target(&target).expect("the target");
    let pinned = format!("SHA256:{}", "C".repeat(43));
    assert_eq!(verify_host_key(&record, "ed25519", &pinned), HostKeyCheck::Match);
    assert_eq!(verify_host_key(&record, "ed25519", &format!("SHA256:{}", "A".repeat(43))), HostKeyCheck::Mismatch);
    assert_eq!(verify_host_key(&record, "rsa", &pinned), HostKeyCheck::Mismatch);
    assert_eq!(HostKeyCheck::NotPinned.as_str(), "not_pinned");

    // An appliance has no host key.
    let appliance = rig.appliance("192.0.2.20");
    expect(&rig.post(&format!("/api/v1/targets/{appliance}/host-keys"), &json!({ "block": block(&[("rsa", 'B')]) })), 400, "invalid_request");
}

// ---------------------------------------------------------------- AC19

const SENTINEL_VALUE: &str = "SENTINEL-CREDENTIAL-VALUE-91c2";
const SENTINEL_PASSWORD: &str = "SENTINEL-CREDENTIAL-PASSWORD-77d0";

fn openssl_form(case: fn(&str) -> String) -> (String, String) {
    let groups: Vec<String> = (0..32u32).map(|i| format!("{:02x}", (i * 7 + 10) % 256)).collect();
    let shown = groups.iter().map(|g| case(g)).collect::<Vec<_>>().join(":");
    (format!("sha256 Fingerprint={shown}"), format!("sha256:{}", groups.concat()))
}

#[test]
pub(crate) fn http_appliance_enrolment() {
    let rig = Rig::new();
    let mut seen = String::new();
    let appliance = rig.appliance("192.0.2.20");
    let basic = rig.appliance("192.0.2.21");
    let executor = rig.executor();
    let policy = format!("/api/v1/targets/{appliance}/policy");
    expect(&rig.get(&policy), 409, "no_command_for_appliance");
    expect(&rig.post(&format!("{policy}/confirm"), &json!({ "revision": 1 })), 409, "no_command_for_appliance");

    // The TLS pin, in both forms.
    let pin_url = format!("/api/v1/targets/{appliance}/tls-pin");
    let lower = format!("sha256:{}", "ab".repeat(32));
    let (status, view) = rig.put(&pin_url, &json!({ "fingerprint": lower }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["tls_pin"], lower.as_str());
    for case in [str::to_ascii_uppercase as fn(&str) -> String, str::to_ascii_lowercase] {
        let (typed, stored) = openssl_form(case);
        let (status, view) = rig.put(&pin_url, &json!({ "fingerprint": typed }));
        assert_eq!(status, 200, "{view}");
        assert_eq!(view["tls_pin"], stored.as_str());
    }
    let (typed, stored) = openssl_form(str::to_ascii_uppercase);
    let (status, view) = rig.put(&pin_url, &json!({ "fingerprint": typed.replace("sha256 Fingerprint", "SHA256 Fingerprint") }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["tls_pin"], stored.as_str());
    for bad in [
        "sha256:abc".to_owned(),
        format!("sha256:{}", "AB".repeat(32)),
        format!("sha256:{}", "ab".repeat(33)),
        format!("md5:{}", "ab".repeat(32)),
        "sha256 Fingerprint=AB:CD".to_owned(),
        typed.replace(':', "-"),
        "anything".to_owned(),
        String::new(),
    ] {
        expect(&rig.put(&pin_url, &json!({ "fingerprint": bad })), 400, "fingerprint_invalid");
    }
    assert_eq!(rig.get(&format!("/api/v1/targets/{appliance}")).1["tls_pin"], stored.as_str());
    expect(&rig.put(&format!("/api/v1/targets/{executor}/tls-pin"), &json!({ "fingerprint": lower })), 409, "credential_not_applicable");

    // The credential: no module yet, then the shape of the module's header.
    let credential_url = format!("/api/v1/targets/{appliance}/credential");
    expect(&rig.put(&credential_url, &json!({ "value": SENTINEL_VALUE })), 400, "credential_invalid");
    rig.activate_ok(&appliance, "demo_api");
    rig.activate_ok(&basic, "demo_basic_api");
    expect(&rig.put(&credential_url, &json!({ "user_id": "user-1", "password": SENTINEL_PASSWORD })), 400, "credential_invalid");
    expect(&rig.put(&credential_url, &json!({ "value": "" })), 400, "credential_invalid");
    expect(&rig.put(&credential_url, &json!({ "value": "line\nbreak" })), 400, "credential_invalid");
    expect(&rig.put(&credential_url, &json!({ "value": "x", "expires_at": "tomorrow" })), 400, "credential_invalid");
    expect(&rig.put(&credential_url, &json!({})), 400, "credential_invalid");
    let (status, body) = rig.put(&credential_url, &json!({ "value": SENTINEL_VALUE, "expires_at": "2027-01-01T00:00:00Z" }));
    assert_eq!((status, &body), (204, &Value::Null));
    let basic_url = format!("/api/v1/targets/{basic}/credential");
    expect(&rig.put(&basic_url, &json!({ "value": SENTINEL_VALUE })), 400, "credential_invalid");
    expect(&rig.put(&basic_url, &json!({ "user_id": "a:b", "password": SENTINEL_PASSWORD })), 400, "credential_invalid");
    let (status, _) = rig.put(&basic_url, &json!({ "user_id": "user-1", "password": SENTINEL_PASSWORD }));
    assert_eq!(status, 204);
    expect(&rig.put(&format!("/api/v1/targets/{executor}/credential"), &json!({ "value": SENTINEL_VALUE })), 409, "credential_not_applicable");

    // What the interface shows.
    let (_, view) = rig.get(&format!("/api/v1/targets/{appliance}"));
    assert_eq!(
        view["credential"],
        json!({ "expires_at": "2027-01-01T00:00:00Z", "form": "value", "set": true, "weaker_than_ssh_key": true })
    );
    assert_eq!(view["modules"][0]["read_only"], true);
    let (_, view) = rig.get(&format!("/api/v1/targets/{basic}"));
    assert_eq!(view["credential"]["form"], "basic");
    assert_eq!(view["credential"]["expires_at"], Value::Null);
    let fresh = rig.appliance("192.0.2.22");
    assert_eq!(rig.get(&format!("/api/v1/targets/{fresh}")).1["credential"]["set"], false);

    // The vault has the secrets; nothing the core says does.
    assert!(rig.vault.get(&credential_name(&appliance)).is_some_and(|s| s.contains(SENTINEL_VALUE)));
    assert!(rig.vault.get(&credential_name(&basic)).is_some_and(|s| s.contains(SENTINEL_PASSWORD)));
    rig.pin_appliance(&basic, "cd");
    for path in ["/api/v1/targets".to_owned(), format!("/api/v1/targets/{appliance}"), format!("/api/v1/targets/{basic}"), "/api/v1/http-executor/policy".to_owned(), "/api/v1/modules".to_owned()] {
        seen.push_str(&rig.get(&path).1.to_string());
    }
    seen.push_str(&rig.put(&credential_url, &json!({ "value": "" })).1.to_string());
    seen.push_str(&rig.put(&basic_url, &json!({ "user_id": SENTINEL_VALUE, "password": 1 })).1.to_string());
    for secret in [SENTINEL_VALUE, SENTINEL_PASSWORD] {
        assert!(!seen.contains(secret), "{secret} reached a response");
    }
    assert!(rig.vault.get(&ssh_key_name(&executor)).is_some_and(|s| s == SENTINEL_PRIVATE_KEY));
}

// ---------------------------------------------------------------- AC23

#[test]
pub(crate) fn target_parameters_validated() {
    let rig = Rig::new();
    let target = rig.executor();
    let url = format!("/api/v1/targets/{target}/parameters");
    expect(&rig.put(&url, &json!({ "values": { "text": "hello" } })), 400, "parameter_invalid");
    rig.activate_ok(&target, "demo_host");
    let before = rig.policy(&target);

    let (status, view) = rig.put(&url, &json!({ "values": { "text": "hello world", "count": 3 } }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["parameters"], json!({ "count": 3, "text": "hello world" }));
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["parameters"], json!({ "count": 3, "text": "hello world" }));
    expect(&rig.put(&url, &json!({ "values": { "nope": "x" } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "count": "3" } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "text": 3 } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "text": "bad!" } })), 400, "parameter_invalid");
    expect(&rig.put(&url, &json!({ "values": { "text": "x".repeat(33) } })), 400, "parameter_invalid");
    expect(&rig.put("/api/v1/targets/t99/parameters", &json!({ "values": {} })), 404, "not_found");
    // The refused values left the stored ones.
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["parameters"], json!({ "count": 3, "text": "hello world" }));

    let after = rig.policy(&target);
    assert_eq!(after["policy"], before["policy"]);
    assert_eq!(after["proposed_revision"], before["proposed_revision"]);
    assert_eq!(after["command"], before["command"]);
}
