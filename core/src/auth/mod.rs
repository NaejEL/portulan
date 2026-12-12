//! Portulan's own login: local accounts, password hashing, sessions and the rate limiter
//! (ADR 0029). The HTTP routes that use them are in `crate::http`.
//!
//! Words are borrowed from standards, not their machinery (ADR 0010): `username` (RFC 8265),
//! session cookie (RFC 6265), Argon2id (RFC 9106).

pub mod codes;
pub mod hash;
pub mod limiter;
pub mod pg;
pub mod rules;
pub mod store;
pub mod token;

pub use codes::Code;
pub use hash::{Argon2idHasher, BoundedHasher, Hasher};
pub use limiter::{MAX_TRACKED_KEYS, RateLimiter};
pub use pg::PgAccountStore;
pub use rules::{check_password, normalize_username};
pub use store::{AccountRecord, AccountStore, CreateOutcome, DeleteOutcome, MemoryStore, SessionRecord, StoreError};

/// Idle timeout of a session: it ends when it was not used for this long.
pub const IDLE_TIMEOUT_SECS: i64 = 24 * 60 * 60;

/// Absolute lifetime of a session, counted from the login.
pub const ABSOLUTE_LIFETIME_SECS: i64 = 30 * 24 * 60 * 60;
