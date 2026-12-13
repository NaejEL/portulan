//! Sources: one activated module reading one target through one executor launcher
//! (Q4), and the registry of modules the scheduler draws from (ADR 0002).

use super::session::{CommandLauncher, Launcher};
use crate::availability::Listing;
use crate::clock::Moment;
use crate::module::{Entry, Module, Parameters, Status as LoadStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The number a source is stored under.
pub type SourceId = i64;

/// The document-local key of the equipment that a source reads (ADR 0040, Q25). It is a
/// key of a module's document only; the `http` request's `target` member is a separate
/// constant of the executor session.
pub const TARGET_KEY: &str = "target";

/// The document-local key of the service served at the address that a source reads.
pub const TARGET_ADMIN_KEY: &str = "target_admin";

/// How to start a local executor: command, arguments, environment and working directory,
/// fixed by the source's configuration (Q11). The environment is empty by default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherSpec {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

impl LauncherSpec {
    /// A command with no arguments, no environment and the current directory.
    pub fn command(program: impl Into<String>) -> LauncherSpec {
        LauncherSpec { program: program.into(), args: Vec::new(), env: BTreeMap::new(), cwd: None }
    }
}

/// A source to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSource {
    pub module: String,
    /// A plain string written by the user.
    pub target: String,
    /// The host name or IP literal the launcher reaches (optional).
    pub address: Option<String>,
    /// For a target read over HTTP, its base URL (optional).
    pub base_url: Option<String>,
    pub launcher: LauncherSpec,
    /// Parameter values by collection name.
    pub parameters: BTreeMap<String, Parameters>,
    /// Interval overrides by collection name, in the manifest's grammar (`90s`, `5min`).
    pub intervals: BTreeMap<String, String>,
    pub enabled: bool,
}

impl NewSource {
    /// An enabled source with no address, no parameters and no override.
    pub fn new(module: impl Into<String>, target: impl Into<String>, launcher: LauncherSpec) -> NewSource {
        NewSource {
            module: module.into(),
            target: target.into(),
            address: None,
            base_url: None,
            launcher,
            parameters: BTreeMap::new(),
            intervals: BTreeMap::new(),
            enabled: true,
        }
    }
}

/// A stored source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRecord {
    pub id: SourceId,
    pub module: String,
    pub target: String,
    pub address: Option<String>,
    pub base_url: Option<String>,
    pub launcher: LauncherSpec,
    pub enabled: bool,
    /// When the source was last enabled: the first run, and the origin of its ticks.
    pub enabled_at: Moment,
    pub parameters: BTreeMap<String, Parameters>,
    /// Interval overrides, in seconds.
    pub intervals: BTreeMap<String, u64>,
}

/// Returns the credential of a source for one request, in the shape that the `http`
/// executor reads in `body.credential` (ADR 0023). The core holds the value for the
/// duration of the request. It never stores or logs it. The vault is out of scope.
pub trait CredentialProvider: Send + Sync {
    /// The credential of this source, if it has one.
    fn credential(&self, source: &SourceRecord) -> Option<Value>;
}

/// A provider with no credential.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoCredentials;

impl CredentialProvider for NoCredentials {
    fn credential(&self, _: &SourceRecord) -> Option<Value> {
        None
    }
}

/// Gives the launcher of a source.
pub trait LauncherFactory: Send + Sync {
    /// The launcher of a source, or why there is none.
    fn launcher(&self, source: &SourceRecord) -> Result<Arc<dyn Launcher>, String>;

    /// The launcher of the stream receiver, which every `listen` collection of every source
    /// goes to (SPEC-stream-ingestion-and-event-storage scope 4): a process that stays up
    /// between runs. A factory that has none refuses.
    fn receiver(&self) -> Result<Arc<dyn Launcher>, String> {
        Err("no stream receiver is configured".to_owned())
    }
}

/// The launchers of production: the child process that the source's configuration names.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommandLaunchers;

impl LauncherFactory for CommandLaunchers {
    fn launcher(&self, source: &SourceRecord) -> Result<Arc<dyn Launcher>, String> {
        Ok(Arc::new(CommandLauncher::from_spec(&source.launcher)))
    }
}

/// The launchers of production with a stream receiver: a child process per run for the
/// source's own executor, and the one receiver process that stays up.
#[derive(Clone)]
pub struct StreamLaunchers {
    receiver: Arc<dyn Launcher>,
}

impl StreamLaunchers {
    /// Launchers whose receiver is this launcher.
    pub fn new(receiver: Arc<dyn Launcher>) -> StreamLaunchers {
        StreamLaunchers { receiver }
    }
}

impl LauncherFactory for StreamLaunchers {
    fn launcher(&self, source: &SourceRecord) -> Result<Arc<dyn Launcher>, String> {
        Ok(Arc::new(CommandLauncher::from_spec(&source.launcher)))
    }

    fn receiver(&self) -> Result<Arc<dyn Launcher>, String> {
        Ok(self.receiver.clone())
    }
}

/// One module of the registry.
#[derive(Clone, Debug)]
pub struct RegistryEntry {
    pub name: String,
    pub listing: Listing,
    /// The module, when it loaded.
    pub module: Option<Arc<Module>>,
    pub active: bool,
}

/// The module registry with each module's availability state (ADR 0002). Modules are
/// activated and deactivated; a refused module is listed and never runs.
#[derive(Clone, Debug, Default)]
pub struct ModuleRegistry {
    entries: BTreeMap<String, RegistryEntry>,
}

impl ModuleRegistry {
    /// An empty registry.
    pub fn new() -> ModuleRegistry {
        ModuleRegistry::default()
    }

    /// A registry from a listing of the loader. Every module starts active.
    pub fn from_entries(entries: Vec<Entry>) -> ModuleRegistry {
        let mut registry = ModuleRegistry::new();
        for entry in entries {
            match entry.status {
                LoadStatus::Loaded(module) => registry.add(*module),
                LoadStatus::Refused(_) => registry.add_refused(&entry.directory),
            }
        }
        registry
    }

    /// Adds a loaded, active module.
    pub fn add(&mut self, module: Module) {
        let name = module.manifest.name.clone();
        self.entries.insert(
            name.clone(),
            RegistryEntry { name, listing: Listing::Loaded, module: Some(Arc::new(module)), active: true },
        );
    }

    /// Adds a module that the loader refused.
    pub fn add_refused(&mut self, name: &str) {
        self.entries.insert(
            name.to_owned(),
            RegistryEntry { name: name.to_owned(), listing: Listing::Refused, module: None, active: true },
        );
    }

    /// Activates or deactivates a module. False when the registry holds no such module.
    pub fn set_active(&mut self, name: &str, active: bool) -> bool {
        match self.entries.get_mut(name) {
            Some(entry) => {
                entry.active = active;
                true
            }
            None => false,
        }
    }

    /// The entry of a module.
    pub fn get(&self, name: &str) -> Option<&RegistryEntry> {
        self.entries.get(name)
    }

    /// The module that may run: loaded and active.
    pub fn runnable(&self, name: &str) -> Option<Arc<Module>> {
        self.entries.get(name).filter(|e| e.active).and_then(|e| e.module.clone())
    }

    /// The module, loaded, active or not.
    pub fn loaded(&self, name: &str) -> Option<Arc<Module>> {
        self.entries.get(name).and_then(|e| e.module.clone())
    }
}
