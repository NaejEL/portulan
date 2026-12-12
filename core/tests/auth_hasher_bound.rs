//! The bound on concurrent password hashing (SPEC-login-and-local-accounts, scope item 1):
//! a burst of logins does not run more hashes at once than the limit.

use portulan_core::auth::{BoundedHasher, Hasher, StoreError};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// A hasher that records how many calls run at the same time.
struct Probe {
    running: AtomicUsize,
    peak: AtomicUsize,
}

impl Probe {
    fn work(&self) {
        let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(30));
        self.running.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Shared(Arc<Probe>);

impl Hasher for Shared {
    fn hash(&self, password: &str) -> Result<String, StoreError> {
        self.0.work();
        Ok(password.to_owned())
    }

    fn verify(&self, _password: &str, _hash: &str) -> bool {
        self.0.work();
        true
    }
}

#[test]
fn hasher_bound_limits_concurrent_work() {
    let probe = Arc::new(Probe { running: AtomicUsize::new(0), peak: AtomicUsize::new(0) });
    let bounded = Arc::new(BoundedHasher::new(Shared(Arc::clone(&probe)), 2));
    let workers: Vec<_> = (0..12)
        .map(|i| {
            let bounded = Arc::clone(&bounded);
            std::thread::spawn(move || {
                if i % 2 == 0 {
                    assert_eq!(bounded.hash("x").expect("hash"), "x");
                } else {
                    assert!(bounded.verify("x", "y"));
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().expect("join");
    }
    let peak = probe.peak.load(Ordering::SeqCst);
    assert!((1..=2).contains(&peak), "peak concurrency {peak}");
    assert_eq!(probe.running.load(Ordering::SeqCst), 0);
}

#[test]
fn hasher_bound_frees_its_slot_after_a_panic() {
    struct Boom;
    impl Hasher for Boom {
        fn hash(&self, _: &str) -> Result<String, StoreError> {
            panic!("boom")
        }
        fn verify(&self, _: &str, _: &str) -> bool {
            true
        }
    }
    let bounded = Arc::new(BoundedHasher::new(Boom, 1));
    let again = Arc::clone(&bounded);
    assert!(std::thread::spawn(move || again.hash("x")).join().is_err());
    assert!(bounded.verify("x", "y"), "the slot was given back");
}
