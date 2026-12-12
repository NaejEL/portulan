//! Entity model, envelope, names, units, dates, software, states, records, links and
//! strict JSON (AC4 to AC16, AC24, AC25).

use portulan_core::{
    CollectorOutput, Coverage, DisplayState, Entity, EntityType, Ident, Identifier, Key, Maintenance,
    Name, PartialDate, Record, Severity, Software, SoftwareLevel, State, Strength, Timestamp,
    TypedValue, Unit, ValueKind, from_str, needs_attention, to_canonical, worst_of,
};
use serde::de::DeserializeOwned;

const P: &str = r#"{"module":"m","collection":"c"}"#;

fn env(text: &str) -> String {
    format!(
        r#"{{"untrusted_text":{},"provenance":{P}}}"#,
        serde_json::to_string(text).unwrap()
    )
}

fn ok<T: DeserializeOwned>(text: &str) -> T {
    match from_str::<T>(text) {
        Ok(value) => value,
        Err(e) => panic!("rejected: {e}\n{text}"),
    }
}

fn bad<T: DeserializeOwned>(text: &str) {
    assert!(from_str::<T>(text).is_err(), "accepted: {text}");
}

fn entity(members: &str) -> String {
    format!(r#"{{"type":"equipment","coverage":"declared",{members}}}"#)
}

const NO_NAME: &str = r#""not_provided":["name"]"#;

fn document(entities: &str, links: &str) -> String {
    format!(
        r#"{{"module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[{entities}],"links":[{links}]}}"#
    )
}

fn names<T: serde::Serialize>(all: &[T]) -> Vec<String> {
    all.iter()
        .map(|v| serde_json::to_value(v).unwrap().as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn entity_type_wire_names() {
    assert_eq!(names(&EntityType::ALL), ["equipment", "guest", "service", "network"]);
    for (text, expected) in [
        ("\"equipment\"", EntityType::Equipment),
        ("\"guest\"", EntityType::Guest),
        ("\"service\"", EntityType::Service),
        ("\"network\"", EntityType::Network),
    ] {
        assert_eq!(ok::<EntityType>(text), expected);
    }
    for text in ["\"Equipment\"", "\"port\"", "\"\""] {
        bad::<EntityType>(text);
    }
}

#[test]
fn identifier_strength_follows_adr_0006() {
    let identifier = |scheme: &str| -> Identifier {
        ok(&format!(r#"{{"scheme":"{scheme}","value":{}}}"#, env("x")))
    };
    for scheme in ["machine_id", "serial_number"] {
        assert_eq!(identifier(scheme).strength(), Strength::Strong, "{scheme}");
    }
    for scheme in ["mac_address", "ip_address", "hostname", "vm_uuid"] {
        assert_eq!(identifier(scheme).strength(), Strength::Weak, "{scheme}");
    }
    for scheme in ["Machine-ID", ""] {
        bad::<Identifier>(&format!(r#"{{"scheme":"{scheme}","value":{}}}"#, env("x")));
    }
    bad::<Identifier>(&format!(
        r#"{{"scheme":"machine_id","strength":"strong","value":{}}}"#,
        env("x")
    ));
}

#[test]
fn coverage_degree_order() {
    assert_eq!(
        names(&Coverage::ALL),
        ["declared", "seen_from_outside", "module_in_read", "module_with_roles"]
    );
    assert!(Coverage::Declared < Coverage::SeenFromOutside);
    assert!(Coverage::SeenFromOutside < Coverage::ModuleInRead);
    assert!(Coverage::ModuleInRead < Coverage::ModuleWithRoles);
    let degrees: Vec<u8> = Coverage::ALL.iter().map(|c| c.degree()).collect();
    assert_eq!(degrees, [1, 2, 3, 4]);
}

#[test]
fn coverage_required_on_every_entity_type() {
    for kind in EntityType::ALL {
        let kind = names(&[kind]).remove(0);
        bad::<Entity>(&format!(r#"{{"type":"{kind}",{NO_NAME}}}"#));
        ok::<Entity>(&format!(r#"{{"type":"{kind}","coverage":"declared",{NO_NAME}}}"#));
    }
}

#[test]
fn bare_string_rejected_where_untrusted_text_expected() {
    let e = env("x");
    // The reference forms are accepted.
    ok::<Entity>(&entity(&format!(r#""name":{e}"#)));
    ok::<Software>(&format!(
        r#"{{"level":"package","name":{e},"channel":{e},"series":{{"name":{e}}},"installed":{{"version":{e}}},"latest":{{"version":{e}}},"not_provided":["series.maintenance","installed.version_published","installed.installed_at","latest.version_published"]}}"#
    ));
    // Each wrapped field, given as a bare string.
    bad::<Entity>(&entity(r#""name":"x""#));
    bad::<Identifier>(r#"{"scheme":"hostname","value":"x"}"#);
    bad::<Entity>(&entity(&format!(
        r#"{NO_NAME},"measures":[{{"name":"temperature","value":1,"unit":"Cel","component":"x"}}]"#
    )));
    bad::<State>(r#"{"name":"os.banner","type":"text","value":"x"}"#);
    bad::<Record>(r#"{"dataset":"share.client","fields":{"address":{"type":"text","value":"x"}}}"#);
    // Each wrapped field of a software item, given as a bare string in an otherwise
    // complete item.
    let full: serde_json::Value = serde_json::from_str(&full_software(&e)).unwrap();
    ok::<Software>(&full.to_string());
    for path in [
        &["name"][..],
        &["channel"],
        &["series", "name"],
        &["installed", "version"],
        &["latest", "version"],
    ] {
        let mut item = full.clone();
        let mut node = &mut item;
        for step in &path[..path.len() - 1] {
            node = node.get_mut(*step).unwrap();
        }
        node[path[path.len() - 1]] = serde_json::json!("x");
        bad::<Software>(&item.to_string());
    }
}

fn full_software(e: &str) -> String {
    format!(
        r#"{{"level":"application","name":{e},"channel":{e},"series":{{"name":{e},"maintenance":"end_of_life"}},"installed":{{"version":{e},"version_published":{{"date":"2026-11","label":"as shown"}},"installed_at":{{"date":"2026-12-01"}}}},"latest":{{"version":{e},"version_published":{{"date":"2026"}}}},"newer_series":[{e}]}}"#
    )
}

#[test]
fn envelope_requires_provenance() {
    bad::<portulan_core::UntrustedText>(r#"{"untrusted_text":"x"}"#);
    bad::<portulan_core::UntrustedText>(r#"{"untrusted_text":"x","provenance":{"module":"m"}}"#);
    bad::<portulan_core::UntrustedText>(
        r#"{"untrusted_text":"x","provenance":{"module":"","collection":"c"}}"#,
    );
    ok::<portulan_core::UntrustedText>(&env("x"));
}

#[test]
fn untrusted_text_preserved_verbatim() {
    let text = "a\u{0}b\u{7}c\u{202e}d\u{200b}e\r\n\t\\\"f";
    let parsed: portulan_core::UntrustedText = ok(&env(text));
    assert_eq!(parsed.untrusted_text, text);
    let again: portulan_core::UntrustedText =
        ok(&portulan_core::to_string(&parsed).unwrap());
    assert_eq!(again.untrusted_text, text);
    assert_eq!(again.untrusted_text.as_bytes(), text.as_bytes());
}

#[test]
fn measure_name_grammar() {
    for text in ["memory.used", "filesystem.size", "temperature", "a1.b_2"] {
        assert!(Name::new(text).is_ok(), "{text}");
    }
    for text in [
        "Memory.used",
        "memory..used",
        ".memory",
        "memory.",
        "memory used",
        "m\u{e9}moire.used",
        "",
        "1memory",
    ] {
        assert!(Name::new(text).is_err(), "{text}");
    }
}

#[test]
fn unit_list_is_closed() {
    let wire = names(&Unit::ALL);
    assert_eq!(
        wire,
        ["1", "%", "By", "KiBy", "MiBy", "GiBy", "By/s", "s", "min", "h", "d", "Cel", "mCel", "/min{rpm}"]
    );
    for text in &wire {
        ok::<Unit>(&serde_json::to_string(text).unwrap());
    }
    for text in ["mV", "V", "degC", "B", "by", "cel", "kB", ""] {
        bad::<Unit>(&serde_json::to_string(text).unwrap());
    }
}

#[test]
fn unit_conversion_to_canonical() {
    assert_eq!(to_canonical(2.0, Unit::Kibibyte), (2048.0, Unit::Byte));
    assert_eq!(to_canonical(3.0, Unit::Mebibyte), (3_145_728.0, Unit::Byte));
    assert_eq!(to_canonical(1.0, Unit::Gibibyte), (1_073_741_824.0, Unit::Byte));
    assert_eq!(to_canonical(47500.0, Unit::Millicelsius), (47.5, Unit::Celsius));
    assert_eq!(to_canonical(2.0, Unit::Hour), (7200.0, Unit::Second));
    assert_eq!(to_canonical(1.0, Unit::Day), (86400.0, Unit::Second));
    assert_eq!(to_canonical(2.0, Unit::Minute), (120.0, Unit::Second));
    assert_eq!(to_canonical(42.0, Unit::Percent), (42.0, Unit::Percent));
    assert_eq!(to_canonical(5.0, Unit::BytePerSecond), (5.0, Unit::BytePerSecond));
}

#[test]
fn not_provided_rules() {
    let name = env("n");
    let named = |not_provided: &str, extra: &str| {
        entity(&format!(r#""name":{name},"not_provided":[{not_provided}]{extra}"#))
    };
    let unnamed = |not_provided: &str, extra: &str| {
        entity(&format!(r#""not_provided":[{not_provided}]{extra}"#))
    };
    let measure = r#","measures":[{"name":"temperature","value":1,"unit":"Cel"}]"#;
    let state = r#","states":[{"name":"smart.overall","type":"boolean","value":true}]"#;

    // Accepted.
    ok::<Entity>(&unnamed(r#""name""#, ""));
    ok::<Entity>(&named("", ""));
    ok::<Entity>(&named(r#""measures.sensor.voltage","states.smart.other""#, measure));
    ok::<Entity>(&named(r#""records.pair_sample""#, ""));
    // (a) present and listed.
    bad::<Entity>(&named(r#""name""#, ""));
    bad::<Entity>(&named(r#""measures.temperature""#, measure));
    bad::<Entity>(&named(r#""states.smart.overall""#, state));
    bad::<Entity>(&named(r#""records.pair_sample""#, r#","records":[{"dataset":"pair_sample","fields":{"a":{"type":"boolean","value":true}}}]"#));
    // (b) not a providable path.
    bad::<Entity>(&named(r#""coverage""#, ""));
    bad::<Entity>(&named(r#""identifiers""#, ""));
    bad::<Entity>(&named(r#""software""#, ""));
    // (c) providable and absent, not listed.
    bad::<Entity>(&unnamed("", ""));
    // (d) malformed.
    bad::<Entity>(&named(r#""""#, ""));
    bad::<Entity>(&named(r#""measures.""#, ""));
    bad::<Entity>(&named(r#""measures.Temperature""#, ""));
    bad::<Entity>(&named(r#"".name""#, ""));
    // (e) listed twice.
    bad::<Entity>(&named(r#""measures.sensor.voltage","measures.sensor.voltage""#, ""));

    // The same five rules on a software item.
    let all = [
        "channel",
        "series.name",
        "series.maintenance",
        "installed.version",
        "installed.version_published",
        "installed.installed_at",
        "latest.version",
        "latest.version_published",
    ];
    let listed = |paths: &[&str]| paths.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join(",");
    let item = |not_provided: &[&str], extra: &str| {
        format!(
            r#"{{"level":"package","name":{name}{extra},"not_provided":[{}]}}"#,
            listed(not_provided)
        )
    };
    ok::<Software>(&item(&all, ""));
    // (a)
    bad::<Software>(&item(&all, &format!(r#","channel":{name}"#)));
    // (b)
    let mut with_extra = all.to_vec();
    with_extra.push("installed.unknown");
    bad::<Software>(&item(&with_extra, ""));
    let mut with_name = all.to_vec();
    with_name.push("name");
    bad::<Software>(&item(&with_name, ""));
    // (c)
    bad::<Software>(&item(&all[1..], ""));
    // (d)
    let mut malformed = all.to_vec();
    malformed.push("installed..version");
    bad::<Software>(&item(&malformed, ""));
    // (e)
    let mut twice = all.to_vec();
    twice.push("channel");
    bad::<Software>(&item(&twice, ""));
}

#[test]
fn software_item_shape() {
    assert_eq!(names(&SoftwareLevel::ALL), ["firmware_os", "package", "application", "container_image"]);
    for text in ["firmware", "Package", "image", ""] {
        bad::<SoftwareLevel>(&serde_json::to_string(text).unwrap());
    }
    assert_eq!(names(&Maintenance::ALL), ["maintained", "end_of_life"]);
    for text in ["security_only", "Maintained", ""] {
        bad::<Maintenance>(&serde_json::to_string(text).unwrap());
    }
    for text in ["2026-12-10", "2026-12", "2026", "2024-02-29"] {
        assert!(PartialDate::new(text).is_ok(), "{text}");
    }
    for text in ["2026-13", "2026-02-30", "2026-12-10T00:00:00Z", "2026-1", "26", "2026-00", "2023-02-29", ""] {
        assert!(PartialDate::new(text).is_err(), "{text}");
    }
    let e = env("v");
    let item: Software = ok(&full_software(&e));
    let installed = item.installed.as_ref().unwrap();
    assert_eq!(installed.version_published.as_ref().unwrap().date.as_str(), "2026-11");
    assert_eq!(installed.installed_at.as_ref().unwrap().date.as_str(), "2026-12-01");
    assert_eq!(item.latest.as_ref().unwrap().version_published.as_ref().unwrap().date.as_str(), "2026");
    assert_eq!(item.newer_series.len(), 1);
    // The three dates are providable on their own.
    bad::<Software>(&format!(r#"{{"level":"package","name":{e},"installed":{{"installed_at":{{"date":"2026-13"}}}}}}"#));
}

#[test]
fn collected_at_is_rfc3339_utc() {
    for text in ["2026-12-10T08:30:00Z", "2026-12-10T08:30:00.123Z", "2024-02-29T00:00:00Z"] {
        assert!(Timestamp::new(text).is_ok(), "{text}");
    }
    for text in [
        "2026-12-10T08:30:00+01:00",
        "2026-12-10 08:30:00Z",
        "2026-12-10T25:00:00Z",
        "2026-12-10",
        "2026-12-10T08:30:00",
        "2026-12-10T08:30:00.Z",
        "2026-02-30T08:30:00Z",
        "",
    ] {
        assert!(Timestamp::new(text).is_err(), "{text}");
    }
}

#[test]
fn worst_state_order_matches_adr_0020() {
    use DisplayState::*;
    let order = [Unreachable, Alert, Warning, Stale, Unknown, Information, NothingToReport, Fine];
    assert_eq!(DisplayState::ALL, order);
    for pair in order.windows(2) {
        let (worse, better) = (pair[0], pair[1]);
        if worse == Warning {
            assert_eq!(worse.rank(), better.rank());
        } else {
            assert!(worse.rank() > better.rank(), "{worse:?} > {better:?}");
        }
    }
    assert_eq!(
        names(&DisplayState::ALL),
        ["unreachable", "alert", "warning", "stale", "unknown", "information", "nothing_to_report", "fine"]
    );
}

#[test]
fn worst_state_tie_and_empty() {
    use DisplayState::*;
    assert_eq!(worst_of([Stale, Warning]), Some(Warning));
    assert_eq!(worst_of([Warning, Stale]), Some(Warning));
    assert_eq!(worst_of([Stale, Unknown]), Some(Stale));
    assert_eq!(worst_of([Fine, Information, Unreachable, Alert]), Some(Unreachable));
    assert_eq!(worst_of(Vec::new()), None);
}

#[test]
fn needs_attention_matches_adr_0020() {
    use DisplayState::*;
    for state in DisplayState::ALL {
        let expected = matches!(state, Unreachable | Alert | Warning | Stale);
        assert_eq!(needs_attention(state), expected, "{state:?}");
    }
}

#[test]
fn severity_maps_to_state() {
    assert_eq!(names(&Severity::ALL), ["alert", "warning", "information"]);
    assert_eq!(Severity::Alert.state(), DisplayState::Alert);
    assert_eq!(Severity::Warning.state(), DisplayState::Warning);
    assert_eq!(Severity::Information.state(), DisplayState::Information);
    bad::<Severity>("\"stale\"");
    bad::<Severity>("\"Alert\"");
}

#[test]
fn state_shape() {
    let e = env("x");
    let state = |kind: &str, value: &str| format!(r#"{{"name":"disk.overall","type":"{kind}","value":{value}}}"#);
    assert_eq!(ValueKind::STATE_KINDS.len(), 4);
    assert!(matches!(ok::<State>(&state("boolean", "true")).value, TypedValue::Boolean(true)));
    assert!(matches!(ok::<State>(&state("word", "\"failed\"")).value, TypedValue::Word(_)));
    assert!(matches!(ok::<State>(&state("text", &e)).value, TypedValue::Text(_)));
    assert!(matches!(
        ok::<State>(&state("timestamp", "\"2026-12-10T08:30:00Z\"")).value,
        TypedValue::Timestamp(_)
    ));
    // Any other type.
    for kind in ["quantity", "number", "string", "Boolean", ""] {
        bad::<State>(&state(kind, "1"));
    }
    // A value of another JSON type.
    bad::<State>(&state("boolean", "\"true\""));
    bad::<State>(&state("boolean", "1"));
    bad::<State>(&state("word", "\"Failed\""));
    bad::<State>(&state("word", "\"failed!\""));
    bad::<State>(&state("word", "true"));
    bad::<State>(&state("text", "\"bare\""));
    bad::<State>(&state("timestamp", "\"2026-12-10\""));
    bad::<State>(&state("timestamp", "20261210"));
    // A number is never a state value.
    bad::<State>(&state("word", "3"));
    bad::<State>(&state("text", "3"));
    // The name follows the measure-name grammar.
    bad::<State>(r#"{"name":"Disk","type":"boolean","value":true}"#);
    // A state has no unit.
    bad::<State>(r#"{"name":"disk.overall","type":"boolean","value":true,"unit":"1"}"#);
    // Two states with one name on one entity.
    let twice = format!("{},{}", state("boolean", "true"), state("boolean", "false"));
    bad::<Entity>(&entity(&format!(r#"{NO_NAME},"states":[{twice}]"#)));
    ok::<Entity>(&entity(&format!(r#"{NO_NAME},"states":[{}]"#, state("boolean", "true"))));
}

#[test]
fn unknown_field_rejected_everywhere() {
    let text = std::fs::read_to_string(data("valid/collector-output/full.json")).unwrap();
    let base: serde_json::Value = serde_json::from_str(&text).unwrap();
    ok::<CollectorOutput>(&text);
    let mut count = 0;
    let mut paths = Vec::new();
    collect_objects(&base, &mut paths);
    for target in &paths {
        let mut doc = base.clone();
        let mut node = &mut doc;
        for step in target {
            node = match step {
                Step::Key(k) => node.get_mut(k.as_str()).unwrap(),
                Step::Index(i) => node.get_mut(*i).unwrap(),
            };
        }
        node.as_object_mut().unwrap().insert("extra_key".to_owned(), serde_json::json!(1));
        bad::<CollectorOutput>(&serde_json::to_string(&doc).unwrap());
        count += 1;
    }
    assert!(count > 40, "only {count} object levels were exercised");
}

enum Step {
    Key(String),
    Index(usize),
}

fn collect_objects(value: &serde_json::Value, out: &mut Vec<Vec<Step>>) {
    fn walk(value: &serde_json::Value, path: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
        match value {
            serde_json::Value::Object(map) => {
                out.push(path.iter().map(clone_step).collect());
                for (k, v) in map {
                    path.push(Step::Key(k.clone()));
                    walk(v, path, out);
                    path.pop();
                }
            }
            serde_json::Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    path.push(Step::Index(i));
                    walk(v, path, out);
                    path.pop();
                }
            }
            _ => {}
        }
    }
    walk(value, &mut Vec::new(), out);
}

fn clone_step(step: &Step) -> Step {
    match step {
        Step::Key(k) => Step::Key(k.clone()),
        Step::Index(i) => Step::Index(*i),
    }
}

pub fn data(relative: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(relative)
}

#[test]
fn duplicate_key_rejected() {
    bad::<CollectorOutput>(
        r#"{"module":"m","module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[]}"#,
    );
    // Nested, inside a typed value and inside an envelope.
    bad::<State>(&format!(
        r#"{{"name":"os.banner","type":"text","value":{{"untrusted_text":"a","untrusted_text":"b","provenance":{P}}}}}"#
    ));
    bad::<Entity>(&entity(r#""not_provided":["name"],"not_provided":["name"]"#));
    bad::<Record>(
        r#"{"dataset":"d","fields":{"a":{"type":"boolean","value":true},"a":{"type":"boolean","value":false}}}"#,
    );
}

#[test]
fn trailing_data_rejected() {
    let good = document("", "");
    ok::<CollectorOutput>(&good);
    bad::<CollectorOutput>(&format!("{good} {{}}"));
    bad::<CollectorOutput>(&format!("{good}x"));
    bad::<CollectorOutput>(&format!("{good}{good}"));
}

#[test]
fn non_finite_number_rejected() {
    for value in ["1e400", "-1e400", "1e999999"] {
        bad::<CollectorOutput>(&document(
            &entity(&format!(
                r#"{NO_NAME},"measures":[{{"name":"memory.used","value":{value},"unit":"By"}}]"#
            )),
            "",
        ));
    }
    bad::<CollectorOutput>(&document(
        &entity(&format!(r#"{NO_NAME},"measures":[{{"name":"memory.used","value":null,"unit":"By"}}]"#)),
        "",
    ));
    bad::<Record>(r#"{"dataset":"d","fields":{"a":{"type":"quantity","value":1e400,"unit":"By"}}}"#);
}

#[test]
fn record_shape() {
    let e = env("x");
    let field = |kind: &str, value: &str| format!(r#"{{"type":"{kind}","value":{value}}}"#);
    let record = ok::<Record>(&format!(
        r#"{{"dataset":"share.client","fields":{{"address":{e_field},"writable":{b},"mode":{w},"seen":{t},"quota":{{"type":"quantity","value":2.5,"unit":"GiBy"}}}}}}"#,
        e_field = field("text", &e),
        b = field("boolean", "true"),
        w = field("word", "\"read_only\""),
        t = field("timestamp", "\"2026-12-10T08:30:00Z\""),
    ));
    assert_eq!(record.fields.len(), 5);
    assert!(matches!(
        record.fields.get(&Ident::new("quota").unwrap()),
        Some(TypedValue::Quantity { value, unit: Unit::Gibibyte }) if *value == 2.5
    ));
    assert_eq!(ValueKind::FIELD_KINDS.len(), 5);
    // Grammars.
    bad::<Record>(&format!(r#"{{"dataset":"Share","fields":{{"a":{}}}}}"#, field("boolean", "true")));
    bad::<Record>(&format!(r#"{{"dataset":"share","fields":{{"A":{}}}}}"#, field("boolean", "true")));
    bad::<Record>(&format!(r#"{{"dataset":"share","fields":{{"a.b":{}}}}}"#, field("boolean", "true")));
    // No field, a bare field, a quantity without a valid unit.
    bad::<Record>(r#"{"dataset":"share","fields":{}}"#);
    bad::<Record>(r#"{"dataset":"share"}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":true}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":"x"}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":{"type":"quantity","value":1,"unit":"mV"}}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":{"type":"quantity","value":1}}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":{"type":"quantity","value":"1","unit":"By"}}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":{"type":"boolean","value":true,"unit":"By"}}}"#);
    bad::<Record>(r#"{"dataset":"share","fields":{"a":{"type":"number","value":1}}}"#);
    // Several records of one dataset keep their order.
    let rows: Vec<String> = ["198.51.100.1", "198.51.100.2", "198.51.100.3"]
        .iter()
        .map(|a| format!(r#"{{"dataset":"share.client","fields":{{"address":{}}}}}"#, field("text", &env(a))))
        .collect();
    let parsed: Entity = ok(&entity(&format!(r#"{NO_NAME},"records":[{}]"#, rows.join(","))));
    let again: Entity = ok(&portulan_core::to_string(&parsed).unwrap());
    let addresses: Vec<String> = again
        .records
        .iter()
        .map(|r| match r.fields.get(&Ident::new("address").unwrap()) {
            Some(TypedValue::Text(t)) => t.untrusted_text.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(addresses, ["198.51.100.1", "198.51.100.2", "198.51.100.3"]);
}

#[test]
fn link_shape() {
    let keyed = |key: &str| entity(&format!(r#""key":"{key}",{NO_NAME}"#));
    let link = |kind: &str, from: &str, to: &str| format!(r#"{{"type":"{kind}","from":"{from}","to":"{to}"}}"#);
    let two = format!("{},{}", keyed("a"), keyed("b"));
    let parsed: CollectorOutput = ok(&document(&two, &link("hosted_by", "a", "b")));
    assert_eq!(parsed.links.len(), 1);
    // Keys.
    for key in ["a", "0", "a_b.c-d", &"a".repeat(64)] {
        assert!(Key::new(key).is_ok(), "{key}");
    }
    for key in ["", "-a", "_a", "A", &"a".repeat(65), "a b"] {
        assert!(Key::new(key).is_err(), "{key}");
    }
    bad::<CollectorOutput>(&document(&format!("{},{}", keyed("a"), keyed("a")), ""));
    // Link type grammar.
    bad::<CollectorOutput>(&document(&two, &link("Hosted", "a", "b")));
    bad::<CollectorOutput>(&document(&two, &link("hosted.by", "a", "b")));
    // A key no entity carries, a link to itself, the same link twice.
    bad::<CollectorOutput>(&document(&two, &link("hosted_by", "a", "c")));
    bad::<CollectorOutput>(&document(&two, &link("hosted_by", "c", "b")));
    bad::<CollectorOutput>(&document(&two, &link("hosted_by", "a", "a")));
    bad::<CollectorOutput>(&document(
        &two,
        &format!("{},{}", link("hosted_by", "a", "b"), link("hosted_by", "a", "b")),
    ));
    // Another type, or the reverse direction, is another link.
    ok::<CollectorOutput>(&document(
        &two,
        &format!("{},{}", link("hosted_by", "a", "b"), link("hosted_by", "b", "a")),
    ));
    ok::<CollectorOutput>(&document(
        &two,
        &format!("{},{}", link("hosted_by", "a", "b"), link("runs_on", "a", "b")),
    ));
}

#[test]
fn null_rejected_where_field_optional() {
    let e = env("x");
    // Entity level: a field that is not provided is absent, never null (ADR 0028).
    bad::<Entity>(&entity(r#""name":null,"not_provided":["name"]"#));
    bad::<Entity>(&entity(&format!(r#""name":{e},"key":null"#)));
    bad::<Entity>(&entity(&format!(
        r#""name":{e},"measures":[{{"name":"a.b","value":1,"unit":"%","component":null}}]"#
    )));
    // A unit that is null on a state or on a typed value.
    bad::<State>(r#"{"name":"a.b","type":"boolean","value":true,"unit":null}"#);
    bad::<Record>(r#"{"dataset":"d","fields":{"a":{"type":"quantity","value":1,"unit":null}}}"#);
    // The same field absent is accepted.
    ok::<Entity>(&entity(&format!(r#""name":{e}"#)));

    // Software: every optional field and sub-field.
    let base = |members: &str| format!(r#"{{"level":"package","name":{e},{members}}}"#);
    for members in [
        r#""channel":null"#,
        r#""series":null"#,
        r#""installed":null"#,
        r#""latest":null"#,
        r#""series":{"name":null}"#,
        r#""series":{"maintenance":null}"#,
        r#""installed":{"version":null}"#,
        r#""installed":{"version_published":null}"#,
        r#""installed":{"installed_at":null}"#,
        r#""latest":{"version":null}"#,
        r#""latest":{"version_published":null}"#,
        r#""installed":{"installed_at":{"date":"2026","label":null}}"#,
    ] {
        bad::<Software>(&base(members));
        assert!(
            serde_json::from_str::<Software>(&base(members)).is_err(),
            "accepted: {members}"
        );
    }
}

#[test]
fn duplicate_key_rejected_without_from_str() {
    // The types refuse a repeated key on their own, so a caller that bypasses
    // `from_str` keeps the guarantee of Q6.
    let text = r#"{"module":"m","module":"m","collection":"c","collected_at":"2026-12-10T08:30:00Z","entities":[]}"#;
    assert!(serde_json::from_str::<CollectorOutput>(text).is_err());
    let record = r#"{"dataset":"d","fields":{"a":{"type":"boolean","value":true},"a":{"type":"boolean","value":false}}}"#;
    assert!(serde_json::from_str::<Record>(record).is_err());
    let state = format!(
        r#"{{"name":"os.banner","type":"text","value":{{"untrusted_text":"a","untrusted_text":"b","provenance":{P}}}}}"#
    );
    assert!(serde_json::from_str::<State>(&state).is_err());
}
