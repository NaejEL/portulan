//! The commands pasted on a target, run in a test root, and the write of the http
//! executor's policy (AC13 to AC16, AC20, AC22).

use super::common::*;
use portulan_core::enrolment::model::ssh_key_name;
use portulan_core::enrolment::{Vault, shell_policy};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const KEY_LINE_OPTIONS: &str = "no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty";

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).permissions().mode() & 0o7777
}

/// The script as the command writes it: with a final line feed.
fn script_as_written() -> String {
    let mut script = read(&executor_script());
    if !script.ends_with('\n') {
        script.push('\n');
    }
    script
}

fn policy_text(proposal: &Value) -> String {
    format!("{}\n", serde_json::to_string(&proposal["policy"]).expect("serialise"))
}

/// A root with two host keys, as an OpenSSH host would have.
fn with_host_keys(rig: &Rig) {
    let ssh = rig.root.path().join("etc/ssh");
    write(&ssh.join("ssh_host_ed25519_key.pub"), "ssh-ed25519 AAAA generic\n");
    write(&ssh.join("ssh_host_rsa_key.pub"), "ssh-rsa AAAA generic\n");
}

fn demo_target(rig: &Rig) -> String {
    let target = rig.executor();
    rig.activate_ok(&target, "demo_host");
    rig.activate_ok(&target, "demo_privileged");
    let (status, view) = rig.put(&format!("/api/v1/targets/{target}/grant-values"), &json!({ "values": { "disk": ["/dev/sda", "/dev/sdb"] } }));
    assert_eq!(status, 200, "{view}");
    target
}

// ---------------------------------------------------------------- AC13

#[test]
fn enrolment_command_contents() {
    let rig = Rig::new();
    let target = demo_target(&rig);
    let proposal = rig.policy(&target);
    let command = proposal["command"].as_str().expect("a command").to_owned();
    assert_eq!(proposal["command_kind"], "enrolment");

    // The shell accepts it.
    let temp = Temp::new();
    let file = temp.path().join("command.sh");
    write(&file, &command);
    let status = Command::new("sh").arg("-n").arg(&file).status().expect("run sh");
    assert!(status.success(), "sh -n refuses the command");

    // The policy, the executor and one authorized_keys line.
    let host = demo_manifest("demo_host");
    let privileged = demo_manifest("demo_privileged");
    let generated = shell_policy(rig.service.config(), &[&host, &privileged]).expect("a policy");
    assert_eq!(policy_text(&proposal), generated.text);
    assert!(command.contains(&format!("<<'PORTULAN_DATA_1' || exit 1\n{}PORTULAN_DATA_1\n", generated.text)));
    assert!(command.contains(&script_as_written()));
    let key_lines: Vec<&str> = command.lines().filter(|l| l.starts_with("command=\"")).collect();
    assert_eq!(
        key_lines,
        [format!(
            "command=\"/usr/lib/portulan/executor.sh --policy /etc/portulan/policy.json\",{KEY_LINE_OPTIONS} {} portulan-{target}",
            test_public_key()
        )]
    );
    assert_eq!(command.matches(KEY_LINE_OPTIONS).count(), 1);

    // No password, no download.
    for word in ["passwd", "password", "curl", "wget", "chpasswd"] {
        assert!(!command.contains(word), "the command has `{word}`");
    }
    assert!(command.contains("useradd --system") && command.contains("adduser -S -D"));
    assert!(command.contains("id -u"));
    assert_eq!(command.matches("portulan-host-key:").count(), 2, "one printf per way of listing host keys");

    // The private key of the target stays in the vault.
    assert_eq!(rig.vault.get(&ssh_key_name(&target)).as_deref(), Some(SENTINEL_PRIVATE_KEY));
    let mut seen = command.clone();
    for path in ["/api/v1/targets".to_owned(), format!("/api/v1/targets/{target}"), format!("/api/v1/targets/{target}/policy"), "/api/v1/modules".to_owned()] {
        seen.push_str(&rig.get(&path).1.to_string());
    }
    assert!(!seen.contains(SENTINEL_PRIVATE_KEY));
    assert!(seen.contains(&test_public_key()));
}

// ---------------------------------------------------------------- AC14

#[test]
fn enrolment_command_runs_in_test_root() {
    let rig = Rig::new();
    let target = demo_target(&rig);
    with_host_keys(&rig);
    let root = rig.root.path();
    write(&root.join("etc/demo-tool/known.conf"), "# existing\n/usr/lib/portulan/executor.sh");
    let proposal = rig.policy(&target);
    let command = proposal["command"].as_str().expect("a command").to_owned();
    let stubs = Stubs::new();

    let (code, out, err) = stubs.run(&command, "0");
    assert_eq!(code, 0, "{err}");
    assert_eq!(read(&root.join("usr/lib/portulan/executor.sh")), script_as_written());
    assert_eq!(mode(&root.join("usr/lib/portulan/executor.sh")), 0o755);
    assert_eq!(read(&root.join("etc/portulan/policy.json")), policy_text(&proposal));
    assert_eq!(mode(&root.join("etc/portulan/policy.json")), 0o644);
    let keys = root.join("home/portulan/.ssh/authorized_keys");
    let authorized = read(&keys);
    assert_eq!(authorized.lines().count(), 1);
    assert!(authorized.contains(&test_public_key()) && authorized.contains(KEY_LINE_OPTIONS));
    assert_eq!(mode(&keys), 0o600);
    assert_eq!(mode(&root.join("home/portulan/.ssh")), 0o700);
    assert!(root.join("var/log/portulan").is_dir());

    // The stubs saw the account and the owner of the policy.
    let logged = stubs.logged();
    assert!(logged.iter().any(|l| l.starts_with("useradd ") && l.contains("--system") && l.ends_with(" portulan")), "{logged:?}");
    assert!(logged.iter().any(|l| l.starts_with("chown root:root ") && l.contains("etc/portulan/policy.json")), "{logged:?}");

    // A file whose name starts with `portulan` is written whole; the others get lines.
    let sudoers = root.join("etc/sudoers.d/portulan-demo_privileged");
    assert_eq!(
        read(&sudoers),
        "portulan ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sda\nportulan ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sdb\n"
    );
    assert_eq!(mode(&sudoers), 0o440);
    let owned = root.join("etc/demo-tool/portulan-demo_host.conf");
    assert_eq!(read(&owned), "# Fictional demo module.\nowner portulan\n");
    assert_eq!(mode(&owned), 0o644);
    assert_eq!(read(&root.join("etc/demo-tool/known.conf")), "# existing\n/usr/lib/portulan/executor.sh\n/etc/portulan/policy.json\n");

    // One line per host key.
    let printed: Vec<&str> = out.lines().filter(|l| l.starts_with("portulan-host-key:")).collect();
    assert_eq!(
        printed,
        [
            format!("portulan-host-key: ed25519 SHA256:{}", "A".repeat(43)),
            format!("portulan-host-key: rsa SHA256:{}", "B".repeat(43))
        ]
    );
    // What it prints is what the API takes.
    let (status, view) = rig.post(&format!("/api/v1/targets/{target}/host-keys"), &json!({ "block": out }));
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["host_keys"].as_array().map(Vec::len), Some(2));

    // A second run leaves the tree as it was.
    let before = tree(root);
    let (code, _, err) = stubs.run(&command, "0");
    assert_eq!(code, 0, "{err}");
    assert_eq!(tree(root), before);

    // Without root nothing is made.
    let other = Rig::new();
    let target = demo_target(&other);
    let command = other.command(&target);
    let stubs = Stubs::new();
    let (code, _, err) = stubs.run(&command, "1000");
    assert_ne!(code, 0);
    assert!(err.contains("root"), "{err}");
    assert!(tree(other.root.path()).is_empty());
    assert!(!stubs.logged().iter().any(|l| l.starts_with("useradd") || l.starts_with("chown")));

    // A symbolic link in a place the account owns is not followed: root writes nothing
    // through it. Here `authorized_keys` points at a file outside the account's home.
    let linked = Rig::new();
    let target = demo_target(&linked);
    with_host_keys(&linked);
    let command = linked.command(&target);
    let victim = linked.root.path().join("victim");
    write(&victim, "untouched\n");
    fs::set_permissions(&victim, fs::Permissions::from_mode(0o644)).expect("set a mode");
    fs::create_dir_all(linked.root.path().join("home/portulan/.ssh")).expect("create the .ssh directory");
    std::os::unix::fs::symlink(&victim, linked.root.path().join("home/portulan/.ssh/authorized_keys")).expect("make a link");
    let stubs = Stubs::new();
    let (code, _, err) = stubs.run(&command, "0");
    assert_ne!(code, 0);
    assert!(err.contains("symbolic link"), "{err}");
    assert_eq!(read(&victim), "untouched\n");
    assert_eq!(mode(&victim), 0o644);
    assert!(!stubs.logged().iter().any(|l| l.starts_with("chown ") && l.contains("authorized_keys")));
}

/// A failed write stops the command: the policy directory is a symbolic link, the
/// install refuses it, and the command exits non-zero without printing the host keys
/// that end a successful run.
#[test]
fn failed_write_aborts_command() {
    let rig = Rig::new();
    let target = demo_target(&rig);
    with_host_keys(&rig);
    let command = rig.command(&target);
    let outside = rig.root.path().join("outside");
    fs::create_dir_all(&outside).expect("create a directory");
    fs::create_dir_all(rig.root.path().join("etc")).expect("create etc");
    std::os::unix::fs::symlink(&outside, rig.root.path().join("etc/portulan")).expect("make a link");
    let stubs = Stubs::new();
    let (code, out, err) = stubs.run(&command, "0");
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("symbolic link"), "{err}");
    assert!(!out.contains("portulan-host-key:"), "{out}");
    assert_eq!(fs::read_dir(&outside).expect("read the directory").count(), 0, "nothing was written through the link");
    assert!(!rig.root.path().join("home/portulan/.ssh/authorized_keys").exists(), "the command went on after the failure");
}

/// A destination that is a directory or a symbolic link is refused: `mv` would move the
/// temporary file into it and report success.
#[test]
fn install_destination_must_be_plain_file() {
    // The policy file path is an existing directory.
    let rig = Rig::new();
    let target = demo_target(&rig);
    with_host_keys(&rig);
    let command = rig.command(&target);
    let dir = rig.root.path().join("etc/portulan/policy.json");
    fs::create_dir_all(&dir).expect("create a directory");
    let stubs = Stubs::new();
    let (code, out, err) = stubs.run(&command, "0");
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("is a directory"), "{err}");
    assert!(!out.contains("portulan-host-key:"), "{out}");
    assert_eq!(fs::read_dir(&dir).expect("read the directory").count(), 0, "nothing was moved into the directory");

    // The policy file path is a link to a file, then to a directory.
    for to_dir in [false, true] {
        let rig = Rig::new();
        let target = demo_target(&rig);
        with_host_keys(&rig);
        let command = rig.command(&target);
        let victim = rig.root.path().join("victim");
        if to_dir {
            fs::create_dir_all(&victim).expect("create a directory");
        } else {
            write(&victim, "untouched\n");
        }
        fs::create_dir_all(rig.root.path().join("etc/portulan")).expect("create the policy directory");
        std::os::unix::fs::symlink(&victim, rig.root.path().join("etc/portulan/policy.json")).expect("make a link");
        let stubs = Stubs::new();
        let (code, out, err) = stubs.run(&command, "0");
        assert_ne!(code, 0, "{err}");
        assert!(err.contains("symbolic link"), "{err}");
        assert!(!out.contains("portulan-host-key:"), "{out}");
        if to_dir {
            assert_eq!(fs::read_dir(&victim).expect("read the directory").count(), 0, "nothing was moved through the link");
        } else {
            assert_eq!(read(&victim), "untouched\n");
        }
        assert!(!rig.root.path().join("home/portulan/.ssh/authorized_keys").exists());
    }
}

/// An account that exists with another home would never have its key read by SSH.
#[test]
fn existing_account_with_other_home_aborts() {
    let rig = Rig::new();
    let target = demo_target(&rig);
    with_host_keys(&rig);
    let command = rig.command(&target);
    let stubs = Stubs::new();
    let (code, _, err) = stubs.run(&command, "0");
    assert_eq!(code, 0, "{err}");
    let before = tree(rig.root.path());
    write(&rig.root.path().join("etc/passwd"), "root:x:0:0:root:/root:/bin/sh\nportulan:x:100:100::/srv/elsewhere:/bin/sh\n");
    let (code, out, err) = stubs.run(&command, "0");
    assert_ne!(code, 0, "{err}");
    assert!(err.contains("/srv/elsewhere"), "{err}");
    assert!(!out.contains("portulan-host-key:"), "{out}");
    let mut after = tree(rig.root.path());
    after.retain(|entry| entry.0 != "etc/passwd");
    assert_eq!(after, before);
}

// ---------------------------------------------------------------- AC15

/// Every entry named `name` under `dir`, at any depth. Links are not followed and what
/// cannot be read (another user's directory, a directory removed meanwhile) is skipped.
fn find_named(dir: &Path, name: &str, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() == name {
            found.push(path.clone());
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            find_named(&path, name, found);
        }
    }
}

fn hostile_module(name: &str, installs: &[(&str, &str)], argv: &[&str]) -> Value {
    let installs: Vec<Value> = installs.iter().map(|(path, content)| json!({ "path": path, "content": content })).collect();
    let mut collection = json!({ "name": "one", "capability": "base", "request": { "read_file": "/etc/example-file" }, "extract": "whole", "decode": "text", "request_only": true });
    let mut touches = json!({ "files_read": ["/etc/example-file"], "installs": installs });
    if !argv.is_empty() {
        collection["request"] = json!({ "run": argv });
        touches = json!({ "commands_run": [argv], "installs": installs });
    }
    json!({
        "manifest_version": 1, "name": name, "version": "1",
        "description": "A fictional module built by a test.",
        "coverage": { "equipment": "module_in_read" },
        "touches": touches,
        "collections": [collection]
    })
}

#[test]
pub(crate) fn hostile_manifest_cannot_inject_shell() {
    let rig = Rig::new();
    let target = rig.executor();
    // The paths the generator refuses: (path, whether the loader lets it through to the generator).
    let paths: [(&str, bool); 11] = [
        ("/etc/zqx/it's", true),
        ("/etc/zqx/$(touch PWN)", true),
        ("/etc/zqx/with space", true),
        ("/etc/zqx/new\nline", true),
        ("/etc/zqx/../shadow", true),
        ("relative/path", false),
        ("/home/portulan/.ssh/authorized_keys", true),
        ("/home/portulan/.ssh", true),
        ("/etc/portulan/policy.json", true),
        ("/usr/lib/portulan/executor.sh", true),
        ("/etc/zqx/trailing/", true),
    ];
    for (i, (path, strict)) in paths.iter().enumerate() {
        let name = format!("zqx_path_{i}");
        add_module(&rig, &name, &hostile_module(&name, &[(*path, "x\n")], &[]));
        let answer = rig.activate_or_refusal(&target, &name);
        let code = code_of(&answer);
        assert_eq!(answer.0, 409, "{path:?}: {}", answer.1);
        if *strict {
            assert_eq!(code, "install_invalid", "{path:?}");
        } else {
            assert!(code == "install_invalid" || code == "module_refused", "{path:?}: {code}");
        }
    }
    add_module(&rig, "zqx_nul", &hostile_module("zqx_nul", &[("/etc/zqx/nul.conf", "a\u{0}b\n")], &[]));
    expect(&rig.activate_or_refusal(&target, "zqx_nul"), 409, "install_invalid");
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["modules"], json!([]));

    // Content the generator writes as data.
    let lines = [
        "PORTULAN_DATA_1",
        "PORTULAN_DATA_2",
        "$(touch PWN)",
        "`touch PWN`",
        "a\rb",
        "'; touch PWN; '",
        "\"; touch PWN; \"",
        "back\\slash",
        "EOF",
        "# comment",
    ];
    let content = format!("{}\n", lines.join("\n"));
    let argv = ["echo", "it's", "$(touch PWN)", "`touch PWN`", "\"q\""];
    add_module(
        &rig,
        "zqx_data",
        &hostile_module("zqx_data", &[("/etc/zqx/portulan-data.conf", &content), ("/etc/zqx/data.conf", &content)], &argv),
    );
    rig.activate_ok(&target, "zqx_data");
    with_host_keys(&rig);
    let proposal = rig.policy(&target);
    let command = proposal["command"].as_str().expect("a command").to_owned();
    assert_eq!(command.matches("<<'PORTULAN_DATA_3'").count(), 2, "the delimiter is not a data line");
    let temp = Temp::new();
    write(&temp.path().join("command.sh"), &command);
    assert!(Command::new("sh").arg("-n").arg(temp.path().join("command.sh")).status().expect("run sh").success());

    let stubs = Stubs::new();
    let (code, _, err) = stubs.run(&command, "0");
    assert_eq!(code, 0, "{err}");
    let root = rig.root.path();
    assert_eq!(read(&root.join("etc/zqx/portulan-data.conf")), content);
    assert_eq!(read(&root.join("etc/zqx/data.conf")), content);
    assert_eq!(read(&root.join("etc/portulan/policy.json")), policy_text(&proposal));
    assert!(read(&root.join("etc/portulan/policy.json")).contains("$(touch PWN)"));

    // Nothing ran, and nothing was made outside the root.
    for (name, _, _) in tree(root) {
        assert!(!name.ends_with("PWN"), "{name}");
    }
    let outside = [crate_dir().join("PWN"), repo_dir().join("PWN"), std::env::temp_dir().join("PWN"), stubs.dir.path().join("PWN")];
    for path in outside {
        assert!(!path.exists(), "{}", path.display());
    }
    // And no file of that name anywhere under the parent of the temporary directories.
    let parent = rig.root.path().parent().expect("a parent").to_path_buf();
    let mut found = Vec::new();
    find_named(&parent, "PWN", &mut found);
    assert!(found.is_empty(), "{found:?}");
    let made: Vec<String> = tree(stubs.dir.path()).into_iter().map(|(n, _, _)| n).collect();
    assert_eq!(made, ["bin/adduser", "bin/chown", "bin/dropbearkey", "bin/id", "bin/ssh-keygen", "bin/useradd", "command.sh", "stub.log"]);
}

// ---------------------------------------------------------------- AC16

fn sudo_module(name: &str, content: &str) -> Value {
    sudo_module_with(name, content, json!(["sudo", "-n", "/usr/sbin/demo-tool", "--read", "{disk}"]))
}

fn sudo_module_with(name: &str, content: &str, argv: Value) -> Value {
    json!({
        "manifest_version": 1, "name": name, "version": "1",
        "description": "A fictional module built by a test.",
        "coverage": { "equipment": "module_in_read" },
        "touches": {
            "commands_run": [argv],
            "installs": [ { "path": format!("/etc/sudoers.d/portulan-{name}"), "content": content } ]
        },
        "collections": [
            {
                "name": "read_disk", "capability": "base", "request": { "run": argv },
                "extract": "whole", "decode": "text", "request_only": true,
                "parameters": [ { "name": "disk", "type": "string", "pattern": "^/dev/(sd[a-z]|vd[a-z])$" } ]
            }
        ]
    })
}

#[test]
pub(crate) fn sudo_rules_must_be_exact() {
    let good = "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read {disk}";
    let bad = [
        "{account} ALL=(root) NOPASSWD: ALL".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool *".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sd?".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sd[a]".to_owned(),
        "{account} ALL=(root) NOPASSWD: !/usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD: sudoedit /etc/hosts".to_owned(),
        "{account} ALL=(root) NOPASSWD: SETENV: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD: NOEXEC: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) PASSWD: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD:SETENV: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(ALL) NOPASSWD: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(ALL:ALL) NOPASSWD: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "root ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD: usr/sbin/demo-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/other-tool --read {disk}".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read {disk} --extra".to_owned(),
        "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sda".to_owned(),
        "{account}  ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read {disk}".to_owned(),
        "# a comment".to_owned(),
        format!("{good}\n{{account}} ALL=(root) NOPASSWD: ALL"),
        format!("{good}\n\n{good} ; reboot"),
    ];
    let rig = Rig::new();
    let target = rig.executor();
    for (i, content) in bad.iter().enumerate() {
        let name = format!("zqx_sudo_{i}");
        add_module(&rig, &name, &sudo_module(&name, &format!("{content}\n")));
        expect(&rig.activate(&target, &name), 409, "sudo_rule_not_exact");
    }
    // A command with no argument reads as "any arguments" and a directory as "any command
    // in it": the rule equals its request and is still refused.
    let inexact = [
        (json!(["sudo", "-n", "/usr/sbin/demo-tool"]), "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool"),
        (json!(["sudo", "-n", "/usr/sbin/", "--read"]), "{account} ALL=(root) NOPASSWD: /usr/sbin/ --read"),
        (json!(["sudo", "-n", "/usr/sbin/"]), "{account} ALL=(root) NOPASSWD: /usr/sbin/"),
    ];
    for (i, (argv, rule)) in inexact.iter().enumerate() {
        let name = format!("zqx_sudo_inexact_{i}");
        add_module(&rig, &name, &sudo_module_with(&name, &format!("{rule}\n"), argv.clone()));
        expect(&rig.activate(&target, &name), 409, "sudo_rule_not_exact");
    }
    assert_eq!(rig.get(&format!("/api/v1/targets/{target}")).1["modules"], json!([]));

    add_module(&rig, "zqx_sudo_good", &sudo_module("zqx_sudo_good", &format!("{good}\n")));
    rig.activate_ok(&target, "zqx_sudo_good");
    rig.put(&format!("/api/v1/targets/{target}/grant-values"), &json!({ "values": { "disk": ["/dev/sda"] } }));
    let command = rig.command(&target);
    assert!(command.lines().any(|l| l == "portulan ALL=(root) NOPASSWD: /usr/sbin/demo-tool --read /dev/sda"));

    // A grant value is plain data in a sudo rule: it matches the pattern and the rule.
    let (status, _) = rig.put(&format!("/api/v1/targets/{target}/grant-values"), &json!({ "values": { "disk": ["/dev/sdb"] } }));
    assert_eq!(status, 200);

    // `>&1` is plain data for sudoers: a rule that matches its request is accepted.
    let rig = Rig::new();
    let target = rig.executor();
    let redirect = json!(["sudo", "-n", "/usr/sbin/demo-tool", "--log", ">&1", "status"]);
    let rule = "{account} ALL=(root) NOPASSWD: /usr/sbin/demo-tool --log >&1 status";
    add_module(&rig, "zqx_sudo_redirect", &sudo_module_with("zqx_sudo_redirect", &format!("{rule}\n"), redirect));
    rig.activate_ok(&target, "zqx_sudo_redirect");
    // The shipped module that needs it is accepted at activation too.
    copy_dir(&repo_dir().join("modules/openmediavault"), &rig.modules.path().join("openmediavault"));
    rig.reload();
    rig.activate_ok(&target, "openmediavault");
}

// ---------------------------------------------------------------- AC20

#[test]
fn http_executor_policy_command() {
    let rig = Rig::new();
    let appliance = rig.appliance("192.0.2.20");
    rig.activate_ok(&appliance, "demo_api");
    rig.pin_appliance(&appliance, "ab");
    let path = rig.root.path().join("etc/portulan/http-executor.policy.json");

    // The proposal: the policy and the diff, and no command (the maintainer's answer to Q4).
    let proposal = rig.http_policy();
    assert_eq!(proposal["pending"], true);
    assert!(proposal.get("command").is_none());
    assert_eq!(proposal["path"], "/etc/portulan/http-executor.policy.json");
    assert!(proposal["diff"]["capabilities"]["added"].as_array().is_some_and(|a| !a.is_empty()));
    assert_eq!(proposal["diff"]["targets"]["added"], json!(["demo_api.feed", "t1"]));
    assert!(!path.exists(), "nothing is written before the confirmation");

    // Only the proposed revision is written.
    let revision = proposal["proposed_revision"].as_u64().expect("a revision");
    let url = "/api/v1/http-executor/policy/confirm";
    expect(&rig.post(url, &json!({ "revision": revision + 1 })), 409, "revision_mismatch");
    assert!(!path.exists());
    let (status, done) = rig.post(url, &json!({ "revision": revision }));
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["applied_revision"], revision);
    assert_eq!(done["pending"], false);
    assert_eq!(read(&path), policy_text(&proposal));
    assert_eq!(mode(&path), 0o644);
    let leftovers: Vec<String> = tree(path.parent().expect("a directory")).into_iter().map(|(n, _, _)| n).collect();
    assert_eq!(leftovers, ["http-executor.policy.json"]);
    let after = rig.http_policy();
    assert_eq!(after["pending"], false);
    assert_eq!(after["diff"]["capabilities"]["added"], json!([]));

    // A change is written when it is confirmed, and replaces the file whole.
    let (status, _) = rig.put("/api/v1/modules/demo_api/methods", &json!({ "methods": ["POST"] }));
    assert_eq!(status, 200);
    assert_eq!(read(&path), policy_text(&proposal), "a proposal is not written");
    let next = rig.http_policy();
    assert_eq!(next["diff"]["capabilities"]["added"], json!(["demo_api/restart"]));
    assert_eq!(next["diff"]["methods"]["added"], json!(["POST"]));
    let (status, _) = rig.post(url, &json!({ "revision": next["proposed_revision"] }));
    assert_eq!(status, 200);
    assert_eq!(read(&path), policy_text(&next));
    assert_eq!(mode(&path), 0o644);
}

// ---------------------------------------------------------------- AC22

#[test]
fn deactivation_removes_capabilities_and_owned_files() {
    let rig = Rig::new();
    let target = demo_target(&rig);
    with_host_keys(&rig);
    let root = rig.root.path();
    let stubs = Stubs::new();
    let first = rig.command(&target);
    let (code, _, err) = stubs.run(&first, "0");
    assert_eq!(code, 0, "{err}");
    let (status, _) = rig.confirm(&target);
    assert_eq!(status, 200);
    let sudoers = root.join("etc/sudoers.d/portulan-demo_privileged");
    assert!(sudoers.exists());
    let known = read(&root.join("etc/demo-tool/known.conf"));
    assert_eq!(known, "/usr/lib/portulan/executor.sh\n/etc/portulan/policy.json\n");

    let (status, view) = rig.send("DELETE", &format!("/api/v1/targets/{target}/modules/demo_privileged"), None);
    assert_eq!(status, 200, "{view}");
    let proposal = rig.policy(&target);
    assert_eq!(proposal["command_kind"], "update");
    let policy = policy_text(&proposal);
    assert!(!policy.contains("demo_privileged") && policy.contains("demo_host/hostname"));
    assert_eq!(proposal["diff"]["capabilities"]["removed"], json!(["demo_privileged/read_disk"]));
    assert_eq!(proposal["diff"]["installs"]["removed"], json!([{ "path": "/etc/sudoers.d/portulan-demo_privileged" }]));
    assert_eq!(
        proposal["diff"]["installs"]["left_in_place"],
        json!([{ "lines": ["/usr/lib/portulan/executor.sh", "/etc/portulan/policy.json"], "path": "/etc/demo-tool/known.conf" }])
    );
    let command = proposal["command"].as_str().expect("a command").to_owned();
    assert!(command.contains("rm -f \"$R\"'/etc/sudoers.d/portulan-demo_privileged'"));
    assert!(!command.contains("authorized_keys") && !command.contains("useradd"), "an update does not enrol again");

    let (code, _, err) = stubs.run(&command, "0");
    assert_eq!(code, 0, "{err}");
    assert!(!sudoers.exists(), "the file the module owned is removed");
    assert_eq!(read(&root.join("etc/demo-tool/known.conf")), known, "appended lines stay");
    assert_eq!(read(&root.join("etc/portulan/policy.json")), policy);
    assert!(root.join("etc/demo-tool/portulan-demo_host.conf").exists());
    assert!(root.join("usr/lib/portulan/executor.sh").exists());
}
