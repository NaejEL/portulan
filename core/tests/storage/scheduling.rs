//! The scheduler: intervals, overlap, the concurrency cap, what runs, and the real-clock
//! driver (AC16 to AC20, AC34).

use super::fakes::{Fake, hello_body};
use super::helpers::*;
use super::server;
use portulan_core::availability::{CoreCode, RunOutcome, Status};
use portulan_core::clock::{Clock, SystemClock};
use portulan_core::collect::{Deadlines, LauncherSpec, ModuleRegistry, NewSource, NoCredentials, Scheduler, SchedulerConfig};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn starts(rig: &Rig, source: i64, collection: &str) -> Vec<i64> {
    rig.runs(source).into_iter().filter(|r| r.0 == collection).map(|r| r.1).collect()
}

fn every(step: i64, last: i64) -> Vec<i64> {
    (0..=last / step).map(|k| k * step).collect()
}

#[test]
fn scheduler_runs_each_collection_at_its_interval() {
    let rig = Rig::new();
    let fake = rig.fake();
    // The runs take 7 s: the starts do not drift by it.
    fake.set_delay(Duration::from_secs(7));
    let id = rig.source("t1", &fake);
    rig.run_to(1830);
    assert_eq!(starts(&rig, id, "served"), every(60, 1800));
    assert_eq!(starts(&rig, id, "served").len(), 31);
    assert_eq!(starts(&rig, id, "slow"), every(900, 1800));
    assert_eq!(starts(&rig, id, "slow").len(), 3);
    assert!(rig.runs(id).iter().all(|r| r.0 != "asked"));
}

#[test]
fn scheduler_never_overlaps_a_collection() {
    // The core's own deadline for an answer is raised, so that a 150 s answer is awaited.
    let deadlines = Deadlines { answer: Duration::from_secs(200), run: Duration::from_secs(300) };
    let rig = Rig::with(Arc::new(NoCredentials), SchedulerConfig { max_sessions: 64, deadlines });
    let slow = rig.fake();
    slow.set_delay(Duration::from_secs(150));
    let fast = rig.fake();
    let a = rig.source("slow", &slow);
    let b = rig.source("fast", &fast);
    rig.run_to(700);

    let served: Vec<_> = rig.store.runs(a).expect("runs").into_iter().filter(|r| r.collection == "served").collect();
    let begun: Vec<i64> = served.iter().map(|r| (r.started_at.millis() - t0().millis()) / 1000).collect();
    assert_eq!(begun, [0, 180, 360, 540]);
    for pair in served.windows(2) {
        assert!(pair[0].finished_at <= pair[1].started_at, "two runs in flight at once");
    }
    assert_eq!(served[0].finished_at, at(150));
    // The ticks that fell during a run were not run later.
    assert_eq!(rig.store.runs(a).expect("runs").iter().filter(|r| r.collection == "served").count(), 4);
    // Another source x collection runs on time meanwhile.
    assert_eq!(starts(&rig, b, "served"), every(60, 660));
}

#[test]
fn scheduler_respects_concurrency_cap() {
    let cap = 2;
    let rig = Rig::with(Arc::new(NoCredentials), SchedulerConfig { max_sessions: cap, ..SchedulerConfig::default() });
    let fake = rig.fake();
    fake.set_hello(hello_body(&["base", "http"], "ok"));
    fake.set_delay(Duration::from_secs(10));
    // Five collections are due at the origin: the cap plus three.
    let id = rig.source_with("t1", &fake, |n| {
        n.parameters.insert("needs".to_owned(), needs_parameters());
    });
    rig.run_to(59);
    let runs = rig.runs(id);
    assert_eq!(runs.len(), cap + 3, "{runs:?}");
    assert!(runs.iter().all(|r| r.1 <= 20), "all five started within three waves: {runs:?}");
    assert_eq!(fake.max_open(), cap);
    assert_eq!(fake.opens(), cap + 3);
}

#[test]
fn scheduler_selects_runnable_collections() {
    let rig = Rig::new();
    let on = rig.fake();
    let off = rig.fake();
    let refused = rig.fake();
    let a = rig.source("t1", &on);
    let b = rig.source_with("t2", &off, |n| n.enabled = false);
    rig.factory.add("t3", Arc::new(refused.clone()));
    let c = rig.store.create_source(&NewSource::new(REFUSED_MODULE, "t3", LauncherSpec::command("/nonexistent/launcher")), t0()).expect("create");
    rig.run_to(130);

    // A request-only collection is never scheduled.
    assert!(rig.runs(a).iter().all(|r| r.0 != "asked"));
    assert!(on.collect_bodies().iter().all(|b| b["collection"] != "gizmo_probe/asked"));
    // A collection whose parameters the source does not supply opens no session.
    let needs: Vec<_> = rig.runs(a).into_iter().filter(|r| r.0 == "needs").collect();
    assert_eq!(needs.len(), 3);
    assert!(needs.iter().all(|r| r.2 == RunOutcome::ParametersMissing && r.3 == Status::Error));
    assert_eq!(on.opens(), rig.runs(a).len() - needs.len());
    // A disabled source opens no session, and its status is `disabled`.
    assert_eq!(off.opens(), 0);
    assert!(rig.runs(b).is_empty());
    assert_eq!(rig.store.collection_availability(b, "served", rig.clock.now()).expect("read").status, Status::Disabled);
    // A module the loader refused opens no session.
    assert_eq!(refused.opens(), 0);
    assert!(rig.runs(c).is_empty());

    // Disabling stops the runs and changes no stored data.
    let observed = |rig: &Rig| {
        let mut all: Vec<_> = rig
            .store
            .entities()
            .expect("list")
            .into_iter()
            .flat_map(|id| view(&rig.store, id).observations)
            .map(|o| (o.collection, o.observed_at, o.entity.name.map(|n| n.untrusted_text)))
            .collect();
        all.sort();
        all
    };
    let before = observed(&rig);
    let opened = on.opens();
    rig.scheduler.set_enabled(a, false).expect("disable");
    rig.run_to(300);
    assert_eq!(on.opens(), opened);
    assert_eq!(observed(&rig), before);
    let a_status = rig.store.collection_availability(a, "served", rig.clock.now()).expect("read");
    assert_eq!(a_status.status, Status::Disabled);

    // Enabling again schedules the source from the current instant.
    rig.run_to(310);
    rig.scheduler.set_enabled(a, true).expect("enable");
    rig.run_to(400);
    assert_eq!(starts(&rig, a, "served"), [0, 60, 120, 310, 370]);

    // A deactivated module opens no session.
    assert!(rig.scheduler.set_module_active(MODULE, false));
    let opened = on.opens();
    rig.run_to(700);
    assert_eq!(on.opens(), opened);
}

#[test]
fn collection_interval_default_and_override() {
    let rig = Rig::new();
    let (fa, fb) = (rig.fake(), rig.fake());
    let a = rig.source("t1", &fa);
    let b = rig.source_with("t2", &fb, |n| {
        n.intervals.insert("served".to_owned(), "2min".to_owned());
    });

    // An override outside the bounds or the grammar is refused, and the manifest value stays.
    for bad in ["9s", "5s", "8d", "169h", "soon", "", "60", "-1min", "1.5min"] {
        let refused = rig.scheduler.set_interval(a, "served", bad).expect_err(bad);
        assert_eq!(refused.code(), Some(CoreCode::IntervalInvalid), "{bad}");
    }
    let refused = rig
        .scheduler
        .add_source(&{
            let mut n = NewSource::new(MODULE, "t9", LauncherSpec::command("/nonexistent/launcher"));
            n.intervals.insert("served".to_owned(), "1s".to_owned());
            n
        })
        .expect_err("a source with a bad interval");
    assert_eq!(refused.code(), Some(CoreCode::IntervalInvalid));
    // The bounds themselves are in.
    let c = rig.source("t3", &rig.fake());
    rig.scheduler.set_interval(c, "served", "10s").expect("the floor");
    rig.scheduler.set_interval(c, "served", "7d").expect("the ceiling");
    rig.scheduler.set_enabled(c, false).expect("keep it quiet");

    rig.run_to(1800);
    // The manifest declares 60 s.
    assert_eq!(starts(&rig, a, "served"), every(60, 1800));
    // No interval: the default of 15 minutes.
    assert_eq!(starts(&rig, a, "plain"), every(900, 1800));
    // The override replaces the manifest's value for that source only.
    assert_eq!(starts(&rig, b, "served"), every(120, 1800));
    assert_eq!(starts(&rig, b, "slow"), every(900, 1800));
    assert_eq!(portulan_core::collect::DEFAULT_INTERVAL_SECS, 900);
}

#[test]
fn real_clock_driver_runs_and_stops() {
    let (store, _) = server::fresh();
    let store = Arc::new(store);
    let temp = Temp::new();
    let mut registry = ModuleRegistry::new();
    registry.add(load_module(&temp));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let factory = Arc::new(super::fakes::Factory::default());
    let fake = Fake::new(clock.clone());
    factory.add("t1", Arc::new(fake.clone()));
    let scheduler = Arc::new(Scheduler::new(store.clone(), clock, registry, factory, Arc::new(NoCredentials), SchedulerConfig::default()));
    let id = scheduler.add_source(&NewSource::new(MODULE, "t1", LauncherSpec::command("/nonexistent/launcher"))).expect("add");
    let driver = scheduler.start().expect("start the driver");

    let begun = Instant::now();
    loop {
        if store.runs(id).expect("runs").iter().any(|r| r.collection == "served") {
            break;
        }
        assert!(begun.elapsed() < Duration::from_secs(2), "no run within 2 s");
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = Instant::now();
    driver.stop();
    assert!(asked.elapsed() < Duration::from_secs(2), "the driver stops within 2 s");
    assert_eq!(fake.open_now(), 0, "no session remains");
    let after = store.runs(id).expect("runs").len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(store.runs(id).expect("runs").len(), after, "nothing runs after the stop");
}
