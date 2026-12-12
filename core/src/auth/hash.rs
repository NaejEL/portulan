//! Password hashing: Argon2id with fixed parameters and a random salt (Q4, RFC 9106).

use super::store::StoreError;
use argon2::{Algorithm, Argon2, Params, PasswordHash, PasswordHasher as _, PasswordVerifier as _, Version};
use std::sync::{Condvar, Mutex};

/// Memory of one hash, in KiB (64 MiB).
pub const MEMORY_KIB: u32 = 65_536;
/// Passes over the memory.
pub const PASSES: u32 = 3;
/// Degree of parallelism.
pub const LANES: u32 = 4;

/// The start of every hash this core writes by default.
pub const DEFAULT_PREFIX: &str = "$argon2id$v=19$m=65536,t=3,p=4$";

/// Hashes passwords and checks them. The server is given one, so a test can count calls.
pub trait Hasher: Send + Sync {
    /// A PHC string for the password, with a new random salt.
    fn hash(&self, password: &str) -> Result<String, StoreError>;

    /// Whether the password matches the PHC string. A string that cannot be read is a
    /// mismatch.
    fn verify(&self, password: &str, hash: &str) -> bool;
}

/// Argon2id, with the parameters written in each PHC string, so a later change of the
/// parameters needs no migration.
pub struct Argon2idHasher {
    params: Params,
}

impl Argon2idHasher {
    /// The default parameters: m=65536 KiB, t=3, p=4.
    pub fn new() -> Argon2idHasher {
        Argon2idHasher::with_costs(MEMORY_KIB, PASSES, LANES).unwrap_or_else(|_| unreachable!("the default costs are valid"))
    }

    /// Other costs, for a host or a test that cannot afford the default.
    pub fn with_costs(memory_kib: u32, passes: u32, lanes: u32) -> Result<Argon2idHasher, StoreError> {
        let params = Params::new(memory_kib, passes, lanes, None).map_err(|e| StoreError(format!("bad Argon2 parameters: {e}")))?;
        Ok(Argon2idHasher { params })
    }
}

impl Default for Argon2idHasher {
    fn default() -> Argon2idHasher {
        Argon2idHasher::new()
    }
}

/// A hasher that lets at most `limit` hashes or checks run at once; the others wait. One
/// hash needs 64 MiB, so a burst of logins must not run all at the same time.
pub struct BoundedHasher<H> {
    inner: H,
    running: Mutex<usize>,
    freed: Condvar,
    limit: usize,
}

/// Gives the slot back when the work ends, even if it panics.
struct Slot<'a>(&'a Mutex<usize>, &'a Condvar);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut running = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *running -= 1;
        self.1.notify_one();
    }
}

impl<H> BoundedHasher<H> {
    /// At most `limit` (at least 1) concurrent calls.
    pub fn new(inner: H, limit: usize) -> BoundedHasher<H> {
        BoundedHasher { inner, running: Mutex::new(0), freed: Condvar::new(), limit: limit.max(1) }
    }

    /// The limit from the host: its available parallelism, at most 4.
    pub fn default_limit() -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get()).min(4)
    }

    fn enter(&self) -> Slot<'_> {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        while *running >= self.limit {
            running = self.freed.wait(running).unwrap_or_else(|e| e.into_inner());
        }
        *running += 1;
        Slot(&self.running, &self.freed)
    }
}

impl<H: Hasher> Hasher for BoundedHasher<H> {
    fn hash(&self, password: &str) -> Result<String, StoreError> {
        let _slot = self.enter();
        self.inner.hash(password)
    }

    fn verify(&self, password: &str, hash: &str) -> bool {
        let _slot = self.enter();
        self.inner.verify(password, hash)
    }
}

impl Hasher for Argon2idHasher {
    fn hash(&self, password: &str) -> Result<String, StoreError> {
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, self.params.clone());
        argon.hash_password(password.as_bytes()).map(|h| h.to_string()).map_err(|e| StoreError(format!("hashing failed: {e}")))
    }

    fn verify(&self, password: &str, hash: &str) -> bool {
        match PasswordHash::new(hash) {
            Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
            Err(_) => false,
        }
    }
}
