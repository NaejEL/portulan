//! Writing a run: the history and the availability always, the data only for a successful
//! run (a failed run never removes or replaces data), and the merging of entities
//! (ADR 0006, ADR 0019).

use super::{EntityId, Result, Store, StoreError};
use crate::availability::RunOutcome;
use crate::clock::Moment;
use crate::collect::execute::RunResult;
use crate::collect::source::{SourceRecord, TARGET_ADMIN_KEY, TARGET_KEY};
use crate::declaration::EventMarker;
use crate::entity::{Coverage, Entity, EntityType, Identifier, Record, Strength};
use crate::names::{Ident, Name};
use crate::output::CollectorOutput;
use crate::text::{Provenance, UntrustedText};
use crate::unit::to_canonical;
use crate::value::TypedValue;
use postgres::Transaction;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

pub(super) fn kind_str(kind: EntityType) -> &'static str {
    match kind {
        EntityType::Equipment => "equipment",
        EntityType::Guest => "guest",
        EntityType::Service => "service",
        EntityType::Network => "network",
    }
}

pub(super) fn kind_parse(text: &str) -> Option<EntityType> {
    EntityType::ALL.into_iter().find(|k| kind_str(*k) == text)
}

pub(super) fn coverage_str(coverage: Coverage) -> &'static str {
    match coverage {
        Coverage::Declared => "declared",
        Coverage::SeenFromOutside => "seen_from_outside",
        Coverage::ModuleInRead => "module_in_read",
        Coverage::ModuleWithRoles => "module_with_roles",
    }
}

pub(super) fn coverage_parse(text: &str) -> Option<Coverage> {
    Coverage::ALL.into_iter().find(|c| coverage_str(*c) == text)
}

/// A text as a JSON string: the form in which identifier values, components and names are
/// stored and compared, so that any text is stored as it is.
pub(super) fn quote(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

pub(super) fn unquote(text: &str) -> Option<String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::String(s)) => Some(s),
        _ => None,
    }
}

/// The key of a series component: empty for a measure with none.
pub(super) fn component_key(component: Option<&str>) -> String {
    component.map(quote).unwrap_or_default()
}

fn special_key(entity: &Entity) -> Option<&str> {
    match (entity.kind, entity.key.as_ref().map(|k| k.as_str())) {
        (EntityType::Equipment, Some(TARGET_KEY)) => Some(TARGET_KEY),
        (EntityType::Service, Some(TARGET_ADMIN_KEY)) => Some(TARGET_ADMIN_KEY),
        _ => None,
    }
}

/// The entity as it is stored: measures and quantities in canonical units (ADR 0028), and
/// the address the core adds to the source's `target` equipment (ADR 0040).
fn prepare(entity: &Entity, source: &SourceRecord, output: &CollectorOutput) -> (Entity, Option<Identifier>) {
    let mut e = entity.clone();
    for m in &mut e.measures {
        let (value, unit) = to_canonical(m.value, m.unit);
        m.value = value;
        m.unit = unit;
    }
    for record in &mut e.records {
        for value in record.fields.values_mut() {
            if let TypedValue::Quantity { value, unit } = value {
                let (v, u) = to_canonical(*value, *unit);
                *value = v;
                *unit = u;
            }
        }
    }
    let mut added = None;
    if e.kind == EntityType::Equipment
        && e.key.as_ref().map(|k| k.as_str()) == Some(TARGET_KEY)
        && let Some(address) = &source.address
    {
        let scheme = if address.parse::<IpAddr>().is_ok() { "ip_address" } else { "hostname" };
        if let Ok(scheme) = Ident::new(scheme) {
            let identifier = Identifier {
                scheme,
                value: UntrustedText {
                    untrusted_text: address.clone(),
                    provenance: Provenance { module: output.module.clone(), collection: output.collection.clone() },
                },
            };
            if !e.identifiers.contains(&identifier) {
                e.identifiers.push(identifier.clone());
                added = Some(identifier);
            }
        }
    }
    (e, added)
}

fn root(tx: &mut Transaction<'_>, id: EntityId) -> Result<EntityId> {
    let mut current = id;
    for _ in 0..1000 {
        let row = tx.query_opt("SELECT merged_into FROM entities WHERE id = $1", &[&current])?;
        match row {
            None => return Err(StoreError::NoSuchEntity),
            Some(row) => match row.get::<_, Option<EntityId>>(0) {
                Some(next) => current = next,
                None => return Ok(current),
            },
        }
    }
    Err(StoreError::Corrupt("merge chain"))
}

fn ids(rows: Vec<postgres::Row>) -> Vec<EntityId> {
    rows.iter().map(|r| r.get::<_, EntityId>(0)).collect()
}

/// The entities of a type that carry an identifier.
fn carriers(tx: &mut Transaction<'_>, kind: &str, scheme: &str, value: &str) -> Result<Vec<EntityId>> {
    Ok(ids(tx.query(
        "SELECT DISTINCT i.entity_id FROM identifiers i JOIN entities en ON en.id = i.entity_id \
         WHERE i.scheme = $1 AND i.value = $2 AND en.kind = $3 AND en.merged_into IS NULL ORDER BY 1",
        &[&scheme, &value, &kind],
    )?))
}

/// Whether the entity carries, for one of the incoming strong schemes, another value.
fn strong_conflict(tx: &mut Transaction<'_>, entity: EntityId, strong: &[(String, String)]) -> Result<bool> {
    for (scheme, value) in strong {
        let other = tx.query_opt(
            "SELECT 1 FROM identifiers WHERE entity_id = $1 AND scheme = $2 AND value <> $3 LIMIT 1",
            &[&entity, scheme, value],
        )?;
        if other.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a `not_same_as` correction separates two entities (corrections win).
fn forbidden(tx: &mut Transaction<'_>, a: EntityId, b: EntityId) -> Result<bool> {
    let rows = tx.query("SELECT a, b FROM corrections WHERE kind = 'not_same_as'", &[])?;
    for row in rows {
        let (x, y): (EntityId, EntityId) = (row.get(0), row.get(1));
        let (rx, ry) = (root(tx, x)?, root(tx, y)?);
        if (rx == a && ry == b) || (rx == b && ry == a) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Merges `gone` into `keep`: every row that referred to `gone` is moved to `keep`.
pub(super) fn merge(tx: &mut Transaction<'_>, keep: EntityId, gone: EntityId) -> Result<()> {
    if keep == gone {
        return Ok(());
    }
    let args: &[&(dyn postgres::types::ToSql + Sync)] = &[&keep, &gone];
    tx.execute("UPDATE entities SET merged_into = $1 WHERE id = $2", args)?;
    tx.execute(
        "delete from identifiers g WHERE g.entity_id = $2 AND EXISTS (SELECT 1 FROM identifiers k \
         WHERE k.entity_id = $1 AND k.scheme = g.scheme AND k.value = g.value AND k.source_id = g.source_id)",
        args,
    )?;
    tx.execute("UPDATE identifiers SET entity_id = $1 WHERE entity_id = $2", args)?;
    tx.execute(
        "delete from observations g WHERE g.entity_id = $2 AND EXISTS (SELECT 1 FROM observations k \
         WHERE k.entity_id = $1 AND k.source_id = g.source_id AND k.collection = g.collection)",
        args,
    )?;
    tx.execute("UPDATE observations SET entity_id = $1 WHERE entity_id = $2", args)?;
    tx.execute("UPDATE measure_points SET entity_id = $1 WHERE entity_id = $2", args)?;
    tx.execute("UPDATE events SET entity_id = $1 WHERE entity_id = $2", args)?;
    tx.execute("UPDATE links SET from_entity = $1 WHERE from_entity = $2", args)?;
    tx.execute("UPDATE links SET to_entity = $1 WHERE to_entity = $2", args)?;
    tx.execute(
        "delete from admin_addresses g WHERE g.entity_id = $2 AND EXISTS (SELECT 1 FROM admin_addresses k \
         WHERE k.entity_id = $1 AND k.source_id = g.source_id)",
        args,
    )?;
    tx.execute("UPDATE admin_addresses SET entity_id = $1 WHERE entity_id = $2", args)?;
    Ok(())
}

/// What one write of a document knows.
struct Ctx<'a> {
    source: &'a SourceRecord,
    collection: &'a str,
    at: Moment,
}

/// Finds the entity an incoming entity is, or creates one (ADR 0006, Q16 to Q18).
fn resolve(tx: &mut Transaction<'_>, ctx: &Ctx<'_>, e: &Entity) -> Result<EntityId> {
    let Ctx { source, collection, at } = *ctx;
    let kind = kind_str(e.kind);
    let mut continuity: BTreeSet<EntityId> = BTreeSet::new();
    if let Some(key) = special_key(e) {
        // The `target` entities of one source are one entity, whichever collection
        // reported them and even with no identifier.
        continuity.extend(ids(tx.query(
            "SELECT DISTINCT o.entity_id FROM observations o JOIN entities en ON en.id = o.entity_id \
             WHERE o.source_id = $1 AND o.doc_key = $2 AND en.kind = $3",
            &[&source.id, &key, &kind],
        )?));
    } else if e.identifiers.is_empty() {
        if let Some(key) = &e.key {
            continuity.extend(ids(tx.query(
                "SELECT DISTINCT o.entity_id FROM observations o JOIN entities en ON en.id = o.entity_id \
                 WHERE o.source_id = $1 AND o.collection = $2 AND o.doc_key = $3 AND en.kind = $4",
                &[&source.id, &collection, &key.as_str(), &kind],
            )?));
        } else if let Some(name) = &e.name {
            continuity.extend(ids(tx.query(
                "SELECT DISTINCT o.entity_id FROM observations o JOIN entities en ON en.id = o.entity_id \
                 WHERE o.source_id = $1 AND o.collection = $2 AND o.doc_key IS NULL AND o.doc_name = $3 AND en.kind = $4",
                &[&source.id, &collection, &quote(&name.untrusted_text), &kind],
            )?));
        }
    }

    let mut strong_pairs: Vec<(String, String)> = Vec::new();
    let mut strong: BTreeSet<EntityId> = BTreeSet::new();
    let mut weak: BTreeSet<EntityId> = BTreeSet::new();
    for id in &e.identifiers {
        if id.strength() == Strength::Strong {
            strong_pairs.push((id.scheme.as_str().to_owned(), quote(&id.value.untrusted_text)));
        }
    }
    for id in &e.identifiers {
        let value = quote(&id.value.untrusted_text);
        let found = carriers(tx, kind, id.scheme.as_str(), &value)?;
        match id.strength() {
            Strength::Strong => strong.extend(found),
            Strength::Weak => {
                if let [only] = found.as_slice()
                    && !strong_conflict(tx, *only, &strong_pairs)?
                {
                    weak.insert(*only);
                }
            }
        }
    }

    // The entity this source x collection reported before, under the same key or, with no
    // key, the same name: it settles which of several strong matches the observation stays
    // with, and it is the entity again when no identifier can tell (a weak identifier that
    // other entities carry too). A match by identifier and a correction still come first.
    let previous: Option<EntityId> = if let Some(key) = &e.key {
        ids(tx.query(
            "SELECT DISTINCT o.entity_id FROM observations o JOIN entities en ON en.id = o.entity_id \
             WHERE o.source_id = $1 AND o.collection = $2 AND o.doc_key = $3 AND en.kind = $4 ORDER BY 1",
            &[&source.id, &collection, &key.as_str(), &kind],
        )?)
        .into_iter()
        .next()
    } else if let Some(name) = &e.name {
        ids(tx.query(
            "SELECT DISTINCT o.entity_id FROM observations o JOIN entities en ON en.id = o.entity_id \
             WHERE o.source_id = $1 AND o.collection = $2 AND o.doc_key IS NULL AND o.doc_name = $3 AND en.kind = $4 ORDER BY 1",
            &[&source.id, &collection, &quote(&name.untrusted_text), &kind],
        )?)
        .into_iter()
        .next()
    } else {
        None
    };

    let primary = if let Some(first) = continuity.iter().next() {
        Some(*first)
    } else if !strong.is_empty() {
        Some(previous.filter(|p| strong.contains(p)).or_else(|| strong.iter().next().copied()).unwrap_or_default())
    } else if weak.len() == 1 {
        weak.iter().next().copied()
    } else if strong_pairs.is_empty() {
        // Only weak identifiers (or none), none of them settling it: the same entity as
        // this source x collection reported before. An unmatched strong identifier is a
        // new entity.
        previous
    } else {
        None
    };

    match primary {
        Some(primary) => {
            for other in continuity.iter().chain(strong.iter()) {
                if *other != primary && !forbidden(tx, primary, *other)? {
                    merge(tx, primary, *other)?;
                }
            }
            Ok(primary)
        }
        None => {
            let row = tx.query_one(
                "INSERT INTO entities (kind, created_at) VALUES ($1, $2) RETURNING id",
                &[&kind, &at.millis()],
            )?;
            Ok(row.get(0))
        }
    }
}

fn persist(tx: &mut Transaction<'_>, ctx: &Ctx<'_>, e: &Entity, added: Option<&Identifier>, id: EntityId) -> Result<()> {
    let Ctx { source, collection, at } = *ctx;
    for identifier in &e.identifiers {
        let core = added == Some(identifier);
        tx.execute(
            "INSERT INTO identifiers (entity_id, scheme, value, source_id, prov_module, prov_collection, added_by_core) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
            &[
                &id,
                &identifier.scheme.as_str(),
                &quote(&identifier.value.untrusted_text),
                &source.id,
                &identifier.value.provenance.module.as_str(),
                &identifier.value.provenance.collection.as_str(),
                &core,
            ],
        )?;
    }
    let doc = serde_json::to_string(e).map_err(|_| StoreError::Corrupt("entity"))?;
    let key = e.key.as_ref().map(|k| k.as_str().to_owned());
    let name = e.name.as_ref().map(|n| quote(&n.untrusted_text));
    tx.execute(
        "INSERT INTO observations (entity_id, source_id, collection, doc_key, doc_name, coverage, observed_at, absent_since, doc) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8) \
         ON CONFLICT (entity_id, source_id, collection) DO UPDATE SET doc_key = EXCLUDED.doc_key, \
         doc_name = EXCLUDED.doc_name, coverage = EXCLUDED.coverage, observed_at = EXCLUDED.observed_at, \
         absent_since = NULL, doc = EXCLUDED.doc",
        &[&id, &source.id, &collection, &key, &name, &coverage_str(e.coverage), &at.millis(), &doc],
    )?;
    for m in &e.measures {
        let unit = serde_json::to_value(m.unit).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        let component = component_key(m.component.as_ref().map(|c| c.untrusted_text.as_str()));
        tx.execute(
            "INSERT INTO measure_points (entity_id, source_id, collection, name, component, at, value, unit) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[&id, &source.id, &collection, &m.name.as_str(), &component, &at.millis(), &m.value, &unit],
        )?;
    }
    if e.kind == EntityType::Service
        && e.key.as_ref().map(|k| k.as_str()) == Some(TARGET_ADMIN_KEY)
        && let Some(url) = &source.base_url
    {
        tx.execute(
            "INSERT INTO admin_addresses (entity_id, source_id, url) VALUES ($1, $2, $3) \
             ON CONFLICT (entity_id, source_id) DO UPDATE SET url = EXCLUDED.url",
            &[&id, &source.id, url],
        )?;
    }
    Ok(())
}

/// How far after the run an event's time may lie before it is flagged `time_in_future`.
const FUTURE_TOLERANCE: std::time::Duration = std::time::Duration::from_secs(3600);

/// Appends one record of an event dataset (scope 6). Its time is the value of the dataset's
/// time field; no event is refused for its time.
fn insert_event(tx: &mut Transaction<'_>, ctx: &Ctx<'_>, entity: EntityId, record: &Record, events: &EventMarkers) -> Result<()> {
    let marker = events.get(&record.dataset).ok_or(StoreError::Corrupt("event dataset"))?;
    let time = match record.fields.get(&marker.time) {
        Some(TypedValue::Timestamp(t)) => Moment::parse(t.as_str()).ok_or(StoreError::Corrupt("event time"))?,
        _ => return Err(StoreError::Corrupt("event time")),
    };
    let future = time > ctx.at.plus(FUTURE_TOLERANCE);
    let fields = serde_json::to_string(&record.fields).map_err(|_| StoreError::Corrupt("event"))?;
    tx.execute(
        "INSERT INTO events (source_id, collection, entity_id, dataset, at, recorded_at, time_in_future, fields) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        &[&ctx.source.id, &ctx.collection, &entity, &record.dataset.as_str(), &time.millis(), &ctx.at.millis(), &future, &fields],
    )?;
    Ok(())
}

/// The datasets declared with `event`, by name: what the store appends instead of replaces.
pub type EventMarkers = BTreeMap<Name, EventMarker>;

/// Replaces the latest observations of a source x collection with a document (a
/// successful run), marks the entities it no longer reports as absent, and replaces its
/// links.
pub(super) fn write_data(
    tx: &mut Transaction<'_>,
    source: &SourceRecord,
    collection: &str,
    output: &CollectorOutput,
    at: Moment,
    events: &EventMarkers,
) -> Result<usize> {
    let ctx = Ctx { source, collection, at };
    let mut written: Vec<(EntityId, Option<String>)> = Vec::new();
    // The records of the datasets declared with `event`, by the position of their entity.
    let mut appended: Vec<(usize, Vec<Record>)> = Vec::new();
    // How many dataset records the document held, events included.
    let mut records_stored = 0;
    for entity in &output.entities {
        let (mut prepared, added) = prepare(entity, source, output);
        records_stored += prepared.records.len();
        if !events.is_empty() {
            // An event is appended, never replaced: it is not part of the latest observation.
            let (mine, rest): (Vec<Record>, Vec<Record>) =
                std::mem::take(&mut prepared.records).into_iter().partition(|r| events.contains_key(&r.dataset));
            prepared.records = rest;
            if !mine.is_empty() {
                appended.push((written.len(), mine));
            }
        }
        let id = resolve(tx, &ctx, &prepared)?;
        persist(tx, &ctx, &prepared, added.as_ref(), id)?;
        written.push((id, prepared.key.as_ref().map(|k| k.as_str().to_owned())));
    }
    // A later entity of the document may have merged an earlier one: settle the ids.
    let mut touched: Vec<EntityId> = Vec::new();
    let mut by_key: BTreeMap<String, EntityId> = BTreeMap::new();
    for (id, key) in written {
        let id = root(tx, id)?;
        touched.push(id);
        if let Some(key) = key {
            by_key.insert(key, id);
        }
    }
    for (index, records) in appended {
        for record in &records {
            insert_event(tx, &ctx, touched[index], record, events)?;
        }
    }
    tx.execute(
        "UPDATE observations SET absent_since = COALESCE(absent_since, $3) \
         WHERE source_id = $1 AND collection = $2 AND entity_id <> ALL($4)",
        &[&source.id, &collection, &at.millis(), &touched],
    )?;
    tx.execute("delete from links WHERE source_id = $1 AND collection = $2", &[&source.id, &collection])?;
    for link in &output.links {
        let (Some(from), Some(to)) = (by_key.get(link.from.as_str()), by_key.get(link.to.as_str())) else {
            continue;
        };
        tx.execute(
            "INSERT INTO links (source_id, collection, kind, from_entity, to_entity) VALUES ($1, $2, $3, $4, $5)",
            &[&source.id, &collection, &link.kind.as_str(), from, to],
        )?;
    }
    Ok(records_stored)
}

/// The rows every run leaves: its place in the history, the availability of its source x
/// collection, and the executor's identity when it sent a valid `hello`.
pub(super) fn run_rows(
    tx: &mut Transaction<'_>,
    source: &SourceRecord,
    collection: &str,
    result: &RunResult,
    record_executor: bool,
) -> Result<()> {
    let started = result.started_at.millis();
    let status = result.status.as_str();
    let outcome = result.outcome.as_str();
    let http_status = result.http_status.map(i32::from);
    tx.execute(
        "INSERT INTO runs (source_id, collection, started_at, finished_at, outcome, code, http_status, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        &[&source.id, &collection, &started, &result.finished_at.millis(), &outcome, &result.code, &http_status, &status],
    )?;
    let success = (result.outcome == RunOutcome::Ok).then(|| result.collected_at.unwrap_or(result.started_at).millis());
    tx.execute(
        "INSERT INTO availability (source_id, collection, status, last_attempt, last_success, last_outcome, last_code) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (source_id, collection) DO UPDATE SET status = EXCLUDED.status, \
         last_attempt = EXCLUDED.last_attempt, \
         last_success = COALESCE(EXCLUDED.last_success, availability.last_success), \
         last_outcome = EXCLUDED.last_outcome, last_code = EXCLUDED.last_code",
        &[&source.id, &collection, &status, &started, &success, &outcome, &result.code],
    )?;
    if let Some(executor) = result.executor.as_ref().filter(|_| record_executor) {
        tx.execute(
            "INSERT INTO source_executors (source_id, name, version, implementation, policy_state, policy_digest, recorded_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (source_id) DO UPDATE SET name = EXCLUDED.name, version = EXCLUDED.version, \
             implementation = EXCLUDED.implementation, policy_state = EXCLUDED.policy_state, \
             policy_digest = EXCLUDED.policy_digest, recorded_at = EXCLUDED.recorded_at",
            &[
                &source.id,
                &executor.name,
                &executor.version,
                &executor.implementation,
                &executor.policy_state,
                &executor.policy_digest,
                &started,
            ],
        )?;
    }
    Ok(())
}

impl Store {
    /// Records a run: its row in the history and the availability of its source x
    /// collection, the executor's identity when it sent a valid `hello`, and, for a
    /// successful run only, the data. A failed run never removes or replaces data.
    pub fn record_run(&self, source: &SourceRecord, collection: &str, result: &RunResult) -> Result<()> {
        self.record_run_with(source, collection, result, &EventMarkers::new())
    }

    /// [`Store::record_run`] for a collection whose output may hold events: the records of
    /// the datasets in `events` are appended with their instant, and nothing of them is
    /// replaced or emptied by a later run (scope 6).
    pub fn record_run_with(&self, source: &SourceRecord, collection: &str, result: &RunResult, events: &EventMarkers) -> Result<()> {
        self.transaction(|tx| {
            run_rows(tx, source, collection, result, true)?;
            if result.outcome == RunOutcome::Ok
                && let Some(output) = &result.output
            {
                let _ = write_data(tx, source, collection, output, result.collected_at.unwrap_or(result.started_at), events)?;
            }
            Ok(())
        })
    }

    /// Records the user's correction that two entities are one (ADR 0006). It wins over
    /// automatic merging and persists. Returns the entity they are now.
    pub fn same_as(&self, a: EntityId, b: EntityId, now: Moment) -> Result<EntityId> {
        self.transaction(|tx| {
            let (ra, rb) = (root(tx, a)?, root(tx, b)?);
            if ra == rb {
                return Ok(ra);
            }
            let kinds = tx.query("SELECT kind FROM entities WHERE id = $1 OR id = $2", &[&ra, &rb])?;
            let first: String = kinds.first().map(|r| r.get(0)).unwrap_or_default();
            if kinds.iter().any(|r| r.get::<_, String>(0) != first) {
                return Err(StoreError::Conflict("entities of different types never merge"));
            }
            // A later same_as replaces an earlier not_same_as between the two.
            let rows = tx.query("SELECT id, a, b FROM corrections WHERE kind = 'not_same_as'", &[])?;
            for row in rows {
                let (id, x, y): (i64, EntityId, EntityId) = (row.get(0), row.get(1), row.get(2));
                let (rx, ry) = (root(tx, x)?, root(tx, y)?);
                if (rx == ra && ry == rb) || (rx == rb && ry == ra) {
                    tx.execute("delete from corrections WHERE id = $1", &[&id])?;
                }
            }
            tx.execute(
                "INSERT INTO corrections (kind, a, b, created_at) VALUES ('same_as', $1, $2, $3)",
                &[&ra, &rb, &now.millis()],
            )?;
            merge(tx, ra, rb)?;
            Ok(ra)
        })
    }

    /// Records the user's correction that two entities are not one. Automatic merging
    /// never joins them afterwards.
    pub fn not_same_as(&self, a: EntityId, b: EntityId, now: Moment) -> Result<()> {
        self.transaction(|tx| {
            let (ra, rb) = (root(tx, a)?, root(tx, b)?);
            if ra == rb {
                return Err(StoreError::Conflict("the two entities are already one"));
            }
            tx.execute(
                "INSERT INTO corrections (kind, a, b, created_at) VALUES ('not_same_as', $1, $2, $3)",
                &[&ra, &rb, &now.millis()],
            )?;
            Ok(())
        })
    }

    /// The entity an id stands for now, after merges.
    pub fn resolve_entity(&self, id: EntityId) -> Result<EntityId> {
        self.transaction(|tx| root(tx, id))
    }
}
