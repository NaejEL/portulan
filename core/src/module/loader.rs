//! Loading modules from disk and listing them (ADR 0004, ADR 0032). A module is one
//! directory. A module that fails is refused with one code from a closed list; the
//! others still load. Loading sends nothing: no executor, no request, no schedule.

use super::codes::{Refusal, RefusalCode as C};
use super::engine::{self, Fail};
use super::manifest::{Capability, Header, Manifest, Request, Served, Stream};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The largest manifest, script and recorded answer, in bytes (Q10).
pub const MANIFEST_CAP: u64 = 256 << 10;
pub const SCRIPT_CAP: u64 = 1 << 20;
pub const TESTDATA_CAP: u64 = 8 << 20;

/// Where a module comes from. Shipped modules and third-party modules have the same
/// format and no other difference than this label (ADR 0004); a shipped module only
/// holds its name when both claim it (ADR 0032).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    Shipped,
    ThirdParty,
}

impl Origin {
    /// The word used in a listing.
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Shipped => "shipped",
            Origin::ThirdParty => "third_party",
        }
    }
}

/// A loaded module: the validated manifest and the text of its script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub script: Option<String>,
}

/// The outcome of loading one directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loaded(Box<Module>),
    Refused(Refusal),
}

/// One line of the listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub origin: Origin,
    pub directory: String,
    pub status: Status,
}

/// What a listing shows of one collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionSummary {
    pub name: String,
    /// `base`, `http` or `streams`.
    pub capability: &'static str,
    /// `read_file`, `run`, `http` or `listen`.
    pub request: &'static str,
    /// The declared method of an `http` request.
    pub method: Option<String>,
    pub destination: Option<String>,
    pub stream: Option<Stream>,
    pub interval: Option<String>,
    pub stale_after: Option<String>,
    /// `map`, `script` or `request_only`.
    pub served_by: &'static str,
}

/// What a listing shows of one credential (ADR 0038, ADR 0034).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialSummary {
    pub kind: String,
    pub read_only: bool,
    pub header: Option<Header>,
}

/// What a listing shows of what a module makes the host listen for, one entry for each
/// `listen` request, so that the user sees it before activating the module (ADR 0004).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenSummary {
    pub collection: String,
    /// Sorted.
    pub transports: Vec<String>,
    pub framing: Option<String>,
    /// `text` or `base64`.
    pub r#as: &'static str,
    /// The port the module proposes: a proposal, shown to the user.
    pub proposed_port: Option<u16>,
}

/// What a listing shows of a loaded module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub name: String,
    pub version: String,
    pub description: String,
    pub methods: Vec<String>,
    /// The methods that need the user's opt-in (ADR 0037).
    pub opt_in_methods: Vec<String>,
    pub collections: Vec<CollectionSummary>,
    pub listens: Vec<ListenSummary>,
    pub credentials: Vec<CredentialSummary>,
}

impl Module {
    /// The summary shown in a listing.
    pub fn summary(&self) -> Summary {
        let m = &self.manifest;
        Summary {
            name: m.name.clone(),
            version: m.version.clone(),
            description: m.description.clone(),
            methods: m.methods(),
            opt_in_methods: m.opt_in_methods(),
            collections: m
                .collections
                .iter()
                .map(|c| {
                    let (method, destination, stream) = match &c.request {
                        Request::Http { method, destination, stream, .. } => {
                            (Some(method.clone()), destination.clone(), stream.clone())
                        }
                        _ => (None, None, None),
                    };
                    CollectionSummary {
                        name: c.name.clone(),
                        capability: match c.capability {
                            Capability::Base => "base",
                            Capability::Http => "http",
                            Capability::Streams => "streams",
                        },
                        request: c.request.kind(),
                        method,
                        destination,
                        stream,
                        interval: c.interval.clone(),
                        stale_after: c.stale_after.clone(),
                        served_by: match c.served_by() {
                            Served::Map => "map",
                            Served::Script => "script",
                            Served::RequestOnly => "request_only",
                        },
                    }
                })
                .collect(),
            listens: m
                .collections
                .iter()
                .filter_map(|c| match &c.request {
                    Request::Listen { transports, framing, r#as, proposed_port } => Some(ListenSummary {
                        collection: c.name.clone(),
                        transports: transports.clone(),
                        framing: framing.clone(),
                        r#as: r#as.as_str(),
                        proposed_port: *proposed_port,
                    }),
                    _ => None,
                })
                .collect(),
            credentials: m
                .touches
                .credentials
                .iter()
                .map(|c| CredentialSummary {
                    kind: c.kind.clone(),
                    read_only: c.read_only,
                    header: c.header.clone(),
                })
                .collect(),
        }
    }
}

impl Entry {
    /// The module, when it loaded.
    pub fn module(&self) -> Option<&Module> {
        match &self.status {
            Status::Loaded(module) => Some(module),
            Status::Refused(_) => None,
        }
    }

    /// The refusal code, when it was refused.
    pub fn code(&self) -> Option<C> {
        match &self.status {
            Status::Loaded(_) => None,
            Status::Refused(r) => Some(r.code),
        }
    }
}

/// Reads a plain file of at most `cap` bytes. A symbolic link, a directory, a special
/// file and a file over the cap are refused. The reason never quotes file content.
pub fn read_plain(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("cannot be read ({:?})", e.kind()))?;
    if !meta.file_type().is_file() {
        return Err("is not a plain file".to_owned());
    }
    if meta.len() > cap {
        return Err(format!("is larger than {cap} bytes"));
    }
    let file = fs::File::open(path).map_err(|e| format!("cannot be opened ({:?})", e.kind()))?;
    let mut bytes = Vec::new();
    file.take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot be read ({:?})", e.kind()))?;
    if bytes.len() as u64 > cap {
        return Err(format!("is larger than {cap} bytes"));
    }
    Ok(bytes)
}

/// Whether `base/name` is a real directory: not a symbolic link to one, not a file.
pub fn is_plain_dir(base: &Path, name: &str) -> bool {
    fs::symlink_metadata(base.join(name)).is_ok_and(|m| m.file_type().is_dir())
}

/// Reads a plain file below a module directory, like [`read_plain`], and refuses a
/// symbolic link at every component below `base`: a `testdata/` or `tests/` folder that
/// is a link to another folder is not followed.
pub fn read_plain_below(base: &Path, parts: &[&str], cap: u64) -> Result<Vec<u8>, String> {
    let Some((last, folders)) = parts.split_last() else {
        return Err("is not a plain file".to_owned());
    };
    let mut path = base.to_path_buf();
    for folder in folders {
        if !is_plain_dir(&path, folder) {
            return Err(format!("is under `{folder}`, which is not a plain folder"));
        }
        path.push(folder);
    }
    read_plain(&path.join(last), cap)
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Loads the module in one directory.
pub fn load_dir(dir: &Path) -> Result<Module, Refusal> {
    // A path such as `.` or `foo/..` has no last component: its name is that of the
    // directory it resolves to.
    let resolved = if dir.file_name().is_none() { fs::canonicalize(dir).ok() } else { None };
    let directory = resolved
        .as_deref()
        .unwrap_or(dir)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned();
    let yaml = dir.join("manifest.yaml");
    let json = dir.join("manifest.json");
    let (path, is_yaml) = match (exists(&yaml), exists(&json)) {
        (false, false) => return Err(Refusal::new(C::ManifestMissing, "no manifest.yaml or manifest.json")),
        (true, true) => {
            return Err(Refusal::new(C::ManifestAmbiguous, "both manifest.yaml and manifest.json exist"));
        }
        (true, false) => (yaml, true),
        (false, true) => (json, false),
    };
    let bytes = read_plain(&path, MANIFEST_CAP)
        .map_err(|reason| Refusal::new(C::ManifestUnreadable, format!("the manifest {reason}")))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| Refusal::new(C::ManifestUnreadable, "the manifest is not UTF-8"))?;
    let manifest = if is_yaml { Manifest::from_yaml(&text)? } else { Manifest::from_json(&text)? };
    if manifest.name != directory {
        return Err(Refusal::new(
            C::NameMismatch,
            format!("the name `{}` differs from the directory name `{directory}`", manifest.name),
        ));
    }
    let script = load_script(dir, &manifest)?;
    Ok(Module { dir: dir.to_path_buf(), manifest, script })
}

fn load_script(dir: &Path, manifest: &Manifest) -> Result<Option<String>, Refusal> {
    let needs = manifest.collections.iter().any(|c| c.served_by() == Served::Script);
    let Some(file) = &manifest.script else {
        if needs {
            return Err(Refusal::new(C::ScriptMissing, "a collection is served by a script and the manifest names none"));
        }
        return Ok(None);
    };
    let bytes = read_plain(&dir.join(file), SCRIPT_CAP)
        .map_err(|reason| Refusal::new(C::ScriptMissing, format!("the script {reason}")))?;
    let source = String::from_utf8(bytes)
        .map_err(|_| Refusal::new(C::ScriptDoesNotCompile, "the script is not UTF-8"))?;
    let exported: BTreeSet<String> = engine::list_exports(&source)
        .map_err(|fail| {
            let detail = match fail {
                Fail::Timeout => "the script ran out of time while loading".to_owned(),
                Fail::Memory => "the script ran out of memory while loading".to_owned(),
                Fail::Script(message) | Fail::Invalid(message) => message,
                Fail::Fault(outcome) => outcome.as_str().to_owned(),
            };
            Refusal::new(C::ScriptDoesNotCompile, detail)
        })?
        .into_iter()
        .collect();
    for c in &manifest.collections {
        let exports = exported.contains(&c.name);
        match (c.served_by(), exports) {
            (Served::Script, false) => {
                return Err(Refusal::new(
                    C::ScriptMissingFunction,
                    format!("the script exports no function `{}`", c.name),
                ));
            }
            (Served::Map | Served::RequestOnly, true) => {
                return Err(Refusal::new(
                    C::CollectionInvalid,
                    format!("collection `{}` is not served by the script, which exports its name", c.name),
                ));
            }
            _ => {}
        }
    }
    Ok(Some(source))
}

/// The module directories of a root: each immediate subdirectory whose name does not
/// start with a dot. Plain files and links are skipped. Sorted by name.
fn directories(root: Option<&Path>) -> Vec<(String, PathBuf)> {
    let Some(root) = root else { return Vec::new() };
    let Ok(read) = fs::read_dir(root) else { return Vec::new() };
    let mut found: Vec<(String, PathBuf)> = read
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            (!name.starts_with('.')).then(|| (name, e.path()))
        })
        .collect();
    found.sort();
    found
}

/// Loads every module of the two roots. Each subdirectory gives one entry, loaded or
/// refused, with its origin. On a name collision the shipped module wins and the
/// third-party module is refused (ADR 0032). The listing is sorted by origin, shipped
/// first, then by name.
pub fn load_roots(shipped: Option<&Path>, third_party: Option<&Path>) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut taken = BTreeSet::new();
    for (directory, path) in directories(shipped) {
        let status = match load_dir(&path) {
            Ok(module) => {
                taken.insert(directory.clone());
                Status::Loaded(Box::new(module))
            }
            Err(refusal) => Status::Refused(refusal),
        };
        entries.push(Entry { origin: Origin::Shipped, directory, status });
    }
    for (directory, path) in directories(third_party) {
        let status = match load_dir(&path) {
            Ok(_) if taken.contains(&directory) => Status::Refused(Refusal::new(
                C::NameCollision,
                format!("a shipped module already holds the name `{directory}`"),
            )),
            Ok(module) => Status::Loaded(Box::new(module)),
            Err(refusal) => Status::Refused(refusal),
        };
        entries.push(Entry { origin: Origin::ThirdParty, directory, status });
    }
    entries
}
