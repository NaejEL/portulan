//! The closed lists of the module runtime: refusal codes of the loader and outcomes of
//! a call (SPEC-module-runtime Q2 and Q7).

use std::fmt;

macro_rules! code_list {
    ($(#[$doc:meta])* $type:ident { $($variant:ident => $text:expr,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $type {
            $($variant,)*
        }

        impl $type {
            /// Every code, in the order of the list.
            pub const ALL: &'static [$type] = &[$($type::$variant,)*];

            /// The code as written in a listing and in the documentation.
            pub fn as_str(self) -> &'static str {
                match self {
                    $($type::$variant => $text,)*
                }
            }
        }

        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

code_list! {
    /// Why the loader refused a module.
    RefusalCode {
        ManifestMissing => "manifest_missing",
        ManifestAmbiguous => "manifest_ambiguous",
        ManifestUnreadable => "manifest_unreadable",
        ManifestInvalid => "manifest_invalid",
        UnsupportedManifestVersion => "unsupported_manifest_version",
        NameInvalid => "name_invalid",
        NameMismatch => "name_mismatch",
        NameCollision => "name_collision",
        CoverageInvalid => "coverage_invalid",
        CollectionInvalid => "collection_invalid",
        TouchesIncomplete => "touches_incomplete",
        ReturnsInvalid => "returns_invalid",
        MappingInvalid => "mapping_invalid",
        ScriptMissing => "script_missing",
        ScriptDoesNotCompile => "script_does_not_compile",
        ScriptMissingFunction => "script_missing_function",
    }
}

code_list! {
    /// How a call of a collection ended.
    Outcome {
        Ok => "ok",
        InputInvalid => "input_invalid",
        OutputInvalid => "output_invalid",
        ScriptFailed => "script_failed",
        ScriptTimeout => "script_timeout",
        ScriptMemoryExceeded => "script_memory_exceeded",
        RequestUndeclared => "request_undeclared",
        RequestParametersInvalid => "request_parameters_invalid",
        RequestLimitExceeded => "request_limit_exceeded",
        AnswerTruncated => "answer_truncated",
        AnswerTimedOut => "answer_timed_out",
    }
}

/// A module that the loader refused, with a code and a short detail. The detail may
/// quote third-party text: it is cleaned and cut by [`clean`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub code: RefusalCode,
    pub detail: String,
}

impl Refusal {
    /// A refusal with a cleaned detail.
    pub fn new(code: RefusalCode, detail: impl AsRef<str>) -> Self {
        Refusal { code, detail: clean(detail.as_ref()) }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for Refusal {}

/// The longest detail kept, in characters.
pub const DETAIL_LIMIT: usize = 240;

/// Makes a text safe to print on one line: control characters become a space and the
/// text is cut at [`DETAIL_LIMIT`] characters.
pub fn clean(text: &str) -> String {
    let mut out: String = text
        .chars()
        .take(DETAIL_LIMIT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().count() > DETAIL_LIMIT {
        out.push_str("...");
    }
    out
}
