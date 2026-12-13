//! The scheduler (Q9, Q10): for every enabled source of a loaded, active module it runs
//! each collection that is not `request_only`, at its interval. It runs against a clock
//! that the caller injects. Its rules: no overlap per source x collection, a missed tick is
//! not queued, a global cap of concurrent sessions, and no backoff (the next tick is the
//! retry).

use super::execute::{Deadlines, RunResult, RunSetup, execute};
use super::listen::{DEFAULT_LISTEN_INTERVAL_SECS, ListenRun, ListenSetup, execute_listen};
use super::source::{CredentialProvider, LauncherFactory, ModuleRegistry, NewSource, SourceId, SourceRecord};
use crate::availability::{ModuleAvailability, RunOutcome};
use crate::clock::{Clock, Moment, VirtualClock};
use crate::module::Module;
use crate::module::manifest::{Collection, parse_span};
use crate::module::run::{Parameters, check_parameters};
use crate::store::{EventMarkers, PurgeRecord, Result, Store, StoreError};
use crate::stream::{ListeningSettings, NoListening};
use crate::stream::settings::transports_of;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

/// The interval of a collection that declares none and has no override (Q9): 15 minutes.
pub const DEFAULT_INTERVAL_SECS: u64 = 15 * 60;

/// A line of the core's log. Nothing that a credential reached is ever given to it.
pub type Logger = Arc<dyn Fn(&str) + Send + Sync>;

/// The scheduler's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchedulerConfig {
    /// The most sessions open at once (Q10): 8.
    pub max_sessions: usize,
    pub deadlines: Deadlines,
}

impl Default for SchedulerConfig {
    fn default() -> SchedulerConfig {
        SchedulerConfig { max_sessions: 8, deadlines: Deadlines::default() }
    }
}

struct Slot {
    /// The origin of the ticks: when the source was last enabled.
    enabled_at: Moment,
    next_due: Moment,
    in_flight: bool,
}

#[derive(Default)]
struct State {
    slots: HashMap<(SourceId, String), Slot>,
    running: usize,
}

/// The first tick of the grid `anchor + k x interval` that is after `now`.
fn grid_after(anchor: Moment, interval_secs: u64, now: Moment) -> Moment {
    let step = i64::try_from(interval_secs.saturating_mul(1000)).unwrap_or(i64::MAX).max(1);
    let elapsed = (now.millis() - anchor.millis()).max(0);
    Moment::from_millis(anchor.millis() + (elapsed / step + 1) * step)
}

/// How often the events older than their keeping period are purged.
const PURGE_EVERY: Duration = Duration::from_secs(3600);

/// The interval of a collection for a source: the source's override, else the
/// manifest's, else the default (10 seconds for a collection that listens).
pub fn interval_secs(source: &SourceRecord, collection: &Collection) -> u64 {
    let default = if collection.is_listen() { DEFAULT_LISTEN_INTERVAL_SECS } else { DEFAULT_INTERVAL_SECS };
    source
        .intervals
        .get(&collection.name)
        .copied()
        .or_else(|| collection.interval.as_deref().and_then(parse_span))
        .unwrap_or(default)
}

/// Runs the collections of the sources in the store.
pub struct Scheduler {
    store: Arc<Store>,
    clock: Arc<dyn Clock>,
    registry: Mutex<ModuleRegistry>,
    launchers: Arc<dyn LauncherFactory>,
    credentials: Arc<dyn CredentialProvider>,
    config: SchedulerConfig,
    log: Logger,
    state: Mutex<State>,
    cancel: Arc<AtomicBool>,
    workers: Mutex<Vec<JoinHandle<()>>>,
    listening: Arc<dyn ListeningSettings>,
    next_purge: Mutex<Option<Moment>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Ends a run's bookkeeping even when the worker panics.
struct Done {
    scheduler: Arc<Scheduler>,
    key: (SourceId, String),
    interval: u64,
}

impl Drop for Done {
    fn drop(&mut self) {
        let now = self.scheduler.clock.now();
        {
            let mut state = lock(&self.scheduler.state);
            state.running = state.running.saturating_sub(1);
            if let Some(slot) = state.slots.get_mut(&self.key) {
                slot.in_flight = false;
                // The ticks that fell during the run are dropped, not queued.
                if slot.next_due <= now {
                    slot.next_due = grid_after(slot.enabled_at, self.interval, now);
                }
            }
        }
        self.scheduler.clock.worker_finished();
    }
}

impl Scheduler {
    /// A scheduler over a store, a registry of modules, and what it needs to reach the
    /// executors. The log goes nowhere until [`Scheduler::with_logger`] sets it.
    pub fn new(
        store: Arc<Store>,
        clock: Arc<dyn Clock>,
        registry: ModuleRegistry,
        launchers: Arc<dyn LauncherFactory>,
        credentials: Arc<dyn CredentialProvider>,
        config: SchedulerConfig,
    ) -> Scheduler {
        Scheduler {
            store,
            clock,
            registry: Mutex::new(registry),
            launchers,
            credentials,
            config,
            log: Arc::new(|_| {}),
            state: Mutex::new(State::default()),
            cancel: Arc::new(AtomicBool::new(false)),
            workers: Mutex::new(Vec::new()),
            listening: Arc::new(NoListening),
            next_purge: Mutex::new(None),
        }
    }

    /// Sets where the listening settings come from. Without it, nothing listens: a `listen`
    /// collection is `disabled` with the code `listening_not_enabled`.
    pub fn with_listening(mut self, listening: Arc<dyn ListeningSettings>) -> Scheduler {
        self.listening = listening;
        self
    }

    /// Sets the log sink.
    pub fn with_logger(mut self, log: Logger) -> Scheduler {
        self.log = log;
        self
    }

    /// The store the scheduler writes to.
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// Activates or deactivates a module. A deactivated module opens no session. False
    /// when the registry holds no such module.
    pub fn set_module_active(&self, name: &str, active: bool) -> bool {
        lock(&self.registry).set_active(name, active)
    }

    /// The availability of a module: its listing, its activation and the worst display state
    /// of its sources (ADR 0002).
    pub fn module_availability(&self, name: &str) -> Result<Option<ModuleAvailability>> {
        let registry = lock(&self.registry).clone();
        self.store.module_availability(&registry, name, self.clock.now())
    }

    fn loaded(&self, module: &str) -> Result<Arc<Module>> {
        lock(&self.registry).loaded(module).ok_or(StoreError::UnknownModule)
    }

    /// Creates a source. The parameters and the interval overrides are checked first:
    /// `parameters_invalid`, `interval_invalid`.
    pub fn add_source(&self, new: &NewSource) -> Result<SourceId> {
        let module = self.loaded(&new.module)?;
        for (collection, params) in &new.parameters {
            check_for(&module, collection, params)?;
        }
        self.store.create_source(new, self.clock.now())
    }

    /// Enables or disables a source. Enabling schedules it again from the current instant.
    pub fn set_enabled(&self, source: SourceId, enabled: bool) -> Result<()> {
        self.store.set_enabled(source, enabled, self.clock.now())
    }

    /// Sets the interval of a source's collection, within the bounds of the manifest's
    /// grammar. Anything else gives `interval_invalid` and the value in force stays.
    pub fn set_interval(&self, source: SourceId, collection: &str, text: &str) -> Result<()> {
        self.store.set_interval(source, collection, text)
    }

    /// Stores the parameter values of a source's collection, after checking them against
    /// the collection's declaration (`parameters_invalid`).
    pub fn set_parameters(&self, source: SourceId, collection: &str, params: &Parameters) -> Result<()> {
        let record = self.store.source(source)?.ok_or(StoreError::NoSuchSource)?;
        let module = self.loaded(&record.module)?;
        check_for(&module, collection, params)?;
        self.store.set_parameters(source, collection, params)
    }

    /// Starts every run that is due now, as far as the cap allows, and returns how many it
    /// started.
    pub fn tick(self: &Arc<Self>) -> usize {
        if self.cancel.load(Ordering::SeqCst) {
            return 0;
        }
        let now = self.clock.now();
        self.purge_if_due(now);
        let sources = match self.store.sources() {
            Ok(sources) => sources,
            Err(e) => {
                (self.log)(&format!("scheduler: cannot read the sources: {e}"));
                return 0;
            }
        };
        let registry = lock(&self.registry).clone();
        let mut state = lock(&self.state);
        let mut idle: Vec<(SourceRecord, String)> = Vec::new();
        let mut due: Vec<(Moment, SourceId, String, SourceRecord, Arc<Module>)> = Vec::new();
        for source in &sources {
            if !source.enabled {
                continue;
            }
            let Some(module) = registry.runnable(&source.module) else { continue };
            for collection in module.manifest.collections.iter().filter(|c| !c.request_only) {
                let slot = state
                    .slots
                    .entry((source.id, collection.name.clone()))
                    .or_insert(Slot { enabled_at: source.enabled_at, next_due: source.enabled_at, in_flight: false });
                if slot.enabled_at != source.enabled_at {
                    slot.enabled_at = source.enabled_at;
                    slot.next_due = source.enabled_at;
                }
                if !slot.in_flight && slot.next_due <= now && collection.is_listen() && !self.is_confirmed(source, collection) {
                    // Nothing listens until the user has confirmed a setting: no run, no
                    // session, and the collection says why.
                    slot.next_due = grid_after(slot.enabled_at, interval_secs(source, collection), now);
                    idle.push((source.clone(), collection.name.clone()));
                    continue;
                }
                if !slot.in_flight && slot.next_due <= now {
                    due.push((slot.next_due, source.id, collection.name.clone(), source.clone(), module.clone()));
                }
            }
        }
        due.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        let mut starts = Vec::new();
        for (_, id, name, source, module) in due {
            if state.running >= self.config.max_sessions {
                break;
            }
            let Some(collection) = module.manifest.collection(&name) else { continue };
            let interval = interval_secs(&source, collection);
            let key = (id, name.clone());
            if let Some(slot) = state.slots.get_mut(&key) {
                slot.in_flight = true;
                slot.next_due = grid_after(slot.enabled_at, interval, now);
            }
            state.running += 1;
            starts.push((Done { scheduler: self.clone(), key, interval }, source, module, name));
        }
        drop(state);
        for (source, name) in idle {
            if let Err(e) = self.store.mark_not_listening(&source, &name, now) {
                (self.log)(&format!("scheduler: source={} collection={name}: cannot record that nothing listens: {e}", source.id));
            }
        }
        let started = starts.len();
        for (done, source, module, name) in starts {
            self.spawn(done, source, module, name);
        }
        lock(&self.workers).retain(|h| !h.is_finished());
        started
    }

    fn spawn(self: &Arc<Self>, done: Done, source: SourceRecord, module: Arc<Module>, collection: String) {
        self.clock.worker_started();
        let me = self.clone();
        let built = std::thread::Builder::new().name("portulan-run".to_owned()).spawn(move || {
            let _done = done;
            me.work(source, module, collection);
        });
        match built {
            Ok(handle) => lock(&self.workers).push(handle),
            Err(e) => {
                // The closure, and the `Done` it holds, was dropped: the bookkeeping is undone.
                (self.log)(&format!("scheduler: cannot start a run: {e}"));
            }
        }
    }

    /// Whether the user confirmed a setting for one of the transports of a collection that
    /// listens.
    fn is_confirmed(&self, source: &SourceRecord, collection: &Collection) -> bool {
        let settings = self.listening.settings(&source.target, &source.module);
        transports_of(collection).iter().any(|t| settings.contains_key(t))
    }

    /// Deletes the events older than their keeping period, once an hour.
    fn purge_if_due(&self, now: Moment) {
        {
            let mut next = lock(&self.next_purge);
            if next.is_some_and(|t| t > now) {
                return;
            }
            *next = Some(now.plus(PURGE_EVERY));
        }
        if let Err(e) = self.purge_events() {
            (self.log)(&format!("scheduler: the purge of events failed: {e}"));
        }
    }

    /// Deletes the events older than the keeping period of their dataset now: the user's
    /// override, else the module's `keep_for`, else 7 days.
    pub fn purge_events(&self) -> Result<Vec<PurgeRecord>> {
        let registry = lock(&self.registry).clone();
        let keep = |module: &str, collection: &str, dataset: &str| -> Option<u64> {
            let module = registry.loaded(module)?;
            let declared = module.manifest.declaration_of(module.manifest.collection(collection)?);
            declared.events.iter().find(|(name, _)| name.as_str() == dataset).and_then(|(_, marker)| marker.keep_for)
        };
        self.store.purge_events(&keep, self.clock.now())
    }

    /// Overrides the keeping period of an event dataset for one source (1 hour to 400
    /// days): `keep_for_invalid` for anything else.
    pub fn set_keep_for(&self, source: SourceId, dataset: &str, text: &str) -> Result<()> {
        self.store.set_keep_for(source, dataset, text)
    }

    fn work_listen(&self, source: SourceRecord, module: Arc<Module>, collection: String) {
        let run = match self.launchers.receiver() {
            Ok(receiver) => execute_listen(&ListenSetup {
                module,
                source: source.clone(),
                collection: collection.clone(),
                receiver,
                host: self.launchers.launcher(&source).ok(),
                credentials: self.credentials.clone(),
                clock: self.clock.clone(),
                deadlines: self.config.deadlines,
                cancel: self.cancel.clone(),
                store: self.store.clone(),
                settings: self.listening.settings(&source.target, &source.module),
            }),
            Err(_) => ListenRun { result: RunResult::failed(RunOutcome::LaunchFailed, self.clock.now()), listening: None },
        };
        let result = run.result;
        if result.cancelled {
            return;
        }
        (self.log)(&format!(
            "run: source={} collection={} outcome={} code={} status={}",
            source.id,
            collection,
            result.outcome,
            result.code.as_deref().unwrap_or("-"),
            result.status
        ));
        if let Err(e) = self.store.record_listen_run(&source, &collection, &result, run.listening.as_ref()) {
            (self.log)(&format!("run: source={} collection={}: the run could not be recorded: {e}", source.id, collection));
        }
    }

    fn work(&self, source: SourceRecord, module: Arc<Module>, collection: String) {
        let events: EventMarkers =
            module.manifest.collection(&collection).map(|c| module.manifest.declaration_of(c).events).unwrap_or_default();
        if module.manifest.collection(&collection).is_some_and(Collection::is_listen) {
            return self.work_listen(source, module, collection);
        }
        let result = match self.launchers.launcher(&source) {
            Ok(launcher) => execute(&RunSetup {
                module,
                source: source.clone(),
                collection: collection.clone(),
                launcher,
                credentials: self.credentials.clone(),
                clock: self.clock.clone(),
                deadlines: self.config.deadlines,
                cancel: self.cancel.clone(),
            }),
            Err(_) => RunResult::failed(RunOutcome::LaunchFailed, self.clock.now()),
        };
        if result.cancelled {
            return;
        }
        // The log names the source, the collection, the outcome and the code: never a
        // credential, and never text from an answer.
        (self.log)(&format!(
            "run: source={} collection={} outcome={} code={} status={}",
            source.id,
            collection,
            result.outcome,
            result.code.as_deref().unwrap_or("-"),
            result.status
        ));
        if let Err(e) = self.store.record_run_with(&source, &collection, &result, &events) {
            (self.log)(&format!("run: source={} collection={}: the run could not be recorded: {e}", source.id, collection));
        }
    }

    /// The first instant after `now` at which an idle collection is due.
    pub fn next_due_after(&self, now: Moment) -> Option<Moment> {
        let purge = (*lock(&self.next_purge)).filter(|t| *t > now);
        let slots = lock(&self.state).slots.values().filter(|s| !s.in_flight && s.next_due > now).map(|s| s.next_due).min();
        [slots, purge].into_iter().flatten().min()
    }

    /// Stops the scheduler: no new run starts, runs in flight end, and every session and
    /// child process is closed.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        let handles: Vec<JoinHandle<()>> = lock(&self.workers).drain(..).collect();
        for handle in handles {
            let _ = handle.join();
        }
    }

    /// Starts the driver on the real clock: it ticks until [`Driver::stop`].
    pub fn start(self: &Arc<Self>) -> std::io::Result<Driver> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let me = self.clone();
        let handle = std::thread::Builder::new().name("portulan-scheduler".to_owned()).spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                me.tick();
                std::thread::sleep(Duration::from_millis(50));
            }
        })?;
        Ok(Driver { stop, handle: Some(handle), scheduler: self.clone() })
    }
}

/// The real-clock driver of a scheduler.
pub struct Driver {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    scheduler: Arc<Scheduler>,
}

impl Driver {
    /// Stops the driver and the scheduler, and waits for the runs in flight.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        self.scheduler.stop();
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn check_for(module: &Module, collection: &str, params: &Parameters) -> Result<()> {
    let declared = module.manifest.collection(collection).ok_or(StoreError::UnknownCollection)?;
    check_parameters(&declared.parameters, params).map_err(|_| StoreError::ParametersInvalid)
}

/// Drives a scheduler on a virtual clock up to `target`, both ends included: every run
/// that is due at an instant up to `target` has started, and every run that ends by then
/// has ended, when it returns. The result does not depend on thread timing.
pub fn drive_virtual(scheduler: &Arc<Scheduler>, clock: &VirtualClock, target: Moment) {
    loop {
        clock.settle();
        if scheduler.tick() > 0 {
            continue;
        }
        let now = clock.now();
        let wake = [clock.next_wake(), scheduler.next_due_after(now)].into_iter().flatten().min();
        match wake {
            Some(t) if t <= target => clock.set_now(t),
            _ if now < target => clock.set_now(target),
            _ => break,
        }
    }
}
