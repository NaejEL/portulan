//! Pushed streams and events in the store (SPEC-stream-ingestion-and-event-storage): the
//! cursor and the state of a `listen` collection, written with the rows each batch covers;
//! gaps; events and how they are read; the keeping period and the purge.

use super::write::{EventMarkers, run_rows, write_data};
use super::{EntityId, Result, Store, StoreError};
use crate::availability::{CoreCode, RunOutcome, Status};
use crate::clock::Moment;
use crate::collect::execute::RunResult;
use crate::collect::source::{SourceId, SourceRecord};
use crate::module::manifest::{KEEP_MAX, KEEP_MIN, parse_duration};
use crate::names::Ident;
use crate::output::CollectorOutput;
use crate::value::TypedValue;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

/// The code of the receiver's error for a capability one of whose listeners is not open
/// (ES-27).
const NOT_LISTENING_CODE: &str = "streams.not_listening";

/// How long events are kept when neither the manifest nor the source says: 7 days.
pub const DEFAULT_KEEP_SECS: u64 = 7 * 86_400;

/// Why records may be missing for a stretch of time. A closed list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GapReason {
    /// The receiver started again: what it held, and what came while it was down, is gone.
    ReceiverRestarted,
    /// The receiver could not be started or its session closed.
    ReceiverUnreachable,
    /// The receiver's buffer was full and it dropped messages.
    BufferFull,
    /// The module's function failed on a batch, which was skipped.
    ScriptFailed,
    /// Nothing was listening: the user removed the listening setting, or the receiver
    /// answered that it was not listening (`listening: false`, or the error
    /// `streams.not_listening`).
    NotListening,
}

impl GapReason {
    /// Every reason, in the order of the list.
    pub const ALL: &'static [GapReason] = &[
        GapReason::ReceiverRestarted,
        GapReason::ReceiverUnreachable,
        GapReason::BufferFull,
        GapReason::ScriptFailed,
        GapReason::NotListening,
    ];

    /// The word as stored and as written in the documentation.
    pub fn as_str(self) -> &'static str {
        match self {
            GapReason::ReceiverRestarted => "receiver_restarted",
            GapReason::ReceiverUnreachable => "receiver_unreachable",
            GapReason::BufferFull => "buffer_full",
            GapReason::ScriptFailed => "script_failed",
            GapReason::NotListening => "not_listening",
        }
    }

    /// The reason written as `text`.
    pub fn parse(text: &str) -> Option<GapReason> {
        GapReason::ALL.iter().copied().find(|r| r.as_str() == text)
    }
}

impl std::fmt::Display for GapReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A gap: records of a source x collection may be missing from `from` to `to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub source_id: SourceId,
    pub collection: String,
    pub from: Moment,
    pub to: Moment,
    pub reason: GapReason,
}

/// What a source x `listen` collection has read so far, and what its function keeps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamCursor {
    /// The receiver's `epoch` of the last batch, none before the first.
    pub epoch: Option<String>,
    /// The last sequence number stored, acknowledged to the receiver at the next request.
    pub last: u64,
    /// The opaque `state` the function returned with the last batch it ended in `ok`. The
    /// core never reads it.
    pub state: Option<Value>,
    /// The instant of the last successful drain.
    pub drained_at: Option<Moment>,
    pub first_drain_at: Option<Moment>,
    pub last_record_at: Option<Moment>,
    /// The instant of the first failed run since the last successful one.
    pub failing_since: Option<Moment>,
    /// The `buffer_full` counter of the last answer.
    pub buffer_full: u64,
}

/// What a batch does to the state the function keeps.
#[derive(Clone, Debug, PartialEq)]
pub enum StateUpdate {
    /// The batch did not end in `ok`: the stored state stays as it was.
    Keep,
    /// The function returned this state, or none.
    Set(Option<Value>),
}

/// Everything one batch writes, in one transaction: the rows it covers, the cursor and the
/// state that move with them, and the gaps it found (scope 5).
pub struct BatchWrite<'a> {
    /// The instant the answer arrived.
    pub at: Moment,
    pub epoch: &'a str,
    /// The cursor after this batch.
    pub last: u64,
    pub state: StateUpdate,
    pub gaps: Vec<(Moment, Moment, GapReason)>,
    /// The `buffer_full` counter of the answer.
    pub buffer_full: u64,
    /// The validated output of the function, for a batch that ended in `ok`.
    pub output: Option<&'a CollectorOutput>,
    /// The datasets declared with `event`.
    pub events: &'a EventMarkers,
    /// The receiver said it is listening. When it is not, the batch is empty and the time
    /// is a gap `not_listening`.
    pub listening: bool,
}

/// What the last answer of the receiver said, kept for the listening state (scope 8).
#[derive(Clone, Debug)]
pub struct ListeningRecord {
    pub listening: bool,
    pub since: Moment,
    pub counters: BTreeMap<String, u64>,
    /// At most 16 addresses.
    pub refused: Vec<IpAddr>,
    /// The listeners in force: each `{transport, bind, port}`, always `in_clear`.
    pub listeners: Vec<ListenerInForce>,
    pub loss_detectable: bool,
}

/// A listener in force for a source x collection. Nothing the receiver reads is protected on
/// the network (ADR 0011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenerInForce {
    pub transport: String,
    pub bind: IpAddr,
    pub port: u16,
    pub in_clear: bool,
}

/// The listening state of a source x `listen` collection, as read. It holds no message, no
/// function state.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamStateView {
    pub source_id: SourceId,
    pub collection: String,
    pub listeners: Vec<ListenerInForce>,
    pub listening: Option<bool>,
    pub since: Option<Moment>,
    pub last_record_at: Option<Moment>,
    pub first_drain_at: Option<Moment>,
    pub drained_at: Option<Moment>,
    /// False when any stored transport of the collection is a datagram transport: the
    /// receiver reads nothing in a message and sees no loss there.
    pub loss_detectable: bool,
    pub refused_senders: Vec<IpAddr>,
    pub counters: BTreeMap<String, u64>,
}

fn opt_moment(millis: Option<i64>) -> Option<Moment> {
    millis.map(Moment::from_millis)
}

fn to_u64(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// Records a gap, merged with the gaps of the same reason that it touches or overlaps.
fn add_gap(tx: &mut postgres::Transaction<'_>, source: SourceId, collection: &str, from: Moment, to: Moment, reason: GapReason) -> Result<()> {
    let (from, to) = if to < from { (to, from) } else { (from, to) };
    let rows = tx.query(
        "SELECT id, from_at, to_at FROM gaps WHERE source_id = $1 AND collection = $2 AND reason = $3 \
         AND from_at <= $5 AND to_at >= $4 ORDER BY id",
        &[&source, &collection, &reason.as_str(), &from.millis(), &to.millis()],
    )?;
    let (mut low, mut high) = (from.millis(), to.millis());
    let mut ids: Vec<i64> = Vec::new();
    for row in &rows {
        ids.push(row.get(0));
        low = low.min(row.get::<_, i64>(1));
        high = high.max(row.get::<_, i64>(2));
    }
    match ids.split_first() {
        None => {
            tx.execute(
                "INSERT INTO gaps (source_id, collection, from_at, to_at, reason) VALUES ($1, $2, $3, $4, $5)",
                &[&source, &collection, &low, &high, &reason.as_str()],
            )?;
        }
        Some((first, rest)) => {
            tx.execute("UPDATE gaps SET from_at = $2, to_at = $3 WHERE id = $1", &[first, &low, &high])?;
            for id in rest {
                tx.execute("delete from gaps WHERE id = $1", &[id])?;
            }
        }
    }
    Ok(())
}

fn gap_from_row(row: &postgres::Row) -> Result<Gap> {
    Ok(Gap {
        source_id: row.get(0),
        collection: row.get(1),
        from: Moment::from_millis(row.get(2)),
        to: Moment::from_millis(row.get(3)),
        reason: GapReason::parse(&row.get::<_, String>(4)).ok_or(StoreError::Corrupt("gap reason"))?,
    })
}

/// A position in the newest-first order of events: the time and the number of the last
/// event of a page. A read given it returns the events after that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventCursor {
    pub at: Moment,
    pub id: i64,
}

/// A read of the events of one dataset over a time range, newest first.
#[derive(Clone, Debug)]
pub struct EventQuery {
    pub source: Option<SourceId>,
    pub entity: Option<EntityId>,
    pub dataset: String,
    /// Both ends are included.
    pub from: Moment,
    pub to: Moment,
    /// The most rows returned, at least 1.
    pub limit: usize,
    pub after: Option<EventCursor>,
}

/// One stored event.
#[derive(Clone, Debug, PartialEq)]
pub struct EventRow {
    pub id: i64,
    pub source_id: SourceId,
    pub collection: String,
    pub entity_id: EntityId,
    pub dataset: String,
    /// The value of the dataset's time field.
    pub at: Moment,
    /// The instant of the run that stored it.
    pub recorded_at: Moment,
    /// The event's time is more than an hour after the run that stored it.
    pub time_in_future: bool,
    pub fields: BTreeMap<Ident, TypedValue>,
}

/// What a purge deleted for one source and dataset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PurgeRecord {
    pub source_id: SourceId,
    pub dataset: String,
    pub purged_at: Moment,
    /// Nothing before this instant remains.
    pub before: Moment,
    pub deleted: u64,
}

/// A page of events with what tells an hour with no event from an hour inside a gap or
/// before the purge horizon.
#[derive(Clone, Debug, PartialEq)]
pub struct EventPage {
    pub events: Vec<EventRow>,
    /// The position to continue from, when more rows match.
    pub next: Option<EventCursor>,
    /// The gaps that overlap the range.
    pub gaps: Vec<Gap>,
    /// The purges whose horizon is after the start of the range: no event before the
    /// horizon is left, and the range reaches before it.
    pub purges: Vec<PurgeRecord>,
}

impl Store {
    /// What a source x `listen` collection has read so far. Not public: it holds the
    /// function's state, which no read function returns.
    pub(crate) fn stream_cursor(&self, source: SourceId, collection: &str) -> Result<Option<StreamCursor>> {
        let row = self.client().query_opt(
            "SELECT epoch, last, state, drained_at, first_drain_at, last_record_at, failing_since, buffer_full \
             FROM stream_state WHERE source_id = $1 AND collection = $2",
            &[&source, &collection],
        )?;
        let Some(row) = row else { return Ok(None) };
        let state = match row.get::<_, Option<String>>(2) {
            Some(text) => Some(serde_json::from_str(&text).map_err(|_| StoreError::Corrupt("stream state"))?),
            None => None,
        };
        Ok(Some(StreamCursor {
            epoch: row.get(0),
            last: to_u64(row.get(1)),
            state,
            drained_at: opt_moment(row.get(3)),
            first_drain_at: opt_moment(row.get(4)),
            last_record_at: opt_moment(row.get(5)),
            failing_since: opt_moment(row.get(6)),
            buffer_full: to_u64(row.get(7)),
        }))
    }

    /// Writes one batch in one transaction: the rows it covers (the output of a batch that
    /// ended in `ok`, with its events appended), the gaps found, and the cursor and the
    /// state, which move only with the rows (scope 5). When the write fails nothing
    /// changed, and the receiver gives the batch again at the next run. It tells whether a
    /// record was stored.
    pub(crate) fn write_batch(&self, source: &SourceRecord, collection: &str, batch: &BatchWrite<'_>) -> Result<bool> {
        self.transaction(|tx| {
            // A record was stored when the batch's output held at least one: a batch whose
            // function failed, or whose output has none, ends no silence.
            let mut record_stored = false;
            if let Some(output) = batch.output {
                record_stored = write_data(tx, source, collection, output, batch.at, batch.events)? > 0;
            }
            let previous = tx.query_opt(
                "SELECT failing_since, not_listening_since FROM stream_state WHERE source_id = $1 AND collection = $2",
                &[&source.id, &collection],
            )?;
            let (failing, silent) = previous.map_or((None, None), |r| (r.get::<_, Option<i64>>(0), r.get::<_, Option<i64>>(1)));
            if let Some(since) = failing {
                add_gap(tx, source.id, collection, Moment::from_millis(since), batch.at, GapReason::ReceiverUnreachable)?;
            }
            // The receiver answered that it is not listening: records may be missing from the
            // first such answer to the next one that is listening. The gap grows with each
            // answer, so that a read sees it while it lasts.
            let still_silent = (!batch.listening).then(|| silent.unwrap_or(batch.at.millis()));
            if let Some(from) = silent.or(still_silent) {
                add_gap(tx, source.id, collection, Moment::from_millis(from), batch.at, GapReason::NotListening)?;
            }
            for (from, to, reason) in &batch.gaps {
                add_gap(tx, source.id, collection, *from, *to, *reason)?;
            }
            let (set_state, state_text): (bool, Option<String>) = match &batch.state {
                StateUpdate::Keep => (false, None),
                StateUpdate::Set(value) => (true, value.as_ref().map(Value::to_string)),
            };
            let recorded = record_stored.then(|| batch.at.millis());
            let last = i64::try_from(batch.last).map_err(|_| StoreError::Corrupt("cursor"))?;
            let buffer_full = i64::try_from(batch.buffer_full).unwrap_or(i64::MAX);
            tx.execute(
                "INSERT INTO stream_state (source_id, collection, epoch, last, state, drained_at, first_drain_at, last_record_at, buffer_full, \
                 not_listening_since) \
                 VALUES ($1, $2, $3, $4, CASE WHEN $8 THEN $5::text ELSE NULL END, $6, $6, $7, $9, $10) \
                 ON CONFLICT (source_id, collection) DO UPDATE SET epoch = EXCLUDED.epoch, last = EXCLUDED.last, \
                 state = CASE WHEN $8 THEN $5::text ELSE stream_state.state END, \
                 drained_at = EXCLUDED.drained_at, \
                 first_drain_at = COALESCE(stream_state.first_drain_at, EXCLUDED.first_drain_at), \
                 last_record_at = COALESCE(EXCLUDED.last_record_at, stream_state.last_record_at), \
                 buffer_full = EXCLUDED.buffer_full, failing_since = NULL, \
                 not_listening_since = EXCLUDED.not_listening_since",
                &[
                    &source.id,
                    &collection,
                    &batch.epoch,
                    &last,
                    &state_text,
                    &batch.at.millis(),
                    &recorded,
                    &set_state,
                    &buffer_full,
                    &still_silent,
                ],
            )?;
            Ok(record_stored)
        })
    }

    /// Records a run of a `listen` collection: its place in the history, its availability,
    /// and the listening state of the last answer. A run that ended with the receiver
    /// unreachable starts, or goes on with, the stretch that the next successful drain
    /// records as a gap.
    pub(crate) fn record_listen_run(
        &self,
        source: &SourceRecord,
        collection: &str,
        result: &RunResult,
        listening: Option<&ListeningRecord>,
    ) -> Result<()> {
        self.transaction(|tx| {
            // The receiver's identity is kept in the stream state, not in the source's
            // executor row, which the source's own collections write.
            run_rows(tx, source, collection, result, false)?;
            if let Some(r) = &result.executor {
                let receiver = json!({
                    "implementation": r.implementation,
                    "name": r.name,
                    "policy_digest": r.policy_digest,
                    "policy_state": r.policy_state,
                    "version": r.version,
                })
                .to_string();
                tx.execute(
                    "INSERT INTO stream_state (source_id, collection, receiver) VALUES ($1, $2, $3) \
                     ON CONFLICT (source_id, collection) DO UPDATE SET receiver = EXCLUDED.receiver",
                    &[&source.id, &collection, &receiver],
                )?;
            }
            if result.outcome == RunOutcome::ExecutorError && result.code.as_deref() == Some(NOT_LISTENING_CODE) {
                // The receiver says a listener of the capability is not open: records may be
                // missing from the first such answer to the next one that listens.
                let at = result.finished_at.millis();
                let row = tx.query_opt(
                    "SELECT not_listening_since FROM stream_state WHERE source_id = $1 AND collection = $2",
                    &[&source.id, &collection],
                )?;
                let since = row.and_then(|r| r.get::<_, Option<i64>>(0)).unwrap_or(result.started_at.millis());
                add_gap(tx, source.id, collection, Moment::from_millis(since), Moment::from_millis(at), GapReason::NotListening)?;
                tx.execute(
                    "INSERT INTO stream_state (source_id, collection, not_listening_since) VALUES ($1, $2, $3) \
                     ON CONFLICT (source_id, collection) DO UPDATE SET not_listening_since = EXCLUDED.not_listening_since",
                    &[&source.id, &collection, &since],
                )?;
            }
            if result.status == Status::Unreachable {
                tx.execute(
                    "INSERT INTO stream_state (source_id, collection, failing_since) VALUES ($1, $2, $3) \
                     ON CONFLICT (source_id, collection) DO UPDATE SET \
                     failing_since = COALESCE(stream_state.failing_since, EXCLUDED.failing_since)",
                    &[&source.id, &collection, &result.started_at.millis()],
                )?;
            }
            if let Some(l) = listening {
                let counters = serde_json::to_string(&l.counters).map_err(|_| StoreError::Corrupt("counters"))?;
                let listeners: Vec<Value> = l
                    .listeners
                    .iter()
                    .map(|x| json!({ "bind": x.bind.to_string(), "in_clear": x.in_clear, "port": x.port, "transport": x.transport }))
                    .collect();
                let listeners = Value::Array(listeners).to_string();
                let refused: Vec<String> = l.refused.iter().take(16).map(IpAddr::to_string).collect();
                tx.execute(
                    "INSERT INTO stream_state (source_id, collection, listening, since, counters, refused, listeners, loss_detectable) \
                     VALUES ($1, $2, $3, $4, $5, $6::text[]::inet[], $7, $8) \
                     ON CONFLICT (source_id, collection) DO UPDATE SET listening = EXCLUDED.listening, since = EXCLUDED.since, \
                     counters = EXCLUDED.counters, refused = EXCLUDED.refused, listeners = EXCLUDED.listeners, \
                     loss_detectable = EXCLUDED.loss_detectable",
                    &[&source.id, &collection, &l.listening, &l.since.millis(), &counters, &refused, &listeners, &l.loss_detectable],
                )?;
            }
            Ok(())
        })
    }

    /// A `listen` collection that is due and has no confirmed setting: it does not run, and
    /// its status is `disabled` with the code `listening_not_enabled` (scope 1). When it
    /// listened before, the time since its last drain is a gap `not_listening`.
    pub(crate) fn mark_not_listening(&self, source: &SourceRecord, collection: &str, now: Moment) -> Result<()> {
        self.transaction(|tx| {
            tx.execute(
                "INSERT INTO availability (source_id, collection, status, last_attempt, last_success, last_outcome, last_code) \
                 VALUES ($1, $2, $3, $4, NULL, NULL, $5) \
                 ON CONFLICT (source_id, collection) DO UPDATE SET status = EXCLUDED.status, \
                 last_attempt = EXCLUDED.last_attempt, last_outcome = NULL, last_code = EXCLUDED.last_code",
                &[&source.id, &collection, &Status::Disabled.as_str(), &now.millis(), &CoreCode::ListeningNotEnabled.as_str()],
            )?;
            let drained = tx.query_opt(
                "SELECT drained_at FROM stream_state WHERE source_id = $1 AND collection = $2",
                &[&source.id, &collection],
            )?;
            if let Some(from) = drained.and_then(|r| r.get::<_, Option<i64>>(0)) {
                add_gap(tx, source.id, collection, Moment::from_millis(from), now, GapReason::NotListening)?;
            }
            Ok(())
        })
    }

    /// The listening state of one source x `listen` collection.
    pub fn stream_state(&self, source: SourceId, collection: &str) -> Result<Option<StreamStateView>> {
        Ok(self.listening_state(source)?.into_iter().find(|s| s.collection == collection))
    }

    /// The listening state of a source: one entry for each of its `listen` collections that
    /// has run.
    pub fn listening_state(&self, source: SourceId) -> Result<Vec<StreamStateView>> {
        let rows = self.client().query(
            "SELECT collection, listeners, listening, since, last_record_at, first_drain_at, drained_at, loss_detectable, \
                    refused::text[], counters FROM stream_state WHERE source_id = $1 ORDER BY collection",
            &[&source],
        )?;
        let mut views = Vec::new();
        for r in rows {
            let listeners: Value = serde_json::from_str(&r.get::<_, String>(1)).map_err(|_| StoreError::Corrupt("listeners"))?;
            let mut in_force = Vec::new();
            for l in listeners.as_array().into_iter().flatten() {
                in_force.push(ListenerInForce {
                    transport: l["transport"].as_str().ok_or(StoreError::Corrupt("listener"))?.to_owned(),
                    bind: l["bind"].as_str().and_then(|b| b.parse().ok()).ok_or(StoreError::Corrupt("listener"))?,
                    port: l["port"].as_u64().and_then(|p| u16::try_from(p).ok()).ok_or(StoreError::Corrupt("listener"))?,
                    in_clear: l["in_clear"].as_bool().unwrap_or(true),
                });
            }
            let refused: Vec<String> = r.get(8);
            let counters: BTreeMap<String, u64> = serde_json::from_str(&r.get::<_, String>(9)).map_err(|_| StoreError::Corrupt("counters"))?;
            views.push(StreamStateView {
                source_id: source,
                collection: r.get(0),
                listeners: in_force,
                listening: r.get(2),
                since: opt_moment(r.get(3)),
                last_record_at: opt_moment(r.get(4)),
                first_drain_at: opt_moment(r.get(5)),
                drained_at: opt_moment(r.get(6)),
                loss_detectable: r.get(7),
                refused_senders: refused.iter().filter_map(|a| a.split('/').next().and_then(|a| a.parse().ok())).collect(),
                counters,
            });
        }
        Ok(views)
    }

    /// The listening state of every source of a module on a target.
    pub fn listening_state_of(&self, target: &str, module: &str) -> Result<Vec<StreamStateView>> {
        let mut views = Vec::new();
        for source in self.sources()?.into_iter().filter(|s| s.target == target && s.module == module) {
            views.extend(self.listening_state(source.id)?);
        }
        Ok(views)
    }

    /// The gaps of a source that overlap a range, oldest first. `collection` narrows them to
    /// one collection.
    pub fn gaps(&self, source: SourceId, collection: Option<&str>, from: Moment, to: Moment) -> Result<Vec<Gap>> {
        let rows = self.client().query(
            "SELECT source_id, collection, from_at, to_at, reason FROM gaps \
             WHERE source_id = $1 AND from_at <= $3 AND to_at >= $2 AND ($4::text IS NULL OR collection = $4) \
             ORDER BY from_at, id",
            &[&source, &from.millis(), &to.millis(), &collection],
        )?;
        rows.iter().map(gap_from_row).collect()
    }

    /// The purges of a source whose horizon lies after `from`: what was deleted reaches
    /// into a range that starts at `from`.
    pub fn purges(&self, source: SourceId, dataset: Option<&str>, from: Moment) -> Result<Vec<PurgeRecord>> {
        let rows = self.client().query(
            "SELECT source_id, dataset, purged_at, before_at, deleted FROM event_purges \
             WHERE source_id = $1 AND before_at > $2 AND ($3::text IS NULL OR dataset = $3) ORDER BY purged_at, id",
            &[&source, &from.millis(), &dataset],
        )?;
        Ok(rows
            .iter()
            .map(|r| PurgeRecord {
                source_id: r.get(0),
                dataset: r.get(1),
                purged_at: Moment::from_millis(r.get(2)),
                before: Moment::from_millis(r.get(3)),
                deleted: to_u64(r.get(4)),
            })
            .collect())
    }

    /// The events of a dataset for a source or an entity over a time range, newest first,
    /// with a row limit and a continuation value, and the gaps and purges that overlap the
    /// range. A caller can tell an hour with no event from an hour inside a gap or before
    /// the purge horizon (scope 9).
    pub fn events(&self, query: &EventQuery) -> Result<EventPage> {
        let entity = match query.entity {
            Some(id) => match self.resolve_entity(id) {
                Ok(root) => Some(root),
                Err(StoreError::NoSuchEntity) => {
                    return Ok(EventPage { events: Vec::new(), next: None, gaps: Vec::new(), purges: Vec::new() });
                }
                Err(e) => return Err(e),
            },
            None => None,
        };
        let limit = query.limit.max(1);
        let fetch = i64::try_from(limit.saturating_add(1)).unwrap_or(i64::MAX);
        let (after_at, after_id) = match query.after {
            Some(c) => (Some(c.at.millis()), Some(c.id)),
            None => (None, None),
        };
        let rows = self.client().query(
            "SELECT id, source_id, collection, entity_id, dataset, at, recorded_at, time_in_future, fields FROM events \
             WHERE dataset = $3 AND at >= $4 AND at <= $5 \
             AND ($1::bigint IS NULL OR source_id = $1) AND ($2::bigint IS NULL OR entity_id = $2) \
             AND ($6::bigint IS NULL OR (at, id) < ($6::bigint, $7::bigint)) \
             ORDER BY at DESC, id DESC LIMIT $8",
            &[&query.source, &entity, &query.dataset, &query.from.millis(), &query.to.millis(), &after_at, &after_id, &fetch],
        )?;
        let mut events = Vec::new();
        for r in &rows {
            let fields: BTreeMap<Ident, TypedValue> =
                crate::strict::from_str(&r.get::<_, String>(8)).map_err(|_| StoreError::Corrupt("event"))?;
            events.push(EventRow {
                id: r.get(0),
                source_id: r.get(1),
                collection: r.get(2),
                entity_id: r.get(3),
                dataset: r.get(4),
                at: Moment::from_millis(r.get(5)),
                recorded_at: Moment::from_millis(r.get(6)),
                time_in_future: r.get(7),
                fields,
            });
        }
        let next = if events.len() > limit {
            events.truncate(limit);
            events.last().map(|e| EventCursor { at: e.at, id: e.id })
        } else {
            None
        };
        // The sources the events came from, or the one asked for: their gaps and purges.
        let mut sources: Vec<SourceId> = query.source.into_iter().collect();
        if sources.is_empty() {
            let rows = self.client().query(
                "SELECT DISTINCT source_id FROM events WHERE entity_id = $1 AND dataset = $2 ORDER BY 1",
                &[&entity, &query.dataset],
            )?;
            sources = rows.iter().map(|r| r.get(0)).collect();
        }
        let mut gaps = Vec::new();
        let mut purges = Vec::new();
        for source in sources {
            gaps.extend(self.gaps(source, None, query.from, query.to)?);
            purges.extend(self.purges(source, Some(&query.dataset), query.from)?);
        }
        Ok(EventPage { events, next, gaps, purges })
    }

    /// Overrides the keeping period of a dataset for one source, within the bounds of the
    /// manifest's grammar: 1 hour to 400 days. Anything else is refused with
    /// `keep_for_invalid` and the value in force stays.
    pub fn set_keep_for(&self, source: SourceId, dataset: &str, text: &str) -> Result<()> {
        let seconds = parse_duration(text).filter(|s| (KEEP_MIN..=KEEP_MAX).contains(s)).ok_or(StoreError::KeepForInvalid)?;
        let seconds = i64::try_from(seconds).map_err(|_| StoreError::KeepForInvalid)?;
        self.transaction(|tx| {
            if tx.query_opt("SELECT 1 FROM sources WHERE id = $1", &[&source])?.is_none() {
                return Err(StoreError::NoSuchSource);
            }
            tx.execute(
                "INSERT INTO source_keep_for (source_id, dataset, seconds) VALUES ($1, $2, $3) \
                 ON CONFLICT (source_id, dataset) DO UPDATE SET seconds = EXCLUDED.seconds",
                &[&source, &dataset, &seconds],
            )?;
            Ok(())
        })
    }

    /// Deletes the events older than the keeping period of their dataset (scope 7), and
    /// records what each purge deleted. `manifest_keep` gives the keeping period that the
    /// module declares for a dataset of a collection, in seconds; a per-source override
    /// wins over it, and 7 days apply when neither is set. Measures, runs and latest
    /// observations are never deleted.
    pub fn purge_events(&self, manifest_keep: &dyn Fn(&str, &str, &str) -> Option<u64>, now: Moment) -> Result<Vec<PurgeRecord>> {
        let kinds = self.client().query(
            "SELECT DISTINCT e.source_id, s.module, e.collection, e.dataset FROM events e JOIN sources s ON s.id = e.source_id \
             ORDER BY 1, 3, 4",
            &[],
        )?;
        let mut done = Vec::new();
        for row in kinds {
            let (source, module, collection, dataset): (SourceId, String, String, String) = (row.get(0), row.get(1), row.get(2), row.get(3));
            let record = self.transaction(|tx| {
                let overridden: Option<i64> = tx
                    .query_opt("SELECT seconds FROM source_keep_for WHERE source_id = $1 AND dataset = $2", &[&source, &dataset])?
                    .map(|r| r.get(0));
                let keep = overridden.map(to_u64).or_else(|| manifest_keep(&module, &collection, &dataset)).unwrap_or(DEFAULT_KEEP_SECS);
                let before = now.minus(Duration::from_secs(keep));
                let deleted = tx.execute(
                    "delete from events WHERE source_id = $1 AND collection = $2 AND dataset = $3 AND at < $4",
                    &[&source, &collection, &dataset, &before.millis()],
                )?;
                if deleted == 0 {
                    return Ok(None);
                }
                let count = i64::try_from(deleted).unwrap_or(i64::MAX);
                tx.execute(
                    "INSERT INTO event_purges (source_id, dataset, purged_at, before_at, deleted) VALUES ($1, $2, $3, $4, $5)",
                    &[&source, &dataset, &now.millis(), &before.millis(), &count],
                )?;
                Ok(Some(PurgeRecord { source_id: source, dataset: dataset.clone(), purged_at: now, before, deleted }))
            })?;
            done.extend(record);
        }
        Ok(done)
    }
}

/// The outcome of a run that ended because the database refused a batch: the core's own
/// code, in the one outcome that the module runtime's `ok` is not.
pub fn storage_failure() -> (RunOutcome, &'static str) {
    (RunOutcome::ModuleOutcome, CoreCode::StorageFailed.as_str())
}
