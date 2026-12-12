//! The published schema of the login API (SPEC-login-and-local-accounts, AC17 and AC18).

use portulan_core::auth::Code;
use serde_json::Value;
use std::path::PathBuf;

fn schema() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../schemas/api/auth.schema.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).expect("the schema is JSON")
}

/// Every subschema that has `"type": "object"`.
fn objects<'a>(value: &'a Value, path: &str, out: &mut Vec<(String, &'a Value)>) {
    match value {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("object") {
                out.push((path.to_owned(), value));
            }
            for (key, child) in map {
                objects(child, &format!("{path}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                objects(child, &format!("{path}/{i}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn auth_schema_shape() {
    let schema = schema();
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");

    let mut found = Vec::new();
    objects(&schema, "", &mut found);
    assert!(found.len() >= 9, "{} object schemas", found.len());
    for (path, object) in &found {
        assert_eq!(object["additionalProperties"], Value::Bool(false), "{path} must refuse unknown members");
    }

    // A definition for each request and response body of the routes.
    let defs = schema["$defs"].as_object().expect("$defs");
    for name in [
        "SetupRequest",
        "LoginRequest",
        "PasswordChangeRequest",
        "NewAccountRequest",
        "SetupStatus",
        "Session",
        "Account",
        "AccountList",
        "Problem",
    ] {
        assert!(defs.contains_key(name), "a definition for {name}");
    }
    let members = |name: &str| -> Vec<String> {
        let mut m: Vec<String> = defs[name]["properties"].as_object().expect("properties").keys().cloned().collect();
        m.sort();
        m
    };
    assert_eq!(members("SetupRequest"), ["password", "setup_token", "username"]);
    assert_eq!(members("LoginRequest"), ["password", "username"]);
    assert_eq!(members("PasswordChangeRequest"), ["current_password", "new_password"]);
    assert_eq!(members("NewAccountRequest"), ["password", "username"]);
    assert_eq!(members("SetupStatus"), ["setup_required", "transport"]);
    assert_eq!(members("Session"), ["expires_at", "transport", "username"]);
    assert_eq!(members("AccountList"), ["accounts"]);
    assert_eq!(members("Account"), ["created_at", "username"]);
}

#[test]
fn problem_codes_closed_list() {
    let schema = schema();
    let listed: Vec<&str> =
        schema["$defs"]["Problem"]["properties"]["code"]["enum"].as_array().expect("an enum").iter().map(|c| c.as_str().expect("text")).collect();
    let in_rust: Vec<&str> = Code::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(listed, in_rust);
}
