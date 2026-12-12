//! The built binary as a server, over a real TCP connection on loopback
//! (SPEC-login-and-local-accounts, AC20). It is the only test of the login API that opens
//! a socket.

#[path = "storage/server.rs"]
#[allow(dead_code)]
mod pgserver;

use portulan_core::auth::{Argon2idHasher, PgAccountStore};
use portulan_core::clock::SystemClock;
use portulan_core::http::{Api, Config, server};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PASSWORD: &str = "SENTINEL-loopback-password-91c2";
const NEW_PASSWORD: &str = "SENTINEL-loopback-changed-5b7e";
const WRONG: &str = "SENTINEL-loopback-wrong-0d3a";

/// The child process, stopped when the test ends, whatever the outcome.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

fn request(address: &str, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Answer {
    let mut stream = TcpStream::connect(address).expect("connect to the server");
    stream.set_read_timeout(Some(Duration::from_secs(60))).expect("timeout");
    let mut text = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    stream.write_all(text.as_bytes()).expect("send");
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).expect("read the answer");
    let raw = String::from_utf8(raw).expect("utf-8");
    let (head, body) = raw.split_once("\r\n\r\n").expect("a head and a body");
    let mut lines = head.split("\r\n");
    let status = lines.next().expect("status line").split(' ').nth(1).expect("code").parse().expect("number");
    let headers = lines.filter_map(|l| l.split_once(": ")).map(|(n, v)| (n.to_ascii_lowercase(), v.to_owned())).collect();
    Answer { status, headers, body: body.to_owned() }
}

fn header<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
    answer.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

fn wait_for(path: &PathBuf, needle: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let text = fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        assert!(Instant::now() < deadline, "no `{needle}` in {} after 120 s: {text:?}", path.display());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Every file under a folder, with its content, for a search of secrets.
fn files_under(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(dir).expect("read the folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push((path.clone(), String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()).into_owned()));
        }
    }
}

/// Serving without a database is refused: the in-memory store is for the tests only.
#[test]
fn http_server_requires_a_database() {
    let output = Command::new(env!("CARGO_BIN_EXE_portulan"))
        .args(["serve", "--listen", "127.0.0.1:0"])
        .stdin(Stdio::null())
        .output()
        .expect("run the binary");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--database"), "{stderr}");
    assert!(!stderr.contains("setup token"), "{stderr}");
}

/// The server over PostgreSQL answers 413 to an oversized body on every path that reaches
/// the store, instead of dropping the connection (the store blocks on its own runtime, so it
/// must never run on a runtime thread).
#[test]
fn http_server_oversized_body_over_postgres() {
    let schema = format!("http{}", std::process::id());
    let store = PgAccountStore::open_in_schema(&pgserver::connection(), &schema).expect("open the account store on the test server");
    let hasher = Argon2idHasher::with_costs(8, 1, 1).expect("costs");
    let mut log = Vec::new();
    let api = Api::start(Arc::new(store), Arc::new(SystemClock), Arc::new(hasher), Config::default(), &mut log).expect("start");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address").to_string();
    std::thread::spawn(move || {
        let _ = server::serve(listener, Arc::new(api));
    });
    let big = "a".repeat(40_000);
    let token_cookie = format!("__Host-portulan-session={}", "A".repeat(43));
    let json = [("Content-Type", "application/json")];
    let session = [("Cookie", token_cookie.as_str())];
    // GET /api/v1/setup takes no body, so the API does not look at it; the point is that the
    // store call it makes does not take the connection down.
    let answer = request(&address, "GET", "/api/v1/setup", &[], &big);
    assert_eq!(answer.status, 200, "{}", answer.body);
    // A body route is refused with 413; a route that authenticates first looks the unknown
    // session token up in the store, and answers 401 from what the store says.
    for (method, path, headers, status) in [
        ("POST", "/api/v1/setup", &json[..], 413),
        ("POST", "/api/v1/session", &json[..], 413),
        ("GET", "/api/v1/session", &session[..], 401),
        ("GET", "/api/v1/accounts", &session[..], 401),
    ] {
        let answer = request(&address, method, path, headers, &big);
        assert_eq!(answer.status, status, "{method} {path}: {}", answer.body);
        assert_eq!(header(&answer, "content-type"), Some("application/problem+json"), "{method} {path}");
    }
    // The server still answers afterwards, from the store.
    let status = request(&address, "GET", "/api/v1/setup", &[], "");
    assert_eq!(status.status, 200, "{}", status.body);
}

#[test]
fn http_server_loopback_round_trip() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("loopback-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let work = dir.join("work");
    fs::create_dir_all(&work).expect("temporary folder");
    let (out_path, err_path) = (dir.join("stdout.txt"), dir.join("stderr.txt"));
    let connection = pgserver::connection();
    let child = Command::new(env!("CARGO_BIN_EXE_portulan"))
        .args(["serve", "--listen", "127.0.0.1:0", "--database", &connection])
        .current_dir(&work)
        .env("TMPDIR", &work)
        .stdin(Stdio::null())
        .stdout(fs::File::create(&out_path).expect("stdout file"))
        .stderr(fs::File::create(&err_path).expect("stderr file"))
        .spawn()
        .expect("start the server");
    let _server = Server(child);

    let log = wait_for(&err_path, "listening on ");
    let address = log
        .lines()
        .find_map(|l| l.strip_prefix("listening on "))
        .expect("the bound address")
        .trim()
        .to_owned();
    assert!(address.starts_with("127.0.0.1:") && !address.ends_with(":0"), "{address}");
    let token_lines: Vec<&str> = log.lines().filter(|l| l.starts_with("setup token: ")).collect();
    assert_eq!(token_lines.len(), 1, "{log}");
    let token = token_lines[0].strip_prefix("setup token: ").expect("label");
    assert_eq!(token.len(), 43);

    let status = request(&address, "GET", "/api/v1/setup", &[], "");
    assert_eq!(status.status, 200);
    assert_eq!(status.body, r#"{"setup_required":true,"transport":"secure"}"#);

    // Setup over TCP, with the real Argon2id parameters.
    let body = format!(r#"{{"setup_token":"{token}","username":"alice","password":"{PASSWORD}"}}"#);
    let setup = request(&address, "POST", "/api/v1/setup", &[("Content-Type", "application/json")], &body);
    assert_eq!(setup.status, 201, "{}", setup.body);
    let set_cookie = header(&setup, "set-cookie").expect("a session cookie");
    assert!(set_cookie.starts_with("__Host-portulan-session="), "{set_cookie}");
    assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("Secure") && set_cookie.contains("SameSite=Strict"));
    let cookie = set_cookie.split(';').next().expect("pair").to_owned();
    let session_token = cookie.split_once('=').expect("pair").1.to_owned();
    assert_eq!(header(&setup, "content-type"), Some("application/json"));

    let me = request(&address, "GET", "/api/v1/session", &[("Cookie", &cookie)], "");
    assert_eq!(me.status, 200);
    assert!(me.body.contains(r#""username":"alice""#), "{}", me.body);

    // An oversized body is refused by the server before the handler sees it.
    let big = format!(r#"{{"username":"{}"}}"#, "a".repeat(40_000));
    let refused = request(&address, "POST", "/api/v1/session", &[("Content-Type", "application/json")], &big);
    assert_eq!(refused.status, 413, "{}", refused.body);
    assert_eq!(header(&refused, "content-type"), Some("application/problem+json"));

    // Password change, refused then accepted; failed logins until the limiter answers 429.
    let json = [("Content-Type", "application/json"), ("Cookie", cookie.as_str())];
    let wrong_change = format!(r#"{{"current_password":"{WRONG}","new_password":"{NEW_PASSWORD}"}}"#);
    let refused_change = request(&address, "POST", "/api/v1/session/password", &json, &wrong_change);
    assert_eq!(refused_change.status, 401, "{}", refused_change.body);
    let change = format!(r#"{{"current_password":"{PASSWORD}","new_password":"{NEW_PASSWORD}"}}"#);
    let changed = request(&address, "POST", "/api/v1/session/password", &json, &change);
    assert_eq!(changed.status, 204, "{}", changed.body);
    let mut answers = vec![refused_change, changed];
    let wrong_login = format!(r#"{{"username":"alice","password":"{WRONG}"}}"#);
    for _ in 0..5 {
        let failed = request(&address, "POST", "/api/v1/session", &[("Content-Type", "application/json")], &wrong_login);
        assert_eq!(failed.status, 401, "{}", failed.body);
        answers.push(failed);
    }
    let limited_login = format!(r#"{{"username":"alice","password":"{NEW_PASSWORD}"}}"#);
    let limited = request(&address, "POST", "/api/v1/session", &[("Content-Type", "application/json")], &limited_login);
    assert_eq!(limited.status, 429, "{}", limited.body);
    answers.push(limited);

    let out = request(&address, "DELETE", "/api/v1/session", &[("Cookie", &cookie)], "");
    assert_eq!(out.status, 204);
    assert!(header(&out, "set-cookie").is_some_and(|c| c.contains("Max-Age=0")));
    let gone = request(&address, "GET", "/api/v1/session", &[("Cookie", &cookie)], "");
    assert_eq!(gone.status, 401);
    assert_eq!(header(&gone, "content-type"), Some("application/problem+json"));
    answers.extend([setup, me, refused, out, gone]);

    // No secret is in a response, in the process's output, or in a file under the temporary
    // folder it worked in; the setup token is on its one startup line.
    let secrets = [PASSWORD, NEW_PASSWORD, WRONG, session_token.as_str()];
    for answer in &answers {
        for secret in secrets {
            // The one place a session token is sent back is the cookie it is issued in.
            let in_headers = answer.headers.iter().any(|(n, v)| n != "set-cookie" && v.contains(secret));
            assert!(!answer.body.contains(secret) && !in_headers, "a secret is in an answer");
        }
    }
    let all_err = fs::read_to_string(&err_path).expect("stderr");
    let all_out = fs::read_to_string(&out_path).expect("stdout");
    let mut files = Vec::new();
    files_under(&work, &mut files);
    let mut texts = vec![(err_path.clone(), all_err.clone()), (out_path.clone(), all_out.clone())];
    texts.extend(files);
    for (path, text) in &texts {
        for secret in secrets {
            assert!(!text.contains(secret), "a secret is in {}", path.display());
        }
    }
    assert_eq!(all_err.matches(token).count(), 1);
    assert!(!all_out.contains(token));
    for (path, text) in &texts[2..] {
        assert!(!text.contains(token), "the setup token is in {}", path.display());
    }
}
