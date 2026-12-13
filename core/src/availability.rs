//! Availability of a source: the closed lists of statuses, run outcomes and the core's own
//! codes, their mapping onto the display states of ADR 0020, and the derivation of the
//! status of a source and of a module (ADR 0002, ADR 0020).

use crate::display::{DisplayState, worst_of};

macro_rules! closed_list {
    ($(#[$doc:meta])* $type:ident { $($variant:ident => $text:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $type {
            $($variant,)*
        }

        impl $type {
            /// Every member, in the order of the list.
            pub const ALL: &'static [$type] = &[$($type::$variant,)*];

            /// The word as stored and as written in the documentation.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($type::$variant => $text,)*
                }
            }

            /// The member written as `text`.
            pub fn parse(text: &str) -> Option<$type> {
                match text {
                    $($text => Some($type::$variant),)*
                    _ => None,
                }
            }
        }

        impl std::fmt::Display for $type {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

closed_list! {
    /// The status of one source x collection (Q5).
    Status {
        Pending => "pending",
        Available => "available",
        Stale => "stale",
        Unreachable => "unreachable",
        Refused => "refused",
        Error => "error",
        Disabled => "disabled",
    }
}

closed_list! {
    /// The status of a source, derived from those of its collections (Q5).
    SourceStatus {
        Disabled => "disabled",
        Pending => "pending",
        Available => "available",
        Stale => "stale",
        Unreachable => "unreachable",
        Degraded => "degraded",
    }
}

closed_list! {
    /// How one run ended (Q6).
    RunOutcome {
        Ok => "ok",
        LaunchFailed => "launch_failed",
        SessionClosed => "session_closed",
        CoreDeadline => "core_deadline",
        ExecutorError => "executor_error",
        ExecutorRefused => "executor_refused",
        ExecutorUnsuitable => "executor_unsuitable",
        HttpStatusNotSuccess => "http_status_not_success",
        AnswerInvalid => "answer_invalid",
        ParametersMissing => "parameters_missing",
        ModuleOutcome => "module_outcome",
    }
}

closed_list! {
    /// The codes the core itself writes, beside the codes of an executor's answers and the
    /// outcomes of the module runtime.
    CoreCode {
        ContractVersion => "contract_version",
        CapabilityMissing => "capability_missing",
        PolicyState => "policy_state",
        DataTimeInFuture => "data_time_in_future",
        IntervalInvalid => "interval_invalid",
        ParametersInvalid => "parameters_invalid",
        SchemaTooNew => "schema_too_new",
        ListeningNotEnabled => "listening_not_enabled",
        NoRecordReceived => "no_record_received",
        StorageFailed => "storage_failed",
    }
}

/// The code of an executor `error` that means the target could not be reached.
pub const CODE_CONNECT_FAILED: &str = "http.connect_failed";
/// The code of an executor `error` for a fingerprint that changed (ADR 0029).
pub const CODE_PIN_MISMATCH: &str = "http.pin_mismatch";
/// The code of an executor `error` for a failed certificate check.
pub const CODE_TLS_FAILED: &str = "http.tls_failed";

impl Status {
    /// Whether a source in this status answers: unreachable and stale both count in
    /// "needs attention", and stale still counts as answering (ADR 0020).
    pub fn is_answering(self) -> bool {
        matches!(self, Status::Available | Status::Stale)
    }
}

/// Whether a text is acceptable as a stored code: `[a-z][a-z0-9_.]{0,63}`.
pub fn is_valid_code(code: &str) -> bool {
    let mut bytes = code.bytes();
    code.len() <= 64
        && matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.'))
}

/// The status of a source x collection that a run outcome gives (Q6). `stale` is passed
/// by the caller for an `ok` run (Q8). `http_status` matters for
/// `http_status_not_success`.
pub fn status_of(outcome: RunOutcome, code: Option<&str>, http_status: Option<u16>, stale: bool) -> Status {
    match outcome {
        RunOutcome::Ok if stale => Status::Stale,
        RunOutcome::Ok => Status::Available,
        RunOutcome::LaunchFailed | RunOutcome::SessionClosed | RunOutcome::CoreDeadline => Status::Unreachable,
        RunOutcome::ExecutorError => match code {
            Some(CODE_CONNECT_FAILED) => Status::Unreachable,
            Some(CODE_PIN_MISMATCH | CODE_TLS_FAILED) => Status::Refused,
            _ => Status::Error,
        },
        RunOutcome::ExecutorRefused => Status::Refused,
        RunOutcome::HttpStatusNotSuccess => match http_status {
            Some(401 | 403) => Status::Refused,
            _ => Status::Error,
        },
        RunOutcome::ExecutorUnsuitable
        | RunOutcome::AnswerInvalid
        | RunOutcome::ParametersMissing
        | RunOutcome::ModuleOutcome => Status::Error,
    }
}

/// The display state of a status (Q7), with the code of the last run for a pin mismatch.
/// `None` means no state of its own.
pub fn display_state(status: Status, code: Option<&str>) -> Option<DisplayState> {
    match status {
        Status::Unreachable => Some(DisplayState::Unreachable),
        Status::Stale => Some(DisplayState::Stale),
        Status::Refused if code == Some(CODE_PIN_MISMATCH) => Some(DisplayState::Alert),
        Status::Refused | Status::Error => Some(DisplayState::Warning),
        Status::Pending => Some(DisplayState::Unknown),
        Status::Available | Status::Disabled => None,
    }
}

/// The display state of a source status (Q7).
pub fn source_display_state(status: SourceStatus) -> Option<DisplayState> {
    match status {
        SourceStatus::Unreachable => Some(DisplayState::Unreachable),
        SourceStatus::Stale => Some(DisplayState::Stale),
        SourceStatus::Degraded => Some(DisplayState::Warning),
        SourceStatus::Pending => Some(DisplayState::Unknown),
        SourceStatus::Available | SourceStatus::Disabled => None,
    }
}

/// The status of a source from the statuses of its collections (Q5).
pub fn derive_source(enabled: bool, collections: &[Status]) -> SourceStatus {
    if !enabled {
        return SourceStatus::Disabled;
    }
    let ran: Vec<Status> = collections.iter().copied().filter(|s| !matches!(s, Status::Pending | Status::Disabled)).collect();
    if ran.is_empty() {
        return SourceStatus::Pending;
    }
    if ran.iter().all(|s| *s == Status::Available) {
        return SourceStatus::Available;
    }
    if ran.iter().all(|s| matches!(s, Status::Available | Status::Stale)) {
        return SourceStatus::Stale;
    }
    if ran.iter().all(|s| *s == Status::Unreachable) {
        return SourceStatus::Unreachable;
    }
    SourceStatus::Degraded
}

/// Whether a module is in the registry as loaded or as refused (SPEC-module-runtime).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    Loaded,
    Refused,
}

/// What the registry holds of a module's availability (ADR 0002).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleAvailability {
    pub listing: Listing,
    pub active: bool,
    /// The worst display state of its sources, `None` when none has a state of its own.
    pub state: Option<DisplayState>,
}

/// The module availability from its listing, its activation and the display states of its
/// sources (worst by ADR 0020's order).
pub fn derive_module(listing: Listing, active: bool, sources: impl IntoIterator<Item = Option<DisplayState>>) -> ModuleAvailability {
    ModuleAvailability { listing, active, state: worst_of(sources.into_iter().flatten()) }
}
