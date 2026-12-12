//! The login API, driven as a function from request to response, with no socket
//! (SPEC-login-and-local-accounts, AC4 to AC19 and AC24). The store is in memory and the
//! clock is the test's.

use portulan_core::auth::{AccountStore, Argon2idHasher, Code, Hasher, MemoryStore, StoreError};
use portulan_core::clock::{Moment, VirtualClock};
use portulan_core::http::{Api, Config, HandlerResponse, Request, Response};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const HOST: &str = "portulan.example";
const PASSWORD: &str = "correct horse battery staple";
const START: i64 = 1_800_000_000;

/// Argon2id at the cheapest cost, so that a test does not wait for 64 MiB.
fn cheap() -> Argon2idHasher {
    Argon2idHasher::with_costs(8, 1, 1).expect("cheap costs")
}

/// A hasher that counts the calls to `verify`.
struct Counting {
    inner: Argon2idHasher,
    verifies: AtomicUsize,
}

impl Counting {
    fn new() -> Arc<Counting> {
        Arc::new(Counting { inner: cheap(), verifies: AtomicUsize::new(0) })
    }

    fn count(&self) -> usize {
        self.verifies.load(Ordering::SeqCst)
    }
}

impl Hasher for Counting {
    fn hash(&self, password: &str) -> Result<String, StoreError> {
        self.inner.hash(password)
    }

    fn verify(&self, password: &str, hash: &str) -> bool {
        self.verifies.fetch_add(1, Ordering::SeqCst);
        self.inner.verify(password, hash)
    }
}

struct Harness {
    api: Api,
    clock: Arc<VirtualClock>,
    store: Arc<MemoryStore>,
    startup: String,
    token: String,
}

fn start_with(config: Config, hasher: Arc<dyn Hasher>) -> Harness {
    let store = Arc::new(MemoryStore::new());
    start_on(store, config, hasher)
}

fn start_on(store: Arc<MemoryStore>, config: Config, hasher: Arc<dyn Hasher>) -> Harness {
    let clock = VirtualClock::new(Moment::from_secs(START));
    let mut log = Vec::new();
    let api = Api::start(store.clone(), clock.clone(), hasher, config, &mut log).expect("start");
    let startup = String::from_utf8(log).expect("utf-8");
    let token = startup.strip_prefix("setup token: ").map(|t| t.trim_end().to_owned()).unwrap_or_default();
    Harness { api, clock, store, startup, token }
}

fn start() -> Harness {
    start_with(Config::default(), Arc::new(cheap()))
}

/// A request builder.
struct R(Request);

fn req(method: &str, path: &str) -> R {
    R(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        headers: vec![("Host".to_owned(), HOST.to_owned())],
        body: Vec::new(),
        remote: "192.0.2.1".to_owned(),
    })
}

impl R {
    fn json(mut self, body: &Value) -> R {
        self.0.headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        self.0.body = body.to_string().into_bytes();
        self
    }

    fn raw(mut self, content_type: &str, body: &[u8]) -> R {
        self.0.headers.push(("Content-Type".to_owned(), content_type.to_owned()));
        self.0.body = body.to_vec();
        self
    }

    fn cookie(mut self, cookie: &str) -> R {
        self.0.headers.push(("Cookie".to_owned(), cookie.to_owned()));
        self
    }

    fn header(mut self, name: &str, value: &str) -> R {
        self.0.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    fn from(mut self, remote: &str) -> R {
        self.0.remote = remote.to_owned();
        self
    }
}

impl Harness {
    fn send(&self, r: R) -> Response {
        self.api.handle(&r.0)
    }

    /// First-run setup: the cookie pair (`name=value`) of the new session.
    fn setup(&self, username: &str, password: &str) -> String {
        let body = json!({"setup_token": self.token, "username": username, "password": password});
        let r = self.send(req("POST", "/api/v1/setup").json(&body));
        assert_eq!(r.status, 201, "{}", r.text());
        cookie_pair(&r)
    }

    fn login(&self, username: &str, password: &str) -> Response {
        self.send(req("POST", "/api/v1/session").json(&json!({"username": username, "password": password})))
    }

    fn login_cookie(&self, username: &str, password: &str) -> String {
        let r = self.login(username, password);
        assert_eq!(r.status, 201, "{}", r.text());
        cookie_pair(&r)
    }

    fn get(&self, path: &str, cookie: &str) -> Response {
        self.send(req("GET", path).cookie(cookie))
    }

    fn create_account(&self, cookie: &str, username: &str, password: &str) -> Response {
        self.send(req("POST", "/api/v1/accounts").cookie(cookie).json(&json!({"username": username, "password": password})))
    }
}

/// `name=value` from the first `Set-Cookie` header.
fn cookie_pair(r: &Response) -> String {
    r.header("set-cookie").expect("a Set-Cookie header").split(';').next().expect("a pair").to_owned()
}

fn token_of(cookie: &str) -> String {
    cookie.split_once('=').expect("a pair").1.to_owned()
}

fn body_json(r: &Response) -> Value {
    serde_json::from_slice(&r.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", r.text()))
}

fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        other => panic!("no reason phrase for {other}"),
    }
}

/// Checks an error response against RFC 9457 and the closed list of codes.
fn assert_problem(r: &Response, status: u16, code: Option<Code>) {
    assert_eq!(r.status, status, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/problem+json"));
    let body = body_json(r);
    assert_eq!(body["type"], "about:blank");
    assert_eq!(body["title"], reason(status));
    assert_eq!(body["status"], status);
    match code {
        Some(code) => {
            assert_eq!(body["code"], code.as_str(), "{}", r.text());
            assert!(Code::ALL.contains(&code));
        }
        None => assert!(body.get("code").is_none(), "{}", r.text()),
    }
    let members = body.as_object().expect("an object").len();
    assert_eq!(members, if code.is_some() { 4 } else { 3 });
}

#[test]
fn username_rules() {
    let h = start();
    let cookie = h.setup("admin", PASSWORD);
    let long64 = "a".repeat(64);
    for (given, stored) in [("alice", "alice"), ("Alice2", "alice2"), ("a", "a"), ("ops-2.backup_x", "ops-2.backup_x"), (long64.as_str(), long64.as_str())] {
        let r = h.create_account(&cookie, given, PASSWORD);
        assert_eq!(r.status, 201, "{given}: {}", r.text());
        assert_eq!(body_json(&r)["username"], stored);
        assert!(h.store.account(stored).expect("read").is_some(), "{stored} is stored");
    }
    let long65 = "a".repeat(65);
    for bad in ["", "-alice", ".alice", "al ice", "alicé", "alice/x", long65.as_str()] {
        let r = h.create_account(&cookie, bad, PASSWORD);
        assert_problem(&r, 422, Some(Code::UsernameInvalid));
    }
    // `alice` exists, so `Alice` is a duplicate.
    let r = h.create_account(&cookie, "Alice", PASSWORD);
    assert_problem(&r, 409, Some(Code::AccountExists));
    // The same rules apply when logging in as a name of the wrong form: it is just unknown.
    assert_problem(&h.login("alicé", PASSWORD), 401, Some(Code::AuthInvalidCredentials));
}

#[test]
fn password_rules() {
    let h = start();
    let cookie = h.setup("admin", PASSWORD);
    let make = |name: &str, password: &str| h.create_account(&cookie, name, password);

    assert_problem(&make("u1", &"x".repeat(14)), 422, Some(Code::PasswordTooShort));
    assert_problem(&make("u1", &"é".repeat(14)), 422, Some(Code::PasswordTooShort));
    assert_eq!(make("u1", &"x".repeat(15)).status, 201);
    assert_eq!(make("u2", &"é".repeat(15)).status, 201);
    assert_problem(&make("u3", &"x".repeat(257)), 422, Some(Code::PasswordTooLong));
    assert_problem(&make("u3", &"é".repeat(257)), 422, Some(Code::PasswordTooLong));

    // 256 scalars are valid, and two that differ only in the last one stay different.
    let a = format!("{}é", "é".repeat(255));
    let b = format!("{}è", "é".repeat(255));
    assert_eq!(a.chars().count(), 256);
    assert_eq!(make("long-a", &a).status, 201);
    assert_eq!(h.login("long-a", &b).status, 401);
    assert_eq!(h.login("long-a", &a).status, 201);
    assert_eq!(make("long-b", &b).status, 201);
    assert_eq!(h.login("long-b", &a).status, 401);
    assert_eq!(h.login("long-b", &b).status, 201);
    // Nothing is normalised: the same password in two Unicode forms does not match.
    assert_eq!(make("form-c", "caf\u{e9} caf\u{e9} caf\u{e9} caf\u{e9}").status, 201);
    assert_eq!(h.login("form-c", "cafe\u{301} cafe\u{301} cafe\u{301} cafe\u{301}").status, 401);
}

#[test]
fn password_hash_is_argon2id() {
    let h = start_with(Config::default(), Arc::new(Argon2idHasher::new()));
    let cookie = h.setup("alice", PASSWORD);
    assert_eq!(h.create_account(&cookie, "bob", PASSWORD).status, 201);
    let alice = h.store.account("alice").expect("read").expect("alice");
    let bob = h.store.account("bob").expect("read").expect("bob");
    assert!(alice.password_hash.starts_with("$argon2id$v=19$m=65536,t=3,p=4$"), "{}", alice.password_hash);
    assert!(bob.password_hash.starts_with("$argon2id$v=19$m=65536,t=3,p=4$"), "{}", bob.password_hash);
    assert_ne!(alice.password_hash, bob.password_hash, "a random salt for each hash");
    assert!(!h.store.dump().contains(PASSWORD));
    assert!(!format!("{alice:?}{bob:?}").contains(PASSWORD));
    assert_eq!(h.login("alice", PASSWORD).status, 201);
    assert_eq!(h.login("alice", "not the password at all").status, 401);
}

#[test]
fn first_run_setup() {
    let h = start();
    // One line, and only that line, on the startup log.
    let lines: Vec<&str> = h.startup.lines().collect();
    assert_eq!(lines.len(), 1, "{:?}", h.startup);
    let token = lines[0].strip_prefix("setup token: ").expect("the line starts with the label");
    assert_eq!(token.len(), 43);
    assert!(token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    assert_eq!(token, h.token);

    let status = h.send(req("GET", "/api/v1/setup"));
    assert_eq!(status.status, 200);
    assert_eq!(body_json(&status), json!({"setup_required": true, "transport": "secure"}));

    // A wrong token: refused, and no account.
    let wrong = json!({"setup_token": "x".repeat(43), "username": "alice", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&wrong)), 403, Some(Code::SetupInvalidToken));
    assert_eq!(h.store.account_count().expect("count"), 0);

    // The right token.
    let cookie = h.setup("Alice", PASSWORD);
    assert_eq!(h.store.account_count().expect("count"), 1);
    let me = h.get("/api/v1/session", &cookie);
    assert_eq!(me.status, 200);
    assert_eq!(body_json(&me)["username"], "alice");

    assert_eq!(body_json(&h.send(req("GET", "/api/v1/setup")))["setup_required"], false);
    let again = json!({"setup_token": h.token, "username": "bob", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&again)), 409, Some(Code::SetupAlreadyDone));
    assert_eq!(h.store.account_count().expect("count"), 1);

    // A restart against the same store prints no setup token.
    let restarted = start_on(h.store.clone(), Config::default(), Arc::new(cheap()));
    assert_eq!(restarted.startup, "");
    let again = json!({"setup_token": h.token, "username": "bob", "password": PASSWORD});
    assert_problem(&restarted.send(req("POST", "/api/v1/setup").json(&again)), 409, Some(Code::SetupAlreadyDone));
}

#[test]
fn first_run_setup_race() {
    let h = Arc::new(start());
    let results = Arc::new(Mutex::new(Vec::new()));
    let workers: Vec<_> = ["alice", "bob"]
        .into_iter()
        .map(|name| {
            let (h, results) = (Arc::clone(&h), Arc::clone(&results));
            std::thread::spawn(move || {
                let body = json!({"setup_token": h.token, "username": name, "password": PASSWORD});
                let r = h.send(req("POST", "/api/v1/setup").json(&body));
                results.lock().expect("lock").push(r.status);
            })
        })
        .collect();
    for w in workers {
        w.join().expect("join");
    }
    let mut statuses = results.lock().expect("lock").clone();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(h.store.account_count().expect("count"), 1);
}

#[test]
fn login_success_and_failure() {
    let h = start();
    h.setup("alice", PASSWORD);
    let ok = h.login("alice", PASSWORD);
    assert_eq!(ok.status, 201);
    let body = body_json(&ok);
    assert_eq!(body["username"], "alice");
    let expires = Moment::parse(body["expires_at"].as_str().expect("a string")).expect("an RFC 3339 UTC timestamp");
    assert_eq!(expires, Moment::from_secs(START + 24 * 3600));
    assert!(body["expires_at"].as_str().expect("a string").ends_with('Z'));
    assert!(ok.header("set-cookie").is_some());

    let wrong = h.login("alice", "this is not the password");
    let unknown = h.login("nobody", "this is not the password");
    assert_problem(&wrong, 401, Some(Code::AuthInvalidCredentials));
    assert_problem(&unknown, 401, Some(Code::AuthInvalidCredentials));
    assert_eq!(wrong.body, unknown.body, "byte-identical bodies");
    assert_eq!(wrong.headers, unknown.headers, "the same headers");
    assert!(wrong.header("set-cookie").is_none());
}

#[test]
fn unknown_user_still_hashes() {
    let counting = Counting::new();
    let h = start_with(Config::default(), counting.clone());
    h.setup("alice", PASSWORD);
    let before = counting.count();
    assert_eq!(h.login("alice", "this is not the password").status, 401);
    assert_eq!(counting.count(), before + 1, "a wrong password: one verification");
    assert_eq!(h.login("nobody", "this is not the password").status, 401);
    assert_eq!(counting.count(), before + 2, "an unknown username: one verification");
    assert_eq!(h.login("not a valid name", "this is not the password").status, 401);
    assert_eq!(counting.count(), before + 3, "a malformed username: one verification");
}

#[test]
fn session_cookie_attributes() {
    let h = start();
    h.setup("alice", PASSWORD);
    let first = h.login("alice", PASSWORD);
    let second = h.login("alice", PASSWORD);
    let (a, b) = (first.header("set-cookie").expect("cookie"), second.header("set-cookie").expect("cookie"));
    let attributes: Vec<&str> = a.split(';').map(str::trim).collect();
    let (name, value) = attributes[0].split_once('=').expect("a pair");
    assert_eq!(name, "__Host-portulan-session");
    assert_eq!(value.len(), 43);
    assert!(value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'));
    for expected in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
        assert!(attributes.contains(&expected), "{expected} in {a}");
    }
    assert!(!attributes.iter().any(|x| x.to_ascii_lowercase().starts_with("domain")), "no Domain in {a}");
    assert_ne!(token_of(&cookie_pair(&first)), token_of(&cookie_pair(&second)));
    assert!(b.starts_with("__Host-portulan-session="));
    // The store holds neither token.
    let dump = h.store.dump();
    assert!(!dump.contains(&token_of(&cookie_pair(&first))));
    assert!(!dump.contains(&token_of(&cookie_pair(&second))));
    // Secure mode says so.
    assert_eq!(body_json(&h.send(req("GET", "/api/v1/setup")))["transport"], "secure");
    assert_eq!(body_json(&h.get("/api/v1/session", &cookie_pair(&first)))["transport"], "secure");
}

#[test]
fn insecure_http_mode_cookie() {
    let h = start_with(Config { insecure_http: true }, Arc::new(cheap()));
    assert_eq!(body_json(&h.send(req("GET", "/api/v1/setup")))["transport"], "insecure");
    let cookie = h.setup("alice", PASSWORD);
    assert!(cookie.starts_with("portulan-session="), "{cookie}");
    let r = h.login("alice", PASSWORD);
    let header = r.header("set-cookie").expect("cookie");
    let attributes: Vec<&str> = header.split(';').map(str::trim).collect();
    assert!(!attributes.contains(&"Secure"), "{header}");
    for expected in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(attributes.contains(&expected), "{expected} in {header}");
    }
    assert_eq!(body_json(&h.get("/api/v1/session", &cookie))["transport"], "insecure");
    assert_eq!(body_json(&h.send(req("GET", "/api/v1/setup")))["transport"], "insecure");
    // The origin of the page is then plain http.
    let ok = h.send(req("POST", "/api/v1/session").header("Origin", &format!("http://{HOST}")).json(&json!({"username": "alice", "password": PASSWORD})));
    assert_eq!(ok.status, 201);
}

#[test]
fn routes_require_session_by_default() {
    let h = start();
    // Reachable without a cookie.
    assert_eq!(h.send(req("GET", "/api/v1/setup")).status, 200);
    let body = json!({"setup_token": "wrong", "username": "alice", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&body)), 403, Some(Code::SetupInvalidToken));
    assert_problem(&h.login("alice", PASSWORD), 401, Some(Code::AuthInvalidCredentials));

    for (method, path) in [
        ("GET", "/api/v1/session"),
        ("DELETE", "/api/v1/session"),
        ("POST", "/api/v1/session/password"),
        ("GET", "/api/v1/accounts"),
        ("POST", "/api/v1/accounts"),
        ("DELETE", "/api/v1/accounts/alice"),
        ("GET", "/api/v1/does-not-exist"),
    ] {
        let r = h.send(req(method, path));
        assert_problem(&r, 401, Some(Code::AuthRequired));
        // A cookie that is not a session is the same.
        let r = h.send(req(method, path).cookie(&format!("__Host-portulan-session={}", "A".repeat(43))));
        assert_problem(&r, 401, Some(Code::AuthRequired));
    }

    let cookie = h.setup("alice", PASSWORD);
    assert_problem(&h.get("/api/v1/does-not-exist", &cookie), 404, None);
    assert_problem(&h.get("/api/v1/accounts/alice", &cookie), 405, None);
    assert_problem(&h.send(req("PUT", "/api/v1/session").cookie(&cookie)), 405, None);
    assert_problem(&h.send(req("DELETE", "/api/v1/setup")), 405, None);
    assert_problem(&h.send(req("GET", "/api/v1/session/password").cookie(&cookie)), 405, None);
    assert_problem(&h.send(req("PUT", "/api/v1/accounts").cookie(&cookie)), 405, None);
    // A path outside /api/v1/ is 404, with or without a cookie.
    assert_problem(&h.send(req("GET", "/")), 404, None);
    assert_problem(&h.get("/elsewhere", &cookie), 404, None);
    assert_problem(&h.get("/api/v2/session", &cookie), 404, None);
}

#[test]
fn logout_ends_session() {
    let h = start();
    let first = h.setup("alice", PASSWORD);
    let second = h.login_cookie("alice", PASSWORD);
    let r = h.send(req("DELETE", "/api/v1/session").cookie(&first));
    assert_eq!(r.status, 204);
    assert!(r.body.is_empty());
    let clear = r.header("set-cookie").expect("a clearing cookie");
    assert!(clear.starts_with("__Host-portulan-session=;"), "{clear}");
    assert!(clear.contains("Max-Age=0"), "{clear}");
    assert_problem(&h.get("/api/v1/session", &first), 401, Some(Code::AuthRequired));
    assert_eq!(h.get("/api/v1/session", &second).status, 200);
}

#[test]
fn session_idle_and_absolute_expiry() {
    let h = start();
    let hour = 3600;
    let at = |secs: i64| h.clock.set_now(Moment::from_secs(START + secs));

    // Idle timeout: 24 h.
    let a = h.setup("alice", PASSWORD);
    at(23 * hour + 59 * 60);
    assert_eq!(h.get("/api/v1/session", &a).status, 200);
    at(23 * hour + 59 * 60 + 24 * hour + 60);
    assert_problem(&h.get("/api/v1/session", &a), 401, Some(Code::AuthRequired));

    // Absolute lifetime: 30 days, even for a session that is used every hour.
    let base = 24 * 2 * hour;
    at(base);
    let b = h.login_cookie("alice", PASSWORD);
    for step in 1..=(29 * 24 + 23) {
        at(base + step * hour);
        assert_eq!(h.get("/api/v1/session", &b).status, 200, "hour {step}");
    }
    at(base + 30 * 24 * hour + 60);
    assert_problem(&h.get("/api/v1/session", &b), 401, Some(Code::AuthRequired));

    // The expiry of a session is reported, and is the sooner of the two limits.
    let c = h.login_cookie("alice", PASSWORD);
    let now = base + 30 * 24 * hour + 60;
    let view = body_json(&h.get("/api/v1/session", &c));
    assert_eq!(Moment::parse(view["expires_at"].as_str().expect("text")), Some(Moment::from_secs(START + now + 24 * hour)));
    for step in 1..=29 {
        at(now + step * 24 * hour - 3600);
        assert_eq!(h.get("/api/v1/session", &c).status, 200);
    }
    at(now + 29 * 24 * hour + 12 * hour);
    let view = body_json(&h.get("/api/v1/session", &c));
    assert_eq!(Moment::parse(view["expires_at"].as_str().expect("text")), Some(Moment::from_secs(START + now + 30 * 24 * hour)));
}

#[test]
fn account_management() {
    let h = start();
    let alice = h.setup("alice", PASSWORD);
    let r = h.create_account(&alice, "bob", "another long passphrase");
    assert_eq!(r.status, 201);
    let bob = h.login_cookie("bob", "another long passphrase");

    let list = h.get("/api/v1/accounts", &alice);
    assert_eq!(list.status, 200);
    let body = body_json(&list);
    let names: Vec<&str> = body["accounts"].as_array().expect("a list").iter().map(|a| a["username"].as_str().expect("name")).collect();
    assert_eq!(names, ["alice", "bob"]);
    for account in body["accounts"].as_array().expect("a list") {
        assert!(Moment::parse(account["created_at"].as_str().expect("text")).is_some());
        assert_eq!(account.as_object().expect("object").len(), 2, "a name and a time, no hash");
    }
    assert!(!list.text().contains("argon2"));

    // Any account may delete another one, and its sessions end.
    let other = h.login_cookie("bob", "another long passphrase");
    let r = h.send(req("DELETE", "/api/v1/accounts/Bob").cookie(&alice));
    assert_eq!(r.status, 204);
    assert_problem(&h.get("/api/v1/session", &bob), 401, Some(Code::AuthRequired));
    assert_problem(&h.get("/api/v1/session", &other), 401, Some(Code::AuthRequired));
    assert_problem(&h.login("bob", "another long passphrase"), 401, Some(Code::AuthInvalidCredentials));

    // The last account stays, and an unknown one is not found.
    assert_problem(&h.send(req("DELETE", "/api/v1/accounts/alice").cookie(&alice)), 409, Some(Code::AccountLast));
    assert_eq!(h.get("/api/v1/session", &alice).status, 200);
    assert_problem(&h.send(req("DELETE", "/api/v1/accounts/carol").cookie(&alice)), 404, Some(Code::AccountNotFound));
    assert_problem(&h.send(req("DELETE", "/api/v1/accounts/not%20a%20name").cookie(&alice)), 404, Some(Code::AccountNotFound));
}

#[test]
fn password_change() {
    let h = start();
    let first = h.setup("alice", PASSWORD);
    let second = h.login_cookie("alice", PASSWORD);
    let change = |cookie: &str, current: &str, new: &str| {
        h.send(req("POST", "/api/v1/session/password").cookie(cookie).json(&json!({"current_password": current, "new_password": new})))
    };

    assert_problem(&change(&first, "wrong current password", "a brand new passphrase"), 401, Some(Code::AuthInvalidCredentials));
    assert_eq!(h.login("alice", PASSWORD).status, 201, "the password is unchanged");
    assert_problem(&change(&first, PASSWORD, "short"), 422, Some(Code::PasswordTooShort));
    assert_eq!(h.login("alice", PASSWORD).status, 201, "the password is unchanged");

    let ok = change(&first, PASSWORD, "a brand new passphrase");
    assert_eq!(ok.status, 204);
    assert_problem(&h.login("alice", PASSWORD), 401, Some(Code::AuthInvalidCredentials));
    assert_eq!(h.login("alice", "a brand new passphrase").status, 201);
    assert_eq!(h.get("/api/v1/session", &first).status, 200, "the session that changed it stays");
    assert_problem(&h.get("/api/v1/session", &second), 401, Some(Code::AuthRequired));

    // The per-username limit: five wrong current passwords, then 429.
    for _ in 0..5 {
        assert_eq!(change(&first, "wrong current password", "yet another passphrase").status, 401);
    }
    let blocked = change(&first, "a brand new passphrase", "yet another passphrase");
    assert_problem(&blocked, 429, Some(Code::AuthRateLimited));
    assert!(blocked.header("retry-after").is_some());
    assert_problem(&h.login("alice", "a brand new passphrase"), 429, Some(Code::AuthRateLimited));
}

#[test]
fn login_rate_limit() {
    let counting = Counting::new();
    let h = start_with(Config::default(), counting.clone());
    h.setup("alice", PASSWORD);

    // Only the TCP peer address counts: a forged `X-Forwarded-For` gives no new address.
    for i in 0..25 {
        let r = h.send(
            req("POST", "/api/v1/session")
                .from("192.0.2.200")
                .header("X-Forwarded-For", &format!("10.9.8.{i}"))
                .json(&json!({"username": format!("probe{i}"), "password": "this is not the password"})),
        );
        assert_eq!(r.status, if i < 20 { 401 } else { 429 }, "attempt {i}");
    }

    let wrong = |name: &str, from: &str| {
        h.send(req("POST", "/api/v1/session").from(from).json(&json!({"username": name, "password": "this is not the password"})))
    };
    let right = |name: &str, from: &str| h.send(req("POST", "/api/v1/session").from(from).json(&json!({"username": name, "password": PASSWORD})));

    for _ in 0..5 {
        assert_eq!(wrong("alice", "192.0.2.1").status, 401);
    }
    let verifies = counting.count();
    let blocked = right("alice", "192.0.2.1");
    assert_problem(&blocked, 429, Some(Code::AuthRateLimited));
    let wait: u64 = blocked.header("retry-after").expect("Retry-After").parse().expect("an integer number of seconds");
    assert!(wait > 0 && wait <= 900, "{wait}");
    assert_eq!(counting.count(), verifies, "a limited attempt checks no password");
    // The username is limited from another address too, and the case does not matter.
    assert_eq!(right("ALICE", "192.0.2.77").status, 429);
    // A little before the end of the window it is still limited, at the end it is not.
    h.clock.set_now(Moment::from_secs(START + 15 * 60 - 1));
    assert_eq!(right("alice", "192.0.2.1").status, 429);
    h.clock.set_now(Moment::from_secs(START + 15 * 60));
    assert_eq!(right("alice", "192.0.2.1").status, 201);

    // A success resets the count of the username.
    for _ in 0..4 {
        assert_eq!(wrong("alice", "192.0.2.2").status, 401);
    }
    assert_eq!(right("alice", "192.0.2.2").status, 201);
    for _ in 0..4 {
        assert_eq!(wrong("alice", "192.0.2.3").status, 401);
    }
    assert_eq!(right("alice", "192.0.2.3").status, 201);

    // From one address, 20 failures over 20 usernames limit the address, not the usernames.
    let later = START + 3600;
    h.clock.set_now(Moment::from_secs(later));
    for i in 0..20 {
        assert_eq!(wrong(&format!("user{i}"), "198.51.100.9").status, 401, "attempt {i}");
    }
    assert_problem(&wrong("user99", "198.51.100.9"), 429, Some(Code::AuthRateLimited));
    assert_problem(&right("alice", "198.51.100.9"), 429, Some(Code::AuthRateLimited));
    assert_eq!(wrong("alice", "198.51.100.10").status, 401, "the same username from another address is still checked");
    assert_eq!(right("alice", "198.51.100.10").status, 201);

    // Setup-token failures count against the address.
    let fresh = start();
    let bad = |n: usize| {
        fresh.send(req("POST", "/api/v1/setup").from("203.0.113.5").json(&json!({"setup_token": format!("{n:043}"), "username": "alice", "password": PASSWORD})))
    };
    for n in 0..20 {
        assert_problem(&bad(n), 403, Some(Code::SetupInvalidToken));
    }
    let blocked = bad(20);
    assert_problem(&blocked, 429, Some(Code::AuthRateLimited));
    assert!(blocked.header("retry-after").is_some());
    // The right token from that address is refused too; from another it works.
    let right_token = json!({"setup_token": fresh.token, "username": "alice", "password": PASSWORD});
    assert_eq!(fresh.send(req("POST", "/api/v1/setup").from("203.0.113.5").json(&right_token)).status, 429);
    assert_eq!(fresh.send(req("POST", "/api/v1/setup").from("203.0.113.6").json(&right_token)).status, 201);
}

#[test]
fn request_checks() {
    let h = start();
    let cookie = h.setup("alice", PASSWORD);
    let good: [(&str, &str, Value); 4] = [
        ("POST", "/api/v1/setup", json!({"setup_token": "x", "username": "bob", "password": PASSWORD})),
        ("POST", "/api/v1/session", json!({"username": "alice", "password": PASSWORD})),
        ("POST", "/api/v1/session/password", json!({"current_password": PASSWORD, "new_password": PASSWORD})),
        ("POST", "/api/v1/accounts", json!({"username": "bob", "password": PASSWORD})),
    ];
    for (method, path, body) in &good {
        let post = |raw: &str| h.send(req(method, path).cookie(&cookie).raw("application/json", raw.as_bytes()));
        let text = body.to_string();
        let first_key = text.split('"').nth(1).expect("a key");
        // Unknown field, duplicate key, trailing data, malformed JSON, not an object, empty.
        let with_extra = text.replacen('{', "{\"extra\":1,", 1);
        let with_duplicate = text.replacen('{', &format!("{{\"{first_key}\":\"again\","), 1);
        for bad in [
            with_extra.as_str(),
            with_duplicate.as_str(),
            &format!("{text} {{}}"),
            &format!("{text}x"),
            "{\"username\":",
            "[]",
            "\"text\"",
            "null",
            "",
        ] {
            assert_problem(&post(bad), 400, Some(Code::RequestMalformed));
        }
        let invalid_utf8 = h.send(req(method, path).cookie(&cookie).raw("application/json", &[b'{', 0xff, b'}']));
        assert_problem(&invalid_utf8, 400, Some(Code::RequestMalformed));

        // Over 16 KiB.
        let padded = format!("{{\"username\":\"{}\"}}", "a".repeat(16 * 1024));
        assert_problem(&post(&padded), 413, Some(Code::RequestTooLarge));
        // Exactly the cap is read (and refused for its content, not its size).
        let at_cap = format!("{{\"username\":\"{}\"}}", "a".repeat(16 * 1024 - 15));
        assert_eq!(at_cap.len(), 16 * 1024);
        assert_problem(&post(&at_cap), 400, Some(Code::RequestMalformed));

        // Content type.
        for content_type in ["text/plain", "application/x-www-form-urlencoded", "application/jsonx", ""] {
            let r = h.send(req(method, path).cookie(&cookie).raw(content_type, text.as_bytes()));
            assert_problem(&r, 415, Some(Code::RequestUnsupportedMediaType));
        }
        let no_type = Request { headers: vec![("Host".to_owned(), HOST.to_owned()), ("Cookie".to_owned(), cookie.clone())], body: text.clone().into_bytes(), ..req(method, path).0 };
        assert_problem(&h.api.handle(&no_type), 415, Some(Code::RequestUnsupportedMediaType));
        // A charset parameter is fine.
        let r = h.send(req(method, path).cookie(&cookie).raw("Application/JSON; charset=utf-8", b"[]"));
        assert_problem(&r, 400, Some(Code::RequestMalformed));
    }

    // Origin, on every state-changing route.
    let state_changing: Vec<(&str, &str, Option<&Value>)> = vec![
        ("POST", "/api/v1/setup", Some(&good[0].2)),
        ("POST", "/api/v1/session", Some(&good[1].2)),
        ("DELETE", "/api/v1/session", None),
        ("POST", "/api/v1/session/password", Some(&good[2].2)),
        ("POST", "/api/v1/accounts", Some(&good[3].2)),
        ("DELETE", "/api/v1/accounts/bob", None),
    ];
    for (method, path, body) in state_changing {
        for origin in ["https://evil.example", "http://portulan.example", "https://portulan.example:8443", "null", "https://portulan.example.evil.example"] {
            let mut r = req(method, path).cookie(&cookie).header("Origin", origin);
            if let Some(body) = body {
                r = r.json(body);
            }
            assert_problem(&h.send(r), 403, Some(Code::RequestForbiddenOrigin));
        }
    }
    // The page's own origin, with or without a port, and no Origin at all, are checked as usual.
    let own = h.send(req("POST", "/api/v1/session").header("Origin", "https://portulan.example").json(&good[1].2));
    assert_eq!(own.status, 201);
    let mut with_port = req("POST", "/api/v1/session").header("Origin", "https://portulan.example:8443").json(&good[1].2);
    with_port.0.headers.retain(|(n, _)| n != "Host");
    with_port.0.headers.push(("Host".to_owned(), "portulan.example:8443".to_owned()));
    assert_eq!(h.send(with_port).status, 201);
    assert_eq!(h.send(req("POST", "/api/v1/session").json(&good[1].2)).status, 201);
    // A GET with a foreign Origin is not state-changing.
    assert_eq!(h.send(req("GET", "/api/v1/session").cookie(&cookie).header("Origin", "https://evil.example")).status, 200);
}

#[test]
fn errors_are_problem_details() {
    let h = start();
    // A sweep of the error answers of the other tests, in one place.
    assert_problem(&h.send(req("GET", "/nowhere")), 404, None);
    assert_problem(&h.send(req("GET", "/api/v1/accounts")), 401, Some(Code::AuthRequired));
    assert_problem(&h.send(req("POST", "/api/v1/setup").raw("text/plain", b"{}")), 415, Some(Code::RequestUnsupportedMediaType));
    assert_problem(&h.send(req("POST", "/api/v1/setup").raw("application/json", b"{")), 400, Some(Code::RequestMalformed));
    assert_problem(&h.send(req("POST", "/api/v1/setup").header("Origin", "https://evil.example")), 403, Some(Code::RequestForbiddenOrigin));
    let wrong = json!({"setup_token": "x", "username": "alice", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&wrong)), 403, Some(Code::SetupInvalidToken));
    let weak = json!({"setup_token": h.token, "username": "alice", "password": "short"});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&weak)), 422, Some(Code::PasswordTooShort));
    let bad_name = json!({"setup_token": h.token, "username": "-alice", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&bad_name)), 422, Some(Code::UsernameInvalid));
    assert_eq!(h.store.account_count().expect("count"), 0, "a refused setup leaves the store empty");
    let cookie = h.setup("alice", PASSWORD);
    let again = json!({"setup_token": h.token, "username": "bob", "password": PASSWORD});
    assert_problem(&h.send(req("POST", "/api/v1/setup").json(&again)), 409, Some(Code::SetupAlreadyDone));
    assert_problem(&h.create_account(&cookie, "alice", PASSWORD), 409, Some(Code::AccountExists));
    assert_problem(&h.create_account(&cookie, "bob", &"x".repeat(300)), 422, Some(Code::PasswordTooLong));
    assert_problem(&h.send(req("DELETE", "/api/v1/accounts/alice").cookie(&cookie)), 409, Some(Code::AccountLast));
    assert_problem(&h.send(req("DELETE", "/api/v1/accounts/zed").cookie(&cookie)), 404, Some(Code::AccountNotFound));
    for _ in 0..5 {
        h.login("alice", "this is not the password");
    }
    let limited = h.login("alice", PASSWORD);
    assert_problem(&limited, 429, Some(Code::AuthRateLimited));
    assert!(limited.header("retry-after").is_some());
    // The Rust list of codes has no duplicate and 15 members.
    let mut names: Vec<&str> = Code::ALL.iter().map(|c| c.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 15);
}

#[test]
fn secrets_never_logged_or_echoed() {
    let sentinel_a = "SENTINEL-first-password-4f9a1c";
    let sentinel_b = "SENTINEL-second-password-77be0d";
    let sentinel_wrong = "SENTINEL-wrong-password-c01d5e";
    let h = start();
    let mut responses = Vec::new();
    let mut tokens = Vec::new();
    let mut note = |r: Response| {
        if let Some(c) = r.header("set-cookie") {
            let token = token_of(c.split(';').next().expect("pair"));
            if !token.is_empty() {
                tokens.push(token);
            }
        }
        responses.push(r);
    };

    let setup_body = json!({"setup_token": h.token, "username": "alice", "password": sentinel_a});
    let r = h.send(req("POST", "/api/v1/setup").json(&setup_body));
    assert_eq!(r.status, 201);
    let cookie = cookie_pair(&r);
    note(r);
    let r = h.login("alice", sentinel_a);
    assert_eq!(r.status, 201);
    let other = cookie_pair(&r);
    note(r);
    for _ in 0..5 {
        let r = h.login("alice", sentinel_wrong);
        assert_eq!(r.status, 401);
        note(r);
    }
    let r = h.login("alice", sentinel_a);
    assert_eq!(r.status, 429);
    note(r);
    h.clock.set_now(Moment::from_secs(START + 16 * 60));
    let change = json!({"current_password": sentinel_a, "new_password": sentinel_b});
    let r = h.send(req("POST", "/api/v1/session/password").cookie(&cookie).json(&change));
    assert_eq!(r.status, 204);
    note(r);
    let r = h.send(req("POST", "/api/v1/session/password").cookie(&cookie).json(&json!({"current_password": sentinel_wrong, "new_password": sentinel_a})));
    assert_eq!(r.status, 401);
    note(r);
    let r = h.send(req("DELETE", "/api/v1/session").cookie(&cookie));
    assert_eq!(r.status, 204);
    note(r);
    let r = h.get("/api/v1/session", &other);
    assert_eq!(r.status, 401);
    note(r);

    assert!(tokens.len() >= 2);
    let secrets = [sentinel_a, sentinel_b, sentinel_wrong];
    let dump = h.store.dump();
    for body in responses.iter().map(|r| r.text()).chain([dump, h.startup.clone()]) {
        for secret in secrets.iter().copied().chain(tokens.iter().map(String::as_str)) {
            assert!(!body.contains(secret), "{secret} leaked into {body}");
        }
    }
    // The startup log holds the setup token and nothing else.
    assert_eq!(h.startup, format!("setup token: {}\n", h.token));
    assert!(!h.store.dump().contains(&h.token));
}

#[test]
fn mounted_handler_requires_session() {
    type Call = (String, String, Vec<u8>, String);
    let seen: Arc<Mutex<Vec<Call>>> = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::new(MemoryStore::new());
    let clock = VirtualClock::new(Moment::from_secs(START));
    let mut log = Vec::new();
    let mut api = Api::start(store, clock, Arc::new(cheap()), Config::default(), &mut log).expect("start");
    let recorder = Arc::clone(&seen);
    api.mount("/api/v1/example/", move |method, path, body, username| {
        recorder.lock().expect("lock").push((method.to_owned(), path.to_owned(), body.to_vec(), username.to_owned()));
        HandlerResponse { status: 418, content_type: "text/x-test".to_owned(), body: b"teapot".to_vec() }
    })
    .expect("mount");
    assert!(api.mount("/elsewhere/", |_, _, _, _| unreachable!()).is_err());
    assert!(api.mount("/api/v1/accounts/", |_, _, _, _| unreachable!()).is_err());
    let token = String::from_utf8(log).expect("utf-8").strip_prefix("setup token: ").expect("token").trim_end().to_owned();

    let send = |r: R| api.handle(&r.0);
    let setup = send(req("POST", "/api/v1/setup").json(&json!({"setup_token": token, "username": "alice", "password": PASSWORD})));
    assert_eq!(setup.status, 201);
    let cookie = cookie_pair(&setup);

    // No cookie: refused, and the handler is not called.
    assert_problem(&send(req("GET", "/api/v1/example/x")), 401, Some(Code::AuthRequired));
    assert_problem(&send(req("POST", "/api/v1/example/x").json(&json!({}))), 401, Some(Code::AuthRequired));
    assert!(seen.lock().expect("lock").is_empty());

    // A session: the answer is the handler's, unchanged.
    let r = send(req("GET", "/api/v1/example/x").cookie(&cookie));
    assert_eq!((r.status, r.header("content-type"), r.body.as_slice()), (418, Some("text/x-test"), &b"teapot"[..]));
    let r = send(req("POST", "/api/v1/example/y/z").cookie(&cookie).raw("application/json", br#"{"a":1}"#));
    assert_eq!(r.status, 418);
    {
        let calls = seen.lock().expect("lock");
        assert_eq!(calls[0], ("GET".to_owned(), "/api/v1/example/x".to_owned(), Vec::new(), "alice".to_owned()));
        assert_eq!(calls[1], ("POST".to_owned(), "/api/v1/example/y/z".to_owned(), br#"{"a":1}"#.to_vec(), "alice".to_owned()));
    }

    // The request checks come first, and the handler is not called.
    let before = seen.lock().expect("lock").len();
    let foreign = send(req("POST", "/api/v1/example/x").cookie(&cookie).header("Origin", "https://evil.example").json(&json!({})));
    assert_problem(&foreign, 403, Some(Code::RequestForbiddenOrigin));
    let big = vec![b' '; 16 * 1024 + 1];
    assert_problem(&send(req("POST", "/api/v1/example/x").cookie(&cookie).raw("application/json", &big)), 413, Some(Code::RequestTooLarge));
    assert_problem(&send(req("POST", "/api/v1/example/x").cookie(&cookie).raw("text/plain", b"hello")), 415, Some(Code::RequestUnsupportedMediaType));
    assert_problem(&send(req("DELETE", "/api/v1/example/x").cookie(&cookie).header("Origin", "https://evil.example")), 403, Some(Code::RequestForbiddenOrigin));
    assert_eq!(seen.lock().expect("lock").len(), before);

    // A path that no route and no mounted prefix matches.
    assert_problem(&send(req("GET", "/api/v1/unmounted/x").cookie(&cookie)), 404, None);
    assert_problem(&send(req("GET", "/api/v1/unmounted/x")), 401, Some(Code::AuthRequired));
    assert_problem(&send(req("GET", "/api/v1/example").cookie(&cookie)), 404, None);
}
