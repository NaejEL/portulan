//! The PostgreSQL account store, against the throwaway test server of the storage tests
//! (SPEC-login-and-local-accounts, scope item 1). It runs the same contract as the in-memory
//! store.

#[path = "storage/server.rs"]
#[allow(dead_code)]
mod server;

use portulan_core::auth::{
    AccountRecord, AccountStore, Argon2idHasher, CreateOutcome, DeleteOutcome, MemoryStore, PgAccountStore, SessionRecord,
};
use portulan_core::clock::{Moment, VirtualClock};
use portulan_core::http::{Api, Config, Request};
use postgres::{Client, NoTls};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn schema() -> String {
    format!("auth{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst))
}

fn open(schema: &str) -> PgAccountStore {
    PgAccountStore::open_in_schema(&server::connection(), schema).expect("open the account store on the test server")
}

fn account(name: &str, at: i64) -> AccountRecord {
    AccountRecord { username: name.to_owned(), password_hash: format!("$argon2id$v=19$m=8,t=1,p=1$c2FsdHNhbHQ$aGFzaA{name}"), created_at: Moment::from_millis(at) }
}

fn session(hash: &str, user: &str, at: i64) -> SessionRecord {
    SessionRecord { token_hash: hash.to_owned(), username: user.to_owned(), created_at: Moment::from_millis(at), last_used_at: Moment::from_millis(at) }
}

/// What every store must do.
fn contract(store: &dyn AccountStore) {
    assert_eq!(store.account_count().expect("count"), 0);
    assert!(store.create_first_account(&account("alice", 10)).expect("first"));
    assert!(!store.create_first_account(&account("bob", 11)).expect("first again"));
    assert_eq!(store.create_account(&account("bob", 12)).expect("create"), CreateOutcome::Created);
    assert_eq!(store.create_account(&account("bob", 13)).expect("create"), CreateOutcome::Exists);
    assert_eq!(store.create_account(&account("carol", 14)).expect("create"), CreateOutcome::Created);

    let all = store.accounts().expect("list");
    assert_eq!(all.iter().map(|a| a.username.as_str()).collect::<Vec<_>>(), ["alice", "bob", "carol"]);
    assert_eq!(store.account("bob").expect("read"), Some(account("bob", 12)));
    assert_eq!(store.account("nobody").expect("read"), None);

    assert!(store.set_password_hash("bob", "new-hash").expect("set"));
    assert!(!store.set_password_hash("nobody", "x").expect("set"));
    assert_eq!(store.account("bob").expect("read").expect("bob").password_hash, "new-hash");

    store.create_session(&session("h1", "bob", 100)).expect("session");
    store.create_session(&session("h2", "bob", 100)).expect("session");
    store.create_session(&session("h3", "carol", 100)).expect("session");
    store.touch_session("h1", Moment::from_millis(500)).expect("touch");
    assert_eq!(store.session("h1").expect("read").expect("h1").last_used_at, Moment::from_millis(500));
    assert_eq!(store.session("h1").expect("read").expect("h1").created_at, Moment::from_millis(100));
    assert_eq!(store.session("unknown").expect("read"), None);

    store.delete_sessions_of("bob", Some("h1")).expect("delete");
    assert!(store.session("h1").expect("read").is_some());
    assert!(store.session("h2").expect("read").is_none());
    assert!(store.session("h3").expect("read").is_some());
    store.delete_session("h1").expect("delete");
    assert!(store.session("h1").expect("read").is_none());

    // Deleting an account ends its sessions.
    store.create_session(&session("h4", "bob", 100)).expect("session");
    assert_eq!(store.delete_account("bob").expect("delete"), DeleteOutcome::Deleted);
    assert!(store.session("h4").expect("read").is_none());
    assert_eq!(store.delete_account("bob").expect("delete"), DeleteOutcome::NotFound);
    assert_eq!(store.delete_account("alice").expect("delete"), DeleteOutcome::Deleted);
    assert_eq!(store.delete_account("carol").expect("delete"), DeleteOutcome::Last);
    assert_eq!(store.account_count().expect("count"), 1);
    assert!(store.session("h3").expect("read").is_some());
}

#[test]
fn memory_store_contract() {
    contract(&MemoryStore::new());
}

#[test]
fn postgres_store_contract() {
    contract(&open(&schema()));
}

#[test]
fn postgres_first_account_race() {
    let name = schema();
    let first = Arc::new(open(&name));
    let second = Arc::new(open(&name));
    let workers: Vec<_> = [("alice", first), ("bob", second)]
        .into_iter()
        .map(|(user, store)| std::thread::spawn(move || store.create_first_account(&account(user, 1)).expect("first")))
        .collect();
    let wins = workers.into_iter().map(|w| w.join().expect("join")).filter(|won| *won).count();
    assert_eq!(wins, 1);
    assert_eq!(open(&name).account_count().expect("count"), 1);
}

#[test]
fn postgres_accounts_survive_a_restart() {
    let name = schema();
    let clock = VirtualClock::new(Moment::from_secs(1_800_000_000));
    let hasher = Arc::new(Argon2idHasher::with_costs(8, 1, 1).expect("costs"));
    let mut log = Vec::new();
    let api = Api::start(Arc::new(open(&name)), clock.clone(), hasher.clone(), Config::default(), &mut log).expect("start");
    let token = String::from_utf8(log).expect("utf-8").strip_prefix("setup token: ").expect("a token").trim_end().to_owned();
    let post = |path: &str, body: String| {
        Request {
            method: "POST".to_owned(),
            path: path.to_owned(),
            headers: vec![("Host".to_owned(), "portulan.example".to_owned()), ("Content-Type".to_owned(), "application/json".to_owned())],
            body: body.into_bytes(),
            remote: "192.0.2.1".to_owned(),
        }
    };
    let setup = api.handle(&post("/api/v1/setup", format!(r#"{{"setup_token":"{token}","username":"alice","password":"a long enough passphrase"}}"#)));
    assert_eq!(setup.status, 201, "{}", setup.text());
    let cookie = setup.header("set-cookie").expect("cookie").split(';').next().expect("pair").to_owned();
    let raw_token = cookie.split_once('=').expect("pair").1.to_owned();

    // The database holds a hash of the token, never the token or the password.
    let mut raw = Client::connect(&server::connection(), NoTls).expect("connect");
    let rows = raw.query(&format!("SELECT token_hash FROM \"{name}\".auth_sessions"), &[]).expect("sessions");
    assert_eq!(rows.len(), 1);
    let stored: String = rows[0].get(0);
    assert_ne!(stored, raw_token);
    assert_eq!(stored.len(), 64);
    let hash: String = raw.query_one(&format!("SELECT password_hash FROM \"{name}\".auth_accounts"), &[]).expect("account").get(0);
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains("a long enough passphrase"));

    // A new process on the same database: no setup token, the account and the session remain.
    let mut log = Vec::new();
    let restarted = Api::start(Arc::new(open(&name)), clock, hasher, Config::default(), &mut log).expect("restart");
    assert!(log.is_empty(), "a restart prints no setup token");
    let me = restarted.handle(&Request {
        method: "GET".to_owned(),
        path: "/api/v1/session".to_owned(),
        headers: vec![("Host".to_owned(), "portulan.example".to_owned()), ("Cookie".to_owned(), cookie)],
        body: Vec::new(),
        remote: "192.0.2.1".to_owned(),
    });
    assert_eq!(me.status, 200, "{}", me.text());
    let login = restarted.handle(&post("/api/v1/session", r#"{"username":"alice","password":"a long enough passphrase"}"#.to_owned()));
    assert_eq!(login.status, 201);
}
