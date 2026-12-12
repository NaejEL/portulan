//! The PostgreSQL account store (ADR 0013). Its two tables, `auth_accounts` and
//! `auth_sessions`, are created here with `CREATE TABLE IF NOT EXISTS` in the schema it is
//! opened in, so they sit beside the core's other tables without joining its numbered
//! migrations. Times are milliseconds since 1970-01-01T00:00:00Z.

use super::store::{AccountRecord, AccountStore, CreateOutcome, DeleteOutcome, SessionRecord, StoreError};
use crate::clock::Moment;
use postgres::{Client, NoTls};
use std::sync::{Mutex, MutexGuard};

/// The schema used when none is named, the same as the core's other store.
pub const DEFAULT_SCHEMA: &str = "portulan";

const TABLES: &str = "\
CREATE TABLE IF NOT EXISTS auth_accounts (
    username      TEXT   PRIMARY KEY,
    password_hash TEXT   NOT NULL,
    created_at    BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS auth_sessions (
    token_hash   TEXT   PRIMARY KEY,
    username     TEXT   NOT NULL REFERENCES auth_accounts (username) on delete cascade,
    created_at   BIGINT NOT NULL,
    last_used_at BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS auth_sessions_username ON auth_sessions (username);";

fn valid_schema(name: &str) -> bool {
    let mut bytes = name.bytes();
    !name.is_empty()
        && name.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

/// Accounts and sessions in PostgreSQL.
pub struct PgAccountStore {
    client: Mutex<Client>,
}

impl PgAccountStore {
    /// Opens the store in the default schema.
    pub fn open(connection: &str) -> Result<PgAccountStore, StoreError> {
        PgAccountStore::open_in_schema(connection, DEFAULT_SCHEMA)
    }

    /// Opens the store in a named schema, which it creates when missing.
    pub fn open_in_schema(connection: &str, schema: &str) -> Result<PgAccountStore, StoreError> {
        if !valid_schema(schema) {
            return Err(StoreError("the schema name must match [a-z_][a-z0-9_]*".to_owned()));
        }
        let mut client = Client::connect(connection, NoTls)?;
        client.batch_execute(&format!("CREATE SCHEMA IF NOT EXISTS \"{schema}\"; SET search_path TO \"{schema}\";"))?;
        client.batch_execute(TABLES)?;
        Ok(PgAccountStore { client: Mutex::new(client) })
    }

    fn client(&self) -> MutexGuard<'_, Client> {
        self.client.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn record(row: &postgres::Row) -> AccountRecord {
    AccountRecord {
        username: row.get(0),
        password_hash: row.get(1),
        created_at: Moment::from_millis(row.get(2)),
    }
}

impl AccountStore for PgAccountStore {
    fn account_count(&self) -> Result<usize, StoreError> {
        let n: i64 = self.client().query_one("SELECT count(*) FROM auth_accounts", &[])?.get(0);
        Ok(usize::try_from(n).unwrap_or(0))
    }

    fn create_account(&self, a: &AccountRecord) -> Result<CreateOutcome, StoreError> {
        let n = self.client().execute(
            "INSERT INTO auth_accounts (username, password_hash, created_at) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            &[&a.username, &a.password_hash, &a.created_at.millis()],
        )?;
        Ok(if n == 1 { CreateOutcome::Created } else { CreateOutcome::Exists })
    }

    fn create_first_account(&self, a: &AccountRecord) -> Result<bool, StoreError> {
        let mut client = self.client();
        let mut tx = client.transaction()?;
        tx.batch_execute("LOCK TABLE auth_accounts IN EXCLUSIVE MODE")?;
        let n: i64 = tx.query_one("SELECT count(*) FROM auth_accounts", &[])?.get(0);
        if n > 0 {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO auth_accounts (username, password_hash, created_at) VALUES ($1, $2, $3)",
            &[&a.username, &a.password_hash, &a.created_at.millis()],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn account(&self, username: &str) -> Result<Option<AccountRecord>, StoreError> {
        let row = self
            .client()
            .query_opt("SELECT username, password_hash, created_at FROM auth_accounts WHERE username = $1", &[&username])?;
        Ok(row.as_ref().map(record))
    }

    fn accounts(&self) -> Result<Vec<AccountRecord>, StoreError> {
        let rows = self.client().query("SELECT username, password_hash, created_at FROM auth_accounts ORDER BY username", &[])?;
        Ok(rows.iter().map(record).collect())
    }

    fn delete_account(&self, username: &str) -> Result<DeleteOutcome, StoreError> {
        let mut client = self.client();
        let mut tx = client.transaction()?;
        tx.batch_execute("LOCK TABLE auth_accounts IN EXCLUSIVE MODE")?;
        if tx.query_opt("SELECT 1 FROM auth_accounts WHERE username = $1", &[&username])?.is_none() {
            return Ok(DeleteOutcome::NotFound);
        }
        let n: i64 = tx.query_one("SELECT count(*) FROM auth_accounts", &[])?.get(0);
        if n <= 1 {
            return Ok(DeleteOutcome::Last);
        }
        tx.execute("delete from auth_accounts WHERE username = $1", &[&username])?;
        tx.commit()?;
        Ok(DeleteOutcome::Deleted)
    }

    fn set_password_hash(&self, username: &str, hash: &str) -> Result<bool, StoreError> {
        let n = self.client().execute("UPDATE auth_accounts SET password_hash = $2 WHERE username = $1", &[&username, &hash])?;
        Ok(n == 1)
    }

    fn create_session(&self, s: &SessionRecord) -> Result<(), StoreError> {
        self.client().execute(
            "INSERT INTO auth_sessions (token_hash, username, created_at, last_used_at) VALUES ($1, $2, $3, $4)",
            &[&s.token_hash, &s.username, &s.created_at.millis(), &s.last_used_at.millis()],
        )?;
        Ok(())
    }

    fn session(&self, token_hash: &str) -> Result<Option<SessionRecord>, StoreError> {
        let row = self.client().query_opt(
            "SELECT token_hash, username, created_at, last_used_at FROM auth_sessions WHERE token_hash = $1",
            &[&token_hash],
        )?;
        Ok(row.map(|r| SessionRecord {
            token_hash: r.get(0),
            username: r.get(1),
            created_at: Moment::from_millis(r.get(2)),
            last_used_at: Moment::from_millis(r.get(3)),
        }))
    }

    fn touch_session(&self, token_hash: &str, now: Moment) -> Result<(), StoreError> {
        self.client().execute("UPDATE auth_sessions SET last_used_at = $2 WHERE token_hash = $1", &[&token_hash, &now.millis()])?;
        Ok(())
    }

    fn delete_session(&self, token_hash: &str) -> Result<(), StoreError> {
        self.client().execute("delete from auth_sessions WHERE token_hash = $1", &[&token_hash])?;
        Ok(())
    }

    fn delete_sessions_of(&self, username: &str, keep: Option<&str>) -> Result<(), StoreError> {
        let keep = keep.unwrap_or("");
        self.client().execute("delete from auth_sessions WHERE username = $1 AND token_hash <> $2", &[&username, &keep])?;
        Ok(())
    }
}
