//! Time for the scheduler: an instant in milliseconds, a clock the scheduler is given,
//! the real clock and a virtual clock that tests drive.

use crate::datetime::Timestamp;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// An instant: milliseconds since 1970-01-01T00:00:00Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(i64);

/// Days from the civil date to 1970-01-01 (proleptic Gregorian calendar).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a number of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

impl Moment {
    /// An instant from milliseconds since the epoch.
    pub const fn from_millis(millis: i64) -> Moment {
        Moment(millis)
    }

    /// An instant from seconds since the epoch.
    pub const fn from_secs(secs: i64) -> Moment {
        Moment(secs * 1000)
    }

    /// Milliseconds since the epoch.
    pub const fn millis(self) -> i64 {
        self.0
    }

    /// This instant, later by a duration.
    pub fn plus(self, d: Duration) -> Moment {
        Moment(self.0.saturating_add(i64::try_from(d.as_millis()).unwrap_or(i64::MAX)))
    }

    /// This instant, earlier by a duration.
    pub fn minus(self, d: Duration) -> Moment {
        Moment(self.0.saturating_sub(i64::try_from(d.as_millis()).unwrap_or(i64::MAX)))
    }

    /// The time from `earlier` to this instant, `None` when `earlier` is later.
    pub fn since(self, earlier: Moment) -> Option<Duration> {
        u64::try_from(self.0 - earlier.0).ok().map(Duration::from_millis)
    }

    /// Reads an RFC 3339 UTC timestamp ending in `Z`. Fractions finer than a
    /// millisecond are cut.
    pub fn parse(text: &str) -> Option<Moment> {
        Timestamp::new(text).ok()?;
        let body = text.strip_suffix('Z')?;
        let (date, time) = body.split_once('T')?;
        let mut d = date.split('-');
        let year: i64 = d.next()?.parse().ok()?;
        let month: i64 = d.next()?.parse().ok()?;
        let day: i64 = d.next()?.parse().ok()?;
        let (clock, fraction) = match time.split_once('.') {
            Some((c, f)) => (c, f),
            None => (time, ""),
        };
        let mut t = clock.split(':');
        let hour: i64 = t.next()?.parse().ok()?;
        let minute: i64 = t.next()?.parse().ok()?;
        let second: i64 = t.next()?.parse().ok()?;
        let mut millis = 0i64;
        for (i, b) in fraction.bytes().take(3).enumerate() {
            millis += i64::from(b - b'0') * [100, 10, 1][i];
        }
        let days = days_from_civil(year, month, day);
        Some(Moment(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis))
    }

    /// The instant as an RFC 3339 UTC timestamp, with milliseconds only when not zero.
    pub fn to_rfc3339(self) -> String {
        let days = self.0.div_euclid(86_400_000);
        let rest = self.0.rem_euclid(86_400_000);
        let (y, m, d) = civil_from_days(days);
        let (h, mi, s, ms) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000);
        if ms == 0 {
            format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
        } else {
            format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
        }
    }
}

/// The time the scheduler runs against. Production uses [`SystemClock`]; a test injects
/// a [`VirtualClock`].
pub trait Clock: Send + Sync {
    /// The current instant.
    fn now(&self) -> Moment;

    /// Waits for a duration of this clock.
    fn sleep(&self, d: Duration);

    /// A worker thread of the scheduler starts. Only the virtual clock counts them.
    fn worker_started(&self) {}

    /// A worker thread of the scheduler ends.
    fn worker_finished(&self) {}
}

/// The real clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Moment {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
        Moment(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

struct Waiter {
    id: u64,
    deadline: Moment,
    woken: bool,
}

struct VirtualState {
    now: Moment,
    /// Worker threads that are running and not waiting on this clock.
    active: usize,
    waiters: Vec<Waiter>,
    next_id: u64,
}

/// A clock that only moves when it is told to. Worker threads that wait on it with
/// [`Clock::sleep`] are woken when it reaches their instant. [`VirtualClock::settle`]
/// returns when every worker is waiting on the clock or has ended, which makes a run of
/// the scheduler deterministic.
pub struct VirtualClock {
    state: Mutex<VirtualState>,
    changed: Condvar,
}

impl VirtualClock {
    /// A virtual clock that starts at an instant.
    pub fn new(start: Moment) -> Arc<VirtualClock> {
        Arc::new(VirtualClock {
            state: Mutex::new(VirtualState { now: start, active: 0, waiters: Vec::new(), next_id: 0 }),
            changed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, VirtualState> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits until no worker is running: each one waits on the clock or has ended.
    pub fn settle(&self) {
        let mut state = self.lock();
        while state.active > 0 {
            state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// The earliest instant at which a waiting worker wakes.
    pub fn next_wake(&self) -> Option<Moment> {
        self.lock().waiters.iter().filter(|w| !w.woken).map(|w| w.deadline).min()
    }

    /// Moves the clock to `to` (never backwards) and wakes the workers whose instant has
    /// come.
    pub fn set_now(&self, to: Moment) {
        let mut state = self.lock();
        if to > state.now {
            state.now = to;
        }
        let now = state.now;
        let mut woken = 0;
        for w in state.waiters.iter_mut().filter(|w| !w.woken && w.deadline <= now) {
            w.woken = true;
            woken += 1;
        }
        state.active += woken;
        self.changed.notify_all();
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> Moment {
        self.lock().now
    }

    fn sleep(&self, d: Duration) {
        let mut state = self.lock();
        let deadline = state.now.plus(d);
        if deadline <= state.now {
            return;
        }
        let id = state.next_id;
        state.next_id += 1;
        state.waiters.push(Waiter { id, deadline, woken: false });
        state.active = state.active.saturating_sub(1);
        self.changed.notify_all();
        loop {
            if state.waiters.iter().any(|w| w.id == id && w.woken) {
                break;
            }
            state = self.changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        state.waiters.retain(|w| w.id != id);
    }

    fn worker_started(&self) {
        self.lock().active += 1;
    }

    fn worker_finished(&self) {
        let mut state = self.lock();
        state.active = state.active.saturating_sub(1);
        self.changed.notify_all();
    }
}
