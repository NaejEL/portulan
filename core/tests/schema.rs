//! The published JSON Schema against the Rust types (AC17).

use portulan_core::{
    Coverage, EntityType, Maintenance, SoftwareLevel, Unit, ValueKind,
};
use serde_json::Value;
use std::path::Path;

fn schema() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../schemas/collector-output.schema.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn visit(value: &Value, f: &mut dyn FnMut(&Value)) {
    f(value);
    match value {
        Value::Object(map) => map.values().for_each(|v| visit(v, f)),
        Value::Array(items) => items.iter().for_each(|v| visit(v, f)),
        _ => {}
    }
}

fn wire<T: serde::Serialize>(all: &[T]) -> Vec<String> {
    all.iter().map(|v| serde_json::to_value(v).unwrap().as_str().unwrap().to_owned()).collect()
}

#[test]
fn schemas_declare_draft_2020_12() {
    assert_eq!(schema()["$schema"], "https://json-schema.org/draft/2020-12/schema");
}

#[test]
fn schemas_close_every_object() {
    let mut objects = 0;
    visit(&schema(), &mut |node| {
        if let Value::Object(map) = node
            && map.get("type") == Some(&Value::String("object".to_owned()))
        {
            objects += 1;
            assert_eq!(map.get("additionalProperties"), Some(&Value::Bool(false)), "{node}");
        }
    });
    assert!(objects >= 15, "only {objects} object schemas found");
}

#[test]
fn schema_refuses_unit_outside_quantity() {
    // Rust refuses `unit` except on a quantity; the field schema must say the same.
    let schema = schema();
    let rules = schema["$defs"]["field"]["allOf"].as_array().unwrap();
    let rule = rules
        .iter()
        .find(|r| r["if"]["properties"]["type"]["const"] == "quantity")
        .expect("no quantity rule on the field schema");
    assert_eq!(rule["then"]["required"], serde_json::json!(["unit"]));
    assert_eq!(rule["else"], serde_json::json!({ "not": { "required": ["unit"] } }));
}

#[test]
fn schema_never_allows_null() {
    visit(&schema(), &mut |node| {
        if let Value::Object(map) = node {
            assert_ne!(map.get("type"), Some(&Value::String("null".to_owned())), "{node}");
            if let Some(Value::Array(types)) = map.get("type") {
                assert!(!types.contains(&Value::String("null".to_owned())), "{node}");
            }
        }
    });
}

#[test]
fn schema_enums_match_rust() {
    let mut found: Vec<Vec<String>> = Vec::new();
    let mut patterns: Vec<String> = Vec::new();
    let mut constants: Vec<String> = Vec::new();
    visit(&schema(), &mut |node| {
        if let Value::Object(map) = node {
            if let Some(Value::Array(items)) = map.get("enum") {
                found.push(items.iter().map(|v| v.as_str().unwrap().to_owned()).collect());
            }
            if let Some(Value::String(p)) = map.get("pattern") {
                patterns.push(p.clone());
            }
            if let Some(Value::Object(p)) = map.get("patternProperties") {
                patterns.extend(p.keys().cloned());
            }
            if let Some(Value::String(c)) = map.get("const") {
                constants.push(c.clone());
            }
        }
    });
    let mut expected = vec![
        wire(&EntityType::ALL),
        wire(&Coverage::ALL),
        wire(&Unit::ALL),
        wire(&SoftwareLevel::ALL),
        wire(&Maintenance::ALL),
        wire(&ValueKind::STATE_KINDS),
        wire(&ValueKind::FIELD_KINDS),
    ];
    expected.sort();
    found.sort();
    assert_eq!(found, expected);

    // Patterns are grammars (shape only). None names a measure, a state, a word, a
    // dataset, a field, a link type or an identifier scheme.
    let grammars = [
        "^[a-z][a-z0-9_]*$",
        "^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$",
        "^[a-z0-9][a-z0-9_.-]{0,63}$",
        "^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\\.[0-9]+)?Z$",
        "^[0-9]{4}(-[0-9]{2}(-[0-9]{2})?)?$",
    ];
    for pattern in &patterns {
        assert!(grammars.contains(&pattern.as_str()), "unexpected pattern {pattern}");
    }
    // The only constants are the value type names, which discriminate typed values.
    let kinds = wire(&ValueKind::FIELD_KINDS);
    for constant in &constants {
        assert!(kinds.contains(constant), "unexpected constant {constant}");
    }
}
