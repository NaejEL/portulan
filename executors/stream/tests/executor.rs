//! Black-box tests of `portulan-executor-stream`: the binary runs as a child process with
//! a policy file, and the tests send datagrams and TCP bytes to it from 127.0.0.1,
//! 127.0.0.2 and ::1 (AC1 to AC19 of SPEC-stream-receiver).

mod common;

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream, UdpSocket};
use std::time::Duration;

use common::*;
use portulan_executor_stream::json::{self, Value};
use portulan_executor_stream::policy;
use portulan_executor_stream::receiver::{MAX_TRACKED_REFUSALS, Receiver};
use portulan_executor_stream::util;

const LO: &str = "127.0.0.1";
const LO2: &str = "127.0.0.2";

/// A policy with one UDP listener `u1` on 127.0.0.1, the sender `fw` (127.0.0.1) and a
/// `text` capability `t/text` and a `base64` capability `t/b64`.
fn udp_policy(limits: &str, port: u16) -> String {
    policy_doc(
        limits,
        &[listener("u1", "udp", LO, port, "datagram")],
        &[sender("fw", &[LO])],
        &[
            listen_cap("t/text", &["u1"], &["fw"], "text"),
            listen_cap("t/b64", &["u1"], &["fw"], "base64"),
        ],
    )
}

/// The `stream.last` of an answer, or 0.
fn last(v: &Value) -> u64 {
    stream_num(v, "last")
}

// ---------------------------------------------------------------- AC3

#[test]
fn message_content_is_never_read() {
    let (pu, pl, po, pe) = (
        free_udp_port(LO),
        free_tcp_port(LO),
        free_tcp_port(LO),
        free_tcp_port(LO),
    );
    let tmp = Tmp::new("content");
    let pol = policy_doc(
        "",
        &[
            listener("udp", "udp", LO, pu, "datagram"),
            listener("lines", "tcp", LO, pl, "lines"),
            listener("octets", "tcp", LO, po, "octet_counted"),
            listener("either", "tcp", LO, pe, "lines_or_octet_counted"),
        ],
        &[sender("fw", &[LO])],
        &[listen_cap("t/all", &["udp", "lines", "octets", "either"], &["fw"], "base64")],
    );
    let mut ex = Exec::with_policy(&tmp, &pol);

    // Every byte value, LF included, on the datagram and the octet-counted framings
    // (also when `lines_or_octet_counted` reads by count). Only a message cut at LF
    // (`lines`, or `lines_or_octet_counted` reading by line) cannot hold an LF: its
    // message is the same 256 octets with the LF replaced by 'z'.
    let full: Vec<u8> = (0..=255u8).collect();
    let mut no_lf = full.clone();
    no_lf.retain(|b| *b != b'\n');
    no_lf.push(b'z');
    assert_eq!((full.len(), no_lf.len()), (256, 256));

    send_udp(LO, LO, pu, &full);
    let mut line = no_lf.clone();
    line.push(b'\n');
    tcp_send(LO, pl, &line);
    let mut counted = b"256 ".to_vec();
    counted.extend_from_slice(&full);
    tcp_send(LO, po, &counted);
    tcp_send(LO, pe, &counted);
    tcp_send(LO, pe, &line);

    let a = ex.wait_for("t/all", "fw", |a| item_count(a) == 5);
    let mut got: Vec<(String, String)> = messages(&a)
        .iter()
        .map(|m| {
            let name = m.get("listener").and_then(Value::as_str).expect("listener");
            let data = m.get("data").and_then(Value::as_str).expect("data");
            (name.to_string(), data.to_string())
        })
        .collect();
    let mut expected: Vec<(String, String)> = [
        ("udp", &full),
        ("lines", &no_lf),
        ("octets", &full),
        ("either", &full),
        ("either", &no_lf),
    ]
    .iter()
    .map(|(n, b)| ((*n).to_string(), util::base64(b)))
    .collect();
    got.sort();
    expected.sort();
    assert_eq!(got, expected, "every message comes back byte for byte");
    let names: BTreeSet<String> = field(&a, "listener").into_iter().collect();
    assert_eq!(names.len(), 4);
}

// ---------------------------------------------------------------- AC4

#[test]
fn base_profile_rules() {
    let tmp = Tmp::new("base");
    let pol = udp_policy("", free_udp_port(LO));
    let mut ex = Exec::with_policy(&tmp, &pol);
    let caps: Vec<&str> = body(&ex.hello)
        .get("capabilities")
        .and_then(Value::as_array)
        .expect("capabilities")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(caps, ["base", "streams"]);
    assert_eq!(ty(&ex.hello), "hello");
    assert_eq!(ex.hello.get("re"), Some(&Value::Null));
    let state = body(&ex.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str);
    assert_eq!(state, Some("ok"));
    let digest = body(&ex.hello).get("policy").and_then(|p| p.get("digest")).and_then(Value::as_str);
    assert_eq!(digest, Some(util::sha256_tag(pol.as_bytes()).as_str()));

    let a = ex.send(r#"{"v":"0.1","id":"h-1","type":"hello","body":{}}"#);
    assert_eq!(ty(&a), "hello");
    assert_eq!(a.get("re").and_then(Value::as_str), Some("h-1"));

    assert_refused(&ex.send("{not json"), "protocol.malformed");
    assert_refused(&ex.send(""), "protocol.malformed");
    assert_refused(
        &ex.send(r#"{"v":"0.1","id":"a","id":"b","type":"hello","body":{}}"#),
        "protocol.malformed",
    );
    let big = ex.raw(&vec![b'x'; 70_000]);
    assert_refused(&big, "protocol.too_large");
    assert_eq!(big.get("re"), Some(&Value::Null));
    let v = ex.send(r#"{"v":"9.9","id":"x-1","type":"hello","body":{}}"#);
    assert_refused(&v, "protocol.unsupported_version");
    assert_eq!(v.get("re").and_then(Value::as_str), Some("x-1"));
    let u = ex.send(r#"{"v":"0.1","id":"x-2","type":"http","body":{}}"#);
    assert_refused(&u, "protocol.unsupported_capability");

    // One answer line for each input line, and the opening hello.
    assert_eq!(ex.transcript.lines().count(), 1 + 7);
    ex.finish();

    // No policy file.
    let mut none = Exec::start("/nonexistent/portulan-stream-policy.json", &[]);
    let state = body(&none.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str);
    assert_eq!(state, Some("missing"));
    let a = none.listen("t/text", "fw", "", 0);
    assert_error(&a, "executor.policy_unavailable");
}

// ---------------------------------------------------------------- AC5

#[test]
fn policy_read_strictly() {
    let l = r#"{"name":"l1","transport":"udp","bind":"192.0.2.2","port":5514,"framing":"datagram"}"#;
    let t = r#"{"name":"l2","transport":"tcp","bind":"2001:db8::2","port":5515,"framing":"lines"}"#;
    let s = r#"{"name":"fw","addresses":["192.0.2.1","2001:db8::1"]}"#;
    let c = r#"{"name":"m/c","kind":"collect","steps":[{"listen":{"listeners":["l1","l2"],"senders":["fw"],"as":"text"}}]}"#;
    let build = |l: &str, t: &str, s: &str, c: &str| {
        format!(
            r#"{{"policy_version":"0.1","listeners":[{l},{t}],"senders":[{s}],"capabilities":[{c}]}}"#
        )
    };
    let valid = build(l, t, s, c);
    assert!(policy::parse(valid.as_bytes()).is_ok(), "the baseline must be valid");

    let mut bad: Vec<(&str, String)> = vec![
        ("unknown top key", valid.replacen('{', r#"{"extra":1,"#, 1)),
        ("unknown listener key", build(&l.replace(r#""port""#, r#""x":1,"port""#), t, s, c)),
        ("unknown sender key", build(l, t, &s.replace(r#""name""#, r#""x":1,"name""#), c)),
        ("unknown capability key", build(l, t, s, &c.replace(r#""kind""#, r#""x":1,"kind""#))),
        ("unknown listen key", build(l, t, s, &c.replace(r#""as""#, r#""x":1,"as""#))),
        ("unknown limits key", valid.replacen('{', r#"{"limits":{"x":1},"#, 1)),
        ("unknown log key", valid.replacen('{', r#"{"log":{"x":1},"#, 1)),
        ("transport outside the list", build(&l.replace("udp", "sctp"), t, s, c)),
        ("framing outside the list", build(l, &t.replace("lines", "frames"), s, c)),
        ("udp with lines", build(&l.replace("datagram", "lines"), t, s, c)),
        ("tcp with datagram", build(l, &t.replace("lines", "datagram"), s, c)),
        ("bind a name", build(&l.replace("192.0.2.2", "localhost"), t, s, c)),
        ("bind with brackets", build(l, &t.replace("2001:db8::2", "[2001:db8::2]"), s, c)),
        ("port 0", build(&l.replace("5514", "0"), t, s, c)),
        ("port 65536", build(&l.replace("5514", "65536"), t, s, c)),
        (
            "two listeners on one socket",
            build(l, &l.replace("\"l1\"", "\"l3\""), s, &c.replace(r#"["l1","l2"]"#, r#"["l1"]"#)),
        ),
        ("empty addresses", build(l, t, r#"{"name":"fw","addresses":[]}"#, c)),
        ("address not a literal", build(l, t, r#"{"name":"fw","addresses":["fw.example"]}"#, c)),
        ("unknown listener", build(l, t, s, &c.replace("\"l2\"", "\"nope\""))),
        ("unknown sender", build(l, t, s, &c.replace("\"fw\"]", "\"nobody\"]"))),
        (
            "second step",
            build(l, t, s, &c.replace("}}]}", r#"}},{"extract":{"kind":"whole"}}]}"#)),
        ),
        ("params", build(l, t, s, &c.replace(r#""steps""#, r#""params":[],"steps""#))),
        ("as hex", build(l, t, s, &c.replace("\"text\"", "\"hex\""))),
        ("duplicate key", valid.replacen('{', r#"{"policy_version":"0.1","#, 1)),
    ];
    bad.push(("empty text", String::new()));
    for (what, doc) in &bad {
        assert!(policy::parse(doc.as_bytes()).is_err(), "must be invalid: {what}");
    }

    // The same through the binary: an invalid policy fails closed and opens nothing.
    let tmp = Tmp::new("strict");
    let port = free_udp_port(LO);
    let pol = udp_policy("", port).replacen('{', r#"{"extra":1,"#, 1);
    let mut ex = Exec::with_policy(&tmp, &pol);
    let state = body(&ex.hello).get("policy").and_then(|p| p.get("state")).and_then(Value::as_str);
    assert_eq!(state, Some("invalid"));
    assert_error(&ex.listen("t/text", "fw", "", 0), "executor.policy_unavailable");
    assert!(UdpSocket::bind((LO, port)).is_ok(), "an invalid policy opens no socket");
}

// ---------------------------------------------------------------- AC6

/// The sockets of a process that listen (TCP) or are bound (UDP), as (protocol, port).
fn open_ports(pid: u32) -> BTreeSet<(String, u16)> {
    let mut inodes = BTreeSet::new();
    for e in std::fs::read_dir(format!("/proc/{pid}/fd")).expect("fd directory").flatten() {
        if let Ok(t) = std::fs::read_link(e.path()) {
            let t = t.to_string_lossy().into_owned();
            if let Some(i) = t.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']')) {
                inodes.insert(i.to_string());
            }
        }
    }
    let mut out = BTreeSet::new();
    for (file, proto) in [("tcp", "tcp"), ("tcp6", "tcp"), ("udp", "udp"), ("udp6", "udp")] {
        let text = std::fs::read_to_string(format!("/proc/{pid}/net/{file}")).unwrap_or_default();
        for l in text.lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 10 || !inodes.contains(f[9]) || (proto == "tcp" && f[3] != "0A") {
                continue;
            }
            let port = f[1].rsplit(':').next().expect("port");
            out.insert((proto.to_string(), u16::from_str_radix(port, 16).expect("hex port")));
        }
    }
    out
}

#[test]
fn only_policy_listeners_are_open() {
    let (p1, p2, other) = (free_tcp_port(LO), free_tcp_port(LO), free_tcp_port(LO));
    let tmp = Tmp::new("open");
    let pol = policy_doc(
        "",
        &[listener("a", "tcp", LO, p1, "lines"), listener("b", "tcp", LO, p2, "octet_counted")],
        &[sender("fw", &[LO])],
        &[listen_cap("t/x", &["a", "b"], &["fw"], "text")],
    );
    let ex = Exec::with_policy(&tmp, &pol);
    let expected: BTreeSet<(String, u16)> =
        [("tcp".to_string(), p1), ("tcp".to_string(), p2)].into_iter().collect();
    assert_eq!(open_ports(ex.pid()), expected);
    assert!(TcpStream::connect((LO, p1)).is_ok());
    assert!(TcpStream::connect((LO, p2)).is_ok());
    assert!(TcpStream::connect((LO, other)).is_err(), "no other port accepts");
    ex.finish();

    let none = Exec::with_policy(&tmp, &policy_doc("", &[], &[], &[]));
    assert!(open_ports(none.pid()).is_empty(), "an empty listeners list opens nothing");
}

// ---------------------------------------------------------------- AC7

#[test]
fn undeclared_sender_is_refused() {
    // Over UDP: a datagram from 127.0.0.2, then one from 127.0.0.1.
    let tmp = Tmp::new("refused-udp");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy("", port));
    send_udp(LO2, LO, port, b"from-undeclared");
    send_udp(LO, LO, port, b"from-declared");
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 1);
    assert_eq!(field(&a, "text"), ["from-declared"]);
    assert_eq!(counter(&a, "refused_sender"), 1);
    let refused = stream(&a).get("refused_senders").and_then(Value::as_array).expect("list");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].get("address").and_then(Value::as_str), Some(LO2));
    assert_eq!(refused[0].get("count").and_then(Value::as_u64), Some(1));
    ex.finish();

    // Over TCP. Deviation from the literal addresses of AC7: std cannot bind a TCP
    // client socket to a chosen source address, so a connection to 127.0.0.1 comes
    // from 127.0.0.1. The roles are swapped: the undeclared source is 127.0.0.1
    // itself, against a policy whose only sender is 127.0.0.2 (then the declared case
    // is 127.0.0.1 against a policy declaring 127.0.0.1). The check under test is the
    // same one: a source address in no `senders` entry is refused, one in an entry is
    // accepted.
    let tmp = Tmp::new("refused-tcp");
    let port = free_tcp_port(LO);
    let pol = |declared: &str| {
        policy_doc(
            "",
            &[listener("t1", "tcp", LO, port, "lines")],
            &[sender("fw", &[declared])],
            &[listen_cap("t/text", &["t1"], &["fw"], "text")],
        )
    };
    let mut ex = Exec::with_policy(&tmp, &pol(LO2));
    // The refused connection is dropped before anything is read from it.
    let mut c = TcpStream::connect((LO, port)).expect("connect");
    let _ = c.write_all(b"from-undeclared\n");
    c.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    let mut buf = [0u8; 8];
    assert!(matches!(c.read(&mut buf), Ok(0) | Err(_)), "the connection is closed");
    let a = ex.wait_for("t/text", "fw", |a| counter(a, "refused_sender") == 1);
    assert_eq!(item_count(&a), 0);
    let refused = stream(&a).get("refused_senders").and_then(Value::as_array).expect("list");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].get("address").and_then(Value::as_str), Some(LO));
    ex.finish();

    // The declared source is accepted.
    let mut ex = Exec::with_policy(&tmp, &pol(LO));
    tcp_send(LO, port, b"from-declared\n");
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 1);
    assert_eq!(field(&a, "text"), ["from-declared"]);
    assert_eq!(counter(&a, "refused_sender"), 0);
    ex.finish();

    // The check function: an IPv4-mapped address is matched in its IPv4 form, and 300
    // distinct refused addresses leave 256 counted one by one and the rest in the
    // overflow counter.
    let doc = udp_policy("", 5514).replace(LO, "192.0.2.1");
    let p = policy::parse(doc.as_bytes()).expect("policy");
    let rx = Receiver::new(&p, None);
    assert_eq!(rx.admit(0, parse_ip("192.0.2.1")), Some(0));
    assert_eq!(rx.admit(0, parse_ip("::ffff:192.0.2.1")), Some(0));
    assert_eq!(rx.refusals(0).total(), 0);
    for i in 0..300u32 {
        let ip = IpAddr::from([10, 0, (i / 256) as u8, (i % 256) as u8]);
        assert_eq!(rx.admit(0, ip), None);
    }
    let r = rx.refusals(0);
    assert_eq!(r.tracked(), MAX_TRACKED_REFUSALS);
    assert_eq!(r.tracked(), 256);
    assert_eq!(r.overflow(), 44);
    assert_eq!(r.total(), 300);
    assert_eq!(r.count_of(&parse_ip("10.0.0.0")), 1);
    assert_eq!(r.count_of(&parse_ip("10.0.1.43")), 0);
}

// ---------------------------------------------------------------- AC8

#[test]
fn datagram_framing() {
    let tmp = Tmp::new("datagram");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy("", port));
    let s = UdpSocket::bind((LO, 0)).expect("bind");
    let long = vec![b'x'; 1400];
    for d in [&b""[..], &[0x00, 0x09, 0xff], &long] {
        s.send_to(d, (LO, port)).expect("send");
        std::thread::sleep(Duration::from_millis(5));
    }
    let a = ex.wait_for("t/b64", "fw", |a| item_count(a) == 3);
    let data = field(&a, "data");
    assert_eq!(data[0], "");
    assert_eq!(data[1], "AAn/");
    assert_eq!(data[2], util::base64(&long));
    assert!(field(&a, "transport").iter().all(|t| t == "udp"));
    assert!(field(&a, "listener").iter().all(|t| t == "u1"));
    assert!(field(&a, "sender").iter().all(|t| t == LO));
    let t = ex.wait_for("t/text", "fw", |a| item_count(a) == 3);
    let text = field(&t, "text");
    assert_eq!(text[0], "");
    assert_eq!(text[1], "\u{1}\u{9}\u{fffd}");
    assert_eq!(text[2].len(), 1400);
    assert_eq!(last(&t), 3);
}

// ---------------------------------------------------------------- AC9

#[test]
fn tcp_framings() {
    let tmp = Tmp::new("framings");
    let ports: Vec<u16> = (0..4).map(|_| free_tcp_port(LO)).collect();
    let pol = policy_doc(
        "",
        &[
            listener("lines", "tcp", LO, ports[0], "lines"),
            listener("octets", "tcp", LO, ports[1], "octet_counted"),
            listener("either", "tcp", LO, ports[2], "lines_or_octet_counted"),
            listener("many", "tcp", LO, ports[3], "lines"),
        ],
        &[sender("fw", &[LO])],
        &[
            listen_cap("t/lines", &["lines"], &["fw"], "text"),
            listen_cap("t/octets", &["octets"], &["fw"], "text"),
            listen_cap("t/either", &["either"], &["fw"], "text"),
            listen_cap("t/many", &["many"], &["fw"], "text"),
        ],
    );
    let mut ex = Exec::with_policy(&tmp, &pol);

    // lines
    tcp_send(LO, ports[0], b"one\ntwo\r\n\nthree");
    let a = ex.wait_for("t/lines", "fw", |a| counter(a, "incomplete_message") == 1);
    assert_eq!(field(&a, "text"), ["one", "two"]);

    // a message over 64 KiB closes its connection
    let mut big = vec![b'a'; 65_537];
    big.push(b'\n');
    let mut c = TcpStream::connect((LO, ports[0])).expect("connect");
    let _ = c.write_all(&big);
    let a = ex.wait_for("t/lines", "fw", |a| counter(a, "frame_too_large") == 1);
    assert_eq!(item_count(&a), 2);
    c.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    let mut buf = [0u8; 8];
    assert!(matches!(c.read(&mut buf), Ok(0) | Err(_)), "the connection is closed");

    // octet_counted
    tcp_send(LO, ports[1], b"3 one5 two\n2");
    let a = ex.wait_for("t/octets", "fw", |a| item_count(a) == 2);
    assert_eq!(field(&a, "text"), ["one", "two\n2"]);
    assert_eq!(counter(&a, "framing_error"), 0);
    let mut c = TcpStream::connect((LO, ports[1])).expect("connect");
    c.write_all(b"x").expect("write");
    let a = ex.wait_for("t/octets", "fw", |a| counter(a, "framing_error") == 1);
    assert_eq!(item_count(&a), 2);
    c.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    assert!(matches!(c.read(&mut buf), Ok(0) | Err(_)), "the connection is closed");

    // lines_or_octet_counted
    tcp_send(LO, ports[2], b"3 one");
    ex.wait_for("t/either", "fw", |a| item_count(a) == 1);
    tcp_send(LO, ports[2], b"<1>a\n");
    let a = ex.wait_for("t/either", "fw", |a| item_count(a) == 2);
    assert_eq!(field(&a, "text"), ["one", "<1>a"]);

    // sixteen connections are served, the seventeenth is closed and counted
    let held: Vec<TcpStream> = (0..16)
        .map(|_| TcpStream::connect((LO, ports[3])).expect("connect"))
        .collect();
    let mut extra = TcpStream::connect((LO, ports[3])).expect("connect");
    extra.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    assert!(matches!(extra.read(&mut buf), Ok(0) | Err(_)), "the extra connection is closed");
    let a = ex.wait_for("t/many", "fw", |a| counter(a, "connections_refused") == 1);
    assert_eq!(item_count(&a), 0);
    drop(held);
}

// ---------------------------------------------------------------- AC10

#[test]
fn buffers_are_per_capability_and_sender() {
    let tmp = Tmp::new("per-buffer");
    let port = free_udp_port("0.0.0.0");
    let pol = policy_doc(
        "",
        &[listener("u1", "udp", "0.0.0.0", port, "datagram")],
        &[sender("s1", &[LO]), sender("s2", &[LO2])],
        &[
            listen_cap("t/a", &["u1"], &["s1", "s2"], "text"),
            listen_cap("t/b", &["u1"], &["s1", "s2"], "text"),
        ],
    );
    let mut ex = Exec::with_policy(&tmp, &pol);
    send_udp(LO, LO, port, b"first");
    let a = ex.wait_for("t/a", "s1", |a| item_count(a) == 1);
    let b = ex.wait_for("t/b", "s1", |a| item_count(a) == 1);
    for v in [&a, &b] {
        assert_eq!((stream_num(v, "first"), last(v)), (1, 1));
        assert_eq!(field(v, "sender"), [LO]);
    }
    assert_eq!(item_count(&ex.listen("t/a", "s2", "", 0)), 0);
    assert_eq!(item_count(&ex.listen("t/b", "s2", "", 0)), 0);
    // The second sender has its own numbering.
    send_udp(LO2, LO, port, b"second");
    let a = ex.wait_for("t/a", "s2", |a| item_count(a) == 1);
    assert_eq!((stream_num(&a, "first"), last(&a)), (1, 1));
    assert_eq!(field(&a, "sender"), [LO2]);
    assert_eq!(item_count(&ex.listen("t/a", "s1", "", 0)), 1);
}

// ---------------------------------------------------------------- AC11

fn send_three(port: u16) {
    for m in ["m1", "m2", "m3"] {
        send_udp(LO, LO, port, m.as_bytes());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn collect_drains_and_acknowledges() {
    let tmp = Tmp::new("drain");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy("", port));
    send_three(port);
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 3);
    let epoch = stream(&a).get("epoch").and_then(Value::as_str).expect("epoch").to_string();
    assert_eq!((stream_num(&a, "first"), last(&a)), (1, 3));
    assert_eq!(field(&a, "text"), ["m1", "m2", "m3"]);
    assert_eq!(stream(&a).get("more"), Some(&Value::Bool(false)));
    assert_eq!(stream(&a).get("listening"), Some(&Value::Bool(true)));
    assert_eq!(body(&a).get("exit_code"), Some(&Value::Null));
    assert_eq!(body(&a).get("truncated"), Some(&Value::Bool(false)));
    assert_eq!(body(&a).get("timed_out"), Some(&Value::Bool(false)));

    // The same request again gives the same items.
    let again = ex.listen("t/text", "fw", "", 0);
    assert_eq!(field(&again, "text"), ["m1", "m2", "m3"]);

    // A wrong epoch: `after` is ignored and nothing is freed.
    let wrong = ex.listen("t/text", "fw", "1-1", 3);
    assert_eq!(field(&wrong, "text"), ["m1", "m2", "m3"]);
    assert_ne!(epoch, "1-1");

    let two = ex.listen("t/text", "fw", &epoch, 2);
    assert_eq!(field(&two, "text"), ["m3"]);
    assert_eq!((stream_num(&two, "first"), last(&two)), (3, 3));
    // Items 1 and 2 are freed.
    assert_eq!(field(&ex.listen("t/text", "fw", "", 0), "text"), ["m3"]);

    let none = ex.listen("t/text", "fw", &epoch, 3);
    assert_eq!(item_count(&none), 0);
    assert_eq!((stream_num(&none, "first"), last(&none)), (0, 0));
    assert_eq!(item_count(&ex.listen("t/text", "fw", "", 0)), 0);

    // The size of one item decides the answer-size limit below.
    // The limit counts an item value as it is written in the answer, with its JSON
    // escapes: the quotes of the message object are written as `\"`.
    let (one_len, one_raw) = {
        let sample = ex.listen("t/b64", "fw", "", 0);
        assert_eq!(item_count(&sample), 3);
        let v = body(&sample).get("items").and_then(Value::as_array).expect("items")[0]
            .get("value")
            .and_then(Value::as_str)
            .expect("value")
            .to_string();
        (Value::string(v.as_str()).encode().len(), v.len())
    };
    assert!(one_len > one_raw, "the written value is longer than the raw one");
    ex.finish();

    // max_items 2
    let tmp = Tmp::new("drain-items");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy(r#""max_items":2"#, port));
    send_three(port);
    let a = ex.wait_for("t/text", "fw", |a| stream(a).get("more") == Some(&Value::Bool(true)));
    assert_eq!(item_count(&a), 2);
    ex.finish();

    // max_answer_bytes below the size of two messages
    let tmp = Tmp::new("drain-bytes");
    let port = free_udp_port(LO);
    let limit = one_len + one_len / 2;
    let mut ex = Exec::with_policy(&tmp, &udp_policy(&format!(r#""max_answer_bytes":{limit}"#), port));
    send_three(port);
    let a = ex.wait_for("t/text", "fw", |a| stream(a).get("more") == Some(&Value::Bool(true)));
    assert_eq!(item_count(&a), 1);
    ex.finish();

    // The bound holds on the answer as it is written: a limit above two raw values but
    // below two escaped ones lets one item through, with `more`, and the written size of
    // the returned items never exceeds the limit.
    let tmp = Tmp::new("drain-escaped");
    let port = free_udp_port(LO);
    let limit = 2 * one_raw + 1;
    assert!(limit < 2 * one_len);
    let pol = udp_policy(&format!(r#""max_answer_bytes":{limit}"#), port);
    let mut ex = Exec::with_policy(&tmp, &pol);
    for m in ["m1", "m2", "m3"] {
        send_udp(LO, LO, port, m.as_bytes());
        std::thread::sleep(Duration::from_millis(5));
    }
    let a = ex.wait_for("t/b64", "fw", |a| stream(a).get("more") == Some(&Value::Bool(true)));
    assert_eq!(item_count(&a), 1);
    let written: usize = body(&a)
        .get("items")
        .and_then(Value::as_array)
        .expect("items")
        .iter()
        .map(|i| Value::string(i.get("value").and_then(Value::as_str).expect("value")).encode().len())
        .sum();
    assert!(written <= limit, "{written} > {limit}");
}

// ---------------------------------------------------------------- AC12

#[test]
fn restart_changes_epoch() {
    let tmp = Tmp::new("epoch");
    let pol = udp_policy("", free_udp_port(LO));
    let mut epochs = Vec::new();
    for _ in 0..2 {
        let mut ex = Exec::with_policy(&tmp, &pol);
        let a = ex.listen("t/text", "fw", "", 0);
        epochs.push(stream(&a).get("epoch").and_then(Value::as_str).expect("epoch").to_string());
    }
    assert_ne!(epochs[0], epochs[1]);
    for e in &epochs {
        let (nanos, pid) = e.split_once('-').expect("a dash");
        assert!((1..=20).contains(&nanos.len()) && nanos.bytes().all(|c| c.is_ascii_digit()), "{e}");
        assert!((1..=10).contains(&pid.len()) && pid.bytes().all(|c| c.is_ascii_digit()), "{e}");
    }
}

// ---------------------------------------------------------------- AC13

#[test]
fn buffer_overflow_is_counted() {
    let tmp = Tmp::new("overflow");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy(r#""max_buffer_messages":10"#, port));
    for i in 1..=15 {
        send_udp(LO, LO, port, format!("n{i}").as_bytes());
    }
    let a = ex.wait_for("t/text", "fw", |a| counter(a, "received") == 15);
    assert_eq!(item_count(&a), 10);
    assert_eq!((stream_num(&a, "first"), last(&a)), (1, 10));
    assert_eq!(counter(&a, "buffer_full"), 5);
    let epoch = stream(&a).get("epoch").and_then(Value::as_str).expect("epoch").to_string();
    assert_eq!(item_count(&ex.listen("t/text", "fw", &epoch, 10)), 0);
    for i in 16..=20 {
        send_udp(LO, LO, port, format!("n{i}").as_bytes());
    }
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 5);
    assert_eq!((stream_num(&a, "first"), last(&a)), (11, 15));
    assert_eq!(field(&a, "text"), ["n16", "n17", "n18", "n19", "n20"]);
}

// ---------------------------------------------------------------- AC14

#[test]
fn listener_failure_is_reported() {
    let tmp = Tmp::new("failure");
    let held = UdpSocket::bind((LO, 0)).expect("bind");
    let taken = held.local_addr().expect("address").port();
    let free = free_udp_port(LO);
    let pol = policy_doc(
        "",
        &[
            listener("bad", "udp", LO, taken, "datagram"),
            listener("good", "udp", LO, free, "datagram"),
        ],
        &[sender("fw", &[LO])],
        &[
            listen_cap("t/bad", &["bad"], &["fw"], "text"),
            listen_cap("t/good", &["good"], &["fw"], "text"),
            listen_cap("t/both", &["bad", "good"], &["fw"], "text"),
        ],
    );
    let mut ex = Exec::with_policy(&tmp, &pol);
    assert_eq!(ty(&ex.hello), "hello");
    let h = ex.send(r#"{"v":"0.1","id":"h-1","type":"hello","body":{}}"#);
    assert_eq!(ty(&h), "hello");
    assert_error(&ex.listen("t/bad", "fw", "", 0), "streams.not_listening");
    assert_error(&ex.listen("t/both", "fw", "", 0), "streams.not_listening");
    send_udp(LO, LO, free, b"still works");
    let a = ex.wait_for("t/good", "fw", |a| ty(a) == "collected" && item_count(a) == 1);
    assert_eq!(field(&a, "text"), ["still works"]);
    assert_eq!(stream(&a).get("listening"), Some(&Value::Bool(true)));
}

// ---------------------------------------------------------------- AC15

#[test]
fn collect_refusals() {
    let tmp = Tmp::new("refusals");
    let mut ex = Exec::with_policy(&tmp, &udp_policy("", free_udp_port(LO)));
    let c = |ex: &mut Exec, extra: &str| ex.collect("r-1", &format!(r#""collection":"t/text"{extra}"#));
    assert_refused(
        &ex.collect("r-1", r#""collection":"t/undeclared","target":"fw","params":{"epoch":"","after":"0"}"#),
        "policy.action_not_permitted",
    );
    let cases = [
        r#","target":"nobody","params":{"epoch":"","after":"0"}"#,
        r#","target":"fw","params":{"epoch":""}"#,
        r#","target":"fw","params":{"epoch":"","after":-1}"#,
        r#","target":"fw","params":{"epoch":"","after":"-1"}"#,
        r#","target":"fw","params":{"epoch":"","after":1.5}"#,
        r#","target":"fw","params":{"epoch":"","after":true}"#,
        // EB-30, EB-32: a JSON number is refused, however small and however valid it looks.
        r#","target":"fw","params":{"epoch":"","after":0}"#,
        r#","target":"fw","params":{"epoch":"","after":12}"#,
        // More than 9 digits, and an empty string.
        r#","target":"fw","params":{"epoch":"","after":"1234567890"}"#,
        r#","target":"fw","params":{"epoch":"","after":""}"#,
        r#","target":"fw","params":{"epoch":"abc","after":"0"}"#,
        r#","target":"fw","params":{"epoch":"1-","after":"0"}"#,
        r#","target":"fw","params":{"epoch":7,"after":"0"}"#,
        r#","target":"fw","params":{"after":"0"}"#,
        r#","target":"fw","params":{"epoch":"","after":"0","extra":"x"}"#,
        r#","target":"fw""#,
        r#","target":"fw","params":[]"#,
        r#","params":{"epoch":"","after":"0"}"#,
    ];
    for extra in cases {
        let a = c(&mut ex, extra);
        assert_refused(&a, "policy.param_invalid");
        assert_eq!(a.get("re").and_then(Value::as_str), Some("r-1"));
        let keys: Vec<&str> = body(&a).as_object().expect("body").iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["code", "message"], "{extra}");
    }
    // Nothing of the request comes back.
    for needle in ["nobody", "abc", "extra", "undeclared"] {
        assert!(!ex.transcript.contains(needle), "the answers echo {needle}");
    }
    // A valid request still works.
    assert_collected(&ex.listen("t/text", "fw", "", 0));
    // Nine digits, leading zeros included, are the largest string accepted.
    assert_collected(&ex.listen("t/text", "fw", "", 999_999_999));
    assert_collected(&ex.collect(
        "r-2",
        r#""collection":"t/text","target":"fw","params":{"epoch":"","after":"000000007"}"#,
    ));
}

// ---------------------------------------------------------------- AC16

#[test]
fn item_values_are_strict_json() {
    let tmp = Tmp::new("strict-json");
    let port = free_udp_port(LO);
    let mut ex = Exec::with_policy(&tmp, &udp_policy("", port));
    send_udp(LO, LO, port, b"quote \" backslash \\ nul \0 \xff end");
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 1);
    let b = ex.wait_for("t/b64", "fw", |a| item_count(a) == 1);
    for (answer, payload) in [(&a, "text"), (&b, "data")] {
        for item in body(answer).get("items").and_then(Value::as_array).expect("items") {
            let value = item.get("value").and_then(Value::as_str).expect("value");
            let m = json::parse(value.as_bytes()).expect("one object under the strict profile");
            let names: BTreeSet<&str> = m.as_object().expect("object").iter().map(|(k, _)| k.as_str()).collect();
            let expected: BTreeSet<&str> =
                [payload, "listener", "transport", "sender", "received_at"].into_iter().collect();
            assert_eq!(names, expected);
            let at = m.get("received_at").and_then(Value::as_str).expect("received_at");
            assert_eq!(at.len(), 24, "{at}");
            assert!(at.ends_with('Z') && at.as_bytes()[19] == b'.' && at.as_bytes()[10] == b'T', "{at}");
        }
    }
    assert_eq!(field(&a, "text"), ["quote \" backslash \\ nul \u{1} \u{fffd} end"]);
}

// ---------------------------------------------------------------- AC17

#[test]
fn receiver_is_inbound_only() {
    for name in ["audit.rs", "framing.rs", "json.rs", "lib.rs", "main.rs", "pattern.rs", "policy.rs", "receiver.rs", "session.rs", "steps.rs", "text.rs", "util.rs"] {
        let path = format!("{}/src/{name}", env!("CARGO_MANIFEST_DIR"));
        let src = std::fs::read_to_string(&path).expect("source file");
        for needle in ["TcpStream::connect", ".connect(", "send_to("] {
            assert!(!src.contains(needle), "{name} contains {needle}");
        }
    }

    let tmp = Tmp::new("inbound");
    let port = free_udp_port(LO);
    let pol = udp_policy("", port);
    let log = tmp.path("audit.log");
    let policy_file = tmp.write("policy.json", &pol);
    let mut ex = Exec::start(&policy_file, &["--log", &log]);
    let sentinel = b"SENTINEL-7f3a";
    send_udp(LO, LO, port, sentinel);
    ex.wait_for("t/text", "fw", |a| item_count(a) == 1);
    ex.wait_for("t/b64", "fw", |a| item_count(a) == 1);
    assert_eq!(ty(&ex.send(r#"{"v":"0.1","id":"h-9","type":"hello","body":{}}"#)), "hello");
    ex.finish();
    let logged = std::fs::read_to_string(&log).expect("the audit log");
    // EB-64: every request answered is logged, an explicit `hello` included; the opening
    // `hello` is not.
    let hello_lines: Vec<Value> = logged
        .lines()
        .filter_map(|l| json::parse(l.as_bytes()).ok())
        .filter(|v| v.get("id").and_then(Value::as_str) == Some("h-9"))
        .collect();
    assert_eq!(hello_lines.len(), 1, "{logged}");
    assert_eq!(hello_lines[0].get("outcome").and_then(Value::as_str), Some("ok"));
    assert_eq!(hello_lines[0].get("capability"), Some(&Value::Null));
    assert!(logged.contains("listener_open"), "{logged}");
    assert!(logged.contains("listener_closed"), "{logged}");
    assert!(logged.contains("t/text"), "{logged}");
    assert!(!logged.contains("SENTINEL"), "{logged}");
    assert!(!logged.contains("7f3a"), "{logged}");
    let b64 = util::base64(sentinel);
    assert!(!logged.contains(&b64), "{logged}");
    assert!(!logged.contains(&b64[..8]), "{logged}");
    for line in logged.lines() {
        assert!(json::parse(line.as_bytes()).is_ok(), "{line}");
    }
}

// ---------------------------------------------------------------- AC18

#[test]
fn base_steps_work() {
    let tmp = Tmp::new("base-steps");
    let file = tmp.write("hostname", "example-host\nsecond line\n");
    let pol = format!(
        r#"{{"policy_version":"0.1","listeners":[],"senders":[],"capabilities":[
        {{"name":"example_linux/hostname","kind":"collect","steps":[{{"read_file":"{file}"}},{{"extract":{{"kind":"line","n":1}}}}]}},
        {{"name":"example_linux/echo","kind":"collect",
          "params":[{{"name":"msg","type":"string","pattern":"[A-Za-z0-9 ._]{{1,32}}"}},{{"name":"n","type":"integer"}}],
          "steps":[{{"run":["printf","%s %s\\n",{{"param":"msg"}},{{"param":"n"}}]}}]}}]}}"#
    );
    let mut ex = Exec::with_policy(&tmp, &pol);
    let a = ex.collect("b-1", r#""collection":"example_linux/hostname""#);
    assert_collected(&a);
    let item = &body(&a).get("items").and_then(Value::as_array).expect("items")[0];
    assert_eq!(item.get("value").and_then(Value::as_str), Some("example-host"));
    assert_eq!(item.get("path").and_then(Value::as_str), Some(file.as_str()));
    assert_eq!(body(&a).get("exit_code"), Some(&Value::Null));
    assert!(body(&a).get("stream").is_none());

    let a = ex.collect(
        "b-2",
        r#""collection":"example_linux/echo","params":{"msg":"hello","n":"42"}"#,
    );
    assert_collected(&a);
    let v = &body(&a).get("items").and_then(Value::as_array).expect("items")[0];
    assert_eq!(v.get("value").and_then(Value::as_str), Some("hello 42\n"));
    assert_eq!(body(&a).get("exit_code").and_then(Value::as_i64), Some(0));
    let bad = ex.collect(
        "b-3",
        r#""collection":"example_linux/echo","params":{"msg":"a;b","n":"42"}"#,
    );
    assert_refused(&bad, "policy.param_invalid");
}

// ---------------------------------------------------------------- AC19

#[test]
fn documents_state_the_rules() {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let doc = std::fs::read_to_string(format!("{root}/docs/protocol/executor-streams.md")).expect("protocol document");
    for needle in [
        "not authenticate",
        "in clear",
        "RFC 6587",
        "RFC 4648",
        "epoch",
        "streams.not_listening",
        "reads nothing inside a message",
        "**ES-1**",
    ] {
        assert!(doc.contains(needle), "the protocol document lacks {needle}");
    }
    let readme = std::fs::read_to_string(format!("{}/README.md", env!("CARGO_MANIFEST_DIR"))).expect("README");
    let example = readme.split("```json").nth(1).and_then(|s| s.split("```").next()).expect("a policy example");
    let doc_prefixes = ["192.0.2.", "198.51.100.", "203.0.113.", "2001:db8:"];
    let mut found = 0;
    for l in example.lines().filter(|l| l.contains("\"bind\"") || l.contains("\"addresses\"")) {
        for part in l.split('"').filter(|p| p.contains('.') || p.contains("::")) {
            if part.bytes().all(|c| c.is_ascii_hexdigit() || c == b'.' || c == b':') {
                assert!(doc_prefixes.iter().any(|p| part.starts_with(p)), "{part} is not a documentation address");
                found += 1;
            }
        }
    }
    assert!(found >= 5, "the example holds addresses");
}

// ---------------------------------------------------------------- IPv6

#[test]
fn ipv6_loopback_is_served() {
    // Scope 11 requires tests on ::1 and AC1 forbids skipped tests: a host that cannot
    // bind ::1 makes this test fail, it does not make it pass silently.
    let probe = UdpSocket::bind("[::1]:0").unwrap_or_else(|e| panic!("::1 cannot be bound: {e}"));
    let port = probe.local_addr().expect("address").port();
    drop(probe);
    let tmp = Tmp::new("v6");
    let pol = policy_doc(
        "",
        &[listener("u6", "udp", "::1", port, "datagram")],
        &[sender("fw", &["::1"])],
        &[listen_cap("t/text", &["u6"], &["fw"], "text")],
    );
    let mut ex = Exec::with_policy(&tmp, &pol);
    send_udp("::1", "::1", port, b"over v6");
    let a = ex.wait_for("t/text", "fw", |a| item_count(a) == 1);
    assert_eq!(field(&a, "text"), ["over v6"]);
    assert_eq!(field(&a, "sender"), ["::1"]);
}
