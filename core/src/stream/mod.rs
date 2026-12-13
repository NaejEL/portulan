//! Listening for pushed streams (ADR 0041, ADR 0042): the settings the user confirms, the
//! policy the core writes for the receiver, and what keeps the receiver up. The receiver is
//! a separate process with its own policy and no access to the vault or the database; what
//! belongs to a protocol or a product lives in modules (SPEC-stream-ingestion-and-event-
//! storage).

pub mod policy;
pub mod settings;

pub use policy::{ActiveListening, ReceiverPolicy, receiver_policy};
pub use settings::{
    ListenSetting, ListeningSettings, MAX_SENDERS, MIN_PORT, NoListening, Proposal, Taken, TransportSettings,
    declared_transports, ip_literal, propose,
};

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Gives the enrolment API what the receiver last said of each `listen` collection of a
/// module on a target: nothing of any message, nothing of a function's state.
pub trait ListeningStates: Send + Sync {
    /// One entry per `listen` collection of the module that has run on the target.
    fn states(&self, target: &str, module: &str) -> Vec<crate::store::StreamStateView>;
}

impl ListeningStates for crate::store::Store {
    fn states(&self, target: &str, module: &str) -> Vec<crate::store::StreamStateView> {
        self.listening_state_of(target, module).unwrap_or_default()
    }
}

/// What the core does to the receiver when its policy changes: end the process, so that the
/// next run starts it with the new policy. The receiver reads its policy once, at start.
pub trait ReceiverRestart: Send + Sync {
    fn restart(&self);
}

impl ReceiverRestart for crate::collect::PersistentLauncher {
    fn restart(&self) {
        crate::collect::PersistentLauncher::restart(self);
    }
}

/// Writes a policy file atomically: a temporary file in the same directory, then a rename.
/// Whatever sits at the temporary path (a link included) is removed first, and the file is
/// created exclusively, so a link placed there beforehand is never followed. Mode 0644.
pub fn write_policy_file(dest: &Path, text: &str) -> std::io::Result<()> {
    let tmp = {
        let mut name = dest.as_os_str().to_owned();
        name.push(".portulan-new");
        std::path::PathBuf::from(name)
    };
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&tmp, dest)
}
