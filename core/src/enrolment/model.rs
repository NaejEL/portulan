//! What the enrolment code keeps: targets, activations, pins, revisions. The store, the
//! vault, the key source and the module catalog are traits with in-memory
//! implementations (Q2, Q3, Q12); a later specification binds the store to PostgreSQL.

use super::error::{ApiError, Code, R};
use crate::module::manifest::{HeaderForm, Manifest};
use crate::module::{Entry, load_roots};
use crate::stream::TransportSettings;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// What a target is: a machine that runs an executor, or an appliance read over HTTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Executor,
    Appliance,
}

impl TargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TargetKind::Executor => "executor",
            TargetKind::Appliance => "appliance",
        }
    }
}

/// One host key printed by the enrolment command: a lower-case type and `SHA256:<base64>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HostKey {
    pub key_type: String,
    pub fingerprint: String,
}

/// What the core keeps of an appliance credential besides the vault entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialMeta {
    pub form: HeaderForm,
    pub expires_at: Option<String>,
}

/// One install of a module, expanded for one target (Q15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub path: String,
    /// A file written whole and removed with its module, against a file that gets the
    /// missing lines appended.
    pub whole: bool,
    pub lines: Vec<String>,
    pub module: String,
}

/// What a revision holds: what the pasted command or the write would put on the target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub policy: String,
    pub capabilities: BTreeMap<String, Value>,
    pub installs: BTreeMap<String, InstallPlan>,
    pub targets: BTreeMap<String, Value>,
    pub methods: BTreeSet<String>,
}

/// The applied and the proposed revision of a target or of the http executor.
#[derive(Clone, Debug, Default)]
pub struct Revisions {
    pub proposed_revision: u64,
    pub applied_revision: u64,
    pub proposed: Option<Snapshot>,
    pub applied: Option<Snapshot>,
}

impl Revisions {
    /// Takes the snapshot the current state gives: a new revision when it differs from
    /// the last proposed one.
    pub fn observe(&mut self, snapshot: Snapshot) {
        if self.proposed.as_ref() != Some(&snapshot) {
            self.proposed_revision += 1;
            self.proposed = Some(snapshot);
        }
    }

    /// Whether a revision waits to be applied.
    pub fn pending(&self) -> bool {
        self.proposed_revision != self.applied_revision
    }

    /// The user confirms that he applied a revision (Q19).
    pub fn confirm(&mut self, revision: u64) -> R<()> {
        if revision != self.proposed_revision {
            return Err(ApiError::new(Code::RevisionMismatch, "only the proposed revision can be confirmed"));
        }
        self.applied_revision = self.proposed_revision;
        self.applied = self.proposed.clone();
        Ok(())
    }
}

/// A target.
#[derive(Clone, Debug)]
pub struct TargetRecord {
    pub id: String,
    pub label: String,
    pub kind: TargetKind,
    pub address: String,
    pub port: u16,
    pub account: String,
    /// The public half of the target's SSH key pair (executor targets).
    pub public_key: Option<String>,
    /// The active modules, with the manifest the user acknowledged (Q21).
    pub modules: BTreeMap<String, Manifest>,
    pub grant_values: BTreeMap<String, Vec<String>>,
    pub parameters: BTreeMap<String, Value>,
    pub host_keys: Vec<HostKey>,
    pub host_key_history: Vec<Vec<HostKey>>,
    pub tls_pin: Option<String>,
    pub credential: Option<CredentialMeta>,
    pub revisions: Revisions,
}

/// The receiver's policy as the core last wrote it, and how many times it changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceiverState {
    pub text: String,
    pub revision: u64,
}

/// Everything the store keeps.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub next_target: u64,
    pub targets: BTreeMap<String, TargetRecord>,
    /// The methods beyond the default one that the user accepted, by module (ADR 0037, Q5).
    pub methods: BTreeMap<String, BTreeSet<String>>,
    pub http_executor: Revisions,
    /// The listening settings the user confirmed, by target and module.
    pub listening: BTreeMap<(String, String), TransportSettings>,
    pub receiver: ReceiverState,
}

/// The store of the enrolment code. The in-memory one keeps nothing across a restart.
pub trait Store: Send {
    fn load(&self) -> State;
    fn save(&mut self, state: State);
}

/// A store in memory.
#[derive(Default)]
pub struct MemoryStore {
    state: State,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }
}

impl Store for MemoryStore {
    fn load(&self) -> State {
        self.state.clone()
    }

    fn save(&mut self, state: State) {
        self.state = state;
    }
}

/// The vault: SSH private keys and API credentials. The API only writes to it (Q3).
pub trait Vault: Send + Sync {
    fn put(&self, name: &str, secret: &str);
    fn get(&self, name: &str) -> Option<String>;
}

/// A vault in memory.
#[derive(Default)]
pub struct MemoryVault {
    entries: Mutex<BTreeMap<String, String>>,
}

impl MemoryVault {
    pub fn new() -> MemoryVault {
        MemoryVault::default()
    }
}

impl Vault for MemoryVault {
    fn put(&self, name: &str, secret: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(name.to_owned(), secret.to_owned());
        }
    }

    fn get(&self, name: &str) -> Option<String> {
        self.entries.lock().ok().and_then(|e| e.get(name).cloned())
    }
}

/// The vault name of a target's SSH private key.
pub fn ssh_key_name(target: &str) -> String {
    format!("ssh-key/{target}")
}

/// The vault name of an appliance credential.
pub fn credential_name(target: &str) -> String {
    format!("credential/{target}")
}

/// An SSH key pair.
pub struct KeyPair {
    pub public_key: String,
    pub private_key: String,
}

/// Where SSH key pairs come from (Q12). Tests arrange one.
pub trait KeySource: Send + Sync {
    fn generate(&self, comment: &str) -> Result<KeyPair, String>;
}

static KEY_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The host's `ssh-keygen`: one ed25519 pair per target, made in a private directory that
/// is removed at once.
pub struct SshKeygen;

impl KeySource for SshKeygen {
    fn generate(&self, comment: &str) -> Result<KeyPair, String> {
        use std::os::unix::fs::DirBuilderExt;
        let n = KEY_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("portulan-key-{}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).map_err(|e| format!("cannot make a directory: {:?}", e.kind()))?;
        let outcome = run_keygen(&dir, comment);
        let _ = std::fs::remove_dir_all(&dir);
        outcome
    }
}

fn run_keygen(dir: &Path, comment: &str) -> Result<KeyPair, String> {
    let file = dir.join("key");
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", comment, "-f"])
        .arg(&file)
        .status()
        .map_err(|e| format!("ssh-keygen cannot run: {:?}", e.kind()))?;
    if !status.success() {
        return Err("ssh-keygen failed".to_owned());
    }
    let private_key = std::fs::read_to_string(&file).map_err(|e| format!("cannot read the key: {:?}", e.kind()))?;
    let public_key = std::fs::read_to_string(dir.join("key.pub")).map_err(|e| format!("cannot read the key: {:?}", e.kind()))?;
    Ok(KeyPair { public_key: public_key.trim().to_owned(), private_key })
}

/// Where the loaded and refused modules come from.
pub trait ModuleCatalog: Send + Sync {
    fn entries(&self) -> Vec<Entry>;
}

/// A catalog that holds a fixed list of entries, which a test may replace.
pub struct FixedCatalog {
    entries: Mutex<Vec<Entry>>,
}

impl FixedCatalog {
    pub fn new(entries: Vec<Entry>) -> FixedCatalog {
        FixedCatalog { entries: Mutex::new(entries) }
    }

    /// Loads the modules of the two roots, as the module loader does.
    pub fn from_roots(shipped: Option<&Path>, third_party: Option<&Path>) -> FixedCatalog {
        FixedCatalog::new(load_roots(shipped, third_party))
    }

    /// Replaces the entries.
    pub fn replace(&self, entries: Vec<Entry>) {
        if let Ok(mut held) = self.entries.lock() {
            *held = entries;
        }
    }
}

impl ModuleCatalog for FixedCatalog {
    fn entries(&self) -> Vec<Entry> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }
}
