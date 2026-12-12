//! The declaration check (scope 3d, AC23) and the record rule of AC24.

use portulan_core::{
    CollectorOutput, Coverage, Declaration, EntityType, Ident, Mismatch, Name, Unit, ValueDecl,
    check, from_str,
};
use std::collections::BTreeMap;
use std::path::Path;

const MEASURE: &str = "zorblax.torque";
const STATE: &str = "gizmo.phase";
const WORD_A: &str = "spinning_up";
const WORD_B: &str = "spun_down";
const DATASET: &str = "widget.slot";
const FIELD_ID: &str = "slot_id";
const FIELD_LABEL: &str = "caption";
const FIELD_LOAD: &str = "fill_level";
const LINK: &str = "plugged_into";
const SCHEME: &str = "asset_tag";

fn ident(text: &str) -> Ident {
    Ident::new(text).unwrap()
}

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

const P: &str = r#"{"module":"m","collection":"c"}"#;

fn document() -> CollectorOutput {
    let text = format!(
        r#"{{"module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[
        {{"type":"equipment","key":"e1","coverage":"module_in_read","not_provided":["name"],
          "identifiers":[{{"scheme":"{SCHEME}","value":{{"untrusted_text":"T-1","provenance":{P}}}}}],
          "measures":[{{"name":"{MEASURE}","value":12.5,"unit":"By/s"}}],
          "states":[{{"name":"{STATE}","type":"word","value":"{WORD_A}"}}],
          "records":[
            {{"dataset":"{DATASET}","fields":{{
              "{FIELD_ID}":{{"type":"word","value":"{WORD_B}"}},
              "{FIELD_LABEL}":{{"type":"text","value":{{"untrusted_text":"x","provenance":{P}}}}},
              "{FIELD_LOAD}":{{"type":"quantity","value":3,"unit":"%"}}}}}},
            {{"dataset":"{DATASET}","fields":{{"{FIELD_ID}":{{"type":"word","value":"{WORD_A}"}}}}}}]}},
        {{"type":"guest","key":"g1","coverage":"seen_from_outside","not_provided":["name"]}}],
        "links":[{{"type":"{LINK}","from":"g1","to":"e1"}}]}}"#
    );
    from_str(&text).unwrap_or_else(|e| panic!("{e}"))
}

fn declaration() -> Declaration {
    let mut fields = BTreeMap::new();
    fields.insert(ident(FIELD_ID), ValueDecl::word([ident(WORD_A), ident(WORD_B)]));
    fields.insert(ident(FIELD_LABEL), ValueDecl::text());
    fields.insert(ident(FIELD_LOAD), ValueDecl::quantity(Unit::Percent));
    let mut declaration = Declaration::default();
    declaration.measures.insert(name(MEASURE), Unit::BytePerSecond);
    declaration.states.insert(name(STATE), ValueDecl::word([ident(WORD_A), ident(WORD_B)]));
    declaration.datasets.insert(name(DATASET), fields);
    declaration.link_types.insert(ident(LINK));
    declaration.coverage.insert(EntityType::Equipment, Coverage::ModuleInRead);
    declaration.coverage.insert(EntityType::Guest, Coverage::SeenFromOutside);
    declaration
}

fn refused(declaration: &Declaration, expected: &str) -> Mismatch {
    let mismatch = check(&document(), declaration).expect_err("the check must refuse");
    assert!(mismatch.to_string().contains(expected), "`{mismatch}` does not name `{expected}`");
    mismatch
}

#[test]
fn undeclared_names_need_no_core_change() {
    // None of these names appears in the core's sources.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = String::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            sources.push_str(&std::fs::read_to_string(path).unwrap());
        }
    }
    for text in [MEASURE, STATE, WORD_A, WORD_B, DATASET, FIELD_ID, FIELD_LABEL, FIELD_LOAD, LINK, SCHEME] {
        assert!(!sources.contains(text), "`{text}` appears in core/src");
    }

    // The output deserialises and the declaration accepts it.
    let output = document();
    assert_eq!(output.entities[0].identifiers[0].scheme.as_str(), SCHEME);
    assert_eq!(check(&output, &declaration()), Ok(()));

    // A declaration that lacks one of the names refuses it, and names it.
    let mut d = declaration();
    d.measures.remove(&name(MEASURE));
    assert_eq!(refused(&d, MEASURE), Mismatch::UndeclaredMeasure { name: MEASURE.to_owned() });

    let mut d = declaration();
    d.states.remove(&name(STATE));
    assert_eq!(refused(&d, STATE), Mismatch::UndeclaredState { name: STATE.to_owned() });

    let mut d = declaration();
    d.states.insert(name(STATE), ValueDecl::word([ident(WORD_B)]));
    assert_eq!(
        refused(&d, WORD_A),
        Mismatch::UndeclaredStateWord { name: STATE.to_owned(), word: WORD_A.to_owned() }
    );

    let mut d = declaration();
    d.datasets.remove(&name(DATASET));
    assert_eq!(refused(&d, DATASET), Mismatch::UndeclaredDataset { name: DATASET.to_owned() });

    let mut d = declaration();
    d.datasets.get_mut(&name(DATASET)).unwrap().remove(&ident(FIELD_LABEL));
    assert_eq!(
        refused(&d, FIELD_LABEL),
        Mismatch::UndeclaredField { dataset: DATASET.to_owned(), field: FIELD_LABEL.to_owned() }
    );

    let mut d = declaration();
    d.link_types.clear();
    assert_eq!(refused(&d, LINK), Mismatch::UndeclaredLinkType { name: LINK.to_owned() });

    // A unit, a type and a coverage degree that differ.
    let mut d = declaration();
    d.measures.insert(name(MEASURE), Unit::Percent);
    assert!(matches!(refused(&d, MEASURE), Mismatch::MeasureUnitDiffers { .. }));

    let mut d = declaration();
    d.states.insert(name(STATE), ValueDecl::boolean());
    assert!(matches!(refused(&d, STATE), Mismatch::StateTypeDiffers { .. }));

    let mut d = declaration();
    d.coverage.insert(EntityType::Equipment, Coverage::Declared);
    assert!(matches!(refused(&d, "Equipment"), Mismatch::CoverageDiffers { .. }));

    // An entity type with no declared degree is refused too.
    let mut d = declaration();
    d.coverage.remove(&EntityType::Guest);
    assert!(matches!(refused(&d, "Guest"), Mismatch::UndeclaredCoverage { .. }));
}

#[test]
fn not_provided_names_must_be_declared() {
    let text = format!(
        r#"{{"module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[
        {{"type":"equipment","coverage":"module_in_read","not_provided":["name","measures.{MEASURE}","states.{STATE}"]}}]}}"#
    );
    let output: CollectorOutput = from_str(&text).unwrap();
    let mut d = declaration();
    d.coverage.remove(&EntityType::Guest);
    assert_eq!(check(&output, &d), Ok(()));

    let mut d = declaration();
    d.measures.remove(&name(MEASURE));
    let mismatch = check(&output, &d).expect_err("an undeclared measure is listed");
    assert_eq!(mismatch, Mismatch::UndeclaredMeasure { name: MEASURE.to_owned() });

    let mut d = declaration();
    d.states.remove(&name(STATE));
    let mismatch = check(&output, &d).expect_err("an undeclared state is listed");
    assert_eq!(mismatch, Mismatch::UndeclaredState { name: STATE.to_owned() });
}

#[test]
fn record_declaration_check() {
    // The second record of the document carries only one of the three declared fields,
    // and the check accepts it.
    let output = document();
    assert_eq!(output.entities[0].records[1].fields.len(), 1);
    assert_eq!(check(&output, &declaration()), Ok(()));

    // A field and a unit the dataset does not declare are refused.
    let mut d = declaration();
    d.datasets.get_mut(&name(DATASET)).unwrap().insert(ident(FIELD_LOAD), ValueDecl::quantity(Unit::Byte));
    assert!(matches!(refused(&d, FIELD_LOAD), Mismatch::FieldUnitDiffers { .. }));

    let mut d = declaration();
    d.datasets.get_mut(&name(DATASET)).unwrap().insert(ident(FIELD_LABEL), ValueDecl::boolean());
    assert!(matches!(refused(&d, FIELD_LABEL), Mismatch::FieldTypeDiffers { .. }));

    let mut d = declaration();
    d.datasets
        .get_mut(&name(DATASET))
        .unwrap()
        .insert(ident(FIELD_ID), ValueDecl::word([ident(WORD_A)]));
    assert!(matches!(refused(&d, WORD_B), Mismatch::UndeclaredFieldWord { .. }));
}

#[test]
fn event_record_needs_its_time() {
    const EVENTS: &str = "gadget.tick";
    let doc = |fields: &str| -> CollectorOutput {
        from_str(&format!(
            r#"{{"module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[
            {{"type":"equipment","key":"e1","coverage":"module_in_read","not_provided":["name"],
              "records":[{{"dataset":"{EVENTS}","fields":{{{fields}}}}}]}}]}}"#
        ))
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let at = r#""seen_at":{"type":"timestamp","value":"2026-12-10T08:30:00Z"}"#;
    let note = format!(r#""note":{{"type":"text","value":{{"untrusted_text":"x","provenance":{P}}}}}"#);
    let declare = |event: bool| {
        let mut fields = BTreeMap::new();
        fields.insert(ident("seen_at"), ValueDecl::timestamp());
        fields.insert(ident("note"), ValueDecl::text());
        let mut d = Declaration::default();
        d.datasets.insert(name(EVENTS), fields);
        d.coverage.insert(EntityType::Equipment, Coverage::ModuleInRead);
        if event {
            d.events.insert(
                name(EVENTS),
                portulan_core::EventMarker { time: ident("seen_at"), keep_for: Some(7 * 86_400) },
            );
        }
        d
    };

    // A record that carries its time field is accepted.
    assert_eq!(check(&doc(&format!("{at},{note}")), &declare(true)), Ok(()));
    // A record without it is refused, and the refusal names the dataset and the field.
    let mismatch = check(&doc(&note), &declare(true)).expect_err("the time field is required");
    assert_eq!(
        mismatch,
        Mismatch::EventWithoutTime { dataset: EVENTS.to_owned(), field: "seen_at".to_owned() }
    );
    let text = mismatch.to_string();
    assert!(text.contains(EVENTS) && text.contains("seen_at"), "{text}");
    // A dataset that is not an event dataset keeps ADR 0038: an absent field is not provided.
    assert_eq!(check(&doc(&note), &declare(false)), Ok(()));
}
