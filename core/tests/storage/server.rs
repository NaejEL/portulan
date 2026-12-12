//! The test server: a throwaway PostgreSQL cluster in the temporary folder, on a Unix
//! socket, started once for the test binary (docs/collection-and-storage.md, "Running the
//! storage tests"). A test that cannot get a server fails; none passes without one.

use portulan_core::store::Store;
use postgres::{Client, NoTls};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub struct Server {
    pub socket_dir: PathBuf,
    /// The shell that stops the server when this program is gone.
    _watchdog: std::process::Child,
}

static SERVER: OnceLock<Server> = OnceLock::new();
static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The directory of the server programs: the newest `/usr/lib/postgresql/<major>/bin`.
fn bin_dir() -> PathBuf {
    let mut found: Vec<(u32, PathBuf)> = fs::read_dir("/usr/lib/postgresql")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let major = e.file_name().to_str()?.parse::<u32>().ok()?;
            let bin = e.path().join("bin");
            bin.join("postgres").is_file().then_some((major, bin))
        })
        .collect();
    found.sort();
    match found.pop() {
        Some((_, bin)) => bin,
        None => panic!(
            "no PostgreSQL server is installed under /usr/lib/postgresql: the storage tests need one \
             (docs/collection-and-storage.md, \"Running the storage tests\")"
        ),
    }
}

/// The library that lets a process find a user name for a numeric id that has no
/// `/etc/passwd` entry (the container's user).
fn nss_wrapper() -> Option<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/lib")];
    dirs.extend(fs::read_dir("/usr/lib").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    dirs.into_iter().map(|d| d.join("libnss_wrapper.so")).find(|p| p.is_file())
}

fn start() -> Server {
    let bin = bin_dir();
    let me = fs::metadata("/proc/self").expect("read /proc/self");
    let base = std::env::temp_dir().join(format!("portulan-pg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let data = base.join("data");
    let socket_dir = base.join("sock");
    fs::create_dir_all(&socket_dir).expect("create the socket folder");
    let passwd = base.join("passwd");
    let group = base.join("group");
    fs::write(&passwd, format!("portulan:x:{}:{}:test:{}:/bin/sh\n", me.uid(), me.gid(), base.display())).expect("passwd");
    fs::write(&group, format!("portulan:x:{}:\n", me.gid())).expect("group");

    let environment = |command: &mut Command| {
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &base)
            .env("TZ", "UTC")
            .env("LC_ALL", "C")
            .env("NSS_WRAPPER_PASSWD", &passwd)
            .env("NSS_WRAPPER_GROUP", &group);
        if let Some(lib) = nss_wrapper() {
            command.env("LD_PRELOAD", lib);
        }
    };

    let mut init = Command::new(bin.join("initdb"));
    init.args(["-D"]).arg(&data).args(["-U", "portulan", "--auth=trust", "-E", "UTF8", "--locale=C", "--no-sync"]);
    environment(&mut init);
    let out = init.output().expect("run initdb");
    assert!(
        out.status.success(),
        "initdb failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // A watchdog shell starts the server and stops it, and removes the cluster, when this
    // test process is gone: nothing is left running in the container afterwards.
    let script = "parent=$1; bin=$2; base=$3; shift 3; \"$bin\" \"$@\" & pg=$!; \
                  while kill -0 \"$parent\" 2>/dev/null && kill -0 \"$pg\" 2>/dev/null; do sleep 1; done; \
                  kill -INT \"$pg\" 2>/dev/null; wait \"$pg\"; rm -rf \"$base\"";
    let mut run = Command::new("sh");
    run.arg("-c")
        .arg(script)
        .arg("sh")
        .arg(std::process::id().to_string())
        .arg(bin.join("postgres"))
        .arg(&base)
        .arg("-D")
        .arg(&data)
        .arg("-k")
        .arg(&socket_dir)
        .args([
            "-c",
            "listen_addresses=",
            "-c",
            "fsync=off",
            "-c",
            "synchronous_commit=off",
            "-c",
            "full_page_writes=off",
            "-c",
            "shared_buffers=16MB",
            "-c",
            "max_connections=100",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    environment(&mut run);
    let mut watchdog = run.spawn().expect("start the PostgreSQL server");

    let deadline = Instant::now() + Duration::from_secs(60);
    while Client::connect(&connection_in(&socket_dir), NoTls).is_err() {
        if Instant::now() >= deadline {
            let _ = watchdog.kill();
            let _ = watchdog.wait();
            panic!("the PostgreSQL server did not accept connections within 60 s");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Server { socket_dir, _watchdog: watchdog }
}

pub fn connection_in(socket_dir: &Path) -> String {
    format!("host={} user=portulan dbname=postgres connect_timeout=5", socket_dir.display())
}

/// The shared server of this test binary, started on first use.
pub fn server() -> &'static Server {
    SERVER.get_or_init(start)
}

/// The connection string of the shared server.
pub fn connection() -> String {
    connection_in(&server().socket_dir)
}

/// A store in a schema of its own, on the server whose socket folder is given. It panics
/// when the store cannot be opened: no storage test passes without a server.
pub fn store_on(socket_dir: &Path, schema: &str) -> Store {
    Store::open_in_schema(&connection_in(socket_dir), schema)
        .unwrap_or_else(|e| panic!("the storage tests need a PostgreSQL server on {}: {e}", socket_dir.display()))
}

/// A new store in a schema of its own on the shared server, and the schema's name.
pub fn fresh() -> (Store, String) {
    let schema = format!("t{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst));
    (store_on(&server().socket_dir, &schema), schema)
}

/// The number of tables and columns of a schema, as the database counts them.
pub fn shape(schema: &str) -> (i64, i64) {
    let mut client = Client::connect(&connection(), NoTls).expect("connect");
    let tables: i64 = client
        .query_one("SELECT count(*) FROM information_schema.tables WHERE table_schema = $1", &[&schema])
        .expect("count tables")
        .get(0);
    let columns: i64 = client
        .query_one("SELECT count(*) FROM information_schema.columns WHERE table_schema = $1", &[&schema])
        .expect("count columns")
        .get(0);
    (tables, columns)
}
