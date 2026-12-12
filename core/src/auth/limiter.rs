//! Rate limiting of login and setup attempts (Q12, Q13): failures are counted per username
//! and per remote address over a sliding window. A limit that is reached answers `429`
//! with `Retry-After`; there is no permanent lockout. The memory is bounded: past
//! [`MAX_TRACKED_KEYS`] keys, the oldest key is dropped first.

use crate::clock::Moment;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

/// Failures allowed per username in the window.
pub const USER_LIMIT: usize = 5;
/// Failures allowed per remote address in the window.
pub const ADDRESS_LIMIT: usize = 20;
/// The sliding window, in milliseconds (15 minutes).
pub const WINDOW_MS: i64 = 15 * 60 * 1000;
/// The most keys the limiter tracks.
pub const MAX_TRACKED_KEYS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    User(String),
    Address(String),
}

struct Entry {
    /// Order of creation: the smallest is the oldest key.
    order: u64,
    failures: VecDeque<i64>,
}

#[derive(Default)]
struct Inner {
    entries: HashMap<Key, Entry>,
    by_order: BTreeMap<u64, Key>,
    next_order: u64,
}

impl Inner {
    /// Forgets the failures that left the window, and the key when none is left.
    fn prune(&mut self, key: &Key, now: i64) {
        let Some(entry) = self.entries.get_mut(key) else { return };
        while entry.failures.front().is_some_and(|t| now - t >= WINDOW_MS) {
            entry.failures.pop_front();
        }
        if entry.failures.is_empty() {
            let order = entry.order;
            self.entries.remove(key);
            self.by_order.remove(&order);
        }
    }

    /// Seconds to wait, when the key has reached its limit.
    fn blocked(&mut self, key: &Key, limit: usize, now: i64) -> Option<u64> {
        self.prune(key, now);
        let entry = self.entries.get(key)?;
        if entry.failures.len() < limit {
            return None;
        }
        let oldest = *entry.failures.front()?;
        let wait_ms = (oldest + WINDOW_MS - now).max(1);
        Some(u64::try_from((wait_ms + 999) / 1000).unwrap_or(1).max(1))
    }

    fn record(&mut self, key: Key, now: i64) {
        if !self.entries.contains_key(&key) {
            while self.entries.len() >= MAX_TRACKED_KEYS {
                let Some((_, oldest)) = self.by_order.pop_first() else { break };
                self.entries.remove(&oldest);
            }
            let order = self.next_order;
            self.next_order += 1;
            self.by_order.insert(order, key.clone());
            self.entries.insert(key.clone(), Entry { order, failures: VecDeque::new() });
        }
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.failures.push_back(now);
        }
    }

    fn forget(&mut self, key: &Key) {
        if let Some(entry) = self.entries.remove(key) {
            self.by_order.remove(&entry.order);
        }
    }
}

/// The limiter, shared by every request.
#[derive(Default)]
pub struct RateLimiter {
    inner: Mutex<Inner>,
}

impl RateLimiter {
    /// An empty limiter.
    pub fn new() -> RateLimiter {
        RateLimiter::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The seconds to wait before another attempt, when the username (if any) or the
    /// address has reached its limit.
    pub fn retry_after(&self, username: Option<&str>, address: &str, now: Moment) -> Option<u64> {
        let now = now.millis();
        let mut inner = self.lock();
        let by_user = username.and_then(|u| inner.blocked(&Key::User(u.to_owned()), USER_LIMIT, now));
        let by_address = inner.blocked(&Key::Address(address.to_owned()), ADDRESS_LIMIT, now);
        by_user.into_iter().chain(by_address).max()
    }

    /// Counts one failure against the username (if any) and the address.
    pub fn record_failure(&self, username: Option<&str>, address: &str, now: Moment) {
        let now = now.millis();
        let mut inner = self.lock();
        if let Some(u) = username {
            inner.record(Key::User(u.to_owned()), now);
        }
        inner.record(Key::Address(address.to_owned()), now);
    }

    /// A success resets the count of the username.
    pub fn record_success(&self, username: &str) {
        self.lock().forget(&Key::User(username.to_owned()));
    }

    /// The number of keys tracked now.
    pub fn tracked_keys(&self) -> usize {
        self.lock().entries.len()
    }
}
