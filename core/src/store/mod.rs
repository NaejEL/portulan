//! The core's PostgreSQL store (ADR 0013): sources, the history of runs, the availability of
//! each source, entities with the identifiers that merge them, measures as a time series,
//! and the latest observation of everything else. The store knows no name that a module
//! declares: those are rows, never tables, columns or SQL text.

mod read;
mod stream;
mod write;

pub use read::{
    CollectionAvailability, EntityView, IdentifierView, LinkView, ObservationView, RunRow, SeriesPoint,
    SourceAvailability,
};
pub use stream::{
    BatchWrite, DEFAULT_KEEP_SECS, EventCursor, EventPage, EventQuery, EventRow, Gap, GapReason, ListenerInForce,
    ListeningRecord, PurgeRecord, StateUpdate, StreamCursor, StreamStateView, storage_failure,
};
pub use write::EventMarkers;
use crate::availability::CoreCode;
use crate::clock::Moment;
use crate::collect::source::{LauncherSpec, NewSource, SourceId, SourceRecord};
use crate::module::manifest::parse_span;
use crate::module::run::{Parameters, parameters_from_json, parameters_to_json};
use postgres::{Client, NoTls, Transaction};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Mutex, MutexGuard};

/// The number an entity is stored under. It is assigned by the core.
pub type EntityId = i64;

/// The schema used when none is named.
pub const DEFAULT_SCHEMA: &str = "portulan";

/// The migrations, in file-name order. Each is a file of `core/migrations/`; a test checks
/// that this list names every file of the folder.
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_initial.sql", include_str!("../../migrations/0001_initial.sql")),
    ("0002_events_and_streams.sql", include_str!("../../migrations/0002_events_and_streams.sql")),
];

/// Why a store call failed.
#[derive(Debug)]
pub enum StoreError {
    /// The database refused or could not be reached. The text is the driver's.
    Db(String),
    /// The database was written by a newer version of the core.
    SchemaTooNew { found: i32, known: i32 },
    /// An interval override outside the grammar or the bounds.
    IntervalInvalid,
    /// A parameter value that the collection's declaration refuses.
    ParametersInvalid,
    /// No such source.
    NoSuchSource,
    /// The registry holds no loaded module of that name.
    UnknownModule,
    /// The module declares no collection of that name.
    UnknownCollection,
    /// No such entity.
    NoSuchEntity,
    /// The request cannot be done: two entities of different types, or one already merged.
    Conflict(&'static str),
    /// A stored value that cannot be read back.
    Corrupt(&'static str),
    /// The schema name is not `[a-z_][a-z0-9_]*`.
    BadSchemaName,
    /// The source's target name is not `[A-Za-z0-9._-]{1,64}`, the form that the `http`
    /// executor's policy gives a target (EH-2).
    TargetInvalid,
    /// A keeping period outside the grammar or the bounds (1 hour to 400 days).
    KeepForInvalid,
}

/// The code of a refused target name.
pub const TARGET_INVALID: &str = "target_invalid";

/// Whether a target name is `[A-Za-z0-9._-]{1,64}`.
pub fn valid_target_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

impl StoreError {
    /// The code of the core's list, when the error has one.
    pub fn code(&self) -> Option<CoreCode> {
        match self {
            StoreError::SchemaTooNew { .. } => Some(CoreCode::SchemaTooNew),
            StoreError::IntervalInvalid => Some(CoreCode::IntervalInvalid),
            StoreError::ParametersInvalid => Some(CoreCode::ParametersInvalid),
            _ => None,
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Db(e) => write!(f, "database error: {e}"),
            StoreError::SchemaTooNew { found, known } => {
                write!(f, "{}: the database is at schema version {found}, this core knows {known}", CoreCode::SchemaTooNew)
            }
            StoreError::IntervalInvalid => f.write_str(CoreCode::IntervalInvalid.as_str()),
            StoreError::ParametersInvalid => f.write_str(CoreCode::ParametersInvalid.as_str()),
            StoreError::NoSuchSource => f.write_str("no such source"),
            StoreError::UnknownModule => f.write_str("no loaded module of that name"),
            StoreError::UnknownCollection => f.write_str("the module declares no collection of that name"),
            StoreError::NoSuchEntity => f.write_str("no such entity"),
            StoreError::Conflict(why) => write!(f, "conflict: {why}"),
            StoreError::Corrupt(what) => write!(f, "corrupt stored value: {what}"),
            StoreError::BadSchemaName => f.write_str("the schema name must match [a-z_][a-z0-9_]*"),
            StoreError::TargetInvalid => write!(f, "{TARGET_INVALID}: the target name must match [A-Za-z0-9._-]{{1,64}}"),
            StoreError::KeepForInvalid => f.write_str("keep_for_invalid: the keeping period must be from 1h to 400d, as <n>h or <n>d"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<postgres::Error> for StoreError {
    fn from(e: postgres::Error) -> StoreError {
        // The server's message, not the driver's wrapper, so that the cause is readable.
        match e.as_db_error() {
            Some(db) => StoreError::Db(db.message().to_owned()),
            None => StoreError::Db(e.to_string()),
        }
    }
}

/// The result of a store call.
pub type Result<T> = std::result::Result<T, StoreError>;

/// The store, opened from a connection string.
pub struct Store {
    client: Mutex<Client>,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Store")
    }
}

fn valid_schema(name: &str) -> bool {
    let mut bytes = name.bytes();
    !name.is_empty()
        && name.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

/// The version recorded by a migration file name: the digits before the first `_`.
fn version_of(file: &str) -> i32 {
    file.split('_').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

impl Store {
    /// Opens the store in the default schema and applies the migrations.
    pub fn open(connection: &str) -> Result<Store> {
        Store::open_in_schema(connection, DEFAULT_SCHEMA)
    }

    /// Opens the store in a named schema of the database.
    pub fn open_in_schema(connection: &str, schema: &str) -> Result<Store> {
        if !valid_schema(schema) {
            return Err(StoreError::BadSchemaName);
        }
        let mut client = Client::connect(connection, NoTls)?;
        client.batch_execute(&format!("CREATE SCHEMA IF NOT EXISTS \"{schema}\"; SET search_path TO \"{schema}\";"))?;
        client.batch_execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (\
               version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at BIGINT NOT NULL)",
        )?;
        let known = MIGRATIONS.iter().map(|(file, _)| version_of(file)).max().unwrap_or(0);
        let found: i32 = client.query_one("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", &[])?.get(0);
        if found > known {
            return Err(StoreError::SchemaTooNew { found, known });
        }
        let mut tx = client.transaction()?;
        for (file, sql) in MIGRATIONS {
            let version = version_of(file);
            let applied = tx.query_opt("SELECT 1 FROM schema_migrations WHERE version = $1", &[&version])?.is_some();
            if !applied {
                tx.batch_execute(sql)?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES ($1, $2, 0)",
                    &[&version, file],
                )?;
            }
        }
        tx.commit()?;
        Ok(Store { client: Mutex::new(client) })
    }

    fn client(&self) -> MutexGuard<'_, Client> {
        self.client.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Runs `work` in one transaction: it commits when `work` returns `Ok`.
    fn transaction<T>(&self, work: impl FnOnce(&mut Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut client = self.client();
        let mut tx = client.transaction()?;
        let value = work(&mut tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// The version string of the server (`SELECT version()`).
    pub fn server_version(&self) -> Result<String> {
        Ok(self.client().query_one("SELECT version()", &[])?.get(0))
    }

    /// The highest migration version recorded in the database.
    pub fn schema_version(&self) -> Result<i32> {
        Ok(self.client().query_one("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", &[])?.get(0))
    }

    // ---- sources ----

    /// Creates a source. The target name is checked (`target_invalid`), and so are the
    /// interval overrides (`interval_invalid`). A source that
    /// is created enabled has its first run at `now`.
    pub fn create_source(&self, new: &NewSource, now: Moment) -> Result<SourceId> {
        if !valid_target_name(&new.target) {
            return Err(StoreError::TargetInvalid);
        }
        let mut intervals = BTreeMap::new();
        for (collection, text) in &new.intervals {
            intervals.insert(collection.clone(), parse_span(text).ok_or(StoreError::IntervalInvalid)?);
        }
        let launcher = serde_json::to_string(&new.launcher).map_err(|_| StoreError::Corrupt("launcher"))?;
        self.transaction(|tx| {
            let row = tx.query_one(
                "INSERT INTO sources (module, target, address, base_url, launcher, enabled, enabled_at, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $7) RETURNING id",
                &[&new.module, &new.target, &new.address, &new.base_url, &launcher, &new.enabled, &now.millis()],
            )?;
            let id: SourceId = row.get(0);
            for (collection, params) in &new.parameters {
                put_parameters(tx, id, collection, params)?;
            }
            for (collection, seconds) in &intervals {
                put_interval(tx, id, collection, *seconds)?;
            }
            Ok(id)
        })
    }

    /// Enables or disables a source. Enabling restarts its schedule at `now`.
    pub fn set_enabled(&self, id: SourceId, enabled: bool, now: Moment) -> Result<()> {
        let changed = if enabled {
            self.client().execute(
                "UPDATE sources SET enabled = TRUE, enabled_at = CASE WHEN enabled THEN enabled_at ELSE $2 END WHERE id = $1",
                &[&id, &now.millis()],
            )?
        } else {
            self.client().execute("UPDATE sources SET enabled = FALSE WHERE id = $1", &[&id])?
        };
        if changed == 0 { Err(StoreError::NoSuchSource) } else { Ok(()) }
    }

    /// Sets the interval of one collection of a source, in the manifest's grammar and
    /// within its bounds. Anything else is refused with `interval_invalid` and the value in
    /// force stays.
    pub fn set_interval(&self, id: SourceId, collection: &str, text: &str) -> Result<()> {
        let seconds = parse_span(text).ok_or(StoreError::IntervalInvalid)?;
        self.transaction(|tx| {
            ensure_source(tx, id)?;
            put_interval(tx, id, collection, seconds)
        })
    }

    /// Removes the override of a collection: the manifest's value applies again.
    pub fn clear_interval(&self, id: SourceId, collection: &str) -> Result<()> {
        self.client().execute("delete from source_intervals WHERE source_id = $1 AND collection = $2", &[&id, &collection])?;
        Ok(())
    }

    /// Stores the parameter values of one collection of a source. The caller has checked
    /// them against the collection's declaration.
    pub fn set_parameters(&self, id: SourceId, collection: &str, params: &Parameters) -> Result<()> {
        self.transaction(|tx| {
            ensure_source(tx, id)?;
            put_parameters(tx, id, collection, params)
        })
    }

    /// One source.
    pub fn source(&self, id: SourceId) -> Result<Option<SourceRecord>> {
        Ok(self.sources()?.into_iter().find(|s| s.id == id))
    }

    /// Every source, in order of creation.
    pub fn sources(&self) -> Result<Vec<SourceRecord>> {
        let mut client = self.client();
        let rows = client.query(
            "SELECT id, module, target, address, base_url, launcher, enabled, enabled_at FROM sources ORDER BY id",
            &[],
        )?;
        let mut sources = Vec::new();
        for row in rows {
            let launcher: String = row.get(5);
            let launcher: LauncherSpec = serde_json::from_str(&launcher).map_err(|_| StoreError::Corrupt("launcher"))?;
            sources.push(SourceRecord {
                id: row.get(0),
                module: row.get(1),
                target: row.get(2),
                address: row.get(3),
                base_url: row.get(4),
                launcher,
                enabled: row.get(6),
                enabled_at: Moment::from_millis(row.get(7)),
                parameters: BTreeMap::new(),
                intervals: BTreeMap::new(),
            });
        }
        let by_id: BTreeMap<SourceId, usize> = sources.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        for row in client.query("SELECT source_id, collection, params FROM source_parameters", &[])? {
            let (id, collection, text): (SourceId, String, String) = (row.get(0), row.get(1), row.get(2));
            let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| StoreError::Corrupt("parameters"))?;
            let params = parameters_from_json(&value).map_err(|_| StoreError::Corrupt("parameters"))?;
            if let Some(i) = by_id.get(&id) {
                sources[*i].parameters.insert(collection, params);
            }
        }
        for row in client.query("SELECT source_id, collection, seconds FROM source_intervals", &[])? {
            let (id, collection, seconds): (SourceId, String, i64) = (row.get(0), row.get(1), row.get(2));
            if let (Some(i), Ok(seconds)) = (by_id.get(&id), u64::try_from(seconds)) {
                sources[*i].intervals.insert(collection, seconds);
            }
        }
        Ok(sources)
    }
}

fn ensure_source(tx: &mut Transaction<'_>, id: SourceId) -> Result<()> {
    if tx.query_opt("SELECT 1 FROM sources WHERE id = $1", &[&id])?.is_some() {
        Ok(())
    } else {
        Err(StoreError::NoSuchSource)
    }
}

fn put_interval(tx: &mut Transaction<'_>, id: SourceId, collection: &str, seconds: u64) -> Result<()> {
    let seconds = i64::try_from(seconds).map_err(|_| StoreError::IntervalInvalid)?;
    tx.execute(
        "INSERT INTO source_intervals (source_id, collection, seconds) VALUES ($1, $2, $3) \
         ON CONFLICT (source_id, collection) DO UPDATE SET seconds = EXCLUDED.seconds",
        &[&id, &collection, &seconds],
    )?;
    Ok(())
}

fn put_parameters(tx: &mut Transaction<'_>, id: SourceId, collection: &str, params: &Parameters) -> Result<()> {
    let text = parameters_to_json(params).to_string();
    tx.execute(
        "INSERT INTO source_parameters (source_id, collection, params) VALUES ($1, $2, $3) \
         ON CONFLICT (source_id, collection) DO UPDATE SET params = EXCLUDED.params",
        &[&id, &collection, &text],
    )?;
    Ok(())
}
