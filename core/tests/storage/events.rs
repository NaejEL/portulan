//! Events (SPEC-stream-ingestion-and-event-storage scopes 6, 7 and 9): appended and not
//! replaced, stored under names that are data, kept for their period and read back with the
//! gaps and the purge horizon that tell an hour with no event from an hour that is lost.

use super::fakes::{collected_body, hello_body};
use super::helpers::*;
use super::server;
use super::streams::{EXAMPLE, PROBE, Stream, TARGET, message, pushed, text_of};
use portulan_core::availability::{RunOutcome, Status};
use portulan_core::clock::Moment;
use portulan_core::collect::{CommandLauncher, LauncherSpec, RunResult, SourceRecord};
use portulan_core::store::{EventQuery, EventRow, Store};
use portulan_core::{EventMarker, Ident, Name};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn markers(datasets: &[(&str, &str)]) -> portulan_core::store::EventMarkers {
    datasets
        .iter()
        .map(|(dataset, time)| {
            (Name::new(dataset).expect("a dataset name"), EventMarker { time: Ident::new(time).expect("a field name"), keep_for: None })
        })
        .collect()
}

/// A record of a dataset: a time field and a text field holding the label.
fn record(doc: &Doc, dataset: &str, time_field: &str, when: Moment, label: &str) -> Value {
    let mut fields = Map::new();
    fields.insert(time_field.to_owned(), json!({ "type": "timestamp", "value": when.to_rfc3339() }));
    fields.insert("label".to_owned(), json!({ "type": "text", "value": doc.env(label) }));
    json!({ "dataset": dataset, "fields": fields })
}

/// An output with one entity that carries these records (and a measure).
fn output(doc: &Doc, at: Moment, records: Vec<Value>) -> portulan_core::CollectorOutput {
    let entity = doc.entity("equipment", Some("box"), None, &[("machine_id", "m-1")], "module_in_read");
    let entity = with(entity, "measures", json!([{ "name": "gizmo.heat", "value": 21.5, "unit": "Cel" }]));
    let entity = if records.is_empty() { entity } else { with(entity, "records", Value::Array(records)) };
    doc.output(&at.to_rfc3339(), vec![entity], vec![])
}

fn failed_run(at: Moment) -> RunResult {
    RunResult {
        outcome: RunOutcome::ExecutorError,
        code: Some("example.broken".to_owned()),
        http_status: None,
        status: Status::Error,
        started_at: at,
        finished_at: at,
        executor: None,
        output: None,
        collected_at: None,
        cancelled: false,
    }
}

fn run(store: &Store, source: &SourceRecord, doc: &Doc, at: Moment, records: Vec<Value>, events: &portulan_core::store::EventMarkers) {
    let result = ok_run(output(doc, at, records), at);
    store.record_run_with(source, "served", &result, events).expect("record a run");
}

fn query(source: &SourceRecord, dataset: &str) -> EventQuery {
    EventQuery {
        source: Some(source.id),
        entity: None,
        dataset: dataset.to_owned(),
        from: t0().minus(Duration::from_secs(86_400)),
        to: t0().plus(Duration::from_secs(86_400 * 30)),
        limit: 1000,
        after: None,
    }
}

fn count(store: &Store, source: &SourceRecord, dataset: &str) -> usize {
    store.events(&query(source, dataset)).expect("read the events").events.len()
}

/// The rows of a dataset in the latest observation of the entity.
fn latest_rows(store: &Store, dataset: &str) -> usize {
    let id = store.entities().expect("list")[0];
    view(store, id).observations.iter().map(|o| o.entity.records.iter().filter(|r| r.dataset.as_str() == dataset).count()).sum()
}

#[test]
fn event_write_rules() {
    let (store, _) = server::fresh();
    let source = make_source(&store, MODULE, "t1", None, None);
    let doc = Doc::new(MODULE, "served");
    let events = markers(&[("gizmo.beat", "time")]);
    let beat = |minute: u64| record(&doc, "gizmo.beat", "time", t0().minus(Duration::from_secs(3600)).plus(Duration::from_secs(60 * minute)), "beat");
    let row = |label: &str| record(&doc, "gizmo.rows", "time", t0(), label);

    // Two runs returning 2 then 3 events leave 5.
    run(&store, &source, &doc, at(0), vec![beat(1), beat(2), row("a"), row("b")], &events);
    assert_eq!(count(&store, &source, "gizmo.beat"), 2);
    run(&store, &source, &doc, at(60), vec![beat(3), beat(4), beat(5), row("c")], &events);
    assert_eq!(count(&store, &source, "gizmo.beat"), 5);

    // A run returning none leaves 5; the rows of the dataset without `event` are the last
    // run's alone.
    run(&store, &source, &doc, at(120), vec![row("d")], &events);
    assert_eq!(count(&store, &source, "gizmo.beat"), 5);
    assert_eq!(latest_rows(&store, "gizmo.rows"), 1);
    assert_eq!(latest_rows(&store, "gizmo.beat"), 0, "an event is not part of the latest observation");

    // A failed run changes neither.
    store.record_run_with(&source, "served", &failed_run(at(180)), &events).expect("record a failed run");
    assert_eq!(count(&store, &source, "gizmo.beat"), 5);
    assert_eq!(latest_rows(&store, "gizmo.rows"), 1);

    // Each event keeps its own time and the instant of the run that stored it.
    let page = store.events(&query(&source, "gizmo.beat")).expect("read");
    assert!(page.events.windows(2).all(|w| w[0].at >= w[1].at), "newest first");
    assert_eq!(page.events.iter().filter(|e| e.recorded_at == at(60)).count(), 3);
    assert!(page.events.iter().all(|e| !e.time_in_future));
}

#[test]
fn event_time_in_the_future_is_flagged_not_refused() {
    let (store, _) = server::fresh();
    let source = make_source(&store, MODULE, "t1", None, None);
    let doc = Doc::new(MODULE, "served");
    let events = markers(&[("gizmo.beat", "time")]);
    let soon = record(&doc, "gizmo.beat", "time", at(0).plus(Duration::from_secs(3000)), "soon");
    let later = record(&doc, "gizmo.beat", "time", at(0).plus(Duration::from_secs(3601)), "later");
    run(&store, &source, &doc, at(0), vec![soon, later], &events);
    let rows = store.events(&query(&source, "gizmo.beat")).expect("read").events;
    assert_eq!(rows.len(), 2, "none is rejected for its time");
    assert_eq!(rows.iter().map(|r| r.time_in_future).collect::<Vec<_>>(), [true, false]);
}

/// The text of every file under these folders.
fn tree_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(dir).expect("read a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&tree_text(&path));
        } else if let Ok(part) = fs::read_to_string(&path) {
            text.push_str(&part);
        }
    }
    text
}

#[test]
fn event_names_are_data() {
    let names = ["zq_wobble", "zq_when", "zq_flux", "zq_module"];
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let code = format!("{}{}", tree_text(&crate_dir.join("src")), tree_text(&crate_dir.join("migrations")));
    for name in names {
        assert!(!code.contains(name), "{name} is already in the core");
    }

    let (store, schema) = server::fresh();
    let source = make_source(&store, "zq_module", "t1", None, None);
    let doc = Doc::new("zq_module", "zq_collection");
    let before = server::shape(&schema);
    let mut fields = Map::new();
    fields.insert("zq_when".to_owned(), json!({ "type": "timestamp", "value": at(0).to_rfc3339() }));
    fields.insert("zq_flux".to_owned(), json!({ "type": "quantity", "value": 4.5, "unit": "1" }));
    fields.insert("zq_note".to_owned(), json!({ "type": "text", "value": doc.env("a note") }));
    let one = json!({ "dataset": "zq_wobble", "fields": fields });
    let events = markers(&[("zq_wobble", "zq_when")]);
    let entity = with(doc.entity("equipment", Some("box"), None, &[("machine_id", "m-1")], "module_in_read"), "records", json!([one]));
    let result = ok_run(doc.output(&at(0).to_rfc3339(), vec![entity], vec![]), at(0));
    store.record_run_with(&source, "zq_collection", &result, &events).expect("record a run");
    assert_eq!(server::shape(&schema), before, "the set of tables and columns is the same");

    let page = store.events(&query(&source, "zq_wobble")).expect("read");
    assert_eq!(page.events.len(), 1);
    let row: &EventRow = &page.events[0];
    assert_eq!(row.dataset, "zq_wobble");
    assert_eq!(row.collection, "zq_collection");
    let keys: BTreeSet<&str> = row.fields.keys().map(Ident::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["zq_flux", "zq_note", "zq_when"]));
    assert_eq!(text_of(row, "zq_note"), "a note");
}

#[test]
fn purge_follows_keep_for() {
    let (store, _) = server::fresh();
    let source = make_source(&store, MODULE, "t1", None, None);
    let doc = Doc::new(MODULE, "served");
    let events = markers(&[("gizmo.hour", "time"), ("gizmo.week", "time"), ("gizmo.over", "time")]);
    let now = t0().plus(Duration::from_secs(10 * 86_400));
    let before = |seconds: u64| now.minus(Duration::from_secs(seconds));

    // A run long ago with a measure, and a run now with events of three datasets.
    run(&store, &source, &doc, at(0), vec![], &events);
    let records = vec![
        record(&doc, "gizmo.hour", "time", before(5400), "old"),
        record(&doc, "gizmo.hour", "time", before(1800), "new"),
        record(&doc, "gizmo.week", "time", before(8 * 86_400), "old"),
        record(&doc, "gizmo.week", "time", before(6 * 86_400), "new"),
        record(&doc, "gizmo.over", "time", before(3 * 3600), "old"),
        record(&doc, "gizmo.over", "time", before(5400), "new"),
    ];
    run(&store, &source, &doc, now, records, &events);
    // The manifest says one hour for the first dataset and nothing for the others; the user
    // keeps the third for two hours, which only that value may set.
    let keep = |_: &str, _: &str, dataset: &str| (dataset == "gizmo.hour").then_some(3600);
    store.set_keep_for(source.id, "gizmo.over", "2h").expect("override");
    assert!(store.set_keep_for(source.id, "gizmo.over", "30min").is_err(), "below one hour");
    assert!(store.set_keep_for(source.id, "gizmo.over", "500d").is_err(), "above 400 days");

    let id = store.entities().expect("list")[0];
    let (points, runs) = (store.series(id, "gizmo.heat", None, at(0), now).expect("series").len(), store.runs(source.id).expect("runs").len());
    let done = store.purge_events(&keep, now).expect("purge");
    assert_eq!(done.len(), 3, "{done:?}");
    let of = |dataset: &str| done.iter().find(|p| p.dataset == dataset).unwrap_or_else(|| panic!("no purge of {dataset}"));
    assert_eq!((of("gizmo.hour").deleted, of("gizmo.hour").before), (1, before(3600)));
    assert_eq!((of("gizmo.week").deleted, of("gizmo.week").before), (1, before(7 * 86_400)));
    assert_eq!((of("gizmo.over").deleted, of("gizmo.over").before), (1, before(2 * 3600)));
    assert!(done.iter().all(|p| p.purged_at == now));
    for dataset in ["gizmo.hour", "gizmo.week", "gizmo.over"] {
        let rows = store.events(&query(&source, dataset)).expect("read").events;
        assert_eq!(rows.len(), 1, "{dataset}");
        assert_eq!(text_of(&rows[0], "label"), "new");
    }
    let recorded = store.purges(source.id, Some("gizmo.hour"), t0()).expect("purges");
    assert_eq!((recorded.len(), recorded[0].before, recorded[0].deleted), (1, before(3600), 1));

    // Measures, runs and the latest observation are never deleted.
    assert_eq!(store.series(id, "gizmo.heat", None, at(0), now).expect("series").len(), points);
    assert_eq!(store.runs(source.id).expect("runs").len(), runs);
    assert_eq!(view(&store, id).observations.len(), 1);
    // Nothing is left to delete the second time, and nothing is recorded.
    assert!(store.purge_events(&keep, now).expect("purge").is_empty());
}

#[test]
fn purge_runs_every_hour() {
    // The probe module keeps its events for one hour; its collection runs every 30 minutes.
    let s = Stream::new();
    let id = s.source(PROBE);
    s.confirm(PROBE, &["tcp"]);
    s.store.set_interval(id, "pushed", "30min").expect("an interval");
    s.arranged.push(&pushed(), &message("old", 1));
    s.run_to(0);
    assert_eq!(s.events(id).len(), 1);
    s.run_to(3700);
    assert_eq!(s.events(id).len(), 1, "the first hour has not passed since its time");
    s.run_to(7300);
    assert!(s.events(id).is_empty());
    let purges = s.store.purges(id, Some("probe_event"), t0()).expect("purges");
    assert_eq!(purges.len(), 1, "{purges:?}");
    assert_eq!((purges[0].deleted, purges[0].before, purges[0].purged_at), (1, at(3600), at(7200)));
}

/// An executor in a few lines of shell: it says the hello it finds in its folder and answers
/// every request with the body it finds there.
const EXECUTOR: &str = r#"hello=$(cat "$1/hello.json")
body=$(cat "$1/body.json")
printf '%s\n' "$hello"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed 's/.*"id":"\([^"]*\)".*/\1/')
  printf '%s\n' "{\"v\":\"0.1\",\"id\":\"e-0002\",\"type\":\"collected\",\"re\":\"$id\",\"body\":$body}"
done
"#;

#[test]
fn pulled_events_are_appended() {
    let s = Stream::new();
    let id = s.source(EXAMPLE);
    // A child process for each run, as in production: it says hello and answers each
    // request with a list of events.
    let work = Temp::new();
    let hello = json!({ "v": "0.1", "id": "e-0001", "type": "hello", "re": null, "body": hello_body(&["http"], "ok") });
    let inner = json!({ "events": [{ "at": "2026-12-12T07:59:00Z", "text": "pulled event" }] }).to_string();
    fs::write(work.path().join("hello.json"), hello.to_string()).expect("write the hello");
    fs::write(work.path().join("body.json"), collected_body(&[inner.as_str()]).to_string()).expect("write the body");
    let script = work.path().join("executor.sh");
    fs::write(&script, EXECUTOR).expect("write the script");
    let mut spec = LauncherSpec::command("/bin/sh");
    spec.args = vec![script.display().to_string(), work.path().display().to_string()];
    s.factory.add(TARGET, Arc::new(CommandLauncher::from_spec(&spec)));

    s.run_to(600);
    let runs = s.runs_of(id, "recent_events");
    assert_eq!(runs.iter().map(|r| r.outcome).collect::<Vec<_>>(), [RunOutcome::Ok; 3]);
    let rows = s.events_of(id, "example_pulled_event").events;
    assert_eq!(rows.len(), 3, "three runs' worth of events");
    assert_eq!(rows.iter().map(|r| r.recorded_at).collect::<BTreeSet<_>>().len(), 3);
    assert!(rows.iter().all(|r| text_of(r, "text") == "pulled event"));
}

#[test]
fn events_read_with_gaps() {
    let s = Stream::new();
    let id = s.source(PROBE);
    s.confirm(PROBE, &["tcp"]);
    for (text, seconds) in [("e1", 11), ("e2", 12), ("e3", 13), ("e4", 14), ("e5", 15)] {
        s.arranged.push(&pushed(), &message(text, seconds));
    }
    s.run_to(0);
    // The receiver's buffer overflowed between the first drain and the second.
    s.arranged.set_full(&pushed(), 3);
    s.run_to(10);

    let ask = |from: u64, to: u64, limit: usize, after| EventQuery {
        source: Some(id),
        entity: None,
        dataset: "probe_event".to_owned(),
        from: at(from),
        to: at(to),
        limit,
        after,
    };
    // Newest first, a page at a time, with the continuation value of each page.
    let first = s.store.events(&ask(0, 20, 2, None)).expect("read");
    assert_eq!(first.events.iter().map(|e| text_of(e, "text")).collect::<Vec<_>>(), ["e5", "e4"]);
    let second = s.store.events(&ask(0, 20, 2, first.next)).expect("read");
    assert_eq!(second.events.iter().map(|e| text_of(e, "text")).collect::<Vec<_>>(), ["e3", "e2"]);
    let third = s.store.events(&ask(0, 20, 2, second.next)).expect("read");
    assert_eq!(third.events.iter().map(|e| text_of(e, "text")).collect::<Vec<_>>(), ["e1"]);
    assert!(first.next.is_some() && second.next.is_some() && third.next.is_none());

    // The range that holds the gap returns it; a range elsewhere does not.
    assert_eq!(first.gaps.len(), 1, "{:?}", first.gaps);
    assert_eq!((first.gaps[0].from, first.gaps[0].to), (at(0), at(10)));
    let elsewhere = s.store.events(&ask(100, 200, 10, None)).expect("read");
    assert!(elsewhere.events.is_empty() && elsewhere.gaps.is_empty() && elsewhere.purges.is_empty());

    // The same events are read for the entity that holds them.
    let entity: EventRow = first.events[0].clone();
    let by_entity = s.store.events(&EventQuery { source: None, entity: Some(entity.entity_id), ..ask(0, 20, 10, None) }).expect("read");
    assert_eq!(by_entity.events.len(), 5);
    assert_eq!(by_entity.gaps.len(), 1);

    // After a purge, the range reaches before the horizon and says so.
    let done = s.store.purge_events(&|_, _, _| Some(3600), at(7200)).expect("purge");
    assert_eq!(done.len(), 1);
    let purged = s.store.events(&ask(0, 20, 10, None)).expect("read");
    assert!(purged.events.is_empty());
    assert_eq!(purged.purges.len(), 1, "{:?}", purged.purges);
    assert_eq!((purged.purges[0].before, purged.purges[0].deleted), (at(3600), 5));
    assert_eq!(purged.gaps.len(), 1, "the gap outlives the events");
    // A range that starts after the horizon is not before it.
    let after = s.store.events(&ask(4000, 5000, 10, None)).expect("read");
    assert!(after.purges.is_empty());
}
