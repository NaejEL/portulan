//! Reading the store: the current view of an entity, the series of a measure, the
//! availability of a source, a source x collection and a module, the history of runs and
//! the executor of a source.

use super::write::{component_key, coverage_parse, kind_parse, unquote};
use super::{EntityId, Result, Store, StoreError};
use crate::availability::{
    CODE_PIN_MISMATCH, ModuleAvailability, RunOutcome, SourceStatus, Status, derive_module, derive_source,
    display_state, source_display_state,
};
use crate::clock::Moment;
use crate::collect::execute::ExecutorIdentity;
use crate::collect::source::{ModuleRegistry, SourceId};
use crate::display::{DisplayState, worst_of};
use crate::entity::{Coverage, Entity, EntityType};
use crate::unit::Unit;
use std::time::Duration;

/// The availability of one source x collection (Q5), with the age of the last success.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionAvailability {
    pub source_id: SourceId,
    pub collection: String,
    /// `disabled` when the source is disabled; its stored data is unchanged.
    pub status: Status,
    pub last_attempt: Option<Moment>,
    pub last_success: Option<Moment>,
    pub last_outcome: Option<RunOutcome>,
    pub last_code: Option<String>,
    /// The age of the last known data: the time since the last success.
    pub age: Option<Duration>,
    pub display_state: Option<DisplayState>,
}

/// The availability of a source and of each collection that has run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceAvailability {
    pub source_id: SourceId,
    pub enabled: bool,
    pub status: SourceStatus,
    pub display_state: Option<DisplayState>,
    pub collections: Vec<CollectionAvailability>,
}

/// An identifier of an entity, with the source that reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentifierView {
    pub scheme: String,
    pub value: String,
    pub source_id: SourceId,
    pub module: String,
    pub collection: String,
    /// True for the address that the core adds for a source's target (ADR 0040).
    pub added_by_core: bool,
}

/// What one source x collection last observed of an entity.
#[derive(Clone, Debug, PartialEq)]
pub struct ObservationView {
    pub source_id: SourceId,
    pub module: String,
    pub target: String,
    pub collection: String,
    pub observed_at: Moment,
    /// Since when the source no longer reports the entity, when it does not.
    pub absent_since: Option<Moment>,
    pub coverage: Coverage,
    /// The latest document of the entity: states, records, software items, `not_provided`
    /// and measures in canonical units.
    pub entity: Entity,
    /// The availability of the source x collection, with the age of its last success.
    pub availability: CollectionAvailability,
}

/// A link of the latest run of a source x collection, between core entity ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkView {
    pub source_id: SourceId,
    pub collection: String,
    pub kind: String,
    pub from: EntityId,
    pub to: EntityId,
}

/// The current view of an entity (ADR 0020): per source, the latest values with
/// `observed_at`, the `not_provided` paths and the availability with its age.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityView {
    pub id: EntityId,
    pub kind: EntityType,
    /// The highest degree of its sources (Q20).
    pub coverage: Coverage,
    pub identifiers: Vec<IdentifierView>,
    pub observations: Vec<ObservationView>,
    pub links: Vec<LinkView>,
    /// The administration address discovered for a service (ADR 0020).
    pub admin_address: Option<String>,
}

impl EntityView {
    /// The degree one source declared for the entity: the highest over its collections.
    pub fn source_coverage(&self, source_id: SourceId) -> Option<Coverage> {
        self.observations.iter().filter(|o| o.source_id == source_id).map(|o| o.coverage).max()
    }
}

/// One point of a measure's series, in the canonical unit.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesPoint {
    pub at: Moment,
    pub value: f64,
    pub unit: Unit,
}

/// One row of the history of runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRow {
    pub source_id: SourceId,
    pub collection: String,
    pub started_at: Moment,
    pub finished_at: Moment,
    pub outcome: RunOutcome,
    pub code: Option<String>,
    pub http_status: Option<u16>,
    pub status: Status,
}

fn collection_availability_from(
    source_id: SourceId,
    collection: String,
    enabled: bool,
    row: Option<&postgres::Row>,
    now: Moment,
) -> Result<CollectionAvailability> {
    let Some(row) = row else {
        let status = if enabled { Status::Pending } else { Status::Disabled };
        return Ok(CollectionAvailability {
            source_id,
            collection,
            status,
            last_attempt: None,
            last_success: None,
            last_outcome: None,
            last_code: None,
            age: None,
            display_state: display_state(status, None),
        });
    };
    let stored: Status = Status::parse(&row.get::<_, String>(0)).ok_or(StoreError::Corrupt("status"))?;
    let last_attempt: Option<i64> = row.get(1);
    let last_success = row.get::<_, Option<i64>>(2).map(Moment::from_millis);
    let last_outcome = row.get::<_, Option<String>>(3).and_then(|o| RunOutcome::parse(&o));
    let last_code: Option<String> = row.get(4);
    let status = if enabled { stored } else { Status::Disabled };
    Ok(CollectionAvailability {
        source_id,
        collection,
        status,
        last_attempt: last_attempt.map(Moment::from_millis),
        last_success,
        last_outcome,
        display_state: display_state(status, last_code.as_deref()),
        last_code,
        age: last_success.and_then(|t| now.since(t)),
    })
}

impl Store {
    /// The roots of every entity: one id per entity, merged ones left out.
    pub fn entities(&self) -> Result<Vec<EntityId>> {
        let rows = self.client().query("SELECT id FROM entities WHERE merged_into IS NULL ORDER BY id", &[])?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }

    /// The current view of an entity. A merged id gives the entity it became.
    pub fn entity(&self, id: EntityId, now: Moment) -> Result<Option<EntityView>> {
        let id = match self.resolve_entity(id) {
            Ok(id) => id,
            Err(StoreError::NoSuchEntity) => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut client = self.client();
        let Some(row) = client.query_opt("SELECT kind FROM entities WHERE id = $1", &[&id])? else {
            return Ok(None);
        };
        let kind = kind_parse(&row.get::<_, String>(0)).ok_or(StoreError::Corrupt("kind"))?;

        let mut identifiers = Vec::new();
        for r in client.query(
            "SELECT scheme, value, source_id, prov_module, prov_collection, added_by_core FROM identifiers \
             WHERE entity_id = $1 ORDER BY source_id, scheme, value",
            &[&id],
        )? {
            identifiers.push(IdentifierView {
                scheme: r.get(0),
                value: unquote(&r.get::<_, String>(1)).ok_or(StoreError::Corrupt("identifier"))?,
                source_id: r.get(2),
                module: r.get(3),
                collection: r.get(4),
                added_by_core: r.get(5),
            });
        }

        let mut observations = Vec::new();
        let rows = client.query(
            "SELECT o.source_id, s.module, s.target, s.enabled, o.collection, o.coverage, o.observed_at, \
                    o.absent_since, o.doc, a.status, a.last_attempt, a.last_success, a.last_outcome, a.last_code \
             FROM observations o JOIN sources s ON s.id = o.source_id \
             LEFT JOIN availability a ON a.source_id = o.source_id AND a.collection = o.collection \
             WHERE o.entity_id = $1 ORDER BY o.source_id, o.collection",
            &[&id],
        )?;
        for r in &rows {
            let source_id: SourceId = r.get(0);
            let collection: String = r.get(4);
            let enabled: bool = r.get(3);
            let doc: String = r.get(8);
            let entity: Entity = crate::strict::from_str(&doc).map_err(|_| StoreError::Corrupt("entity"))?;
            // The availability columns start at 9 in this row: rebuild them as a row-like
            // value by reading them directly.
            let stored: Option<String> = r.get(9);
            let availability = match stored {
                None => collection_availability_from(source_id, collection.clone(), enabled, None, now)?,
                Some(status) => {
                    let stored = Status::parse(&status).ok_or(StoreError::Corrupt("status"))?;
                    let last_success = r.get::<_, Option<i64>>(11).map(Moment::from_millis);
                    let last_code: Option<String> = r.get(13);
                    let status = if enabled { stored } else { Status::Disabled };
                    CollectionAvailability {
                        source_id,
                        collection: collection.clone(),
                        status,
                        last_attempt: r.get::<_, Option<i64>>(10).map(Moment::from_millis),
                        last_success,
                        last_outcome: r.get::<_, Option<String>>(12).and_then(|o| RunOutcome::parse(&o)),
                        display_state: display_state(status, last_code.as_deref()),
                        last_code,
                        age: last_success.and_then(|t| now.since(t)),
                    }
                }
            };
            observations.push(ObservationView {
                source_id,
                module: r.get(1),
                target: r.get(2),
                collection,
                observed_at: Moment::from_millis(r.get(6)),
                absent_since: r.get::<_, Option<i64>>(7).map(Moment::from_millis),
                coverage: coverage_parse(&r.get::<_, String>(5)).ok_or(StoreError::Corrupt("coverage"))?,
                entity,
                availability,
            });
        }
        let coverage = observations.iter().map(|o| o.coverage).max().unwrap_or(Coverage::Declared);

        let mut links = Vec::new();
        for r in client.query(
            "SELECT source_id, collection, kind, from_entity, to_entity FROM links \
             WHERE from_entity = $1 OR to_entity = $1 ORDER BY source_id, collection, kind, from_entity, to_entity",
            &[&id],
        )? {
            links.push(LinkView { source_id: r.get(0), collection: r.get(1), kind: r.get(2), from: r.get(3), to: r.get(4) });
        }
        let admin_address = client
            .query_opt("SELECT url FROM admin_addresses WHERE entity_id = $1 ORDER BY source_id LIMIT 1", &[&id])?
            .map(|r| r.get(0));
        Ok(Some(EntityView { id, kind, coverage, identifiers, observations, links, admin_address }))
    }

    /// The points of a measure of an entity between two instants, both included, oldest
    /// first, in the canonical unit. `component` is the measure's component, if it has one.
    pub fn series(
        &self,
        id: EntityId,
        name: &str,
        component: Option<&str>,
        from: Moment,
        to: Moment,
    ) -> Result<Vec<SeriesPoint>> {
        let id = match self.resolve_entity(id) {
            Ok(id) => id,
            Err(StoreError::NoSuchEntity) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let key = component_key(component);
        let rows = self.client().query(
            "SELECT at, value, unit FROM measure_points WHERE entity_id = $1 AND name = $2 AND component = $3 \
             AND at >= $4 AND at <= $5 ORDER BY at, value",
            &[&id, &name, &key, &from.millis(), &to.millis()],
        )?;
        let mut points = Vec::new();
        for r in rows {
            let unit: Unit = serde_json::from_value(serde_json::Value::String(r.get(2))).map_err(|_| StoreError::Corrupt("unit"))?;
            points.push(SeriesPoint { at: Moment::from_millis(r.get(0)), value: r.get(1), unit });
        }
        Ok(points)
    }

    /// The availability of one source x collection. A collection that never ran is
    /// `pending`; every collection of a disabled source is `disabled`.
    pub fn collection_availability(&self, source: SourceId, collection: &str, now: Moment) -> Result<CollectionAvailability> {
        let mut client = self.client();
        let Some(s) = client.query_opt("SELECT enabled FROM sources WHERE id = $1", &[&source])? else {
            return Err(StoreError::NoSuchSource);
        };
        let enabled: bool = s.get(0);
        let row = client.query_opt(
            "SELECT status, last_attempt, last_success, last_outcome, last_code FROM availability \
             WHERE source_id = $1 AND collection = $2",
            &[&source, &collection],
        )?;
        collection_availability_from(source, collection.to_owned(), enabled, row.as_ref(), now)
    }

    /// The availability of a source, derived from the collections that have run (Q5).
    pub fn source_availability(&self, source: SourceId, now: Moment) -> Result<SourceAvailability> {
        let mut client = self.client();
        let Some(s) = client.query_opt("SELECT enabled FROM sources WHERE id = $1", &[&source])? else {
            return Err(StoreError::NoSuchSource);
        };
        let enabled: bool = s.get(0);
        let rows = client.query(
            "SELECT status, last_attempt, last_success, last_outcome, last_code, collection FROM availability \
             WHERE source_id = $1 ORDER BY collection",
            &[&source],
        )?;
        let mut collections = Vec::new();
        for row in &rows {
            collections.push(collection_availability_from(source, row.get(5), enabled, Some(row), now)?);
        }
        let stored: Vec<Status> = rows
            .iter()
            .map(|r| Status::parse(&r.get::<_, String>(0)).ok_or(StoreError::Corrupt("status")))
            .collect::<Result<_>>()?;
        let status = derive_source(enabled, &stored);
        // A pinned fingerprint that changed is an alert whatever the source's own state
        // (ADR 0029).
        let alert = enabled
            && collections.iter().any(|c| c.status == Status::Refused && c.last_code.as_deref() == Some(CODE_PIN_MISMATCH));
        let display_state = worst_of(source_display_state(status).into_iter().chain(alert.then_some(DisplayState::Alert)));
        Ok(SourceAvailability { source_id: source, enabled, status, display_state, collections })
    }

    /// The availability of a module in the registry (ADR 0002): its listing and activation
    /// state, and the worst display state of its sources by ADR 0020's order.
    pub fn module_availability(&self, registry: &ModuleRegistry, module: &str, now: Moment) -> Result<Option<ModuleAvailability>> {
        let Some(entry) = registry.get(module) else { return Ok(None) };
        let mut states = Vec::new();
        for source in self.sources()?.into_iter().filter(|s| s.module == module) {
            states.push(self.source_availability(source.id, now)?.display_state);
        }
        Ok(Some(derive_module(entry.listing, entry.active, states)))
    }

    /// The history of runs of a source, oldest first.
    pub fn runs(&self, source: SourceId) -> Result<Vec<RunRow>> {
        let rows = self.client().query(
            "SELECT collection, started_at, finished_at, outcome, code, http_status, status FROM runs \
             WHERE source_id = $1 ORDER BY started_at, id",
            &[&source],
        )?;
        let mut runs = Vec::new();
        for r in rows {
            runs.push(RunRow {
                source_id: source,
                collection: r.get(0),
                started_at: Moment::from_millis(r.get(1)),
                finished_at: Moment::from_millis(r.get(2)),
                outcome: RunOutcome::parse(&r.get::<_, String>(3)).ok_or(StoreError::Corrupt("outcome"))?,
                code: r.get(4),
                http_status: r.get::<_, Option<i32>>(5).and_then(|s| u16::try_from(s).ok()),
                status: Status::parse(&r.get::<_, String>(6)).ok_or(StoreError::Corrupt("status"))?,
            });
        }
        Ok(runs)
    }

    /// The executor identity from the latest valid `hello` of a source (ADR 0011).
    pub fn executor(&self, source: SourceId) -> Result<Option<ExecutorIdentity>> {
        let row = self.client().query_opt(
            "SELECT name, version, implementation, policy_state, policy_digest FROM source_executors WHERE source_id = $1",
            &[&source],
        )?;
        Ok(row.map(|r| ExecutorIdentity {
            name: r.get(0),
            version: r.get(1),
            implementation: r.get(2),
            policy_state: r.get(3),
            policy_digest: r.get(4),
        }))
    }
}
