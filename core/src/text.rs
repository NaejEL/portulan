//! The untrusted-text envelope (ADR 0028, ADR 0009).

use serde::{Deserialize, Serialize};
use std::fmt;

/// A non-empty string written by a module, not by equipment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PlainText(String);

impl PlainText {
    /// Wraps a non-empty text.
    pub fn new(text: &str) -> Result<Self, EmptyText> {
        if text.is_empty() {
            Err(EmptyText)
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An empty string where a non-empty one is required.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyText;

impl fmt::Display for EmptyText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the text must not be empty")
    }
}

impl TryFrom<String> for PlainText {
    type Error = EmptyText;
    fn try_from(text: String) -> Result<Self, EmptyText> {
        Self::new(&text)
    }
}

impl From<PlainText> for String {
    fn from(value: PlainText) -> String {
        value.0
    }
}

/// Where a text comes from: the module that emitted it and the named collection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub module: PlainText,
    pub collection: PlainText,
}

/// A string read from equipment or an upstream source. It is carried verbatim: nothing
/// is normalised, escaped or truncated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UntrustedText {
    pub untrusted_text: String,
    pub provenance: Provenance,
}
