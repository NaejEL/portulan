//! The rate limiter's memory (SPEC-login-and-local-accounts, AC15).

use portulan_core::auth::{MAX_TRACKED_KEYS, RateLimiter};
use portulan_core::clock::Moment;

#[test]
fn rate_limiter_memory_bounded() {
    let limiter = RateLimiter::new();
    let now = Moment::from_secs(1_800_000_000);
    for i in 0..100_000 {
        limiter.record_failure(Some(&format!("user{i}")), &format!("10.{}.{}.{}", i / 65_536 % 256, i / 256 % 256, i % 256), now);
        assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
    }
    assert_eq!(limiter.tracked_keys(), MAX_TRACKED_KEYS);
    assert_eq!(MAX_TRACKED_KEYS, 10_000);
}

#[test]
fn rate_limiter_drops_the_oldest_key_first() {
    let limiter = RateLimiter::new();
    let now = Moment::from_secs(1_800_000_000);
    // Five failures make "first" blocked.
    for _ in 0..5 {
        limiter.record_failure(Some("first"), "192.0.2.1", now);
    }
    assert!(limiter.retry_after(Some("first"), "192.0.2.9", now).is_some());
    // Enough newer keys push it out; a newer key stays.
    for i in 0..MAX_TRACKED_KEYS {
        limiter.record_failure(Some(&format!("later{i}")), "192.0.2.2", now);
    }
    assert!(limiter.retry_after(Some("first"), "192.0.2.9", now).is_none());
    assert!(limiter.tracked_keys() <= MAX_TRACKED_KEYS);
}

#[test]
fn rate_limiter_window_slides() {
    let limiter = RateLimiter::new();
    for i in 0..5 {
        limiter.record_failure(Some("alice"), "192.0.2.1", Moment::from_secs(1_800_000_000 + i * 60));
    }
    // The first failure leaves the window 15 minutes after it, so the user is free again.
    let at = |secs: i64| Moment::from_secs(1_800_000_000 + secs);
    assert_eq!(limiter.retry_after(Some("alice"), "192.0.2.9", at(299)), Some(601));
    assert_eq!(limiter.retry_after(Some("alice"), "192.0.2.9", at(899)), Some(1));
    assert_eq!(limiter.retry_after(Some("alice"), "192.0.2.9", at(900)), None);
}
