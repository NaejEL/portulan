//! The account store: an interface with an in-memory implementation (here) and a
//! PostgreSQL one (`pg`). Raw passwords and raw session tokens are never stored: an
//! account keeps a PHC string, a session keeps the hash of its token.

use crate::clock::Moment;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Mutex, MutexGuard};

/// A store call failed. The text is for the operator's log, never for a response.
#[derive(Debug)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl From<postgres::Error> for StoreError {
    fn from(e: postgres::Error) -> StoreError {
        match e.as_db_error() {
            Some(db) => StoreError(format!("database error: {}", db.message())),
            None => StoreError(format!("database error: {e}")),
        }
    }
}

/// An account: a username, a PHC string and the creation time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountRecord {
    pub username: String,
    pub password_hash: String,
    pub created_at: Moment,
}

/// A session, kept under the hash of its token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    pub token_hash: String,
    pub username: String,
    pub created_at: Moment,
    pub last_used_at: Moment,
}

/// The result of creating an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateOutcome {
    Created,
    /// The username is taken.
    Exists,
}

/// The result of deleting an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteOutcome {
    Deleted,
    NotFound,
    /// The account is the only one left.
    Last,
}

/// Where accounts and sessions live. Every method is one atomic step.
pub trait AccountStore: Send + Sync {
    /// The number of accounts.
    fn account_count(&self) -> Result<usize, StoreError>;

    /// Creates the account unless the username is taken.
    fn create_account(&self, record: &AccountRecord) -> Result<CreateOutcome, StoreError>;

    /// Creates the account only if the store holds none: `false` when one exists. This is
    /// the step that makes first-run setup happen once, even under concurrent requests.
    fn create_first_account(&self, record: &AccountRecord) -> Result<bool, StoreError>;

    /// One account.
    fn account(&self, username: &str) -> Result<Option<AccountRecord>, StoreError>;

    /// Every account, ordered by username.
    fn accounts(&self) -> Result<Vec<AccountRecord>, StoreError>;

    /// Deletes an account and every session of it. The last account is kept.
    fn delete_account(&self, username: &str) -> Result<DeleteOutcome, StoreError>;

    /// Replaces the PHC string of an account: `false` when there is no such account.
    fn set_password_hash(&self, username: &str, hash: &str) -> Result<bool, StoreError>;

    /// Stores a session.
    fn create_session(&self, record: &SessionRecord) -> Result<(), StoreError>;

    /// One session, by the hash of its token.
    fn session(&self, token_hash: &str) -> Result<Option<SessionRecord>, StoreError>;

    /// Sets the time of last use of a session.
    fn touch_session(&self, token_hash: &str, now: Moment) -> Result<(), StoreError>;

    /// Ends a session.
    fn delete_session(&self, token_hash: &str) -> Result<(), StoreError>;

    /// Ends every session of an account except the one whose token hash is `keep`.
    fn delete_sessions_of(&self, username: &str, keep: Option<&str>) -> Result<(), StoreError>;
}

#[derive(Default)]
struct Inner {
    accounts: BTreeMap<String, AccountRecord>,
    sessions: HashMap<String, SessionRecord>,
}

/// The in-memory store: what the tests use. Nothing survives the process.
#[derive(Default)]
pub struct MemoryStore {
    inner: Mutex<Inner>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The whole store as JSON text, for a test that looks for a secret in it.
    pub fn dump(&self) -> String {
        let inner = self.lock();
        let accounts: Vec<_> = inner
            .accounts
            .values()
            .map(|a| serde_json::json!({"username": a.username, "password_hash": a.password_hash, "created_at": a.created_at.millis()}))
            .collect();
        let mut sessions: Vec<_> = inner
            .sessions
            .values()
            .map(|s| {
                serde_json::json!({"token_hash": s.token_hash, "username": s.username,
                    "created_at": s.created_at.millis(), "last_used_at": s.last_used_at.millis()})
            })
            .collect();
        sessions.sort_by_key(|s| s.to_string());
        serde_json::json!({"accounts": accounts, "sessions": sessions}).to_string()
    }
}

impl AccountStore for MemoryStore {
    fn account_count(&self) -> Result<usize, StoreError> {
        Ok(self.lock().accounts.len())
    }

    fn create_account(&self, record: &AccountRecord) -> Result<CreateOutcome, StoreError> {
        let mut inner = self.lock();
        if inner.accounts.contains_key(&record.username) {
            return Ok(CreateOutcome::Exists);
        }
        inner.accounts.insert(record.username.clone(), record.clone());
        Ok(CreateOutcome::Created)
    }

    fn create_first_account(&self, record: &AccountRecord) -> Result<bool, StoreError> {
        let mut inner = self.lock();
        if !inner.accounts.is_empty() {
            return Ok(false);
        }
        inner.accounts.insert(record.username.clone(), record.clone());
        Ok(true)
    }

    fn account(&self, username: &str) -> Result<Option<AccountRecord>, StoreError> {
        Ok(self.lock().accounts.get(username).cloned())
    }

    fn accounts(&self) -> Result<Vec<AccountRecord>, StoreError> {
        Ok(self.lock().accounts.values().cloned().collect())
    }

    fn delete_account(&self, username: &str) -> Result<DeleteOutcome, StoreError> {
        let mut inner = self.lock();
        if !inner.accounts.contains_key(username) {
            return Ok(DeleteOutcome::NotFound);
        }
        if inner.accounts.len() <= 1 {
            return Ok(DeleteOutcome::Last);
        }
        inner.accounts.remove(username);
        inner.sessions.retain(|_, s| s.username != username);
        Ok(DeleteOutcome::Deleted)
    }

    fn set_password_hash(&self, username: &str, hash: &str) -> Result<bool, StoreError> {
        match self.lock().accounts.get_mut(username) {
            Some(account) => {
                account.password_hash = hash.to_owned();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn create_session(&self, record: &SessionRecord) -> Result<(), StoreError> {
        self.lock().sessions.insert(record.token_hash.clone(), record.clone());
        Ok(())
    }

    fn session(&self, token_hash: &str) -> Result<Option<SessionRecord>, StoreError> {
        Ok(self.lock().sessions.get(token_hash).cloned())
    }

    fn touch_session(&self, token_hash: &str, now: Moment) -> Result<(), StoreError> {
        if let Some(session) = self.lock().sessions.get_mut(token_hash) {
            session.last_used_at = now;
        }
        Ok(())
    }

    fn delete_session(&self, token_hash: &str) -> Result<(), StoreError> {
        self.lock().sessions.remove(token_hash);
        Ok(())
    }

    fn delete_sessions_of(&self, username: &str, keep: Option<&str>) -> Result<(), StoreError> {
        self.lock().sessions.retain(|hash, s| s.username != username || keep == Some(hash.as_str()));
        Ok(())
    }
}
