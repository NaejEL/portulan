//! The display states the interface ranks (ADR 0020) and the finding severity.
//! These are not the module-declared states of an entity.

use serde::{Deserialize, Serialize};

/// The eight states of ADR 0020.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayState {
    Unreachable,
    Alert,
    Warning,
    Stale,
    Unknown,
    Information,
    NothingToReport,
    Fine,
}

impl DisplayState {
    /// Every state, from the worst rank to the best.
    pub const ALL: [DisplayState; 8] = [
        DisplayState::Unreachable,
        DisplayState::Alert,
        DisplayState::Warning,
        DisplayState::Stale,
        DisplayState::Unknown,
        DisplayState::Information,
        DisplayState::NothingToReport,
        DisplayState::Fine,
    ];

    /// The rank: a higher number is worse. Warning and stale share one rank.
    pub fn rank(self) -> u8 {
        match self {
            DisplayState::Unreachable => 6,
            DisplayState::Alert => 5,
            DisplayState::Warning | DisplayState::Stale => 4,
            DisplayState::Unknown => 3,
            DisplayState::Information => 2,
            DisplayState::NothingToReport => 1,
            DisplayState::Fine => 0,
        }
    }
}

/// The worst of several states, or `None` for an empty input. When warning and stale
/// tie, the result is warning, because a stale source "is a warning" (ADR 0020).
pub fn worst_of<I: IntoIterator<Item = DisplayState>>(states: I) -> Option<DisplayState> {
    states.into_iter().fold(None, |worst, state| match worst {
        None => Some(state),
        Some(current) if state.rank() > current.rank() => Some(state),
        Some(current)
            if state.rank() == current.rank() && state == DisplayState::Warning =>
        {
            Some(DisplayState::Warning)
        }
        keep => keep,
    })
}

/// Whether a state counts in "needs attention": unreachable, alert, warning and stale.
pub fn needs_attention(state: DisplayState) -> bool {
    state.rank() >= DisplayState::Warning.rank()
}

/// The severity of a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Alert,
    Warning,
    Information,
}

impl Severity {
    /// Every severity.
    pub const ALL: [Severity; 3] = [Severity::Alert, Severity::Warning, Severity::Information];

    /// The state of the same name.
    pub fn state(self) -> DisplayState {
        match self {
            Severity::Alert => DisplayState::Alert,
            Severity::Warning => DisplayState::Warning,
            Severity::Information => DisplayState::Information,
        }
    }
}
