//! Merging of entities, corrections, coverage, links, absence and the target's address
//! (AC27 to AC33, AC39).

use super::helpers::*;
use super::server;
use portulan_core::availability::RunOutcome;
use portulan_core::collect::source::{TARGET_ADMIN_KEY, TARGET_KEY};
use portulan_core::collect::{RunResult, SourceRecord};
use portulan_core::store::Store;
use portulan_core::{Coverage, EntityType};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn ent(doc: &Doc, kind: &str, key: Option<&str>, ids: &[(&str, &str)]) -> Value {
    doc.entity(kind, key, None, ids, "module_in_read")
}

/// The documents of a source: the names of the modules of these tests live as long as the
/// process.
fn doc_of(source: &SourceRecord, collection: &'static str) -> Doc {
    Doc::new(Box::leak(source.module.clone().into_boxed_str()), collection)
}

fn degree(text: &str) -> Coverage {
    match text {
        "declared" => Coverage::Declared,
        "seen_from_outside" => Coverage::SeenFromOutside,
        "module_in_read" => Coverage::ModuleInRead,
        _ => Coverage::ModuleWithRoles,
    }
}

fn count(store: &Store) -> usize {
    store.entities().expect("list the entities").len()
}

#[test]
fn merge_strong_identifier_alone() {
    let (store, _) = server::fresh();
    let a = make_source(&store, "gizmo_a", "t1", None, None);
    let b = make_source(&store, "gizmo_b", "t2", None, None);
    for (n, scheme) in ["machine_id", "serial_number"].into_iter().enumerate() {
        let before = count(&store);
        let (da, db) = (doc_of(&a, "served"), doc_of(&b, "served"));
        let (host, mac) = (format!("one-{n}.example"), format!("00:00:5e:00:53:0{n}"));
        let one = ent(&da, "equipment", Some("box"), &[(scheme, "x-1"), ("hostname", host.as_str())]);
        let two = ent(&db, "equipment", Some("box"), &[(scheme, "x-1"), ("mac_address", mac.as_str())]);
        put(&store, &a, "served", at(10), da.output(&at(10).to_rfc3339(), vec![one], vec![]));
        put(&store, &b, "served", at(20), db.output(&at(20).to_rfc3339(), vec![two], vec![]));
        assert_eq!(count(&store), before + 1, "{scheme}: one entity for both sources");
        let merged = store
            .entities()
            .expect("list")
            .into_iter()
            .map(|id| view(&store, id))
            .find(|v| v.identifiers.iter().any(|i| i.scheme == scheme))
            .expect("the merged entity");
        let sources: Vec<i64> = merged.identifiers.iter().map(|i| i.source_id).collect();
        assert!(sources.contains(&a.id) && sources.contains(&b.id), "{scheme}: identifiers of both sources");
        let schemes: Vec<&str> = merged.identifiers.iter().map(|i| i.scheme.as_str()).collect();
        assert!(schemes.contains(&"hostname") && schemes.contains(&"mac_address"), "{schemes:?}");
        assert_eq!(merged.observations.len(), 2);
    }
}

#[test]
fn merge_weak_only_without_ambiguity() {
    let (store, _) = server::fresh();
    let next = std::cell::Cell::new(0_u64);
    // A new source reports one entity: the identifiers meet only what other sources stored.
    let say = |kind: &str, ids: &[(&str, &str)]| -> usize {
        let n = next.get() + 1;
        next.set(n);
        let source = make_source(&store, "gizmo_a", &format!("t{n}"), None, None);
        let d = doc_of(&source, "served");
        put(&store, &source, "served", at(n), d.output(&at(n).to_rfc3339(), vec![ent(&d, kind, Some("k"), ids)], vec![]));
        count(&store)
    };

    // A weak identifier carried by exactly one entity, with no conflicting strong one: merges.
    assert_eq!(say("equipment", &[("machine_id", "m-1"), ("ip_address", "192.0.2.1")]), 1);
    assert_eq!(say("equipment", &[("ip_address", "192.0.2.1")]), 1);
    // A weak match whose entity has another strong identifier does not merge.
    assert_eq!(say("equipment", &[("machine_id", "m-9"), ("ip_address", "192.0.2.1")]), 2);
    // The address is now carried by two entities: it merges with neither.
    assert_eq!(say("equipment", &[("ip_address", "192.0.2.1")]), 3);
    // A hostname carried by two entities of the type merges with neither.
    assert_eq!(say("equipment", &[("machine_id", "m-2"), ("hostname", "dup.example")]), 4);
    assert_eq!(say("equipment", &[("machine_id", "m-3"), ("hostname", "dup.example")]), 5);
    assert_eq!(say("equipment", &[("hostname", "dup.example")]), 6, "an ambiguous weak identifier creates a new entity");
    // A scheme outside the five of ADR 0006 is weak: unique merges, ambiguous does not.
    assert_eq!(say("equipment", &[("machine_id", "m-4"), ("vm_uuid", "u-1")]), 7);
    assert_eq!(say("equipment", &[("vm_uuid", "u-1")]), 7, "a unique vm_uuid merges, as a weak identifier does");
    assert_eq!(say("equipment", &[("machine_id", "m-5"), ("vm_uuid", "u-1")]), 8, "another machine_id does not merge");
    assert_eq!(say("equipment", &[("vm_uuid", "u-1")]), 9, "an ambiguous vm_uuid creates a new entity");
    // An equipment and a guest with the same machine_id are never merged.
    assert_eq!(say("guest", &[("machine_id", "m-1")]), 10);
}

#[test]
fn same_entity_across_runs_with_ambiguous_weak_identifier() {
    let (store, _) = server::fresh();
    // Two other entities already carry the hostname: it is ambiguous for everyone.
    for (n, machine) in ["m-2", "m-3"].into_iter().enumerate() {
        let other = make_source(&store, "gizmo_b", &format!("o{n}"), None, None);
        let d = doc_of(&other, "served");
        let e = ent(&d, "equipment", Some("k"), &[("machine_id", machine), ("hostname", "dup.example")]);
        put(&store, &other, "served", at(1), d.output(&at(1).to_rfc3339(), vec![e], vec![]));
    }
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let d = doc_of(&s, "served");
    let doc = |n: u64| {
        d.output(
            &at(n).to_rfc3339(),
            vec![
                ent(&d, "equipment", Some("a"), &[("hostname", "dup.example")]),
                ent(&d, "equipment", Some("b"), &[("hostname", "dup.example")]),
                d.entity("equipment", None, Some("by name"), &[("hostname", "dup.example")], "module_in_read"),
            ],
            vec![],
        )
    };
    put(&store, &s, "served", at(10), doc(10));
    let first = store.entities().expect("list");
    assert_eq!(first.len(), 5, "the two others and one entity per reported entity");
    for n in [20, 30, 40] {
        put(&store, &s, "served", at(n), doc(n));
        assert_eq!(store.entities().expect("list"), first, "run at {n}: no new entity");
    }
    for id in first {
        for o in view(&store, id).observations {
            assert_eq!(o.absent_since, None, "nothing is marked absent: {}", o.collection);
        }
    }
}

#[test]
fn same_entity_across_runs() {
    let (store, _) = server::fresh();
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let d = doc_of(&s, "served");

    // The same document stored twice creates no entity.
    let doc = d.output(
        &at(1).to_rfc3339(),
        vec![ent(&d, "equipment", Some("box"), &[("machine_id", "m-1")]), ent(&d, "guest", Some("vm"), &[("hostname", "vm.example")])],
        vec![],
    );
    put(&store, &s, "served", at(1), doc.clone());
    let first = store.entities().expect("list");
    put(&store, &s, "served", at(2), doc);
    assert_eq!(store.entities().expect("list"), first);
    assert_eq!(first.len(), 2);

    // No identifier, a key: matched in its own source x collection by type and key.
    let (store, _) = server::fresh();
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let other = make_source(&store, "gizmo_b", "t2", None, None);
    let d = doc_of(&s, "served");
    let named = |name: &str| d.entity("equipment", Some("k1"), Some(name), &[], "module_in_read");
    put(&store, &s, "served", at(1), d.output(&at(1).to_rfc3339(), vec![named("first name")], vec![]));
    let id = store.entities().expect("list")[0];
    put(&store, &s, "served", at(2), d.output(&at(2).to_rfc3339(), vec![named("second name")], vec![]));
    assert_eq!(store.entities().expect("list"), [id], "the key identifies it, whatever the name");
    // Another source x collection with the same key is another entity.
    let od = doc_of(&other, "served");
    put(&store, &other, "served", at(3), od.output(&at(3).to_rfc3339(), vec![od.entity("equipment", Some("k1"), Some("x"), &[], "module_in_read")], vec![]));
    assert_eq!(count(&store), 2);
    // Another type with the same key is another entity.
    put(&store, &s, "served", at(4), d.output(&at(4).to_rfc3339(), vec![d.entity("guest", Some("k1"), Some("g"), &[], "module_in_read")], vec![]));
    assert_eq!(count(&store), 3);

    // No identifier, no key: matched by type and the exact name.
    let (store, _) = server::fresh();
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let d = doc_of(&s, "served");
    let by_name = |name: &str| d.entity("equipment", None, Some(name), &[], "module_in_read");
    put(&store, &s, "served", at(1), d.output(&at(1).to_rfc3339(), vec![by_name("Unit X")], vec![]));
    let id = store.entities().expect("list")[0];
    put(&store, &s, "served", at(2), d.output(&at(2).to_rfc3339(), vec![by_name("Unit X")], vec![]));
    assert_eq!(store.entities().expect("list"), [id]);
    put(&store, &s, "served", at(3), d.output(&at(3).to_rfc3339(), vec![by_name("Unit Y")], vec![]));
    assert_eq!(count(&store), 2, "another name is another entity");
    let old = view(&store, id);
    assert_eq!(old.observations[0].absent_since, Some(at(3)), "the entity no longer reported is absent");

    // No identifier, no key, no name: a new entity on each run, the previous one absent.
    let (store, _) = server::fresh();
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let d = doc_of(&s, "served");
    let nameless = || d.entity("equipment", None, None, &[], "module_in_read");
    put(&store, &s, "served", at(1), d.output(&at(1).to_rfc3339(), vec![nameless()], vec![]));
    let first = store.entities().expect("list")[0];
    put(&store, &s, "served", at(2), d.output(&at(2).to_rfc3339(), vec![nameless()], vec![]));
    let ids = store.entities().expect("list");
    assert_eq!(ids.len(), 2);
    assert_eq!(view(&store, first).observations[0].absent_since, Some(at(2)));
    let latest = *ids.iter().find(|i| **i != first).expect("a new entity");
    assert_eq!(view(&store, latest).observations[0].absent_since, None);
}

#[test]
fn user_corrections_win() {
    let (store, schema) = server::fresh();
    let (s1, s2, s3) = (
        make_source(&store, "gizmo_a", "t1", None, None),
        make_source(&store, "gizmo_b", "t2", None, None),
        make_source(&store, "gizmo_c", "t3", None, None),
    );
    let (d1, d2, d3) = (doc_of(&s1, "served"), doc_of(&s2, "served"), doc_of(&s3, "served"));
    put(&store, &s1, "served", at(1), d1.output(&at(1).to_rfc3339(), vec![ent(&d1, "equipment", Some("a"), &[("machine_id", "m-1")])], vec![]));
    put(&store, &s2, "served", at(2), d2.output(&at(2).to_rfc3339(), vec![ent(&d2, "equipment", Some("b"), &[("serial_number", "s-1")])], vec![]));
    let ids = store.entities().expect("list");
    assert_eq!(ids.len(), 2);
    let (a, b) = (ids[0], ids[1]);

    // After not_same_as, a document that would merge them by a strong identifier does not.
    store.not_same_as(a, b, at(3)).expect("record the correction");
    let both = d3.output(
        &at(4).to_rfc3339(),
        vec![ent(&d3, "equipment", Some("ab"), &[("machine_id", "m-1"), ("serial_number", "s-1")])],
        vec![],
    );
    put(&store, &s3, "served", at(4), both.clone());
    assert_ne!(store.resolve_entity(a).expect("resolve"), store.resolve_entity(b).expect("resolve"));
    assert_eq!(count(&store), 2);

    // After same_as, two entities with nothing in common read as one.
    put(&store, &s1, "served", at(5), d1.output(&at(5).to_rfc3339(), vec![
        ent(&d1, "equipment", Some("a"), &[("machine_id", "m-1")]),
        ent(&d1, "equipment", Some("c"), &[("machine_id", "m-7")]),
        ent(&d1, "equipment", Some("d"), &[("machine_id", "m-8")]),
    ], vec![]));
    assert_eq!(count(&store), 4);
    let find = |scheme: &str, value: &str| {
        store
            .entities()
            .expect("list")
            .into_iter()
            .map(|id| view(&store, id))
            .find(|v| v.identifiers.iter().any(|i| i.scheme == scheme && i.value == value))
            .expect("an entity")
            .id
    };
    let (c, d) = (find("machine_id", "m-7"), find("machine_id", "m-8"));
    let one = store.same_as(c, d, at(6)).expect("record the correction");
    assert_eq!(store.resolve_entity(c).expect("resolve"), store.resolve_entity(d).expect("resolve"));
    assert_eq!(view(&store, c).id, one);
    assert_eq!(view(&store, d).id, one);
    assert_eq!(count(&store), 3);

    // The corrections persist across a reopen.
    drop(store);
    let reopened = server::store_on(&server::server().socket_dir, &schema);
    assert_eq!(reopened.resolve_entity(c).expect("resolve"), reopened.resolve_entity(d).expect("resolve"));
    assert_ne!(reopened.resolve_entity(a).expect("resolve"), reopened.resolve_entity(b).expect("resolve"));
    let s3 = reopened.source(s3.id).expect("read").expect("the source");
    put(&reopened, &s3, "served", at(7), both);
    assert_ne!(reopened.resolve_entity(a).expect("resolve"), reopened.resolve_entity(b).expect("resolve"));
    assert_eq!(count(&reopened), 3);
}

#[test]
fn coverage_of_merged_entity() {
    let (store, _) = server::fresh();
    let a = make_source(&store, "gizmo_a", "t1", None, None);
    let b = make_source(&store, "gizmo_b", "t2", None, None);
    for (first, second, expected, id) in [
        ("declared", "module_in_read", Coverage::ModuleInRead, "m-1"),
        ("seen_from_outside", "module_with_roles", Coverage::ModuleWithRoles, "m-2"),
        ("module_in_read", "seen_from_outside", Coverage::ModuleInRead, "m-3"),
    ] {
        let (da, db) = (doc_of(&a, "served"), doc_of(&b, "served"));
        put(&store, &a, "served", at(1), da.output(&at(1).to_rfc3339(), vec![da.entity("equipment", Some(id), None, &[("machine_id", id)], first)], vec![]));
        put(&store, &b, "served", at(2), db.output(&at(2).to_rfc3339(), vec![db.entity("equipment", Some(id), None, &[("machine_id", id)], second)], vec![]));
        let v = store
            .entities()
            .expect("list")
            .into_iter()
            .map(|i| view(&store, i))
            .find(|v| v.identifiers.iter().any(|i| i.value == id))
            .expect("the merged entity");
        assert_eq!(v.coverage, expected);
        assert_eq!(v.source_coverage(a.id), Some(degree(first)));
        assert_eq!(v.source_coverage(b.id), Some(degree(second)));
    }
}

#[test]
fn links_resolve_to_core_entities() {
    let (store, _) = server::fresh();
    let a = make_source(&store, "gizmo_a", "t1", None, None);
    let b = make_source(&store, "gizmo_b", "t2", None, None);
    let (da, db) = (doc_of(&a, "served"), doc_of(&b, "served"));
    // Another source reports the host first: the document's end is merged into its entity.
    put(&store, &b, "served", at(1), db.output(&at(1).to_rfc3339(), vec![ent(&db, "equipment", Some("host"), &[("machine_id", "m-1")])], vec![]));
    let host = store.entities().expect("list")[0];
    let doc = da.output(
        &at(2).to_rfc3339(),
        vec![ent(&da, "equipment", Some("h"), &[("machine_id", "m-1")]), ent(&da, "guest", Some("g"), &[("hostname", "vm.example")])],
        vec![json!({ "type": "runs_on", "from": "g", "to": "h" })],
    );
    put(&store, &a, "served", at(2), doc);
    let ids = store.entities().expect("list");
    assert_eq!(ids.len(), 2);
    let guest = *ids.iter().find(|i| **i != host).expect("the guest");
    let v = view(&store, host);
    assert_eq!(v.links.len(), 1);
    assert_eq!((v.links[0].kind.as_str(), v.links[0].from, v.links[0].to, v.links[0].source_id), ("runs_on", guest, host, a.id));
    assert_eq!(view(&store, guest).links, v.links);

    // A later successful run without the link removes it.
    let without = da.output(
        &at(3).to_rfc3339(),
        vec![ent(&da, "equipment", Some("h"), &[("machine_id", "m-1")]), ent(&da, "guest", Some("g"), &[("hostname", "vm.example")])],
        vec![],
    );
    put(&store, &a, "served", at(3), without);
    assert!(view(&store, host).links.is_empty());
    assert!(view(&store, guest).links.is_empty());
}

#[test]
fn entity_absent_from_latest_run() {
    let (store, _) = server::fresh();
    let s = make_source(&store, "gizmo_a", "t1", None, None);
    let d = doc_of(&s, "served");
    let named = |key: &str, id: &str, name: &str| d.entity("equipment", Some(key), Some(name), &[("machine_id", id)], "module_in_read");
    put(&store, &s, "served", at(1), d.output(&at(1).to_rfc3339(), vec![named("a", "m-1", "Alpha"), named("b", "m-2", "Beta")], vec![]));
    put(&store, &s, "served", at(2), d.output(&at(2).to_rfc3339(), vec![named("a", "m-1", "Alpha")], vec![]));
    assert_eq!(count(&store), 2, "the entity is still stored");
    let of = |id: &str| {
        store
            .entities()
            .expect("list")
            .into_iter()
            .map(|i| view(&store, i))
            .find(|v| v.identifiers.iter().any(|i| i.value == id))
            .expect("an entity")
    };
    let (alpha, beta) = (of("m-1"), of("m-2"));
    assert_eq!(alpha.observations[0].absent_since, None);
    assert_eq!(beta.observations[0].absent_since, Some(at(2)));
    assert_eq!(beta.observations[0].observed_at, at(1));
    let kept = beta.observations[0].entity.name.as_ref().expect("the name is kept");
    assert_eq!(kept.untrusted_text, "Beta");

    // A failed run marks nothing absent.
    store.record_run(&s, "served", &RunResult::failed(RunOutcome::LaunchFailed, at(3))).expect("record a failed run");
    assert_eq!(of("m-1").observations[0].absent_since, None);
    assert_eq!(of("m-2").observations[0].absent_since, Some(at(2)));
    assert_eq!(of("m-2").observations[0].observed_at, at(1));

    // An entity that comes back is no longer absent.
    put(&store, &s, "served", at(4), d.output(&at(4).to_rfc3339(), vec![named("a", "m-1", "Alpha"), named("b", "m-2", "Beta")], vec![]));
    assert_eq!(of("m-2").observations[0].absent_since, None);
    assert_eq!(of("m-2").observations[0].observed_at, at(4));
}

fn core_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn target_address_is_added_by_the_core() {
    let (store, _) = server::fresh();
    let with_address = |m: &str, t: &str, address: &str| make_source(&store, m, t, Some(address), Some("https://192.0.2.10:8007"));
    let of_source = |source: &SourceRecord, kind: EntityType, key: &str| {
        store
            .entities()
            .expect("list")
            .into_iter()
            .map(|i| view(&store, i))
            .find(|v| {
                v.kind == kind
                    && v.observations.iter().any(|o| o.source_id == source.id && o.entity.key.as_ref().is_some_and(|k| k.as_str() == key))
            })
            .expect("the entity of the source")
    };

    // The address becomes an identifier, of the scheme its form gives.
    for (address, scheme) in [("192.0.2.10", "ip_address"), ("nas-1.example.org", "hostname"), ("2001:db8::10", "ip_address")] {
        let source = with_address("gizmo_a", &address.replace(':', "-"), address);
        let d = doc_of(&source, "served");
        let doc = d.output(
            &at(1).to_rfc3339(),
            vec![ent(&d, "equipment", Some(TARGET_KEY), &[]), ent(&d, "equipment", Some("node-b"), &[])],
            vec![],
        );
        put(&store, &source, "served", at(1), doc);
        let other = doc_of(&source, "slow");
        put(&store, &source, "slow", at(1), other.output(&at(1).to_rfc3339(), vec![ent(&other, "guest", Some(TARGET_KEY), &[])], vec![]));
        let v = of_source(&source, EntityType::Equipment, TARGET_KEY);
        let added: Vec<_> = v.identifiers.iter().filter(|i| i.source_id == source.id).collect();
        assert_eq!(added.len(), 1, "{address}");
        assert_eq!((added[0].scheme.as_str(), added[0].value.as_str(), added[0].added_by_core), (scheme, address, true));
        assert_eq!(added[0].module, "gizmo_a");
        assert_eq!(added[0].collection, "served");
        // Another key of the type gets nothing, and neither does another type.
        assert!(of_source(&source, EntityType::Equipment, "node-b").identifiers.is_empty());
    }
    // A guest keyed `target` gets nothing: find the guests.
    let guests: Vec<_> = store.entities().expect("list").into_iter().map(|i| view(&store, i)).filter(|v| v.kind == EntityType::Guest).collect();
    assert_eq!(guests.len(), 3);
    assert!(guests.iter().all(|g| g.identifiers.is_empty()));

    // Two collections of one source: one entity, whichever has an identifier.
    let source = with_address("gizmo_b", "t-two", "198.51.100.4");
    let (c1, c2) = (doc_of(&source, "served"), doc_of(&source, "slow"));
    put(&store, &source, "served", at(2), c1.output(&at(2).to_rfc3339(), vec![ent(&c1, "equipment", Some(TARGET_KEY), &[("machine_id", "m-5")])], vec![]));
    put(&store, &source, "slow", at(3), c2.output(&at(3).to_rfc3339(), vec![ent(&c2, "equipment", Some(TARGET_KEY), &[])], vec![]));
    let one = of_source(&source, EntityType::Equipment, TARGET_KEY);
    let mut collections: Vec<&str> = one.observations.iter().map(|o| o.collection.as_str()).collect();
    collections.sort_unstable();
    assert_eq!(collections, ["served", "slow"]);
    assert!(one.identifiers.iter().any(|i| i.value == "m-5"));

    // The administration address of the service served at the address.
    let source = with_address("gizmo_c", "t-admin", "192.0.2.20");
    let d = doc_of(&source, "served");
    put(&store, &source, "served", at(4), d.output(&at(4).to_rfc3339(), vec![
        ent(&d, "service", Some(TARGET_ADMIN_KEY), &[]),
        ent(&d, "service", Some("other"), &[]),
    ], vec![]));
    assert_eq!(of_source(&source, EntityType::Service, TARGET_ADMIN_KEY).admin_address.as_deref(), Some("https://192.0.2.10:8007"));
    assert_eq!(of_source(&source, EntityType::Service, "other").admin_address, None);
    let bare = make_source(&store, "gizmo_d", "t-bare", Some("192.0.2.30"), None);
    let d = doc_of(&bare, "served");
    put(&store, &bare, "served", at(5), d.output(&at(5).to_rfc3339(), vec![ent(&d, "service", Some(TARGET_ADMIN_KEY), &[])], vec![]));
    assert_eq!(of_source(&bare, EntityType::Service, TARGET_ADMIN_KEY).admin_address, None);

    // A source with no address stores the same documents unchanged.
    let none = make_source(&store, "gizmo_e", "t-none", None, None);
    let (c1, c2) = (doc_of(&none, "served"), doc_of(&none, "slow"));
    put(&store, &none, "served", at(6), c1.output(&at(6).to_rfc3339(), vec![ent(&c1, "equipment", Some(TARGET_KEY), &[])], vec![]));
    put(&store, &none, "slow", at(7), c2.output(&at(7).to_rfc3339(), vec![ent(&c2, "equipment", Some(TARGET_KEY), &[])], vec![]));
    let unchanged = of_source(&none, EntityType::Equipment, TARGET_KEY);
    assert!(unchanged.identifiers.is_empty());
    assert_eq!(unchanged.observations.len(), 2);

    // The word is in the core's sources only as the convention's two key names.
    let mut files = Vec::new();
    rust_files(&core_src(), &mut files);
    for file in files {
        let text = fs::read_to_string(&file).expect("read a source");
        for (n, line) in text.lines().enumerate() {
            if line.contains("\"target\"") || line.contains("\"target_admin\"") {
                assert!(line.contains("TARGET_KEY") || line.contains("TARGET_ADMIN_KEY"), "{}:{}: {line}", file.display(), n + 1);
            }
        }
    }
    assert_eq!((TARGET_KEY, TARGET_ADMIN_KEY), ("target", "target_admin"));
}
