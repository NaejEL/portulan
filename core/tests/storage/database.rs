//! The store as a database: the server, the migrations, what is stored and how it reads
//! back (AC1, AC2, AC5 to AC9).

use super::helpers::*;
use super::server;
use portulan_core::store::{MIGRATIONS, SeriesPoint, Store, StoreError};
use portulan_core::{TypedValue, Unit};
use postgres::{Client, NoTls};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn raw_client() -> Client {
    Client::connect(&server::connection(), NoTls).expect("connect to the test server")
}

fn count(client: &mut Client, schema: &str, table: &str) -> i64 {
    client.query_one(&format!("SELECT count(*) FROM \"{schema}\".{table}"), &[]).expect("count rows").get(0)
}

fn files_under(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("read a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn core_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn storage_server_is_real() {
    let (store, _) = server::fresh();
    let version = store.server_version().expect("SELECT version()");
    assert!(version.starts_with("PostgreSQL"), "{version}");
}

#[test]
fn missing_server_fails_loudly() {
    let temp = Temp::new();
    let nothing = temp.path().join("nothing-listens-here");
    fs::create_dir_all(&nothing).expect("create a folder");
    assert!(Store::open_in_schema(&server::connection_in(&nothing), "t_missing").is_err());
    let helper = std::panic::catch_unwind(|| server::store_on(&nothing, "t_missing"));
    assert!(helper.is_err(), "the helper must panic when no server answers");
}

#[test]
fn migrations_apply_once() {
    // The list of the binary names every file of the folder, in file-name order.
    let mut files: Vec<String> = fs::read_dir(core_dir().join("migrations"))
        .expect("read the migrations folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let known: Vec<&str> = MIGRATIONS.iter().map(|(name, _)| *name).collect();
    assert_eq!(files, known);
    assert!(files.iter().all(|f| f.ends_with(".sql")));

    let (store, schema) = server::fresh();
    let version = store.schema_version().expect("read the version");
    assert_eq!(version, i32::try_from(files.len()).expect("small"), "the version is that of the last migration");
    let mut client = raw_client();
    assert_eq!(count(&mut client, &schema, "schema_migrations"), i64::try_from(files.len()).expect("small"));
    let before = server::shape(&schema);
    assert!(before.0 > 5, "the migration made the tables: {before:?}");

    // A second open applies none.
    let again = server::store_on(&server::server().socket_dir, &schema);
    assert_eq!(again.schema_version().expect("read the version"), version);
    assert_eq!(count(&mut client, &schema, "schema_migrations"), i64::try_from(files.len()).expect("small"));
    assert_eq!(server::shape(&schema), before);

    // A database written by a newer core is refused, and left as it was.
    client
        .execute(&format!("INSERT INTO \"{schema}\".schema_migrations (version, name, applied_at) VALUES (9999, 'x', 0)"), &[])
        .expect("record a newer version");
    let refused = Store::open_in_schema(&server::connection(), &schema).expect_err("a newer schema is refused");
    assert!(matches!(refused, StoreError::SchemaTooNew { found: 9999, .. }), "{refused}");
    assert_eq!(refused.code().map(|c| c.as_str()), Some("schema_too_new"));
    assert_eq!(server::shape(&schema), before);
    assert_eq!(count(&mut client, &schema, "schema_migrations"), i64::try_from(files.len()).expect("small") + 1);
}

#[test]
fn storage_needs_no_schema_change_for_new_names() {
    let module = "zorblax_probe";
    let measure = "quuxel.flux";
    let state = "quuxel.phase";
    let words = ["wibbly", "wobbly"];
    let dataset = "quuxel.tally";
    let fields = ["alpha_q", "beta_q", "gamma_q"];
    let link = "zorb_feeds";
    let scheme = "zorb_tag";
    let names = [module, measure, state, words[0], words[1], dataset, fields[0], fields[1], fields[2], link, scheme];

    // None of the names is in the core's sources or migrations.
    let mut files = Vec::new();
    files_under(&core_dir().join("src"), &mut files);
    files_under(&core_dir().join("migrations"), &mut files);
    assert!(files.len() > 10);
    for file in files {
        let text = fs::read_to_string(&file).expect("read a file");
        for name in names {
            assert!(!text.contains(name), "{name} appears in {}", file.display());
        }
    }

    let (store, schema) = server::fresh();
    let before = server::shape(&schema);
    let doc = Doc::new(module, "tally");
    let source = make_source(&store, module, "t1", None, None);
    let a = with(
        with(
            with(
                doc.entity("equipment", Some("a"), Some("Unit A"), &[(scheme, "tag-1")], "module_in_read"),
                "measures",
                json!([{ "name": measure, "value": 3.5, "unit": "Cel" }]),
            ),
            "states",
            json!([{ "name": state, "type": "word", "value": words[1] }]),
        ),
        "records",
        json!([{ "dataset": dataset, "fields": {
            fields[0]: { "type": "text", "value": doc.env("one") },
            fields[1]: { "type": "boolean", "value": true },
            fields[2]: { "type": "quantity", "value": 2, "unit": "By" },
        } }]),
    );
    let b = doc.entity("equipment", Some("b"), Some("Unit B"), &[(scheme, "tag-2")], "module_in_read");
    let link_json = json!({ "type": link, "from": "a", "to": "b" });
    put(&store, &source, "tally", t0(), doc.output(&t0().to_rfc3339(), vec![a, b], vec![link_json]));

    let ids = store.entities().expect("list the entities");
    assert_eq!(ids.len(), 2);
    let mut seen = Vec::new();
    for id in ids {
        let v = view(&store, id);
        let o = &v.observations[0];
        seen.push((o.entity.name.as_ref().map(|n| n.untrusted_text.clone()), v));
    }
    seen.sort_by(|x, y| x.0.cmp(&y.0));
    let (_, a_view) = &seen[0];
    let (_, b_view) = &seen[1];
    assert_eq!(a_view.identifiers[0].scheme, scheme);
    let entity = &a_view.observations[0].entity;
    assert_eq!(entity.measures[0].name.as_str(), measure);
    assert_eq!(entity.states[0].name.as_str(), state);
    assert!(matches!(&entity.states[0].value, TypedValue::Word(w) if w.as_str() == words[1]));
    assert_eq!(entity.records[0].dataset.as_str(), dataset);
    let keys: Vec<&str> = entity.records[0].fields.keys().map(|k| k.as_str()).collect();
    assert_eq!(keys, fields);
    let series = store.series(a_view.id, measure, None, t0(), t0()).expect("read the series");
    assert_eq!(series, [SeriesPoint { at: t0(), value: 3.5, unit: Unit::Celsius }]);
    assert_eq!(a_view.links.len(), 1);
    assert_eq!(a_view.links[0].kind, link);
    assert_eq!((a_view.links[0].from, a_view.links[0].to), (a_view.id, b_view.id));

    assert_eq!(server::shape(&schema), before, "no table or column was added for the new names");
}

#[test]
fn untrusted_text_stored_verbatim() {
    let evil = "'); DROP TABLE x; --\u{202E}\u{200B}\u{0001}";
    let (store, schema) = server::fresh();
    let before = server::shape(&schema);
    let doc = Doc::new("gizmo_probe", "served");
    let source = make_source(&store, "gizmo_probe", "t1", None, None);
    let entity = with(
        with(
            doc.entity("equipment", Some("a"), Some(evil), &[("machine_id", evil)], "module_in_read"),
            "states",
            json!([{ "name": "gizmo.note", "type": "text", "value": doc.env(evil) }]),
        ),
        "records",
        json!([{ "dataset": "gizmo.rows", "fields": { "label": { "type": "text", "value": doc.env(evil) } } }]),
    );
    put(&store, &source, "served", t0(), doc.output(&t0().to_rfc3339(), vec![entity], vec![]));

    let ids = store.entities().expect("list the entities");
    assert_eq!(ids.len(), 1);
    let v = view(&store, ids[0]);
    assert_eq!(v.identifiers[0].value, evil);
    let e = &v.observations[0].entity;
    let name = e.name.as_ref().expect("a name");
    assert_eq!(name.untrusted_text, evil);
    assert_eq!(name.provenance.module.as_str(), "gizmo_probe");
    assert_eq!(name.provenance.collection.as_str(), "served");
    assert_eq!(e.identifiers[0].value.untrusted_text, evil);
    match &e.states[0].value {
        TypedValue::Text(t) => {
            assert_eq!(t.untrusted_text, evil);
            assert_eq!(t.provenance.module.as_str(), "gizmo_probe");
        }
        other => panic!("a text state, got {other:?}"),
    }
    let field = e.records[0].fields.values().next().expect("a field");
    assert!(matches!(field, TypedValue::Text(t) if t.untrusted_text == evil && t.provenance.collection.as_str() == "served"));

    assert_eq!(server::shape(&schema), before);
    let mut client = raw_client();
    let stray: i64 = client
        .query_one("SELECT count(*) FROM information_schema.tables WHERE table_schema = $1 AND table_name = 'x'", &[&schema])
        .expect("look for a table x")
        .get(0);
    assert_eq!(stray, 0);
}

fn temperature(doc: &Doc, value: f64, unit: &str) -> serde_json::Value {
    with(
        doc.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-8")], "module_in_read"),
        "measures",
        json!([{ "name": "temperature", "value": value, "unit": unit, "component": doc.env("cpu0") }]),
    )
}

#[test]
fn measures_are_a_time_series_in_canonical_units() {
    let (store, _) = server::fresh();
    let doc = Doc::new("gizmo_probe", "served");
    let source = make_source(&store, "gizmo_probe", "t1", None, None);
    let (t1, t2, t3) = (at(60), at(120), at(180));
    let first = doc.output(&t1.to_rfc3339(), vec![temperature(&doc, 47500.0, "mCel")], vec![]);
    let second = doc.output(&t2.to_rfc3339(), vec![temperature(&doc, 48.0, "Cel")], vec![]);
    let gone = with(
        doc.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-8")], "module_in_read"),
        "not_provided",
        json!(["measures.temperature"]),
    );
    let third = doc.output(&t3.to_rfc3339(), vec![gone], vec![]);
    put(&store, &source, "served", t1, first);
    put(&store, &source, "served", t2, second);
    put(&store, &source, "served", t3, third);

    let ids = store.entities().expect("list the entities");
    assert_eq!(ids.len(), 1);
    let id = ids[0];
    let points = |component: Option<&str>, from, to| store.series(id, "temperature", component, from, to).expect("series");
    assert_eq!(
        points(Some("cpu0"), t1, t3),
        [SeriesPoint { at: t1, value: 47.5, unit: Unit::Celsius }, SeriesPoint { at: t2, value: 48.0, unit: Unit::Celsius }]
    );
    assert_eq!(points(Some("cpu0"), t2, t3), [SeriesPoint { at: t2, value: 48.0, unit: Unit::Celsius }]);
    assert!(points(Some("cpu1"), t1, t3).is_empty());
    assert!(points(None, t1, t3).is_empty());

    let v = store.entity(id, t3).expect("read").expect("the entity exists");
    let current = &v.observations[0].entity;
    assert!(current.measures.is_empty(), "48 is not the current value");
    assert_eq!(current.not_provided, ["measures.temperature"]);
    assert_eq!(v.observations[0].observed_at, t3);
}

#[test]
fn current_view_holds_latest_per_source() {
    let (store, _) = server::fresh();
    let da = Doc::new("gizmo_a", "served");
    let db = Doc::new("gizmo_b", "served");
    let a = make_source(&store, "gizmo_a", "t1", None, None);
    let b = make_source(&store, "gizmo_b", "t2", None, None);
    let mode = |value: &str| json!([{ "name": "gizmo.mode", "type": "word", "value": value }]);
    let peer = |d: &Doc| d.entity("equipment", Some("peer"), Some("Peer"), &[("hostname", "peer.example")], "seen_from_outside");
    let first_a = da.output(
        &at(10).to_rfc3339(),
        vec![
            with(da.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-1")], "module_in_read"), "states", mode("calm")),
            peer(&da),
        ],
        vec![json!({ "type": "runs_on", "from": "box", "to": "peer" })],
    );
    let doc_b = db.output(
        &at(20).to_rfc3339(),
        vec![with(db.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-1")], "module_in_read"), "states", mode("busy"))],
        vec![],
    );
    put(&store, &a, "served", at(10), first_a);
    put(&store, &b, "served", at(20), doc_b.clone());

    let ids: Vec<i64> = store.entities().expect("list");
    assert_eq!(ids.len(), 2, "the box and its peer");
    let boxed = ids
        .iter()
        .map(|id| view(&store, *id))
        .find(|v| v.observations.len() == 2)
        .expect("the entity both sources report");
    assert_eq!(boxed.observations.len(), 2);
    let by_source = |source: i64| boxed.observations.iter().find(|o| o.source_id == source).expect("an observation");
    let (oa, ob) = (by_source(a.id), by_source(b.id));
    assert_eq!((oa.module.as_str(), oa.collection.as_str(), oa.observed_at), ("gizmo_a", "served", at(10)));
    assert_eq!((ob.module.as_str(), ob.collection.as_str(), ob.observed_at), ("gizmo_b", "served", at(20)));
    assert!(matches!(&oa.entity.states[0].value, TypedValue::Word(w) if w.as_str() == "calm"));
    assert!(matches!(&ob.entity.states[0].value, TypedValue::Word(w) if w.as_str() == "busy"));
    assert_eq!(boxed.links.len(), 1);

    // A second run of A replaces A's latest observation, and only A's.
    let second_a = da.output(
        &at(70).to_rfc3339(),
        vec![
            with(
                with(
                    with(
                        da.entity("equipment", Some("box"), Some("Box"), &[("machine_id", "m-1")], "module_in_read"),
                        "states",
                        mode("busy"),
                    ),
                    "records",
                    json!([{ "dataset": "gizmo.rows", "fields": { "label": { "type": "text", "value": da.env("row0") } } }]),
                ),
                "not_provided",
                json!(["measures.gizmo.heat"]),
            ),
            peer(&da),
        ],
        vec![json!({ "type": "hosts", "from": "peer", "to": "box" })],
    );
    put(&store, &a, "served", at(70), second_a.clone());
    let after = view(&store, boxed.id);
    assert_eq!(after.observations.len(), 2);
    let by_source = |source: i64| after.observations.iter().find(|o| o.source_id == source).expect("an observation");
    assert_eq!(by_source(a.id).entity, second_a.entities[0]);
    assert_eq!(by_source(a.id).observed_at, at(70));
    assert_eq!(by_source(b.id).entity, doc_b.entities[0]);
    assert_eq!(by_source(b.id).observed_at, at(20));
    assert_eq!(after.links.len(), 1);
    assert_eq!(after.links[0].kind, "hosts");
    assert_eq!(after.links[0].source_id, a.id);
}
