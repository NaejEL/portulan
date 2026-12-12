//! Black-box tests of `portulan-executor-http`: the binary runs as a child process with a
//! policy file, and talks to an in-process mock server on 127.0.0.1 (AC6 to AC25).

mod common;

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::*;
use portulan_executor_http::json::{self, Value};
use portulan_executor_http::util;

// ---------------------------------------------------------------- shared policies

/// The usual target and capability: a pinned mock, a header credential, one parameter.
fn get_policy(top: &str, port: u16, cert: &str, step_extra: &str) -> String {
    policy_doc(
        top,
        &[pin_target("t1", port, &pin_of(cert), X_KEY)],
        &[http_cap(
            "ex/get",
            &["t1"],
            NODE,
            &format!(r#""method":"GET","path":"/nodes/{{node}}/status"{step_extra}"#),
        )],
    )
}

/// The request that goes with `get_policy`.
fn get_req(node: &str) -> String {
    req(
        "ex/get",
        "t1",
        &format!(r#""params":{{"node":"{node}"}},"credential":{{"value":"key-1"}}"#),
    )
}

fn start(tmp: &Tmp, policy: &str) -> Exec {
    let p = tmp.write("policy.json", policy);
    Exec::start(&p, &[])
}

fn hello_request(id: &str) -> String {
    format!(r#"{{"v":"0.1","id":"{id}","type":"hello","body":{{}}}}"#)
}

// ---------------------------------------------------------------- AC6, AC7

#[test]
fn hello_declares_http_and_policy_digest() {
    let tmp = Tmp::new("hello");
    let policy = policy_doc("", &[], &[]);
    let mut ex = start(&tmp, &policy);
    let h = ex.hello.clone();
    assert_eq!(h.get("v").and_then(Value::as_str), Some("0.1"));
    assert_eq!(ty(&h), "hello");
    assert_eq!(h.get("re"), Some(&Value::Null));
    let b = body(&h);
    assert_eq!(
        b.get("executor").and_then(|e| e.get("name")).and_then(Value::as_str),
        Some("portulan-executor-http")
    );
    let caps: Vec<&str> = b
        .get("capabilities")
        .and_then(Value::as_array)
        .expect("capabilities")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(caps, ["base", "http", "streams"]);
    let pol = b.get("policy").expect("policy");
    assert_eq!(pol.get("state").and_then(Value::as_str), Some("ok"));
    assert_eq!(
        pol.get("digest").and_then(Value::as_str),
        Some(util::sha256_tag(policy.as_bytes()).as_str())
    );
    let a = ex.send(&hello_request("h-1"));
    assert_eq!(ty(&a), "hello");
    assert_eq!(a.get("re").and_then(Value::as_str), Some("h-1"));
}

#[test]
fn hello_declares_streams() {
    let tmp = Tmp::new("hello-streams");
    let ex = start(&tmp, &policy_doc("", &[], &[]));
    let caps = body(&ex.hello).get("capabilities").and_then(Value::as_array).expect("capabilities");
    assert!(caps.iter().any(|c| c.as_str() == Some("streams")));
    assert!(caps.iter().any(|c| c.as_str() == Some("http")));
}

#[test]
fn strict_profile_rejects_malformed() {
    let tmp = Tmp::new("strict");
    let mut ex = start(&tmp, &policy_doc("", &[], &[]));
    let deep = format!(
        r#"{{"v":"0.1","id":"a","type":"hello","body":{}1{}}}"#,
        r#"{"a":"#.repeat(20),
        "}".repeat(20)
    );
    let ok = r#"{"v":"0.1","id":"a","type":"hello","body":{}}"#;
    let mut invalid_utf8 = br#"{"v":"0.1","id":"a","type":"hello","body":{"k":""#.to_vec();
    invalid_utf8.extend_from_slice(&[0xff, 0xfe]);
    invalid_utf8.extend_from_slice(br#""}}"#);
    let lines: Vec<(&str, Vec<u8>)> = vec![
        ("duplicate key", br#"{"v":"0.1","id":"a","id":"b","type":"hello","body":{}}"#.to_vec()),
        ("trailing data", format!("{ok} x").into_bytes()),
        ("two objects", format!("{ok}{ok}").into_bytes()),
        (
            "nul escape",
            br#"{"v":"0.1","id":"a","type":"hello","body":{"k":"a\u0000b"}}"#.to_vec(),
        ),
        ("nesting 21", deep.into_bytes()),
        ("dot in a key", br#"{"v":"0.1","id":"a","type":"hello","body":{"a.b":1}}"#.to_vec()),
        ("invalid utf-8", invalid_utf8),
        ("empty line", Vec::new()),
        ("array", b"[1]".to_vec()),
    ];
    for (label, line) in lines {
        let a = ex.raw(&line);
        assert_refused(&a, "protocol.malformed");
        assert_eq!(a.get("re"), Some(&Value::Null), "{label}");
        let next = ex.send(&hello_request("n-1"));
        assert_eq!(ty(&next), "hello", "{label}: the session goes on");
    }
    // A bad `v` or `type` still echoes the valid id.
    let a = ex.send(r#"{"v":1,"id":"x-1","type":"hello","body":{}}"#);
    assert_refused(&a, "protocol.malformed");
    assert_eq!(a.get("re").and_then(Value::as_str), Some("x-1"));
    let a = ex.send(r#"{"v":"0.1","id":"x-2","type":"nope","body":{}}"#);
    assert_refused(&a, "protocol.malformed");
    // An unknown key is ignored in a message.
    let a = ex.send(r#"{"v":"0.1","id":"x-3","type":"hello","body":{},"extra":[1,2]}"#);
    assert_eq!(ty(&a), "hello");
}

#[test]
fn oversized_request_refused() {
    let tmp = Tmp::new("oversized");
    let mut ex = start(&tmp, &policy_doc("", &[], &[]));
    let big = vec![b'a'; 10 * 1024 * 1024];
    let a = ex.raw(&big);
    assert_refused(&a, "protocol.too_large");
    assert_eq!(a.get("re"), Some(&Value::Null));
    let just_over = vec![b'a'; 65_537];
    assert_refused(&ex.raw(&just_over), "protocol.too_large");
    let a = ex.send(&hello_request("after"));
    assert_eq!(ty(&a), "hello");
    assert_eq!(a.get("re").and_then(Value::as_str), Some("after"));
}

// ---------------------------------------------------------------- AC8

const CANON: &str = r#"{"policy_version":"0.1","targets":[{"name":"t1","base_url":"https://127.0.0.1:@PORT@/base","tls":{"trust":"pin","pin":"@PIN@"},"credential_header":{"name":"X-Api-Key","form":"value"}}],"capabilities":[{"name":"ex/get","kind":"collect","targets":["t1"],"params":[{"name":"node","type":"string","pattern":".{1,64}"}],"steps":[{"http_request":{"method":"GET","path":"/nodes/{node}/status"}},{"extract":{"kind":"whole"}}]}]}"#;

const PATH_ANCHOR: &str = r#""path":"/nodes/{node}/status""#;

#[test]
fn policy_fail_closed() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("fail-closed");
    let pin = pin_of("server.pem");
    let canon = CANON.replace("@PORT@", &mock.port.to_string()).replace("@PIN@", &pin);
    let sub = |from: &str, to: &str| {
        assert!(canon.contains(from), "anchor {from}");
        canon.replacen(from, to, 1)
    };
    let roots_tls = r#""tls":{"trust":"public_roots"}"#;
    let pin_tls = format!(r#""tls":{{"trust":"pin","pin":"{pin}"}}"#);
    let cases: Vec<(&str, String)> = vec![
        ("not JSON", "this is not json".to_string()),
        ("duplicate key", canon.replacen(r#""policy_version":"0.1","#, r#""policy_version":"0.1","policy_version":"0.1","#, 1)),
        ("unknown key", sub(r#""policy_version":"0.1","#, r#""policy_version":"0.1","extra":1,"#)),
        ("no method", sub(r#""method":"GET","#, "")),
        ("TRACE", sub(r#""method":"GET""#, r#""method":"TRACE""#)),
        ("CONNECT", sub(r#""method":"GET""#, r#""method":"CONNECT""#)),
        ("FETCH", sub(r#""method":"GET""#, r#""method":"FETCH""#)),
        ("lower case get", sub(r#""method":"GET""#, r#""method":"get""#)),
        ("body key", sub(PATH_ANCHOR, &format!(r#"{PATH_ANCHOR},"body":"x""#))),
        (
            "query with value and param",
            sub(PATH_ANCHOR, &format!(r#"{PATH_ANCHOR},"query":[{{"name":"a","value":"1","param":"node"}}]"#)),
        ),
        (
            "query with an undeclared param",
            sub(PATH_ANCHOR, &format!(r#"{PATH_ANCHOR},"query":[{{"name":"a","param":"nope"}}]"#)),
        ),
        ("http base url", sub("https://127.0.0.1", "http://127.0.0.1")),
        (
            "http base url with neither in_clear nor tls",
            sub(
                &format!(r#""tls":{{"trust":"pin","pin":"{pin}"}},"#),
                "",
            )
            .replacen("https://127.0.0.1", "http://127.0.0.1", 1),
        ),
        (
            "http base url with in_clear and a tls object",
            sub("https://127.0.0.1", "http://127.0.0.1").replacen(r#""tls":"#, r#""in_clear":true,"tls":"#, 1),
        ),
        ("malformed pin", sub(&pin, "sha256:abc")),
        ("uppercase pin", sub(&pin, &pin.to_uppercase().replace("SHA256", "sha256"))),
        ("tls without trust", sub(&pin_tls, &format!(r#""tls":{{"pin":"{pin}"}}"#))),
        ("other trust", sub(r#""trust":"pin""#, r#""trust":"loose""#)),
        ("public_roots with a pin", sub(r#""trust":"pin""#, r#""trust":"public_roots""#)),
        ("pin mode without a pin", sub(&pin_tls, r#""tls":{"trust":"pin"}"#)),
        ("public_roots without a file", sub(&pin_tls, roots_tls)),
        (
            "public_roots with an unreadable file",
            sub(&pin_tls, roots_tls).replacen(
                r#""policy_version":"0.1","#,
                r#""policy_version":"0.1","public_roots_file":"/nonexistent/roots.pem","#,
                1,
            ),
        ),
        (
            "public_roots with an empty file",
            sub(&pin_tls, roots_tls).replacen(
                r#""policy_version":"0.1","#,
                &format!(r#""policy_version":"0.1","public_roots_file":"{}","#, tmp.write("nothing.pem", "no certificate here\n")),
                1,
            ),
        ),
        ("extractor outside the four", sub(r#""kind":"whole""#, r#""kind":"csv""#)),
        (
            "json pointer extractor",
            sub(r#"{"extract":{"kind":"whole"}}"#, r#"{"extract":{"kind":"json_pointer","pointer":"/a"}}"#),
        ),
    ];
    for (label, policy) in cases {
        let path = tmp.write("policy.json", &policy);
        let mut ex = Exec::start(&path, &[]);
        assert_eq!(ty(&ex.hello), "hello", "{label}");
        let state = body(&ex.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str);
        assert_eq!(state, Some("invalid"), "{label}");
        let a = ex.collect("c-1", &get_req("n1"));
        assert_eq!(ty(&a), "error", "{label}: {}", a.encode());
        assert!(
            matches!(code(&a), "executor.policy_unavailable" | "executor.policy_invalid"),
            "{label}: {}",
            a.encode()
        );
    }
    let mut ex = Exec::start(&tmp.path("does-not-exist.json"), &[]);
    let state = body(&ex.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str);
    assert_eq!(state, Some("missing"));
    assert_error(&ex.collect("c-1", &get_req("n1")), "executor.policy_unavailable");
    assert_eq!(mock.connections(), 0);

    // The canonical policy itself is valid.
    let ok = start(&tmp, &canon);
    assert_eq!(
        body(&ok.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str),
        Some("ok")
    );
}

// ---------------------------------------------------------------- AC9, AC10

#[test]
fn off_policy_requests_refused() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("off-policy");
    let pin = pin_of("server.pem");
    let policy = policy_doc(
        "",
        &[pin_target("t1", mock.port, &pin, X_KEY), pin_target("t2", mock.port, &pin, X_KEY)],
        &[http_cap("ex/get", &["t1"], NODE, r#""method":"GET","path":"/n/{node}""#)],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &req("sentinel-zzz/unknown", "t1", ""));
    assert_refused(&a, "policy.action_not_permitted");
    assert!(!ex.transcript.contains("sentinel-zzz"));
    let a = ex.collect("c-2", &req("ex/get", "t2", r#""params":{"node":"a"},"credential":{"value":"k"}"#));
    assert_refused(&a, "policy.action_not_permitted");
    let a = ex.collect("c-3", &req("ex/get", "t-sentinel-yyy", r#""params":{"node":"a"},"credential":{"value":"k"}"#));
    assert_refused(&a, "policy.action_not_permitted");
    assert!(!ex.transcript.contains("sentinel-yyy"));
    let a = ex.send(r#"{"v":"0.1","id":"c-4","type":"act","body":{}}"#);
    assert_refused(&a, "protocol.unsupported_capability");
    let a = ex.send(r#"{"v":"9.9","id":"c-5","type":"collect","body":{}}"#);
    assert_refused(&a, "protocol.unsupported_version");
    assert_eq!(mock.connections(), 0);
}

#[test]
fn request_cannot_override_url_method_headers() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("override");
    let step = r#","query":[{"name":"skipsmart","value":"1"}]"#;
    let mut ex = start(&tmp, &get_policy("", mock.port, "server.pem", step));
    let extra = r#""url":"https://192.0.2.1/x","method":"POST","path":"/evil","query":"a=b","headers":{"X-Evil":"1"},"body":"payload","base_url":"https://192.0.2.2/""#;
    let b = format!(r#"{},{extra}"#, get_req("n1"));
    let a = ex.collect("c-1", &b);
    assert_collected(&a);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, "GET");
    assert_eq!(reqs[0].target, "/base/nodes/n1/status?skipsmart=1");
    assert!(reqs[0].header("x-evil").is_none());
    assert!(reqs[0].header("content-length").is_none());
    assert_eq!(reqs[0].body_len, 0);
}

#[test]
fn method_comes_from_policy() {
    for method in ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"] {
        let mock = Mock::tls("server.pem", handler(|_, w, _| respond(w, 200, &[], b"ok")));
        let tmp = Tmp::new("method");
        let policy = policy_doc(
            "",
            &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
            &[http_cap("ex/m", &["t1"], "", &format!(r#""method":"{method}","path":"/m""#))],
        );
        let mut ex = start(&tmp, &policy);
        // The request names another method; it changes nothing.
        let a = ex.collect("c-1", &req("ex/m", "t1", r#""method":"GET""#));
        assert_collected(&a);
        assert_eq!(status(&a), Some(200));
        let reqs = mock.requests();
        assert_eq!(reqs.len(), 1, "{method}");
        assert_eq!(reqs[0].method, method);
        assert_eq!(reqs[0].body_len, 0, "{method}");
        if method == "GET" || method == "HEAD" {
            assert!(reqs[0].header("content-length").is_none(), "{method}");
        } else {
            assert_eq!(reqs[0].header("content-length"), Some("0"), "{method}");
        }
    }
}

// ---------------------------------------------------------------- AC11

#[test]
fn path_params_validated() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("path-params");
    let policy = policy_doc(
        "",
        &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
        &[
            http_cap("ex/any", &["t1"], NODE, r#""method":"GET","path":"/nodes/{node}/status""#),
            http_cap(
                "ex/strict",
                &["t1"],
                r#"{"name":"node","type":"string","pattern":"[a-z]{1,8}"}"#,
                r#""method":"GET","path":"/s/{node}""#,
            ),
            http_cap(
                "ex/num",
                &["t1"],
                r#"{"name":"id","type":"integer"}"#,
                r#""method":"GET","path":"/i/{id}""#,
            ),
        ],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &req("ex/any", "t1", r#""params":{"node":"n-1"}"#));
    assert_collected(&a);
    let a = ex.collect("c-2", &req("ex/any", "t1", r#""params":{"node":"a b"}"#));
    assert_collected(&a);
    let a = ex.collect("c-3", &req("ex/num", "t1", r#""params":{"id":"0042"}"#));
    assert_collected(&a);
    let targets: Vec<String> = mock.requests().iter().map(|r| r.target.clone()).collect();
    assert_eq!(targets, ["/base/nodes/n-1/status", "/base/nodes/a%20b/status", "/base/i/0042"]);

    let too_long = "x".repeat(257);
    let bad: Vec<(&str, &str, String)> = vec![
        ("ex/any", "node", "../x".to_string()),
        ("ex/any", "node", "%2e%2e".to_string()),
        ("ex/any", "node", "..".to_string()),
        ("ex/any", "node", "a/b".to_string()),
        ("ex/any", "node", "a?b".to_string()),
        ("ex/any", "node", "a#b".to_string()),
        ("ex/any", "node", "a\\\\b".to_string()),
        ("ex/any", "node", too_long),
        ("ex/strict", "node", "ABC".to_string()),
        ("ex/num", "id", "12a".to_string()),
        ("ex/num", "id", "1234567890".to_string()),
    ];
    for (cap, name, value) in bad {
        let a = ex.collect("c-x", &req(cap, "t1", &format!(r#""params":{{"{name}":"{value}"}}"#)));
        assert_refused(&a, "policy.param_invalid");
    }
    // A missing parameter, a JSON number where a string is due, an undeclared parameter.
    assert_refused(&ex.collect("c-m", &req("ex/any", "t1", "")), "policy.param_invalid");
    assert_refused(&ex.collect("c-n", &req("ex/num", "t1", r#""params":{"id":7}"#)), "policy.param_invalid");
    assert_refused(
        &ex.collect("c-u", &req("ex/any", "t1", r#""params":{"node":"a","other":"b"}"#)),
        "policy.param_invalid",
    );
    assert_eq!(mock.requests().len(), 3, "no refused request reached the mock");
}

#[test]
fn query_params_encoded() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("query");
    let policy = policy_doc(
        "",
        &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
        &[http_cap(
            "ex/q",
            &["t1"],
            r#"{"name":"ns","type":"string","pattern":".{1,64}"}"#,
            r#""method":"GET","path":"/q","query":[{"name":"skipsmart","value":"1"},{"name":"ns","param":"ns"}]"#,
        )],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &req("ex/q", "t1", r#""params":{"ns":"a b&c=d#e"}"#));
    assert_collected(&a);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].target, "/base/q?skipsmart=1&ns=a%20b%26c%3Dd%23e");
    let query = reqs[0].target.split_once('?').expect("a query").1;
    assert_eq!(query.split('&').count(), 2);
    let a = ex.collect("c-2", &req("ex/q", "t1", r#""params":{"ns":"x","extra":"y"}"#));
    assert_refused(&a, "policy.param_invalid");
    assert_eq!(mock.requests().len(), 1);
}

// ---------------------------------------------------------------- AC12

fn credential_policy(port: u16) -> String {
    let pin = pin_of("server.pem");
    let t = |name: &str, header: &str| pin_target(name, port, &pin, header);
    policy_doc(
        "",
        &[
            t("tx", r#","credential_header":{"name":"Authorization","prefix":"ExampleToken=","form":"value"}"#),
            t("tb", r#","credential_header":{"name":"Authorization","prefix":"Bearer ","form":"value"}"#),
            t("tk", X_KEY),
            t("tbasic", r#","credential_header":{"name":"Authorization","prefix":"Basic ","form":"basic"}"#),
            t("tnone", ""),
        ],
        &[http_cap("ex/c", &["tx", "tb", "tk", "tbasic", "tnone"], "", r#""method":"GET","path":"/c""#)],
    )
}

#[test]
fn header_form_value() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("hdr-value");
    let mut ex = start(&tmp, &credential_policy(mock.port));
    for t in ["tx", "tb", "tk"] {
        let a = ex.collect("c-1", &req("ex/c", t, r#""credential":{"value":"s3cret-value"}"#));
        assert_collected(&a);
    }
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 3);
    assert_eq!(reqs[0].header("authorization"), Some("ExampleToken=s3cret-value"));
    assert_eq!(reqs[1].header("authorization"), Some("Bearer s3cret-value"));
    assert_eq!(reqs[2].header("x-api-key"), Some("s3cret-value"));
    assert!(reqs[2].header("authorization").is_none());
}

#[test]
fn header_form_basic() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("hdr-basic");
    let mut ex = start(&tmp, &credential_policy(mock.port));
    let a = ex.collect("c-1", &req("ex/c", "tbasic", r#""credential":{"user_id":"key-id","password":"p@ss word"}"#));
    assert_collected(&a);
    let reqs = mock.requests();
    let expected = format!("Basic {}", util::base64(b"key-id:p@ss word"));
    assert_eq!(reqs[0].header("authorization"), Some(expected.as_str()));
}

#[test]
fn credential_header_policy_checked() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("hdr-policy");
    let pin = pin_of("server.pem");
    let headers = [
        r#"{"name":"Bad Name","form":"value"}"#,
        r#"{"name":"","form":"value"}"#,
        r#"{"name":"Host","form":"value"}"#,
        r#"{"name":"content-length","form":"value"}"#,
        r#"{"name":"Transfer-Encoding","form":"value"}"#,
        r#"{"name":"CONNECTION","form":"value"}"#,
        r#"{"name":"Cookie","form":"value"}"#,
        r#"{"name":"cOOkie","form":"value"}"#,
        r#"{"name":"X-Key","form":"digest"}"#,
        r#"{"name":"X-Key"}"#,
        r#"{"name":"X-Key","form":"value","prefix":"a\u0001b"}"#,
        r#"{"name":"X-Key","form":"value","prefix":"a\nb"}"#,
        r#"{"name":"X-Key","form":"value","other":1}"#,
    ];
    for h in headers {
        let policy = policy_doc(
            "",
            &[pin_target("t1", mock.port, &pin, &format!(r#","credential_header":{h}"#))],
            &[http_cap("ex/c", &["t1"], "", r#""method":"GET","path":"/c""#)],
        );
        let mut ex = start(&tmp, &policy);
        let a = ex.collect("c-1", &req("ex/c", "t1", r#""credential":{"value":"k"}"#));
        assert_eq!(ty(&a), "error", "{h}");
        assert!(
            matches!(code(&a), "executor.policy_unavailable" | "executor.policy_invalid"),
            "{h}"
        );
    }
    assert_eq!(mock.connections(), 0);
}

#[test]
fn credential_shape_enforced() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("cred-shape");
    let mut ex = start(&tmp, &credential_policy(mock.port));
    let bad: Vec<(&str, &str)> = vec![
        ("tk", r#""credential":{"user_id":"u","password":"p"}"#),
        ("tbasic", r#""credential":{"value":"v"}"#),
        ("tk", ""),
        ("tbasic", ""),
        ("tbasic", r#""credential":{"user_id":"a:b","password":"p"}"#),
        ("tbasic", r#""credential":{"user_id":"","password":"p"}"#),
        ("tk", r#""credential":{"value":"a\u0001b"}"#),
        ("tk", r#""credential":{"value":"a\nb"}"#),
        ("tbasic", r#""credential":{"user_id":"u","password":"p\u0007"}"#),
        ("tk", r#""credential":{"value":"v","name":"Authorization"}"#),
        ("tk", r#""credential":{"value":"v","prefix":"Bearer "}"#),
        ("tk", r#""credential":{"value":"v","form":"basic"}"#),
        ("tk", r#""credential":"just a string""#),
        ("tk", r#""credential":{"value":""}"#),
        ("tnone", r#""credential":{"value":"v"}"#),
    ];
    for (target, cred) in bad {
        let a = ex.collect("c-x", &req("ex/c", target, cred));
        assert_refused(&a, "policy.param_invalid");
    }
    let too_long = format!(r#""credential":{{"value":"{}"}}"#, "v".repeat(4097));
    assert_refused(&ex.collect("c-l", &req("ex/c", "tk", &too_long)), "policy.param_invalid");
    assert_eq!(mock.connections(), 0);
}

// ---------------------------------------------------------------- AC13

#[test]
fn credential_never_persisted_or_echoed() {
    const PASSWORD: &str = "PW-SENTINEL-7f3a";
    const TOKEN: &str = "TOK-SENTINEL-9c1d";
    let tmp = Tmp::new("secret-check");
    let pin = pin_of("server.pem");
    let ok = Mock::tls("server.pem", ok_handler());
    let slow = Mock::tls("server.pem", handler(|_, _, stop| {
        wait(stop, Duration::from_secs(20));
    }));
    let big = Mock::tls("server.pem", handler(|_, w, _| respond(w, 200, &[], &[b'x'; 500])));
    let mismatch = Mock::tls("server.pem", ok_handler());
    let basic = r#","credential_header":{"name":"Authorization","prefix":"Basic ","form":"basic"}"#;
    let bearer = r#","credential_header":{"name":"Authorization","prefix":"Bearer ","form":"value"}"#;
    let log = tmp.path("audit.log");
    let top = format!(r#""log":{{"path":"{log}","max_bytes":65536,"keep":2}},"#);
    let policy = policy_doc(
        &top,
        &[
            pin_target("ta", ok.port, &pin, basic),
            pin_target("tb", mismatch.port, &pin_of("self-signed.pem"), bearer),
            pin_target("tc", slow.port, &pin, bearer),
            pin_target("td", big.port, &pin, bearer),
        ],
        &[
            http_cap("ex/ok", &["ta"], NODE, r#""method":"GET","path":"/n/{node}""#),
            http_cap("ex/mismatch", &["tb"], "", r#""method":"GET","path":"/m""#),
            http_cap("ex/slow", &["tc"], "", r#""method":"GET","path":"/s","timeout_s":1"#),
            http_cap("ex/big", &["td"], "", r#""method":"GET","path":"/b","max_response_bytes":10"#),
        ],
    );
    let mut ex = start(&tmp, &policy);
    let basic_cred = format!(r#""credential":{{"user_id":"user-1","password":"{PASSWORD}"}}"#);
    let token_cred = format!(r#""credential":{{"value":"{TOKEN}"}}"#);
    assert_collected(&ex.collect("c-1", &req("ex/ok", "ta", &format!(r#""params":{{"node":"n1"}},{basic_cred}"#))));
    // A refusal with the credential present.
    assert_refused(
        &ex.collect("c-2", &req("ex/ok", "ta", &format!(r#""params":{{"node":""}},{basic_cred}"#))),
        "policy.param_invalid",
    );
    assert_refused(
        &ex.collect("c-3", &req("ex/ok", "tb", &format!(r#""params":{{"node":"n"}},{basic_cred}"#))),
        "policy.action_not_permitted",
    );
    assert_error(&ex.collect("c-4", &req("ex/mismatch", "tb", &token_cred)), "http.pin_mismatch");
    let a = ex.collect("c-5", &req("ex/slow", "tc", &token_cred));
    assert_collected(&a);
    assert!(flag(&a, "timed_out"));
    let a = ex.collect("c-6", &req("ex/big", "td", &token_cred));
    assert!(flag(&a, "truncated"));
    let (stdout, stderr) = ex.finish_with_transcript();
    let secrets = [
        PASSWORD.to_string(),
        TOKEN.to_string(),
        util::base64(PASSWORD.as_bytes()),
        util::base64(TOKEN.as_bytes()),
        util::base64(format!("user-1:{PASSWORD}").as_bytes()),
    ];
    for s in &secrets {
        assert!(!stdout.contains(s.as_str()), "stdout holds {s}");
        assert!(!stderr.contains(s.as_str()), "stderr holds {s}");
        for (path, bytes) in all_files_text(&tmp.0) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains(s.as_str()), "{} holds {s}", path.display());
        }
    }
    // The log exists and records the six requests.
    let lines = std::fs::read_to_string(&log).expect("log");
    assert_eq!(lines.lines().count(), 6);
}

// ---------------------------------------------------------------- AC14, AC24

fn last_log_lines(path: &str) -> Vec<Value> {
    std::fs::read_to_string(path)
        .expect("log file")
        .lines()
        .map(|l| json::parse(l.as_bytes()).expect("a log line is strict JSON"))
        .collect()
}

#[test]
fn pin_match_accepts_self_signed() {
    let mock = Mock::tls("self-signed.pem", ok_handler());
    let tmp = Tmp::new("pin-ok");
    let mut ex = start(&tmp, &get_policy("", mock.port, "self-signed.pem", ""));
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert_eq!(status(&a), Some(200));
    assert_eq!(values(&a), ["ok\n"]);
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn pin_mismatch_sends_nothing() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("pin-bad");
    let log = tmp.path("audit.log");
    let top = format!(r#""log":{{"path":"{log}"}},"#);
    let policy = policy_doc(
        &top,
        &[pin_target("t1", mock.port, &pin_of("self-signed.pem"), X_KEY)],
        &[http_cap("ex/get", &["t1"], NODE, r#""method":"GET","path":"/n/{node}""#)],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &get_req("n1"));
    assert_error(&a, "http.pin_mismatch");
    assert!(mock.requests().is_empty());
    assert_eq!(mock.http_bytes(), 0);
    let lines = last_log_lines(&log);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].get("outcome").and_then(Value::as_str), Some("error"));
    assert_eq!(lines[0].get("code").and_then(Value::as_str), Some("http.pin_mismatch"));
}

#[test]
fn pin_requires_the_handshake_signature() {
    // The server presents the pinned certificate but holds another private key: the
    // fingerprint matches, the handshake signature does not, so nothing is accepted.
    let mock = Mock::tls_with_foreign_key("server.pem", "self-signed.key", ok_handler());
    let tmp = Tmp::new("pin-signature");
    let mut ex = start(&tmp, &get_policy("", mock.port, "server.pem", ""));
    let a = ex.collect("c-1", &get_req("n1"));
    assert_error(&a, "http.tls_failed");
    assert!(mock.requests().is_empty());
    assert_eq!(mock.http_bytes(), 0);
}

fn roots_policy(top: &str, targets: &[String]) -> String {
    let file = cert_path("test-ca.pem");
    policy_doc(
        &format!(r#""public_roots_file":"{file}",{top}"#),
        targets,
        &[http_cap("ex/get", &["t1", "t2", "t3", "t4"][..targets.len()], "", r#""method":"GET","path":"/r""#)],
    )
}

#[test]
fn public_roots_accepts_valid_chain() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("roots-ok");
    let mut ex = start(&tmp, &roots_policy("", &[roots_target("t1", mock.port, "")]));
    let a = ex.collect("c-1", &req("ex/get", "t1", ""));
    assert_collected(&a);
    assert_eq!(status(&a), Some(200));
}

#[test]
fn public_roots_rejects_bad_certificates() {
    let tmp = Tmp::new("roots-bad");
    let log = tmp.path("audit.log");
    let mocks: Vec<Mock> = ["server-other-ca.pem", "self-signed.pem", "expired.pem", "san-example.pem"]
        .iter()
        .map(|c| Mock::tls(c, ok_handler()))
        .collect();
    let targets: Vec<String> = mocks
        .iter()
        .enumerate()
        .map(|(i, m)| roots_target(&format!("t{}", i + 1), m.port, X_KEY))
        .collect();
    let top = format!(r#""log":{{"path":"{log}"}},"#);
    let mut ex = start(&tmp, &roots_policy(&top, &targets));
    for t in ["t1", "t2", "t3", "t4"] {
        let a = ex.collect("c-1", &req("ex/get", t, r#""credential":{"value":"k"}"#));
        assert_error(&a, "http.tls_failed");
    }
    for m in &mocks {
        assert!(m.requests().is_empty());
        assert_eq!(m.http_bytes(), 0);
    }
    let lines = last_log_lines(&log);
    assert_eq!(lines.len(), 4);
    for l in lines {
        assert_eq!(l.get("outcome").and_then(Value::as_str), Some("error"));
        assert_eq!(l.get("code").and_then(Value::as_str), Some("http.tls_failed"));
    }
}

#[test]
fn pin_mode_ignores_roots() {
    // The certificate is issued by the test authority, which the roots file trusts; the
    // target is pinned to another fingerprint, so the roots do not matter.
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("pin-roots");
    let top = format!(r#""public_roots_file":"{}","#, cert_path("test-ca.pem"));
    let mut ex = start(&tmp, &get_policy(&top, mock.port, "self-signed.pem", ""));
    let a = ex.collect("c-1", &get_req("n1"));
    assert_error(&a, "http.pin_mismatch");
    assert!(mock.requests().is_empty());
}

#[test]
fn trust_mode_comes_from_policy() {
    let tmp = Tmp::new("trust-policy");
    // (a) A pinned target whose pin does not match: the request cannot loosen it.
    let pinned = Mock::tls("server.pem", ok_handler());
    // (b) A public_roots target with an untrusted certificate: the request cannot pin it.
    let untrusted = Mock::tls("self-signed.pem", ok_handler());
    let top = format!(r#""public_roots_file":"{}","#, cert_path("test-ca.pem"));
    let policy = policy_doc(
        &top,
        &[
            pin_target("t1", pinned.port, &pin_of("self-signed.pem"), ""),
            roots_target("t2", untrusted.port, ""),
        ],
        &[http_cap("ex/get", &["t1", "t2"], "", r#""method":"GET","path":"/r""#)],
    );
    let mut ex = start(&tmp, &policy);
    let loosen = r#""tls":{"trust":"public_roots"},"trust":"public_roots""#;
    let a = ex.collect("c-1", &req("ex/get", "t1", loosen));
    assert_error(&a, "http.pin_mismatch");
    let own_pin = pin_of("self-signed.pem");
    let tighten = format!(r#""tls":{{"trust":"pin","pin":"{own_pin}"}},"trust":"pin","pin":"{own_pin}""#);
    let a = ex.collect("c-2", &req("ex/get", "t2", &tighten));
    assert_error(&a, "http.tls_failed");
    assert!(pinned.requests().is_empty());
    assert!(untrusted.requests().is_empty());
}

#[test]
fn target_without_credential_header() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("no-cred");
    let mut ex = start(&tmp, &roots_policy("", &[roots_target("t1", mock.port, "")]));
    let a = ex.collect("c-1", &req("ex/get", "t1", ""));
    assert_collected(&a);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].header("authorization").is_none());
    assert!(reqs[0].header("x-api-key").is_none());
    let a = ex.collect("c-2", &req("ex/get", "t1", r#""credential":{"value":"k"}"#));
    assert_refused(&a, "policy.param_invalid");
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn in_clear_target_reports_in_clear() {
    let mock = Mock::plain(ok_handler());
    let tmp = Tmp::new("clear");
    let policy = policy_doc(
        "",
        &[format!(
            r#"{{"name":"t1","base_url":"http://127.0.0.1:{}/base","in_clear":true}}"#,
            mock.port
        )],
        &[http_cap("ex/get", &["t1"], "", r#""method":"GET","path":"/c""#)],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &req("ex/get", "t1", ""));
    assert_collected(&a);
    assert!(flag(&a, "in_clear"));
    // A credential for a target in clear is refused and never sent.
    let a = ex.collect("c-2", &req("ex/get", "t1", r#""credential":{"value":"k"}"#));
    assert_refused(&a, "policy.param_invalid");
    assert!(flag(&a, "in_clear"));
    assert_eq!(mock.requests().len(), 1);
    assert!(mock.requests()[0].header("x-api-key").is_none());
}

#[test]
fn in_clear_flag_on_every_answer() {
    let mock = Mock::plain(ok_handler());
    let tmp = Tmp::new("clear-all");
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let policy = policy_doc(
        "",
        &[
            format!(r#"{{"name":"t1","base_url":"http://127.0.0.1:{}/base","in_clear":true}}"#, mock.port),
            format!(r#"{{"name":"t2","base_url":"http://127.0.0.1:{dead}/base","in_clear":true}}"#),
        ],
        &[
            http_cap("ex/get", &["t1"], NODE, r#""method":"GET","path":"/c/{node}""#),
            http_cap("ex/dead", &["t2"], "", r#""method":"GET","path":"/c""#),
        ],
    );
    let mut ex = start(&tmp, &policy);
    // Refusal: parameter invalid.
    let a = ex.collect("c-1", &req("ex/get", "t1", ""));
    assert_refused(&a, "policy.param_invalid");
    assert!(flag(&a, "in_clear"));
    // Error: the connection fails.
    let a = ex.collect("c-2", &req("ex/dead", "t2", ""));
    assert_error(&a, "http.connect_failed");
    assert!(flag(&a, "in_clear"));
    // A refusal before the target is known carries no flag.
    let a = ex.collect("c-3", &req("ex/get", "nope", ""));
    assert_refused(&a, "policy.action_not_permitted");
    assert!(body(&a).get("in_clear").is_none());
}

#[test]
fn in_clear_target_with_credential_header_sends_it_and_says_so() {
    let mock = Mock::plain(ok_handler());
    let tmp = Tmp::new("clear-cred");
    let policy = policy_doc(
        "",
        &[format!(
            r#"{{"name":"t1","base_url":"http://127.0.0.1:{}/base","in_clear":true{X_KEY}}}"#,
            mock.port
        )],
        &[http_cap("ex/get", &["t1"], "", r#""method":"GET","path":"/c""#)],
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &req("ex/get", "t1", r#""credential":{"value":"k-1"}"#));
    assert_collected(&a);
    assert!(flag(&a, "in_clear"));
    let seen = mock.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].header("x-api-key"), Some("k-1"));
    // The target declares a credential header: a request without one is refused.
    let a = ex.collect("c-2", &req("ex/get", "t1", ""));
    assert_refused(&a, "policy.param_invalid");
    assert!(flag(&a, "in_clear"));
    assert_eq!(mock.requests().len(), 1);
}

#[test]
fn audit_log_has_method_when_request_sent_then_failed() {
    let mock = Mock::tls(
        "server.pem",
        handler(|_req, w, _stop| {
            let _ = w.write_all(b"not http at all\r\n\r\n");
        }),
    );
    let tmp = Tmp::new("audit-method");
    let log = tmp.path("audit.log");
    let top = format!(r#""log":{{"path":"{log}","max_bytes":65536,"keep":2}},"#);
    let policy = get_policy(&top, mock.port, "server.pem", "");
    let mut ex = start(&tmp, &policy);
    assert_error(&ex.collect("c-1", &get_req("n1")), "http.bad_response");
    let lines = last_log_lines(&log);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].get("code").and_then(Value::as_str), Some("http.bad_response"));
    assert_eq!(lines[0].get("method").and_then(Value::as_str), Some("GET"));
}

#[test]
fn audit_log_has_no_method_when_handshake_timed_out() {
    // The server accepts the TCP connection and never answers the TLS handshake: the
    // deadline passes before any request byte is sent, so the entry has no `method`.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let held = std::thread::spawn(move || {
        let conn = listener.accept();
        std::thread::sleep(Duration::from_secs(3));
        drop(conn);
    });
    let tmp = Tmp::new("audit-no-method");
    let log = tmp.path("audit.log");
    let top = format!(r#""log":{{"path":"{log}","max_bytes":65536,"keep":2}},"#);
    let policy = get_policy(&top, port, "server.pem", r#","timeout_s":1"#);
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert!(flag(&a, "timed_out"));
    let lines = last_log_lines(&log);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].get("method").is_none());
    held.join().expect("join");
}

// ---------------------------------------------------------------- AC15

#[test]
fn redirect_not_followed() {
    let second = Mock::tls("server.pem", ok_handler());
    let loc = format!("https://127.0.0.1:{}/elsewhere", second.port);
    let first = Mock::tls(
        "server.pem",
        handler(move |_, w, _| respond(w, 302, &[("Location", loc.as_str())], b"moved")),
    );
    let tmp = Tmp::new("redirect");
    let mut ex = start(&tmp, &get_policy("", first.port, "server.pem", ""));
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert_eq!(status(&a), Some(302));
    assert_eq!(values(&a), ["moved\n"]);
    assert_eq!(first.requests().len(), 1);
    assert_eq!(second.connections(), 0);
}

#[test]
fn proxy_environment_ignored() {
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    proxy.set_nonblocking(true).expect("nonblocking");
    let proxy_port = proxy.local_addr().expect("address").port();
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (h, s) = (hits.clone(), stop.clone());
    let watcher = std::thread::spawn(move || {
        while !s.load(Ordering::SeqCst) {
            if proxy.accept().is_ok() {
                h.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("proxy");
    let path = tmp.write("policy.json", &get_policy("", mock.port, "server.pem", ""));
    let url = format!("http://127.0.0.1:{proxy_port}");
    let env = [
        ("HTTPS_PROXY", url.as_str()),
        ("HTTP_PROXY", url.as_str()),
        ("ALL_PROXY", url.as_str()),
        ("https_proxy", url.as_str()),
        ("http_proxy", url.as_str()),
        ("all_proxy", url.as_str()),
    ];
    let mut ex = Exec::start_with(&path, &[], &env, None);
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert_eq!(mock.requests().len(), 1);
    stop.store(true, Ordering::SeqCst);
    let _ = watcher.join();
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[test]
fn no_compression_requested() {
    let mock = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("compression");
    let mut ex = start(&tmp, &get_policy("", mock.port, "server.pem", ""));
    assert_collected(&ex.collect("c-1", &get_req("n1")));
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    for r in reqs {
        let enc = r.header("accept-encoding").unwrap_or("").to_ascii_lowercase();
        assert!(!enc.contains("gzip") && !enc.contains("deflate") && !enc.contains("br"));
    }
}

// ---------------------------------------------------------------- AC16, AC17

fn chunked_head(w: &mut dyn Write) {
    let _ = w.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
    let _ = w.flush();
}

/// Writes one chunk; false when the peer is gone.
fn chunk(w: &mut dyn Write, data: &[u8]) -> bool {
    let mut buf = format!("{:x}\r\n", data.len()).into_bytes();
    buf.extend_from_slice(data);
    buf.extend_from_slice(b"\r\n");
    w.write_all(&buf).is_ok() && w.flush().is_ok()
}

#[test]
fn response_size_capped() {
    let mock = Mock::tls(
        "server.pem",
        handler(|rq, w, stop| match rq.target.as_str() {
            "/base/len" => respond(w, 200, &[], &[b'x'; 1000]),
            "/base/chunked" => {
                chunked_head(w);
                while !stop.load(Ordering::SeqCst) && chunk(w, &[b'y'; 50]) {}
            }
            _ => {
                let _ = w.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                while !stop.load(Ordering::SeqCst) && w.write_all(&[b'z'; 50]).is_ok() {}
            }
        }),
    );
    let tmp = Tmp::new("cap");
    let step = |p: &str| format!(r#""method":"GET","path":"/{p}","max_response_bytes":100,"timeout_s":5"#);
    let policy = policy_doc(
        "",
        &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
        &[
            http_cap("ex/len", &["t1"], "", &step("len")),
            http_cap("ex/chunked", &["t1"], "", &step("chunked")),
            http_cap("ex/close", &["t1"], "", &step("close")),
        ],
    );
    let mut ex = start(&tmp, &policy);
    for name in ["ex/len", "ex/chunked", "ex/close"] {
        let t0 = Instant::now();
        let a = ex.collect("c-1", &req(name, "t1", ""));
        assert!(t0.elapsed() < Duration::from_secs(5), "{name}");
        assert_collected(&a);
        assert!(flag(&a, "truncated"), "{name}");
        assert!(!flag(&a, "timed_out"), "{name}");
        assert!(values(&a).is_empty(), "{name}");
        assert_eq!(status(&a), Some(200));
    }
}

#[test]
fn slow_server_times_out() {
    let mock = Mock::tls("server.pem", handler(|_, _, stop| {
        wait(stop, Duration::from_secs(30));
    }));
    let tmp = Tmp::new("slow");
    let policy = get_policy("", mock.port, "server.pem", r#","timeout_s":2"#);
    let mut ex = start(&tmp, &policy);
    let t0 = Instant::now();
    let a = ex.collect("c-1", &get_req("n1"));
    assert!(t0.elapsed() < Duration::from_secs(4), "took {:?}", t0.elapsed());
    assert_collected(&a);
    assert!(flag(&a, "timed_out"));
    assert!(values(&a).is_empty());
    assert_eq!(status(&a), None);
    // A server that accepts the connection and never completes the handshake.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let silent_port = silent.local_addr().expect("address").port();
    let keep = std::thread::spawn(move || silent.accept().map(|(s, _)| (s, std::thread::sleep(Duration::from_secs(4)))));
    let policy = get_policy("", silent_port, "server.pem", r#","timeout_s":2"#);
    let mut ex = start(&tmp, &policy);
    let t0 = Instant::now();
    let a = ex.collect("c-2", &get_req("n1"));
    assert!(t0.elapsed() < Duration::from_secs(4), "took {:?}", t0.elapsed());
    assert!(flag(&a, "timed_out"));
    let _ = keep.join();
}

#[test]
fn slow_body_times_out() {
    let mock = Mock::tls(
        "server.pem",
        handler(|_, w, stop| {
            let _ = w.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n");
            let _ = w.flush();
            for _ in 0..30 {
                if wait(stop, Duration::from_secs(1)) || w.write_all(b"x").is_err() || w.flush().is_err() {
                    return;
                }
            }
        }),
    );
    let tmp = Tmp::new("slow-body");
    let policy = get_policy("", mock.port, "server.pem", r#","timeout_s":3"#);
    let mut ex = start(&tmp, &policy);
    let t0 = Instant::now();
    let a = ex.collect("c-1", &get_req("n1"));
    assert!(t0.elapsed() < Duration::from_secs(5), "took {:?}", t0.elapsed());
    assert_collected(&a);
    assert!(flag(&a, "timed_out"));
    assert!(values(&a).is_empty());
    assert_eq!(status(&a), Some(200));
}

// ---------------------------------------------------------------- AC18

#[test]
fn body_extractors() {
    let mock = Mock::tls(
        "server.pem",
        handler(|rq, w, _| match rq.target.as_str() {
            "/base/json" => respond(w, 200, &[], br#"{"a":1}"#),
            "/base/lines" => respond(w, 200, &[], b"h1 h2\nroot 5 x\nuser 7 y\nk=v\n"),
            _ => respond(w, 200, &[], b"a\0b\xffc"),
        }),
    );
    let tmp = Tmp::new("extract");
    let cap = |name: &str, path: &str, extract: &str| {
        format!(
            r#"{{"name":"{name}","kind":"collect","targets":["t1"],"steps":[{{"http_request":{{"method":"GET","path":"/{path}"}}}},{{"extract":{extract}}}]}}"#
        )
    };
    let policy = policy_doc(
        "",
        &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
        &[
            cap("x/whole", "json", r#"{"kind":"whole"}"#),
            cap("x/line", "lines", r#"{"kind":"line","n":2}"#),
            cap("x/field", "lines", r#"{"kind":"field","separator":"whitespace","n":2,"skip_lines":1}"#),
            cap("x/kv", "lines", r#"{"kind":"key_value","separator":"=","key":"k"}"#),
            cap("x/bin", "bin", r#"{"kind":"whole"}"#),
        ],
    );
    let mut ex = start(&tmp, &policy);
    let run = |ex: &mut Exec, name: &str| values(&ex.collect("c-1", &req(name, "t1", "")));
    assert_eq!(run(&mut ex, "x/whole"), ["{\"a\":1}\n"]);
    assert_eq!(run(&mut ex, "x/line"), ["root 5 x"]);
    assert_eq!(run(&mut ex, "x/field"), ["5", "7"]);
    assert_eq!(run(&mut ex, "x/kv"), ["v"]);
    assert_eq!(run(&mut ex, "x/bin"), ["a\u{1}b\u{FFFD}c\n"]);
}

#[test]
fn non_success_status_reported() {
    let mock = Mock::tls("server.pem", handler(|_, w, _| respond(w, 404, &[], b"not here")));
    let tmp = Tmp::new("status");
    let mut ex = start(&tmp, &get_policy("", mock.port, "server.pem", ""));
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert_eq!(status(&a), Some(404));
    assert_eq!(values(&a), ["not here\n"]);
    assert!(!flag(&a, "truncated") && !flag(&a, "timed_out"));
}

// ---------------------------------------------------------------- AC19

#[test]
fn base_read_file_step() {
    let tmp = Tmp::new("read-file");
    let file = tmp.write("data.txt", "alpha\nbeta\n");
    let policy = format!(
        r#"{{"policy_version":"0.1","capabilities":[{{"name":"b/file","kind":"collect","steps":[{{"read_file":"{file}"}},{{"extract":{{"kind":"line","n":2}}}}]}},{{"name":"b/missing","kind":"collect","steps":[{{"read_file":"{file}.none"}}]}}]}}"#
    );
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", r#""collection":"b/file""#);
    assert_collected(&a);
    assert_eq!(values(&a), ["beta"]);
    let item = &body(&a).get("items").and_then(Value::as_array).expect("items")[0];
    assert_eq!(item.get("path").and_then(Value::as_str), Some(file.as_str()));
    assert_eq!(body(&a).get("exit_code"), Some(&Value::Null));
    let a = ex.collect("c-2", r#""collection":"b/missing""#);
    assert_collected(&a);
    assert!(values(&a).is_empty());
}

#[test]
fn base_run_step_argv_only() {
    let tmp = Tmp::new("run");
    let policy = r#"{"policy_version":"0.1","capabilities":[{"name":"b/echo","kind":"collect","params":[{"name":"msg","type":"string","pattern":".{1,100}"}],"steps":[{"run":["echo",{"param":"msg"}]}]}]}"#;
    let path = tmp.write("policy.json", policy);
    let mut ex = Exec::start_with(&path, &[], &[], Some(&tmp.0));
    let payload = "a;touch PWNED $(touch PWNED2) `touch PWNED3` | touch PWNED4";
    let a = ex.collect("c-1", &format!(r#""collection":"b/echo","params":{{"msg":"{payload}"}}"#));
    assert_collected(&a);
    assert_eq!(values(&a), [format!("{payload}\n")]);
    assert_eq!(body(&a).get("exit_code").and_then(Value::as_i64), Some(0));
    for f in ["PWNED", "PWNED2", "PWNED3", "PWNED4"] {
        assert!(!tmp.0.join(f).exists(), "{f} was created");
    }
}

// ---------------------------------------------------------------- AC20

#[test]
fn audit_log_lines_and_rotation() {
    let mock = Mock::tls("server.pem", ok_handler());
    let wrong = Mock::tls("server.pem", ok_handler());
    let tmp = Tmp::new("audit");
    let log = tmp.path("audit.log");
    let pin = pin_of("server.pem");
    let top = format!(r#""log":{{"path":"{log}","max_bytes":4096,"keep":2}},"#);
    let policy = policy_doc(
        &top,
        &[
            pin_target("t1", mock.port, &pin, X_KEY),
            pin_target("t2", wrong.port, &pin_of("self-signed.pem"), ""),
        ],
        &[
            http_cap("ex/get", &["t1"], NODE, r#""method":"GET","path":"/n/{node}""#),
            http_cap("ex/bad", &["t2"], "", r#""method":"GET","path":"/n""#),
        ],
    );
    let mut ex = start(&tmp, &policy);
    assert_collected(&ex.collect("id-ok", &get_req("n1")));
    assert_refused(&ex.collect("id-refused", &req("nope/none", "t1", "")), "policy.action_not_permitted");
    assert_error(&ex.collect("id-error", &req("ex/bad", "t2", "")), "http.pin_mismatch");
    let lines = last_log_lines(&log);
    assert_eq!(lines.len(), 3);
    let text = |l: &Value, k: &str| l.get(k).and_then(Value::as_str).map(str::to_string);
    for l in &lines {
        let at = text(l, "at").expect("at");
        assert_eq!(at.len(), 20, "{at}");
        assert!(at.ends_with('Z') && at.as_bytes()[10] == b'T');
        assert!(l.get("duration_ms").and_then(Value::as_u64).is_some());
        assert!(l.get("id").is_some() && l.get("capability").is_some() && l.get("target").is_some());
    }
    assert_eq!(text(&lines[0], "id").as_deref(), Some("id-ok"));
    assert_eq!(text(&lines[0], "outcome").as_deref(), Some("ok"));
    assert_eq!(text(&lines[0], "capability").as_deref(), Some("ex/get"));
    assert_eq!(text(&lines[0], "target").as_deref(), Some("t1"));
    assert_eq!(text(&lines[0], "method").as_deref(), Some("GET"));
    assert_eq!(lines[0].get("http_status").and_then(Value::as_u64), Some(200));
    assert!(lines[0].get("code").is_none());
    assert_eq!(text(&lines[1], "outcome").as_deref(), Some("refused"));
    assert_eq!(text(&lines[1], "code").as_deref(), Some("policy.action_not_permitted"));
    assert!(lines[1].get("method").is_none() && lines[1].get("http_status").is_none());
    assert_eq!(text(&lines[2], "outcome").as_deref(), Some("error"));
    assert_eq!(text(&lines[2], "code").as_deref(), Some("http.pin_mismatch"));
    assert!(lines[2].get("method").is_none());

    for i in 0..500 {
        let a = ex.collect(&format!("r-{i}"), &req("nope/none", "t1", ""));
        assert_eq!(ty(&a), "refused");
    }
    let size = |p: &str| std::fs::metadata(p).map(|m| m.len());
    assert!(size(&log).expect("log") <= 4096);
    assert!(size(&format!("{log}.1")).expect("log.1") <= 4096);
    assert!(size(&format!("{log}.2")).expect("log.2") <= 4096);
    assert!(size(&format!("{log}.3")).is_err(), "no third rotated file");
}

// ---------------------------------------------------------------- AC25: event streams

fn sse_head(w: &mut dyn Write, chunked: bool, content_type: &str) {
    let te = if chunked { "Transfer-Encoding: chunked\r\n" } else { "" };
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nCache-Control: no-cache\r\n{te}Connection: close\r\n\r\n");
    let _ = w.write_all(head.as_bytes());
    let _ = w.flush();
}

fn stream_cap(name: &str, path: &str, stream: &str) -> String {
    http_cap(
        name,
        &["t1"],
        "",
        &format!(r#""method":"GET","path":"{path}","timeout_s":3,"stream":{stream}"#),
    )
}

fn stream_ex(tmp: &Tmp, mock: &Mock, caps: &[String]) -> Exec {
    let policy = policy_doc("", &[pin_target("t1", mock.port, &pin_of("server.pem"), "")], caps);
    start(tmp, &policy)
}

fn sample(a: &Value) -> (i64, i64, String) {
    let s = body(a).get("sample").expect("sample");
    (
        s.get("events").and_then(Value::as_i64).expect("events"),
        s.get("discarded").and_then(Value::as_i64).expect("discarded"),
        s.get("ended_by").and_then(Value::as_str).expect("ended_by").to_string(),
    )
}

#[test]
fn stream_sample_ends_by_count() {
    let closed = Arc::new(AtomicBool::new(false));
    let c2 = closed.clone();
    let mock = Mock::tls(
        "server.pem",
        handler(move |_, w, stop| {
            sse_head(w, true, "text/event-stream");
            for i in 0..100 {
                let ev = format!("event: message\ndata: {{\"n\":{i}}}\n\n");
                if !chunk(w, ev.as_bytes()) {
                    c2.store(true, Ordering::SeqCst);
                    return;
                }
                if wait(stop, Duration::from_millis(200)) {
                    return;
                }
            }
        }),
    );
    let tmp = Tmp::new("stream-count");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[stream_cap("s/count", "/s", r#"{"events":2,"within_seconds":10,"discard":1}"#)],
    );
    let t0 = Instant::now();
    let a = ex.collect("c-1", &req("s/count", "t1", ""));
    assert!(t0.elapsed() < Duration::from_secs(3), "took {:?}", t0.elapsed());
    assert_collected(&a);
    assert_eq!(values(&a), [r#"{"n":1}"#, r#"{"n":2}"#]);
    assert_eq!(sample(&a), (2, 1, "count".to_string()));
    assert!(!flag(&a, "truncated") && !flag(&a, "timed_out"));
    assert_eq!(status(&a), Some(200));
    for _ in 0..40 {
        if closed.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(closed.load(Ordering::SeqCst), "the mock saw the connection closed");
}

#[test]
fn stream_sample_ends_by_duration() {
    let mock = Mock::tls(
        "server.pem",
        handler(|rq, w, stop| {
            sse_head(w, true, "text/event-stream");
            if rq.target != "/base/silent" {
                chunk(w, b"data: only\n\n");
            }
            wait(stop, Duration::from_secs(8));
        }),
    );
    let tmp = Tmp::new("stream-duration");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[
            stream_cap("s/keep", "/one", r#"{"events":2,"within_seconds":2,"discard":0}"#),
            stream_cap("s/drop", "/one", r#"{"events":2,"within_seconds":2,"discard":1}"#),
            stream_cap("s/none", "/silent", r#"{"events":2,"within_seconds":2,"discard":0}"#),
        ],
    );
    let t0 = Instant::now();
    let a = ex.collect("c-1", &req("s/keep", "t1", ""));
    assert!(t0.elapsed() < Duration::from_secs(4), "took {:?}", t0.elapsed());
    assert_eq!(values(&a), ["only"]);
    assert_eq!(sample(&a), (1, 0, "duration".to_string()));
    let a = ex.collect("c-2", &req("s/drop", "t1", ""));
    assert!(values(&a).is_empty());
    assert_eq!(sample(&a), (0, 1, "duration".to_string()));
    let a = ex.collect("c-3", &req("s/none", "t1", ""));
    assert!(values(&a).is_empty());
    assert_eq!(sample(&a), (0, 0, "duration".to_string()));
    assert!(!flag(&a, "truncated") && !flag(&a, "timed_out"));
}

#[test]
fn stream_sample_ends_by_close() {
    let mock = Mock::tls(
        "server.pem",
        handler(|_, w, _| {
            sse_head(w, false, "text/event-stream");
            let _ = w.write_all(b"data: one\n\ndata: two\n\n");
            let _ = w.flush();
        }),
    );
    let tmp = Tmp::new("stream-close");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[stream_cap("s/close", "/c", r#"{"events":5,"within_seconds":5,"discard":0}"#)],
    );
    let a = ex.collect("c-1", &req("s/close", "t1", ""));
    assert_eq!(values(&a), ["one", "two"]);
    assert_eq!(sample(&a), (2, 0, "closed".to_string()));
}

#[test]
fn stream_events_are_parsed() {
    let mock = Mock::tls(
        "server.pem",
        handler(|_, w, _| {
            sse_head(w, false, "text/event-stream");
            let mut raw: Vec<u8> = Vec::new();
            raw.extend_from_slice(b"data:x\r\n\r\n");
            raw.extend_from_slice(b"data: x\n\n");
            raw.extend_from_slice(b"data: a\ndata: b\n\n");
            raw.extend_from_slice(b": keep-alive\n\n");
            raw.extend_from_slice(b"event: e\nid: 1\nretry: 5\ndata: k\n\n");
            raw.extend_from_slice(b"event: nodata\n\n");
            raw.extend_from_slice(b"data: bad\xff\x00end\n\n");
            raw.extend_from_slice(b"data: cr\r\rdata: lone-cr\r\r");
            raw.extend_from_slice(b"data: unfinished\n");
            let _ = w.write_all(&raw);
            let _ = w.flush();
        }),
    );
    let tmp = Tmp::new("stream-parse");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[stream_cap("s/parse", "/p", r#"{"events":20,"within_seconds":5,"discard":0}"#)],
    );
    let a = ex.collect("c-1", &req("s/parse", "t1", ""));
    assert_eq!(
        values(&a),
        ["x", "x", "a\nb", "k", "bad\u{FFFD}\u{1}end", "cr", "lone-cr"]
    );
    assert_eq!(sample(&a), (7, 0, "closed".to_string()));
}

#[test]
fn stream_recognised_at_the_headers() {
    let mock = Mock::tls(
        "server.pem",
        handler(|rq, w, stop| {
            if rq.target == "/base/json" {
                let _ = w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 5\r\nConnection: close\r\n\r\n");
                let _ = w.flush();
                wait(stop, Duration::from_secs(5));
                let _ = w.write_all(b"{\"a\":");
            } else {
                sse_head(w, false, "Text/Event-Stream; charset=utf-8");
                let _ = w.write_all(b"data: charset\n\n");
                let _ = w.flush();
            }
        }),
    );
    let tmp = Tmp::new("stream-headers");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[
            stream_cap("s/json", "/json", r#"{"events":2,"within_seconds":10,"discard":0}"#),
            stream_cap("s/charset", "/charset", r#"{"events":1,"within_seconds":10,"discard":0}"#),
        ],
    );
    let t0 = Instant::now();
    let a = ex.collect("c-1", &req("s/json", "t1", ""));
    assert!(t0.elapsed() < Duration::from_secs(3), "the executor waited for the body");
    assert_collected(&a);
    assert!(values(&a).is_empty());
    assert_eq!(sample(&a), (0, 0, "not_a_stream".to_string()));
    assert_eq!(status(&a), Some(200));
    let a = ex.collect("c-2", &req("s/charset", "t1", ""));
    assert_eq!(values(&a), ["charset"]);
    assert_eq!(sample(&a), (1, 0, "count".to_string()));
}

#[test]
fn stream_respects_size_cap_and_header_deadline() {
    let mock = Mock::tls(
        "server.pem",
        handler(|rq, w, stop| {
            if rq.target == "/base/silent" {
                wait(stop, Duration::from_secs(30));
                return;
            }
            sse_head(w, true, "text/event-stream");
            let mut big = b"data: ".to_vec();
            big.extend_from_slice(&[b'q'; 400]);
            big.extend_from_slice(b"\n\n");
            let _ = chunk(w, &big);
            wait(stop, Duration::from_secs(5));
        }),
    );
    let tmp = Tmp::new("stream-cap");
    let mut ex = stream_ex(
        &tmp,
        &mock,
        &[
            http_cap(
                "s/big",
                &["t1"],
                "",
                r#""method":"GET","path":"/big","max_response_bytes":64,"stream":{"events":1,"within_seconds":5,"discard":0}"#,
            ),
            http_cap(
                "s/silent",
                &["t1"],
                "",
                r#""method":"GET","path":"/silent","timeout_s":2,"stream":{"events":1,"within_seconds":5,"discard":0}"#,
            ),
        ],
    );
    let a = ex.collect("c-1", &req("s/big", "t1", ""));
    assert_collected(&a);
    assert!(flag(&a, "truncated"));
    assert!(values(&a).is_empty());
    assert!(body(&a).get("sample").is_none());
    let t0 = Instant::now();
    let a = ex.collect("c-2", &req("s/silent", "t1", ""));
    assert!(t0.elapsed() < Duration::from_secs(4), "took {:?}", t0.elapsed());
    assert!(flag(&a, "timed_out"));
    assert!(values(&a).is_empty());
    assert!(body(&a).get("sample").is_none());
}

#[test]
fn stream_policy_is_checked() {
    let tmp = Tmp::new("stream-policy");
    let mock = Mock::tls("server.pem", ok_handler());
    let streams = [
        r#"{"events":0,"within_seconds":1,"discard":0}"#,
        r#"{"events":65,"within_seconds":1,"discard":0}"#,
        r#"{"events":1,"within_seconds":0,"discard":0}"#,
        r#"{"events":1,"within_seconds":31,"discard":0}"#,
        r#"{"events":1,"within_seconds":1,"discard":-1}"#,
        r#"{"events":1,"within_seconds":1,"discard":9}"#,
        r#"{"events":1,"within_seconds":1}"#,
        r#"{"events":"1","within_seconds":1,"discard":0}"#,
        r#"{"events":1.5,"within_seconds":1,"discard":0}"#,
        r#"{"events":1,"within_seconds":1,"discard":0,"extra":1}"#,
    ];
    for s in streams {
        let policy = policy_doc(
            "",
            &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
            &[stream_cap("s/x", "/s", s)],
        );
        let mut ex = start(&tmp, &policy);
        let a = ex.collect("c-1", &req("s/x", "t1", ""));
        assert_eq!(ty(&a), "error", "{s}");
        assert!(matches!(code(&a), "executor.policy_unavailable" | "executor.policy_invalid"), "{s}");
    }
    // An extractor other than `whole`.
    let cap = r#"{"name":"s/x","kind":"collect","targets":["t1"],"steps":[{"http_request":{"method":"GET","path":"/s","stream":{"events":1,"within_seconds":1,"discard":0}}},{"extract":{"kind":"line","n":1}}]}"#;
    let policy = policy_doc("", &[pin_target("t1", mock.port, &pin_of("server.pem"), "")], &[cap.to_string()]);
    let mut ex = start(&tmp, &policy);
    assert_eq!(ty(&ex.collect("c-1", &req("s/x", "t1", ""))), "error");
    // The boundaries themselves are valid.
    for s in [
        r#"{"events":1,"within_seconds":1,"discard":0}"#,
        r#"{"events":64,"within_seconds":30,"discard":8}"#,
    ] {
        let policy = policy_doc(
            "",
            &[pin_target("t1", mock.port, &pin_of("server.pem"), "")],
            &[stream_cap("s/x", "/s", s)],
        );
        let ex = start(&tmp, &policy);
        assert_eq!(
            body(&ex.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str),
            Some("ok"),
            "{s}"
        );
    }
    assert_eq!(mock.connections(), 0);
}

#[test]
fn stream_keeps_request_rules() {
    let second = Mock::tls("server.pem", ok_handler());
    let loc = format!("https://127.0.0.1:{}/x", second.port);
    let mock = Mock::tls(
        "server.pem",
        handler(move |rq, w, _| {
            if rq.target.ends_with("/redirect") {
                respond(w, 302, &[("Location", loc.as_str()), ("Content-Type", "text/event-stream")], b"data: no\n\n");
            } else {
                sse_head(w, false, "text/event-stream");
                let _ = w.write_all(b"data: a\n\ndata: b\n\ndata: c\n\n");
                let _ = w.flush();
            }
        }),
    );
    let tmp = Tmp::new("stream-rules");
    let stream = r#"{"events":2,"within_seconds":5,"discard":0}"#;
    let step = |path: &str, method: &str| format!(r#""method":"{method}","path":"{path}","stream":{stream}"#);
    let policy = policy_doc(
        "",
        &[
            pin_target("t1", mock.port, &pin_of("server.pem"), X_KEY),
            pin_target("tbad", mock.port, &pin_of("self-signed.pem"), ""),
        ],
        &[
            http_cap("s/get", &["t1"], "", &step("/s", "GET")),
            http_cap("s/post", &["t1"], "", &step("/s", "POST")),
            http_cap("s/redirect", &["t1"], "", &step("/redirect", "GET")),
            http_cap("s/pinned", &["tbad"], "", &step("/s", "GET")),
        ],
    );
    let mut ex = start(&tmp, &policy);
    // The request carries its own `stream`: it changes nothing.
    let a = ex.collect(
        "c-1",
        &req(
            "s/get",
            "t1",
            r#""credential":{"value":"key-9"},"stream":{"events":1,"within_seconds":1,"discard":3},"method":"POST""#,
        ),
    );
    assert_eq!(values(&a), ["a", "b"]);
    assert_eq!(sample(&a), (2, 0, "count".to_string()));
    let a = ex.collect("c-2", &req("s/post", "t1", r#""credential":{"value":"key-9"}"#));
    assert_eq!(values(&a), ["a", "b"]);
    let a = ex.collect("c-3", &req("s/redirect", "t1", r#""credential":{"value":"key-9"}"#));
    assert_collected(&a);
    assert_eq!(status(&a), Some(302));
    assert_eq!(second.connections(), 0);
    let a = ex.collect("c-4", &req("s/pinned", "tbad", ""));
    assert_error(&a, "http.pin_mismatch");
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 3);
    assert_eq!(reqs[0].method, "GET");
    assert_eq!(reqs[0].header("x-api-key"), Some("key-9"));
    assert_eq!(reqs[1].method, "POST");
    assert_eq!(reqs[1].header("content-length"), Some("0"));
    assert!(reqs[0].header("accept").is_none(), "the executor adds no header of its own");
}

#[test]
fn plain_step_on_an_event_stream_is_not_a_sample() {
    // A step without `stream` reads an endless event stream as an ordinary body.
    let mock = Mock::tls(
        "server.pem",
        handler(|_, w, stop| {
            sse_head(w, true, "text/event-stream");
            while !stop.load(Ordering::SeqCst) && chunk(w, b"data: tick\n\n") {
                std::thread::sleep(Duration::from_millis(5));
            }
        }),
    );
    let tmp = Tmp::new("plain-stream");
    let policy = get_policy("", mock.port, "server.pem", r#","max_response_bytes":200,"timeout_s":3"#);
    let mut ex = start(&tmp, &policy);
    let a = ex.collect("c-1", &get_req("n1"));
    assert_collected(&a);
    assert!(flag(&a, "truncated"));
    assert!(body(&a).get("sample").is_none());
}

// ---------------------------------------------------------------- AC23

#[test]
fn protocol_doc_json_blocks_parse_strict() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/protocol/executor-http.md");
    let text = std::fs::read_to_string(path).expect("docs/protocol/executor-http.md");
    let mut blocks = 0;
    let mut in_json = false;
    let mut current = String::new();
    for line in text.lines() {
        if in_json {
            if line.trim_start().starts_with("```") {
                in_json = false;
                blocks += 1;
                assert!(
                    json::parse(current.as_bytes()).is_ok(),
                    "a json block does not parse under the strict profile:\n{current}"
                );
                current.clear();
            } else {
                current.push_str(line);
                current.push('\n');
            }
        } else if line.trim_start().starts_with("```json") {
            in_json = true;
        }
    }
    assert!(blocks >= 2, "the protocol text has json examples");
    // Every rule has an ID and cites an Accepted ADR or says it is a choice of this
    // specification.
    let mut rules = 0;
    for line in text.lines().filter(|l| l.starts_with("- **EH-")) {
        rules += 1;
        assert!(
            line.contains("ADR") || line.contains("choice of this specification"),
            "rule without a source: {line}"
        );
    }
    assert!(rules >= 20, "{rules} rules");
}
