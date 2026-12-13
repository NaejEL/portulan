//! The closed list of error codes of the enrolment API and the error body: an RFC 9457
//! problem details object with a `code` member, as in `docs/api/auth.md`.

use serde_json::{Map, Value, json};
use std::fmt;

macro_rules! codes {
    ($($variant:ident => ($text:expr, $status:expr),)*) => {
        /// An error code of the enrolment API (SPEC-policy-generation-and-enrolment, scope 9).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Code {
            $($variant,)*
        }

        impl Code {
            /// Every code, in the order of the list.
            pub const ALL: &'static [Code] = &[$(Code::$variant,)*];

            /// The code as written in a response and in the documentation.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Code::$variant => $text,)*
                }
            }

            /// The HTTP status of the code.
            pub fn status(self) -> u16 {
                match self {
                    $(Code::$variant => $status,)*
                }
            }
        }
    };
}

codes! {
    InvalidRequest => ("invalid_request", 400),
    NotFound => ("not_found", 404),
    ModuleNotLoaded => ("module_not_loaded", 404),
    ModuleRefused => ("module_refused", 409),
    ModuleKindMismatch => ("module_kind_mismatch", 409),
    ModuleAlreadyActive => ("module_already_active", 409),
    ModuleNotActive => ("module_not_active", 409),
    TouchesRequired => ("touches_required", 400),
    TouchesChanged => ("touches_changed", 409),
    MethodNotDeclared => ("method_not_declared", 400),
    MethodNeedsNoOptIn => ("method_needs_no_opt_in", 400),
    InstallInvalid => ("install_invalid", 409),
    InstallNotAllowed => ("install_not_allowed", 409),
    SudoRuleNotExact => ("sudo_rule_not_exact", 409),
    ParameterInvalid => ("parameter_invalid", 400),
    CapabilityNameInvalid => ("capability_name_invalid", 409),
    FingerprintInvalid => ("fingerprint_invalid", 400),
    PinAlreadySet => ("pin_already_set", 409),
    CredentialInvalid => ("credential_invalid", 400),
    CredentialNotApplicable => ("credential_not_applicable", 409),
    NoCommandForAppliance => ("no_command_for_appliance", 409),
    RevisionMismatch => ("revision_mismatch", 409),
    ListenNotDeclared => ("listen_not_declared", 400),
    BindInvalid => ("bind_invalid", 400),
    PortInvalid => ("port_invalid", 400),
    SenderInvalid => ("sender_invalid", 400),
    ListenerConflict => ("listener_conflict", 409),
    SenderConflict => ("sender_conflict", 409),
    SettingIncomplete => ("setting_incomplete", 400),
    InternalError => ("internal_error", 500),
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An error of the API: a code, a status and a fixed sentence. The sentence never quotes
/// a request body, a manifest text or a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub code: Code,
    pub status: u16,
    pub detail: String,
    /// The loader's refusal code, for `module_refused`.
    pub refusal: Option<String>,
}

impl ApiError {
    /// An error with the status of its code.
    pub fn new(code: Code, detail: impl Into<String>) -> ApiError {
        ApiError { code, status: code.status(), detail: detail.into(), refusal: None }
    }

    /// An error of the server itself (a file that cannot be read or written). The body
    /// names no internal detail.
    pub fn fault() -> ApiError {
        ApiError::new(Code::InternalError, "the server could not complete the request")
    }

    /// The problem details object.
    pub fn body(&self) -> Value {
        let text = self.code.as_str().replace('_', " ");
        let mut title = String::new();
        for (i, c) in text.chars().enumerate() {
            title.push(if i == 0 { c.to_ascii_uppercase() } else { c });
        }
        let mut map = Map::new();
        map.insert("code".to_owned(), json!(self.code.as_str()));
        map.insert("detail".to_owned(), json!(self.detail));
        if let Some(refusal) = &self.refusal {
            map.insert("refusal".to_owned(), json!(refusal));
        }
        map.insert("status".to_owned(), json!(self.status));
        map.insert("title".to_owned(), json!(title));
        map.insert("type".to_owned(), json!("about:blank"));
        Value::Object(map)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for ApiError {}

/// A result of the enrolment code.
pub type R<T> = Result<T, ApiError>;
