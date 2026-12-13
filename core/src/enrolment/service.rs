//! The enrolment API: a handler of the shape the login layer mounts (method, path, body
//! bytes, username of the session) that answers the fixed routes of `routes`. Every route
//! sits behind the session of the login layer. A request that fails changes nothing: the
//! handler works on a copy of the state and saves it only when the request succeeds.

use super::command::{CommandSpec, enrolment_command};
use super::config::Config;
use super::error::{ApiError, Code, R};
use super::http_policy::{Appliance, HttpPolicy, appliance_header, http_policy};
use super::installs::{check_reserved_parameters, expand, merge};
use super::model::{
    CredentialMeta, HostKey, KeySource, ModuleCatalog, Revisions, Snapshot, State, Store, TargetKind, TargetRecord, Vault,
    credential_name, ssh_key_name,
};
use super::report::{diff, kind_of, manifest_report, pending_installs, touches_report};
use super::api::routes::{Method, Route, resolve};
use super::shell_policy::shell_policy;
use super::texts::{
    normalise_pin, normalise_public_key, parse_host_keys, valid_account, valid_address, valid_label,
};
use crate::clock::Moment;
use crate::http::{Api, HandlerResponse};
use crate::module::manifest::{Capability, HeaderForm, Manifest, ParamKind, Parameter, is_method_word};
use crate::module::run::{ParamValue, Parameters, check_parameters};
use crate::module::{Entry, Status};
use crate::stream::settings::{declared_transports, transports_of};
use crate::stream::{
    ActiveListening, ListenSetting, ListeningSettings, ListeningStates, MAX_SENDERS, MIN_PORT, ReceiverPolicy,
    ReceiverRestart, Taken, TransportSettings, ip_literal, propose, receiver_policy, write_policy_file,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const JSON: &str = "application/json";
const PROBLEM: &str = "application/problem+json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTarget {
    kind: String,
    label: String,
    address: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    account: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivateBody {
    module: String,
    #[serde(default)]
    touches: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListeningBody {
    settings: BTreeMap<String, Option<SettingBody>>,
    #[serde(default)]
    listens: Option<Value>,
}

/// A setting as sent: every value is explicit, none is filled in for the user.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingBody {
    #[serde(default)]
    bind: Option<Value>,
    #[serde(default)]
    port: Option<Value>,
    #[serde(default)]
    senders: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MethodsBody {
    methods: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantBody {
    values: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParametersBody {
    values: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostKeysBody {
    block: String,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinBody {
    fingerprint: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmBody {
    revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CredentialBody {
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    expires_at: Option<String>,
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> R<T> {
    let bad = || ApiError::new(Code::InvalidRequest, "the body is not strict JSON of the expected shape");
    let text = std::str::from_utf8(body).map_err(|_| bad())?;
    crate::strict::from_str(text).map_err(|_| bad())
}

fn not_found(what: &str) -> ApiError {
    ApiError::new(Code::NotFound, format!("no such {what}"))
}

fn no_target() -> ApiError {
    ApiError::new(Code::NotFound, "no such target")
}

fn find_module<'a>(entries: &'a [Entry], name: &str) -> R<&'a Manifest> {
    let Some(entry) = entries.iter().find(|e| e.directory == name) else {
        return Err(ApiError::new(Code::ModuleNotLoaded, "no such module"));
    };
    match &entry.status {
        Status::Loaded(module) => Ok(&module.manifest),
        Status::Refused(refusal) => {
            let mut error = ApiError::new(Code::ModuleRefused, "the loader refused this module");
            error.refusal = Some(refusal.code.as_str().to_owned());
            Err(error)
        }
    }
}

fn loaded<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Manifest> {
    find_module(entries, name).ok()
}

fn keys_json(keys: &[HostKey]) -> Vec<Value> {
    keys.iter().map(|k| json!({ "fingerprint": k.fingerprint, "type": k.key_type })).collect()
}

fn modules_list(entries: &[Entry]) -> Value {
    let list: Vec<Value> = entries
        .iter()
        .map(|entry| match &entry.status {
            Status::Loaded(module) => json!({
                "kind": kind_of(&module.manifest),
                "module": entry.directory,
                "origin": entry.origin.as_str(),
                "status": "loaded",
                "version": module.manifest.version,
            }),
            Status::Refused(refusal) => json!({
                "code": refusal.code.as_str(),
                "module": entry.directory,
                "origin": entry.origin.as_str(),
                "status": "refused",
            }),
        })
        .collect();
    json!({ "modules": list })
}

/// The declarations of a parameter name across the active modules of a target.
fn declared_parameters<'a>(target: &'a TargetRecord, name: &str) -> Vec<&'a Parameter> {
    target
        .modules
        .values()
        .flat_map(|m| m.collections.iter())
        .flat_map(|c| c.parameters.iter())
        .filter(|p| p.name == name)
        .collect()
}

/// Whether a value suits a declared parameter: its type and its pattern. A grant value
/// travels as text, so an integer parameter reads it from text.
fn value_ok(parameter: &Parameter, value: &Value, text_integers: bool) -> bool {
    let parsed = match (parameter.kind, value) {
        (ParamKind::String, Value::String(text)) => Some(ParamValue::Text(text.clone())),
        (ParamKind::Integer, Value::Number(n)) => n.as_i64().map(ParamValue::Integer),
        (ParamKind::Integer, Value::String(text)) if text_integers => text.parse::<i64>().ok().map(ParamValue::Integer),
        _ => None,
    };
    let Some(parsed) = parsed else { return false };
    let mut values = Parameters::new();
    values.insert(parameter.name.clone(), parsed);
    check_parameters(std::slice::from_ref(parameter), &values).is_ok()
}

fn secret_text_ok(text: &str) -> bool {
    text.len() <= 4096 && !text.chars().any(char::is_control)
}

struct ShellProposal {
    snapshot: Snapshot,
    /// The collections that need a grant value that the user did not give.
    missing: Vec<String>,
}

fn http_snapshot(policy: HttpPolicy) -> Snapshot {
    Snapshot {
        policy: policy.text,
        capabilities: policy.capabilities,
        installs: BTreeMap::new(),
        targets: policy.targets,
        methods: policy.methods,
    }
}

/// Whether a module suits a kind of target: an executor target runs `base` collections, an
/// appliance is read over `http`, and a collection that listens suits both, since the
/// receiver is reached on the core's host, not on the target.
fn suits(kind: TargetKind, manifest: &Manifest) -> bool {
    let others: Vec<_> = manifest.collections.iter().filter(|c| !c.is_listen()).collect();
    if others.is_empty() && !manifest.collections.is_empty() {
        return true;
    }
    let wanted = match kind {
        TargetKind::Executor => Capability::Base,
        TargetKind::Appliance => Capability::Http,
    };
    others.iter().all(|c| c.capability == wanted)
}

/// The policy of the receiver for the settings the state holds.
fn receiver_policy_of(state: &State) -> ReceiverPolicy {
    let mut active = Vec::new();
    for ((target, module), settings) in &state.listening {
        let Some(manifest) = state.targets.get(target).and_then(|t| t.modules.get(module)) else { continue };
        active.push(ActiveListening { target, manifest, settings });
    }
    receiver_policy(&active)
}

/// The text of each address, as the API gives it.
fn addresses(list: &[IpAddr]) -> Vec<String> {
    list.iter().map(IpAddr::to_string).collect()
}

/// The enrolment API.
pub struct Service {
    cfg: Config,
    catalog: Arc<dyn ModuleCatalog>,
    store: Mutex<Box<dyn Store>>,
    vault: Arc<dyn Vault>,
    keys: Arc<dyn KeySource>,
    receiver: Option<Arc<dyn ReceiverRestart>>,
    states: Option<Arc<dyn ListeningStates>>,
}

impl ListeningSettings for Service {
    fn settings(&self, target: &str, module: &str) -> TransportSettings {
        let held = self.store.lock().ok().map(|guard| guard.load());
        held.and_then(|state| state.listening.get(&(target.to_owned(), module.to_owned())).cloned()).unwrap_or_default()
    }
}

impl Service {
    pub fn new(
        cfg: Config,
        catalog: Arc<dyn ModuleCatalog>,
        store: Box<dyn Store>,
        vault: Arc<dyn Vault>,
        keys: Arc<dyn KeySource>,
    ) -> Service {
        Service { cfg, catalog, store: Mutex::new(store), vault, keys, receiver: None, states: None }
    }

    /// Makes the service manage the receiver: it writes the receiver's policy file at once,
    /// and again, followed by `receiver.restart()`, each time the policy changes.
    pub fn with_receiver(mut self, receiver: Arc<dyn ReceiverRestart>) -> Service {
        self.receiver = Some(receiver);
        if let Ok(mut guard) = self.store.lock() {
            let mut state = guard.load();
            let policy = receiver_policy_of(&state);
            if self.write_receiver_policy(&policy.text).is_ok() && policy.text != state.receiver.text {
                state.receiver.text = policy.text;
                state.receiver.revision += 1;
                guard.save(state);
            }
        }
        self
    }

    /// Gives the API the listening state of the sources.
    pub fn with_states(mut self, states: Arc<dyn ListeningStates>) -> Service {
        self.states = Some(states);
        self
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// A copy of a target as the store holds it, for the checks that need the record
    /// (such as `verify_host_key`).
    pub fn target(&self, id: &str) -> Option<TargetRecord> {
        self.store.lock().ok()?.load().targets.get(id).cloned()
    }

    /// Mounts the API behind the session of the login layer: every route needs a valid
    /// session, and a path no route matches gets a 404 with the `not_found` code.
    pub fn mount(self: Arc<Self>, api: &mut Api) -> Result<(), &'static str> {
        api.mount("/api/v1/", move |method, path, body, username| self.handle(method, path, body, username))
    }

    /// Answers one request of a session.
    pub fn handle(&self, method: &str, path: &str, body: &[u8], _username: &str) -> HandlerResponse {
        let result = match self.store.lock() {
            Ok(mut guard) => {
                let mut state = guard.load();
                let result = self.dispatch(&mut state, method, path, body);
                if result.is_ok() && method != Method::Get.as_str() {
                    guard.save(state);
                }
                result
            }
            Err(_) => Err(ApiError::fault()),
        };
        match result {
            Ok((204, _)) => HandlerResponse { status: 204, content_type: JSON.to_owned(), body: Vec::new() },
            Ok((status, value)) => {
                HandlerResponse { status, content_type: JSON.to_owned(), body: serde_json::to_vec(&value).unwrap_or_default() }
            }
            Err(error) => HandlerResponse {
                status: error.status,
                content_type: PROBLEM.to_owned(),
                body: serde_json::to_vec(&error.body()).unwrap_or_default(),
            },
        }
    }

    fn dispatch(&self, state: &mut State, method: &str, path: &str, body: &[u8]) -> R<(u16, Value)> {
        let Some((route, args)) = resolve(method, path) else { return Err(not_found("route")) };
        let entries = self.catalog.entries();
        let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
        match route {
            Route::Modules => Ok((200, modules_list(&entries))),
            Route::Touches => {
                let manifest = find_module(&entries, arg(0))?;
                let opted = state.methods.get(arg(0)).cloned().unwrap_or_default();
                Ok((200, touches_report(manifest, &opted)))
            }
            Route::MethodsRead => {
                let manifest = find_module(&entries, arg(0))?;
                Ok((200, Self::methods_view(state, manifest)))
            }
            Route::MethodsSet => self.set_methods(state, &entries, arg(0), body),
            Route::TargetCreate => self.create_target(state, &entries, body),
            Route::TargetList => {
                let list: Vec<Value> = state.targets.values().map(|t| self.view(t, &entries)).collect();
                Ok((200, json!({ "targets": list })))
            }
            Route::TargetRead => {
                let target = state.targets.get(arg(0)).ok_or_else(no_target)?;
                Ok((200, self.view(target, &entries)))
            }
            Route::Activate => self.activate(state, &entries, arg(0), body),
            Route::Deactivate => self.deactivate(state, &entries, arg(0), arg(1)),
            Route::GrantValues => self.set_grant_values(state, &entries, arg(0), body),
            Route::Parameters => self.set_parameters(state, &entries, arg(0), body),
            Route::HostKeys => self.set_host_keys(state, &entries, arg(0), body),
            Route::Credential => self.set_credential(state, arg(0), body),
            Route::TlsPin => self.set_tls_pin(state, &entries, arg(0), body),
            Route::PolicyRead => self.read_policy(state, arg(0)),
            Route::PolicyConfirm => self.confirm_policy(state, &entries, arg(0), body),
            Route::HttpPolicyRead => self.read_http_policy(state),
            Route::HttpPolicyConfirm => self.confirm_http_policy(state, body),
            Route::ListeningRead => self.read_listening(state, arg(0), arg(1)),
            Route::ListeningSet => self.set_listening(state, arg(0), arg(1), body),
            Route::ReceiverPolicyRead => Ok(self.read_receiver_policy(state)),
        }
    }

    // ---- what a target would receive

    fn shell_proposal(&self, target: &TargetRecord) -> R<ShellProposal> {
        let manifests: Vec<&Manifest> = target.modules.values().collect();
        let policy = shell_policy(&self.cfg, &manifests)?;
        let mut plans = Vec::new();
        let mut missing = BTreeSet::new();
        for manifest in &manifests {
            let expanded = expand(&self.cfg, &target.account, manifest, &target.grant_values)?;
            for parameter in &expanded.missing {
                for collection in &manifest.collections {
                    if collection.parameters.iter().any(|p| &p.name == parameter) {
                        missing.insert(format!("{}/{}", manifest.name, collection.name));
                    }
                }
            }
            plans.extend(expanded.plans);
        }
        let installs = merge(plans)?;
        Ok(ShellProposal {
            snapshot: Snapshot {
                policy: policy.text,
                capabilities: policy.capabilities,
                installs,
                ..Snapshot::default()
            },
            missing: missing.into_iter().collect(),
        })
    }

    fn http_proposal(&self, state: &State) -> R<HttpPolicy> {
        let appliances: Vec<Appliance<'_>> = state
            .targets
            .values()
            .filter(|t| t.kind == TargetKind::Appliance)
            .map(|t| Appliance {
                id: t.id.clone(),
                address: t.address.clone(),
                port: t.port,
                pin: t.tls_pin.clone(),
                modules: t.modules.values().collect(),
            })
            .collect();
        http_policy(&self.cfg, &appliances, &state.methods)
    }

    /// Takes the proposals the state now gives. A proposal that cannot be built is an
    /// error, so a change that would break one is refused.
    fn refresh(&self, state: &mut State) -> R<()> {
        let ids: Vec<String> =
            state.targets.values().filter(|t| t.kind == TargetKind::Executor).map(|t| t.id.clone()).collect();
        for id in ids {
            let Some(target) = state.targets.get(&id) else { continue };
            let snapshot = self.shell_proposal(target)?.snapshot;
            if let Some(target) = state.targets.get_mut(&id) {
                target.revisions.observe(snapshot);
            }
        }
        let snapshot = http_snapshot(self.http_proposal(state)?);
        state.http_executor.observe(snapshot);
        self.sync_receiver(state)
    }

    fn receiver_path(&self) -> PathBuf {
        PathBuf::from(format!("{}{}", self.cfg.root_prefix, self.cfg.receiver_policy_path))
    }

    fn write_receiver_policy(&self, text: &str) -> R<()> {
        write_policy_file(&self.receiver_path(), text).map_err(|_| ApiError::fault())
    }

    /// Takes the receiver's policy that the settings now give. When it changed, the core
    /// writes the file itself and restarts the receiver, which reads its policy once, at
    /// start.
    fn sync_receiver(&self, state: &mut State) -> R<()> {
        let policy = receiver_policy_of(state);
        if policy.text == state.receiver.text {
            return Ok(());
        }
        if self.receiver.is_some() {
            self.write_receiver_policy(&policy.text)?;
        }
        state.receiver.text = policy.text;
        state.receiver.revision += 1;
        if let Some(receiver) = &self.receiver {
            receiver.restart();
        }
        Ok(())
    }

    /// Drops the stored settings of a transport that the acknowledged manifest of a module
    /// no longer declares, and the settings of a module that is no longer active.
    fn prune_listening(state: &mut State, target_id: &str, module: &str) {
        let key = (target_id.to_owned(), module.to_owned());
        let declared = state.targets.get(target_id).and_then(|t| t.modules.get(module)).map(declared_transports);
        match (declared, state.listening.get_mut(&key)) {
            (None, _) => {
                state.listening.remove(&key);
            }
            (Some(declared), Some(settings)) => {
                settings.retain(|transport, _| declared.contains(transport));
                if settings.is_empty() {
                    state.listening.remove(&key);
                }
            }
            (Some(_), None) => {}
        }
    }

    // ---- views

    fn view(&self, target: &TargetRecord, entries: &[Entry]) -> Value {
        let modules: Vec<Value> = target
            .modules
            .iter()
            .map(|(name, acknowledged)| {
                let review_required =
                    loaded(entries, name).is_none_or(|current| manifest_report(current) != manifest_report(acknowledged));
                let credentials = &acknowledged.touches.credentials;
                let read_only = if credentials.is_empty() { Value::Null } else { json!(credentials.iter().all(|c| c.read_only)) };
                json!({
                    "module": name,
                    "read_only": read_only,
                    "review_required": review_required,
                    "version": acknowledged.version,
                })
            })
            .collect();
        let mut view = json!({
            "address": target.address,
            "grant_values": target.grant_values,
            "id": target.id,
            "kind": target.kind.as_str(),
            "label": target.label,
            "modules": modules,
            "parameters": target.parameters,
            "port": target.port,
        });
        match target.kind {
            TargetKind::Executor => {
                let missing = self.shell_proposal(target).map(|p| p.missing).unwrap_or_default();
                view["account"] = json!(target.account);
                view["applied_revision"] = json!(target.revisions.applied_revision);
                view["executor"] = json!("shell");
                view["grant_values_missing"] = json!(missing);
                view["host_key_history"] = json!(target.host_key_history.iter().map(|h| keys_json(h)).collect::<Vec<_>>());
                view["host_keys"] = json!(keys_json(&target.host_keys));
                view["pending"] = json!(target.revisions.pending());
                view["posture"] = json!("observation_only");
                view["proposed_revision"] = json!(target.revisions.proposed_revision);
                view["public_key"] = json!(target.public_key);
            }
            TargetKind::Appliance => {
                let credential = match &target.credential {
                    Some(meta) => json!({
                        "expires_at": meta.expires_at,
                        "form": if meta.form == HeaderForm::Basic { "basic" } else { "value" },
                        "set": true,
                        "weaker_than_ssh_key": true,
                    }),
                    None => json!({ "expires_at": null, "form": null, "set": false, "weaker_than_ssh_key": true }),
                };
                view["credential"] = credential;
                view["executor"] = json!("http");
                view["tls_pin"] = json!(target.tls_pin);
            }
        }
        view
    }

    fn target_view(&self, state: &State, entries: &[Entry], id: &str) -> R<(u16, Value)> {
        let target = state.targets.get(id).ok_or_else(no_target)?;
        Ok((200, self.view(target, entries)))
    }

    fn methods_view(state: &State, manifest: &Manifest) -> Value {
        let opted = state.methods.get(&manifest.name).cloned().unwrap_or_default();
        json!({ "module": manifest.name, "opt_in_methods": manifest.opt_in_methods(), "opted_in_methods": opted })
    }

    // ---- opt-in beyond the default method

    fn set_methods(&self, state: &mut State, entries: &[Entry], module: &str, body: &[u8]) -> R<(u16, Value)> {
        let manifest = find_module(entries, module)?;
        let body: MethodsBody = parse(body)?;
        let declared = manifest.opt_in_methods();
        let mut chosen = BTreeSet::new();
        for method in body.methods {
            if !is_method_word(&method) {
                return Err(ApiError::new(Code::InvalidRequest, "a method is 1 to 16 capital letters"));
            }
            if declared.contains(&method) {
                chosen.insert(method);
            } else if manifest.methods().contains(&method) {
                return Err(ApiError::new(Code::MethodNeedsNoOptIn, "the default method needs no opt-in"));
            } else {
                return Err(ApiError::new(Code::MethodNotDeclared, "the module does not declare this method"));
            }
        }
        if chosen.is_empty() {
            state.methods.remove(&manifest.name);
        } else {
            state.methods.insert(manifest.name.clone(), chosen);
        }
        self.refresh(state)?;
        Ok((200, Self::methods_view(state, manifest)))
    }

    // ---- targets

    fn create_target(&self, state: &mut State, entries: &[Entry], body: &[u8]) -> R<(u16, Value)> {
        let body: NewTarget = parse(body)?;
        let kind = match body.kind.as_str() {
            "executor" => TargetKind::Executor,
            "appliance" => TargetKind::Appliance,
            _ => return Err(ApiError::new(Code::InvalidRequest, "the kind is executor or appliance")),
        };
        if !valid_label(&body.label) {
            return Err(ApiError::new(Code::InvalidRequest, "the label is 1 to 128 characters with no control character"));
        }
        if !valid_address(&body.address) {
            return Err(ApiError::new(Code::InvalidRequest, "the address is an IP address or a host name"));
        }
        let port = body.port.unwrap_or(if kind == TargetKind::Executor { 22 } else { 443 });
        if port == 0 {
            return Err(ApiError::new(Code::InvalidRequest, "the port is 1 to 65535"));
        }
        let account = body.account.unwrap_or_else(|| self.cfg.account.clone());
        if !valid_account(&account) {
            return Err(ApiError::new(Code::InvalidRequest, "the account name is [a-z_][a-z0-9_-]{0,31}"));
        }
        state.next_target += 1;
        let id = format!("t{}", state.next_target);
        let mut public_key = None;
        if kind == TargetKind::Executor {
            let pair = self
                .keys
                .generate(&format!("portulan-{id}"))
                .map_err(|_| ApiError::fault())?;
            let public = normalise_public_key(&pair.public_key)
                .ok_or_else(ApiError::fault)?;
            self.vault.put(&ssh_key_name(&id), &pair.private_key);
            public_key = Some(public);
        }
        let target = TargetRecord {
            id: id.clone(),
            label: body.label,
            kind,
            address: body.address,
            port,
            account,
            public_key,
            modules: BTreeMap::new(),
            grant_values: BTreeMap::new(),
            parameters: BTreeMap::new(),
            host_keys: Vec::new(),
            host_key_history: Vec::new(),
            tls_pin: None,
            credential: None,
            revisions: Revisions::default(),
        };
        state.targets.insert(id.clone(), target);
        self.refresh(state)?;
        let (_, view) = self.target_view(state, entries, &id)?;
        Ok((201, view))
    }

    fn activate(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: ActivateBody = parse(body)?;
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        let manifest = find_module(entries, &body.module)?.clone();
        if !suits(target.kind, &manifest) {
            return Err(ApiError::new(Code::ModuleKindMismatch, "the module does not suit this kind of target"));
        }
        let acknowledging = match target.modules.get(&manifest.name) {
            Some(held) if manifest_report(held) == manifest_report(&manifest) => {
                return Err(ApiError::new(Code::ModuleAlreadyActive, "the module is already active on this target"));
            }
            Some(_) => true,
            None => false,
        };
        let echoed = body
            .touches
            .ok_or_else(|| ApiError::new(Code::TouchesRequired, "activation needs the touches report the user saw"))?;
        let opted = state.methods.get(&manifest.name).cloned().unwrap_or_default();
        if echoed != touches_report(&manifest, &opted) {
            return Err(ApiError::new(Code::TouchesChanged, "the touches report differs from the current one"));
        }
        check_reserved_parameters(&manifest)?;
        let name = manifest.name.clone();
        if let Some(target) = state.targets.get_mut(target_id) {
            target.modules.insert(name.clone(), manifest);
        }
        Self::prune_listening(state, target_id, &name);
        self.refresh(state)?;
        let (_, view) = self.target_view(state, entries, target_id)?;
        Ok((if acknowledging { 200 } else { 201 }, view))
    }

    fn deactivate(&self, state: &mut State, entries: &[Entry], target_id: &str, module: &str) -> R<(u16, Value)> {
        let target = state.targets.get_mut(target_id).ok_or_else(no_target)?;
        if target.modules.remove(module).is_none() {
            return Err(ApiError::new(Code::ModuleNotActive, "the module is not active on this target"));
        }
        Self::prune_listening(state, target_id, module);
        self.refresh(state)?;
        self.target_view(state, entries, target_id)
    }

    // ---- values

    fn set_grant_values(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: GrantBody = parse(body)?;
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Executor {
            return Err(ApiError::new(Code::InvalidRequest, "grant values belong to executor targets"));
        }
        let mut grants = BTreeMap::new();
        for (name, values) in &body.values {
            let declared = declared_parameters(target, name);
            if declared.is_empty() || values.len() > 64 {
                return Err(ApiError::new(Code::ParameterInvalid, "a grant value names a parameter that no active module declares"));
            }
            for value in values {
                if !declared.iter().all(|p| value_ok(p, &Value::String(value.clone()), true)) {
                    return Err(ApiError::new(Code::ParameterInvalid, "a grant value does not match its declared type and pattern"));
                }
            }
            let sorted: BTreeSet<String> = values.iter().cloned().collect();
            if !sorted.is_empty() {
                grants.insert(name.clone(), sorted.into_iter().collect::<Vec<String>>());
            }
        }
        if let Some(target) = state.targets.get_mut(target_id) {
            target.grant_values = grants;
        }
        self.refresh(state)?;
        self.target_view(state, entries, target_id)
    }

    fn set_parameters(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: ParametersBody = parse(body)?;
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        for (name, value) in &body.values {
            let declared = declared_parameters(target, name);
            if declared.is_empty() || !declared.iter().all(|p| value_ok(p, value, false)) {
                return Err(ApiError::new(Code::ParameterInvalid, "a value does not match a parameter an active module declares"));
            }
        }
        if let Some(target) = state.targets.get_mut(target_id) {
            target.parameters = body.values;
        }
        self.target_view(state, entries, target_id)
    }

    // ---- enrolment of the two kinds of target

    fn set_host_keys(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: HostKeysBody = parse(body)?;
        let target = state.targets.get_mut(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Executor {
            return Err(ApiError::new(Code::InvalidRequest, "host keys belong to executor targets"));
        }
        let keys = parse_host_keys(&body.block)
            .ok_or_else(|| ApiError::new(Code::FingerprintInvalid, "the block holds no valid host-key line, or a malformed one"))?;
        if target.host_keys.is_empty() {
            target.host_keys = keys;
        } else if target.host_keys != keys {
            if !body.replace {
                return Err(ApiError::new(Code::PinAlreadySet, "other host keys are pinned: the user must replace them"));
            }
            let old = std::mem::replace(&mut target.host_keys, keys);
            target.host_key_history.push(old);
        }
        self.target_view(state, entries, target_id)
    }

    fn set_credential(&self, state: &mut State, target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: CredentialBody = parse(body)?;
        let target = state.targets.get_mut(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Appliance {
            return Err(ApiError::new(Code::CredentialNotApplicable, "an executor target has no API credential"));
        }
        let modules: Vec<&Manifest> = target.modules.values().collect();
        let Some(header) = appliance_header(&modules)? else {
            return Err(ApiError::new(Code::CredentialInvalid, "no active module declares a credential header"));
        };
        let secret = match (header.form, &body.value, &body.user_id, &body.password) {
            (HeaderForm::Value, Some(value), None, None) if !value.is_empty() && secret_text_ok(value) => {
                json!({ "value": value })
            }
            (HeaderForm::Basic, None, Some(user_id), Some(password))
                if !user_id.is_empty() && !user_id.contains(':') && secret_text_ok(user_id) && secret_text_ok(password) =>
            {
                json!({ "password": password, "user_id": user_id })
            }
            _ => return Err(ApiError::new(Code::CredentialInvalid, "the credential does not have the shape the module's header needs")),
        };
        if let Some(expires_at) = &body.expires_at
            && Moment::parse(expires_at).is_none()
        {
            return Err(ApiError::new(Code::CredentialInvalid, "expires_at is an RFC 3339 timestamp"));
        }
        self.vault.put(&credential_name(target_id), &secret.to_string());
        target.credential = Some(CredentialMeta { form: header.form, expires_at: body.expires_at });
        Ok((204, Value::Null))
    }

    fn set_tls_pin(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: PinBody = parse(body)?;
        let target = state.targets.get_mut(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Appliance {
            return Err(ApiError::new(Code::CredentialNotApplicable, "an executor target has no TLS pin"));
        }
        let pin = normalise_pin(&body.fingerprint)
            .ok_or_else(|| ApiError::new(Code::FingerprintInvalid, "the fingerprint is not a SHA-256 fingerprint"))?;
        target.tls_pin = Some(pin);
        self.refresh(state)?;
        self.target_view(state, entries, target_id)
    }

    // ---- revisions

    fn command_for(&self, target: &TargetRecord, snapshot: &Snapshot) -> R<String> {
        let script = std::fs::read_to_string(&self.cfg.executor_script)
            .map_err(|_| ApiError::fault())?;
        let public_key = target
            .public_key
            .as_deref()
            .ok_or_else(ApiError::fault)?;
        let (writes, removals) = pending_installs(target.revisions.applied.as_ref(), snapshot);
        Ok(enrolment_command(&CommandSpec {
            cfg: &self.cfg,
            target_id: &target.id,
            account: &target.account,
            public_key,
            executor_script: &script,
            policy: &snapshot.policy,
            revision: target.revisions.proposed_revision,
            full: target.revisions.applied.is_none(),
            writes: &writes,
            removals: &removals,
        }))
    }

    fn read_policy(&self, state: &State, target_id: &str) -> R<(u16, Value)> {
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Executor {
            return Err(ApiError::new(Code::NoCommandForAppliance, "an appliance runs no executor: no command is made for it (ADR 0035)"));
        }
        let proposal = self.shell_proposal(target)?;
        let revisions = &target.revisions;
        let pending = revisions.pending();
        let command = if pending { Some(self.command_for(target, &proposal.snapshot)?) } else { None };
        let policy: Value = serde_json::from_str(&proposal.snapshot.policy).unwrap_or(Value::Null);
        Ok((
            200,
            json!({
                "applied_revision": revisions.applied_revision,
                "command": command,
                "command_kind": if !pending { Value::Null } else if revisions.applied.is_none() { json!("enrolment") } else { json!("update") },
                "diff": diff(revisions.applied.as_ref(), &proposal.snapshot),
                "grant_values_missing": proposal.missing,
                "pending": pending,
                "policy": policy,
                "proposed_revision": revisions.proposed_revision,
                "target_id": target.id,
            }),
        ))
    }

    fn confirm_policy(&self, state: &mut State, entries: &[Entry], target_id: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: ConfirmBody = parse(body)?;
        let target = state.targets.get_mut(target_id).ok_or_else(no_target)?;
        if target.kind != TargetKind::Executor {
            return Err(ApiError::new(Code::NoCommandForAppliance, "an appliance runs no executor: there is nothing to confirm (ADR 0035)"));
        }
        target.revisions.confirm(body.revision)?;
        self.target_view(state, entries, target_id)
    }

    fn read_http_policy(&self, state: &State) -> R<(u16, Value)> {
        let snapshot = http_snapshot(self.http_proposal(state)?);
        let revisions = &state.http_executor;
        let policy: Value = serde_json::from_str(&snapshot.policy).unwrap_or(Value::Null);
        Ok((
            200,
            json!({
                "applied_revision": revisions.applied_revision,
                "diff": diff(revisions.applied.as_ref(), &snapshot),
                "path": self.cfg.http_policy_path,
                "pending": revisions.pending(),
                "policy": policy,
                "proposed_revision": revisions.proposed_revision,
            }),
        ))
    }

    /// The core writes the http executor's policy itself (Q4, the maintainer's answer):
    /// a temporary file, then a rename, mode 0644.
    fn write_http_policy(&self, text: &str) -> R<()> {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let fault = |_step: &str| ApiError::fault();
        let dest = PathBuf::from(format!("{}{}", self.cfg.root_prefix, self.cfg.http_policy_path));
        let tmp = PathBuf::from(format!("{}.portulan-new", dest.display()));
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|_| fault("prepared"))?;
        }
        // Whatever sits at the temporary path (a link included) is removed first, and the
        // file is created exclusively, so a link placed there beforehand is never followed.
        match std::fs::remove_file(&tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(fault("written")),
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&tmp)
            .map_err(|_| fault("written"))?;
        file.write_all(text.as_bytes()).map_err(|_| fault("written"))?;
        file.sync_all().map_err(|_| fault("written"))?;
        drop(file);
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)).map_err(|_| fault("written"))?;
        std::fs::rename(&tmp, &dest).map_err(|_| fault("written"))
    }

    fn confirm_http_policy(&self, state: &mut State, body: &[u8]) -> R<(u16, Value)> {
        let body: ConfirmBody = parse(body)?;
        if body.revision != state.http_executor.proposed_revision {
            return Err(ApiError::new(Code::RevisionMismatch, "only the proposed revision can be confirmed"));
        }
        let text = http_snapshot(self.http_proposal(state)?).policy;
        self.write_http_policy(&text)?;
        state.http_executor.confirm(body.revision)?;
        Ok((
            200,
            json!({
                "applied_revision": state.http_executor.applied_revision,
                "path": self.cfg.http_policy_path,
                "pending": false,
            }),
        ))
    }

    // ---- listening (ADR 0041, ADR 0042)

    /// The stored settings of every module but `module`: the listeners a proposal avoids.
    fn taken_by_others(state: &State, module: &str) -> Vec<Taken> {
        state
            .listening
            .iter()
            .filter(|((_, m), _)| m != module)
            .flat_map(|(_, settings)| settings.iter().map(|(t, s)| Taken { transport: t.clone(), bind: s.bind, port: s.port }))
            .collect()
    }

    /// What the receiver last said of one transport of a module on a target.
    fn transport_state(&self, target_id: &str, manifest: &Manifest, transport: &str, stored: &TransportSettings) -> Value {
        let views = self.states.as_ref().map(|s| s.states(target_id, &manifest.name)).unwrap_or_default();
        let mine: Vec<_> = views
            .iter()
            .filter(|v| manifest.collection(&v.collection).is_some_and(|c| transports_of(c).iter().any(|t| t == transport)))
            .collect();
        let listening = if mine.is_empty() || mine.iter().any(|v| v.listening.is_none()) {
            Value::Null
        } else {
            json!(mine.iter().all(|v| v.listening == Some(true)))
        };
        let moment = |m: Option<crate::clock::Moment>| m.map_or(Value::Null, |m| json!(m.to_rfc3339()));
        let since = mine.iter().filter_map(|v| v.since).min();
        let last_record_at = mine.iter().filter_map(|v| v.last_record_at).max();
        let mut refused: BTreeSet<IpAddr> = BTreeSet::new();
        for view in &mine {
            refused.extend(view.refused_senders.iter().copied());
        }
        let refused: Vec<IpAddr> = refused.into_iter().take(16).collect();
        // Loss is detectable per collection (SPEC scope 8): false when any stored transport
        // of a collection that uses this one is udp.
        let loss_detectable = !manifest.collections.iter().filter(|c| c.is_listen()).any(|c| {
            let used = transports_of(c);
            used.iter().any(|t| t == transport) && used.iter().any(|t| t == "udp" && stored.contains_key("udp"))
        });
        json!({
            "in_clear": true,
            "in_force": true,
            "last_record_at": moment(last_record_at),
            "listening": listening,
            "loss_detectable": loss_detectable,
            "refused_senders": addresses(&refused),
            "since": moment(since),
        })
    }

    fn listening_view(&self, state: &State, target_id: &str, module: &str) -> R<Value> {
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        let manifest = target.modules.get(module).ok_or_else(|| ApiError::new(Code::ModuleNotActive, "the module is not active on this target"))?;
        let stored = state.listening.get(&(target_id.to_owned(), module.to_owned()));
        let taken = Self::taken_by_others(state, module);
        let configured = self.cfg.listen_bind.as_deref().and_then(ip_literal);
        let mut transports = serde_json::Map::new();
        for transport in declared_transports(manifest) {
            let entry = match stored.and_then(|s| s.get(&transport)) {
                Some(setting) => {
                    let mut value = self.transport_state(target_id, manifest, &transport, stored.unwrap_or(&TransportSettings::new()));
                    value["bind"] = json!(setting.bind.to_string());
                    value["port"] = json!(setting.port);
                    value["senders"] = json!(addresses(&setting.senders));
                    value
                }
                None => {
                    let proposal = propose(manifest, &transport, configured, &target.address, &taken);
                    json!({
                        "in_force": false,
                        "proposed": {
                            "bind": proposal.bind.map(|b| b.to_string()),
                            "port": proposal.port,
                            "senders": addresses(&proposal.senders),
                        },
                    })
                }
            };
            transports.insert(transport, entry);
        }
        Ok(json!({ "module": module, "target_id": target_id, "transports": transports }))
    }

    fn read_listening(&self, state: &State, target_id: &str, module: &str) -> R<(u16, Value)> {
        Ok((200, self.listening_view(state, target_id, module)?))
    }

    fn set_listening(&self, state: &mut State, target_id: &str, module: &str, body: &[u8]) -> R<(u16, Value)> {
        let body: ListeningBody = parse(body)?;
        let target = state.targets.get(target_id).ok_or_else(no_target)?;
        let manifest = target
            .modules
            .get(module)
            .ok_or_else(|| ApiError::new(Code::ModuleNotActive, "the module is not active on this target"))?;
        let echoed = body
            .listens
            .ok_or_else(|| ApiError::new(Code::TouchesRequired, "a listening setting needs the `listens` part of the touches report the user saw"))?;
        if echoed != json!(manifest.touches.listens) {
            return Err(ApiError::new(Code::TouchesChanged, "the `listens` part of the touches report differs from the current one"));
        }
        let declared = declared_transports(manifest);
        if body.settings.keys().any(|t| !declared.contains(t)) {
            return Err(ApiError::new(Code::ListenNotDeclared, "the module declares no listening on this transport"));
        }
        let given: Vec<(&String, &SettingBody)> = body.settings.iter().filter_map(|(t, s)| s.as_ref().map(|s| (t, s))).collect();
        if given.iter().any(|(_, s)| s.bind.is_none() || s.port.is_none() || s.senders.is_none()) {
            return Err(ApiError::new(Code::SettingIncomplete, "a setting gives bind, port and senders, all of them"));
        }
        let mut parsed: BTreeMap<String, ListenSetting> = BTreeMap::new();
        let mut binds = BTreeMap::new();
        for (transport, s) in &given {
            let bind = s.bind.as_ref().and_then(Value::as_str).and_then(ip_literal);
            let Some(bind) = bind else {
                return Err(ApiError::new(Code::BindInvalid, "the bind address is an IPv4 or IPv6 literal"));
            };
            binds.insert((*transport).clone(), bind);
        }
        let mut ports = BTreeMap::new();
        for (transport, s) in &given {
            let port = s.port.as_ref().and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p >= MIN_PORT);
            let Some(port) = port else {
                return Err(ApiError::new(Code::PortInvalid, "the port is 1024 to 65535"));
            };
            ports.insert((*transport).clone(), port);
        }
        for (transport, s) in &given {
            let list = s.senders.as_ref().and_then(Value::as_array);
            let sender_invalid = || ApiError::new(Code::SenderInvalid, "the senders are one to eight IPv4 or IPv6 literals");
            let Some(list) = list.filter(|l| (1..=MAX_SENDERS).contains(&l.len())) else { return Err(sender_invalid()) };
            let mut senders: BTreeSet<IpAddr> = BTreeSet::new();
            for item in list {
                senders.insert(item.as_str().and_then(ip_literal).ok_or_else(sender_invalid)?);
            }
            parsed.insert(
                (*transport).clone(),
                ListenSetting { bind: binds[*transport], port: ports[*transport], senders: senders.into_iter().collect() },
            );
        }
        let key = (target_id.to_owned(), module.to_owned());
        for (other, settings) in &state.listening {
            for (transport, new) in &parsed {
                if let Some(held) = settings.get(transport)
                    && other.1 != module
                    && held.bind == new.bind
                    && held.port == new.port
                {
                    return Err(ApiError::new(
                        Code::ListenerConflict,
                        "another module listens on this transport, address and port: each would receive the other's messages",
                    ));
                }
            }
        }
        for (other, settings) in &state.listening {
            if other.0 == target_id {
                continue;
            }
            let taken: BTreeSet<IpAddr> = settings.values().flat_map(|s| s.senders.iter().copied()).collect();
            if parsed.values().any(|new| new.senders.iter().any(|a| taken.contains(a))) {
                return Err(ApiError::new(
                    Code::SenderConflict,
                    "a sender address is already stored for another target, on any listener: the receiver names a sender by its address alone, so one address cannot stand for two targets",
                ));
            }
        }
        let mut settings = state.listening.get(&key).cloned().unwrap_or_default();
        for (transport, setting) in &body.settings {
            match parsed.remove(transport) {
                Some(new) if setting.is_some() => {
                    settings.insert(transport.clone(), new);
                }
                _ => {
                    settings.remove(transport);
                }
            }
        }
        if settings.is_empty() {
            state.listening.remove(&key);
        } else {
            state.listening.insert(key, settings);
        }
        self.refresh(state)?;
        Ok((200, self.listening_view(state, target_id, module)?))
    }

    fn read_receiver_policy(&self, state: &State) -> (u16, Value) {
        let policy = receiver_policy_of(state);
        let parsed: Value = serde_json::from_str(&policy.text).unwrap_or(Value::Null);
        (
            200,
            json!({
                "capabilities": policy.capabilities,
                "listeners": policy.listeners,
                "path": self.cfg.receiver_policy_path,
                "policy": parsed,
                "revision": state.receiver.revision,
                "senders": policy.senders,
            }),
        )
    }
}
