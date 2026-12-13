//! Collection scheduling in the core: sources, launchers and sessions, one run of a
//! collection through an executor, and the scheduler that repeats it (ADR 0011, ADR 0017,
//! ADR 0023, ADR 0032, ADR 0036). The core sends an executor only a collection name and
//! typed parameters.

pub mod execute;
pub mod listen;
pub mod scheduler;
pub mod session;
pub mod source;
pub mod wire;

pub use execute::{Deadlines, ExecutorIdentity, RunResult, RunSetup, execute};
pub use listen::{DEFAULT_LISTEN_INTERVAL_SECS, ListenRun, ListenSetup, execute_listen};
pub use scheduler::{DEFAULT_INTERVAL_SECS, Driver, Logger, Scheduler, SchedulerConfig, drive_virtual, interval_secs};
pub use session::{CommandLauncher, LaunchError, Launcher, PersistentLauncher, RecvError, SendError, Session};
pub use source::{
    CommandLaunchers, CredentialProvider, LauncherFactory, LauncherSpec, ModuleRegistry, NewSource, NoCredentials,
    RegistryEntry, SourceId, SourceRecord, StreamLaunchers,
};
