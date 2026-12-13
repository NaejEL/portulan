//! Helpers shared by the enrolment tests: temporary directories, the API driven as a
//! function, modules built by a test, and the stubs a pasted command runs against.

use portulan_core::enrolment::{
    Config, FixedCatalog, KeyPair, KeySource, MemoryStore, MemoryVault, ModuleCatalog, Service,
};
use portulan_core::module::manifest::Manifest;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Every error code the API really answered with in this process, with its status.
static PRODUCED: Mutex<BTreeMap<String, u16>> = Mutex::new(BTreeMap::new());

/// Records an error answer.
pub fn record_produced(code: &str, status: u16) {
    if let Ok(mut produced) = PRODUCED.lock() {
        produced.insert(code.to_owned(), status);
    }
}

/// The codes answered so far, with the status each came with.
pub fn produced_codes() -> BTreeMap<String, u16> {
    PRODUCED.lock().map(|p| p.clone()).unwrap_or_default()
}

/// The text the arranged key source gives as a private key. It must appear nowhere in the
/// command or in any API response.
pub const SENTINEL_PRIVATE_KEY: &str = "SENTINEL-PRIVATE-KEY-0f3a9c11-do-not-print";

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn repo_dir() -> PathBuf {
    crate_dir().join("..")
}

/// The committed data of the enrolment tests: demo modules, expected policies, test key.
pub fn data_dir() -> PathBuf {
    crate_dir().join("tests/enrolment")
}

pub fn demo_modules_dir() -> PathBuf {
    data_dir().join("modules")
}

/// The shipped shell executor.
pub fn executor_script() -> PathBuf {
    repo_dir().join("executors/shell/executor.sh")
}

/// A certificate bundle a test gives the http executor as its public roots.
pub fn roots_file() -> String {
    repo_dir().join("executors/http/tests/certs/test-ca.pem").to_string_lossy().into_owned()
}

/// A directory that is removed when it goes out of scope.
pub struct Temp(PathBuf);

static COUNTER: AtomicUsize = AtomicUsize::new(0);

impl Temp {
    pub fn new() -> Temp {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("portulan-enrol-{}-{n}", std::process::id()));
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

/// Writes a file, creating its directories.
pub fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create directories");
    }
    fs::write(path, text).expect("write a file");
}

/// The committed generic public key of the tests, as `<type> <base64>`.
pub fn test_public_key() -> String {
    let text = fs::read_to_string(data_dir().join("test_key.pub")).expect("the test key");
    text.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

/// A key source that gives the committed public key and a sentinel private key.
pub struct ArrangedKeys;

impl KeySource for ArrangedKeys {
    fn generate(&self, comment: &str) -> Result<KeyPair, String> {
        Ok(KeyPair { public_key: format!("{} {comment}", test_public_key()), private_key: SENTINEL_PRIVATE_KEY.to_owned() })
    }
}

/// Writes a module directory with this manifest.
pub fn write_module(root: &Path, name: &str, manifest: &Value) {
    write(&root.join(name).join("manifest.json"), &serde_json::to_string_pretty(manifest).expect("serialise"));
}

/// The manifest of a demo module, as the loader reads it.
pub fn demo_manifest(name: &str) -> Manifest {
    let text = fs::read_to_string(demo_modules_dir().join(name).join("manifest.json")).expect("a demo manifest");
    Manifest::from_json(&text).expect("the demo manifest loads")
}

/// A receiver that counts how often the core restarts it, and ends the process of a real
/// receiver a test attached to it.
#[derive(Default)]
pub struct Restarts {
    count: AtomicUsize,
    process: Mutex<Option<Arc<portulan_core::collect::PersistentLauncher>>>,
}

impl Restarts {
    pub fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    /// Makes every restart end the process of this launcher too.
    pub fn attach(&self, launcher: Arc<portulan_core::collect::PersistentLauncher>) {
        if let Ok(mut slot) = self.process.lock() {
            *slot = Some(launcher);
        }
    }
}

impl portulan_core::stream::ReceiverRestart for Restarts {
    fn restart(&self) {
        self.count.fetch_add(1, Ordering::SeqCst);
        let launcher = self.process.lock().ok().and_then(|slot| slot.clone());
        if let Some(launcher) = launcher {
            launcher.restart();
        }
    }
}

/// The API, a catalog the test controls, and the vault.
pub struct Rig {
    pub service: Arc<Service>,
    pub catalog: Arc<FixedCatalog>,
    pub vault: Arc<MemoryVault>,
    pub root: Temp,
    pub modules: Temp,
}

impl Rig {
    /// A copy of the demo modules under `tests/enrolment/modules`.
    pub fn new() -> Rig {
        Rig::with(|_| {})
    }

    pub fn with(edit: impl FnOnce(&mut Config)) -> Rig {
        let modules = Temp::new();
        copy_dir(&demo_modules_dir(), modules.path());
        Rig::on(modules, edit)
    }

    /// A rig whose modules are the directories already in `modules`.
    pub fn on(modules: Temp, edit: impl FnOnce(&mut Config)) -> Rig {
        Rig::build(modules, edit, None)
    }

    /// A rig whose service manages a stream receiver that `restarts` counts, with the demo
    /// modules and the example receiver module.
    pub fn receiving(restarts: Arc<Restarts>, edit: impl FnOnce(&mut Config)) -> Rig {
        let modules = Temp::new();
        copy_dir(&demo_modules_dir(), modules.path());
        copy_dir(&crate_dir().join("tests/modules/example_receiver"), &modules.path().join("example_receiver"));
        Rig::build(modules, edit, Some(restarts))
    }

    fn build(modules: Temp, edit: impl FnOnce(&mut Config), restarts: Option<Arc<Restarts>>) -> Rig {
        let root = Temp::new();
        let mut cfg = Config {
            root_prefix: root.path().to_string_lossy().into_owned(),
            executor_script: executor_script(),
            ..Config::default()
        };
        edit(&mut cfg);
        let catalog = Arc::new(FixedCatalog::from_roots(None, Some(modules.path())));
        let vault = Arc::new(MemoryVault::new());
        let service = Service::new(cfg, catalog.clone(), Box::new(MemoryStore::new()), vault.clone(), Arc::new(ArrangedKeys));
        let service = Arc::new(match restarts {
            Some(restarts) => service.with_receiver(restarts),
            None => service,
        });
        Rig { service, catalog, vault, root, modules }
    }

    /// Reloads the catalog from the module directory.
    pub fn reload(&self) {
        self.catalog.replace(FixedCatalog::from_roots(None, Some(self.modules.path())).entries());
    }

    pub fn send(&self, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        self.send_raw(method, path, &bytes)
    }

    pub fn send_raw(&self, method: &str, path: &str, body: &[u8]) -> (u16, Value) {
        let answer = self.service.handle(method, path, body, "tester");
        let value = if answer.body.is_empty() { Value::Null } else { serde_json::from_slice(&answer.body).expect("a JSON body") };
        let expected = if answer.status >= 400 { "application/problem+json" } else { "application/json" };
        assert_eq!(answer.content_type, expected, "{method} {path}");
        if answer.status >= 400
            && let Some(code) = value["code"].as_str()
        {
            record_produced(code, answer.status);
        }
        (answer.status, value)
    }

    pub fn get(&self, path: &str) -> (u16, Value) {
        self.send("GET", path, None)
    }

    pub fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        self.send("POST", path, Some(body))
    }

    pub fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        self.send("PUT", path, Some(body))
    }

    /// Creates an executor target and returns its id.
    pub fn executor(&self) -> String {
        self.executor_as("192.0.2.10", None)
    }

    pub fn executor_as(&self, address: &str, account: Option<&str>) -> String {
        let mut body = json!({ "kind": "executor", "label": "Host one", "address": address });
        if let Some(account) = account {
            body["account"] = json!(account);
        }
        let (status, view) = self.post("/api/v1/targets", &body);
        assert_eq!(status, 201, "{view}");
        view["id"].as_str().expect("an id").to_owned()
    }

    /// Creates an appliance target and returns its id.
    pub fn appliance(&self, address: &str) -> String {
        let (status, view) = self.post("/api/v1/targets", &json!({ "kind": "appliance", "label": "Appliance", "address": address }));
        assert_eq!(status, 201, "{view}");
        view["id"].as_str().expect("an id").to_owned()
    }

    pub fn touches(&self, module: &str) -> Value {
        let (status, report) = self.get(&format!("/api/v1/modules/{module}/touches"));
        assert_eq!(status, 200, "{report}");
        report
    }

    /// Activates a module with the report the user saw.
    pub fn activate(&self, target: &str, module: &str) -> (u16, Value) {
        let touches = self.touches(module);
        self.post(&format!("/api/v1/targets/{target}/modules"), &json!({ "module": module, "touches": touches }))
    }

    /// Activates a module, or returns the answer that stopped it when the report cannot be
    /// read (the loader refused the module).
    pub fn activate_or_refusal(&self, target: &str, module: &str) -> (u16, Value) {
        let (status, report) = self.get(&format!("/api/v1/modules/{module}/touches"));
        if status != 200 {
            return (status, report);
        }
        self.post(&format!("/api/v1/targets/{target}/modules"), &json!({ "module": module, "touches": report }))
    }

    pub fn activate_ok(&self, target: &str, module: &str) -> Value {
        let (status, view) = self.activate(target, module);
        assert!(status == 200 || status == 201, "{module}: {status} {view}");
        view
    }

    /// Pastes the TLS pin of an appliance: `byte` repeated 32 times, as two hex digits.
    pub fn pin_appliance(&self, target: &str, byte: &str) {
        let pin = format!("sha256:{}", byte.repeat(32));
        let (status, body) = self.put(&format!("/api/v1/targets/{target}/tls-pin"), &json!({ "fingerprint": pin }));
        assert_eq!(status, 200, "{body}");
    }

    pub fn policy(&self, target: &str) -> Value {
        let (status, body) = self.get(&format!("/api/v1/targets/{target}/policy"));
        assert_eq!(status, 200, "{body}");
        body
    }

    pub fn confirm(&self, target: &str) -> (u16, Value) {
        let revision = self.policy(target)["proposed_revision"].clone();
        self.post(&format!("/api/v1/targets/{target}/policy/confirm"), &json!({ "revision": revision }))
    }

    pub fn http_policy(&self) -> Value {
        let (status, body) = self.get("/api/v1/http-executor/policy");
        assert_eq!(status, 200, "{body}");
        body
    }

    /// The command of a target.
    pub fn command(&self, target: &str) -> String {
        self.policy(target)["command"].as_str().expect("a command").to_owned()
    }
}

/// Copies a directory tree.
pub fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create the copy");
    for entry in fs::read_dir(from).expect("read a directory") {
        let entry = entry.expect("read an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

/// The problem details code of an error response.
pub fn code_of(response: &(u16, Value)) -> String {
    response.1["code"].as_str().unwrap_or_default().to_owned()
}

/// Checks that a response is the error a test expects: the status, the `code`, and the
/// other members of a problem details object.
pub fn expect(response: &(u16, Value), status: u16, code: &str) {
    let body = &response.1;
    assert_eq!(response.0, status, "{body}");
    assert_eq!(body["code"], code, "{body}");
    assert_eq!(body["type"], "about:blank", "{body}");
    assert!(body["title"].as_str().is_some_and(|t| !t.is_empty()), "{body}");
    assert_eq!(body["status"], status, "{body}");
}

/// Every file under a directory.
pub fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            source_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The text of every source file of the core.
pub fn core_sources() -> String {
    let mut files = Vec::new();
    source_files(&crate_dir().join("src"), &mut files);
    files.iter().filter_map(|p| fs::read_to_string(p).ok()).collect()
}

/// Rewrites the manifest of a module in the rig's module directory and reloads the catalog.
pub fn edit_manifest(rig: &Rig, name: &str, edit: impl FnOnce(&mut Value)) {
    let path = rig.modules.path().join(name).join("manifest.json");
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(&path).expect("a manifest")).expect("JSON");
    edit(&mut manifest);
    write_module(rig.modules.path(), name, &manifest);
    rig.reload();
}

/// Adds a module to the rig's module directory and reloads the catalog.
pub fn add_module(rig: &Rig, name: &str, manifest: &Value) {
    write_module(rig.modules.path(), name, manifest);
    rig.reload();
}

/// The stubs of the programs a pasted command needs as root, and the log they write.
pub struct Stubs {
    pub dir: Temp,
    pub log: PathBuf,
}

impl Stubs {
    pub fn new() -> Stubs {
        let dir = Temp::new();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).expect("stub directory");
        let log = dir.path().join("stub.log");
        let record = "printf '%s %s\\n' \"${0##*/}\" \"$*\" >> \"$STUB_LOG\"\n";
        let scripts = [
            // `id -u` prints the stubbed uid; `id -u <account>` succeeds once a stub created it.
            (
                "id",
                format!(
                    "#!/bin/sh\n{record}if [ \"$1\" = -u ] && [ -z \"$2\" ]; then echo \"${{STUB_UID:-0}}\"; exit 0; fi\nif [ \"$1\" = -u ]; then grep -q \"^\\(useradd\\|adduser\\) .* $2\\$\" \"$STUB_LOG\" 2>/dev/null; exit $?; fi\nexit 0\n"
                ),
            ),
            ("useradd", format!("#!/bin/sh\n{record}exit 0\n")),
            ("adduser", format!("#!/bin/sh\n{record}exit 0\n")),
            ("chown", format!("#!/bin/sh\n{record}exit 0\n")),
            (
                "ssh-keygen",
                format!(
                    "#!/bin/sh\n{record}for a; do f=$a; done\ncase $f in\n  *rsa*) echo '3072 SHA256:{} no comment (RSA)' ;;\n  *) echo '256 SHA256:{} no comment (ED25519)' ;;\nesac\nexit 0\n",
                    "B".repeat(43),
                    "A".repeat(43)
                ),
            ),
            (
                "dropbearkey",
                format!(
                    "#!/bin/sh\n{record}echo 'Public key portion is:'\necho 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGdlbmVyaWM generic'\necho 'Fingerprint: SHA256:{}'\nexit 0\n",
                    "C".repeat(43)
                ),
            ),
        ];
        for (name, text) in scripts {
            let path = bin.join(name);
            fs::write(&path, text).expect("write a stub");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make a stub executable");
        }
        Stubs { dir, log }
    }

    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    /// The lines the stubs logged.
    pub fn logged(&self) -> Vec<String> {
        fs::read_to_string(&self.log).map(|t| t.lines().map(str::to_owned).collect()).unwrap_or_default()
    }

    /// Runs a command text with `sh`, the stubs first on the path, and the given `id`
    /// answer. Returns the exit status, standard output and standard error.
    pub fn run(&self, script: &str, uid: &str) -> (i32, String, String) {
        let file = self.dir.path().join("command.sh");
        write(&file, script);
        let real = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned());
        let output = Command::new("sh")
            .arg(&file)
            .env("PATH", format!("{}:{real}", self.bin().display()))
            .env("STUB_LOG", &self.log)
            .env("STUB_UID", uid)
            .stdin(Stdio::null())
            .output()
            .expect("run sh");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }
}

/// Runs a program in stream mode: every line is written to its input, which is then
/// closed, and every line of its output is read. The first line is the opening `hello`.
pub fn converse(mut command: Command, lines: &[String]) -> Vec<Value> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start the executor");
    let mut input = child.stdin.take().expect("its input");
    for line in lines {
        writeln!(input, "{line}").expect("write a request");
    }
    drop(input);
    let output = child.wait_with_output().expect("wait for the executor");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON: {l}: {e}")))
        .collect()
}

/// A `collect` request.
pub fn collect_line(id: &str, body: &Value) -> String {
    json!({ "v": "0.1", "id": id, "type": "collect", "body": body }).to_string()
}

/// Every file under a directory, sorted, with its content and mode: a picture of a tree.
pub fn tree(root: &Path) -> Vec<(String, Vec<u8>, u32)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>, u32)>) {
        let mut entries: Vec<_> = fs::read_dir(dir).expect("read a directory").map(|e| e.expect("entry").path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let relative = path.strip_prefix(root).expect("inside the root").to_string_lossy().into_owned();
                let mode = fs::metadata(&path).expect("metadata").permissions().mode() & 0o7777;
                out.push((relative, fs::read(&path).expect("read a file"), mode));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}
