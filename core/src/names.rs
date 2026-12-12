//! Name grammars. A module writes these names, the core only checks their shape.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A name that does not match its grammar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameError(String);

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NameError {}

fn is_ident(s: &str) -> bool {
    let mut bytes = s.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

macro_rules! name_type {
    ($(#[$doc:meta])* $type:ident, $check:expr, $what:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $type(String);

        impl $type {
            /// Checks the grammar and wraps the text.
            pub fn new(text: &str) -> Result<Self, NameError> {
                let check: fn(&str) -> bool = $check;
                if check(text) {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(NameError(format!("`{text}` is not {}", $what)))
                }
            }

            /// The text, as written.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $type {
            type Error = NameError;
            fn try_from(text: String) -> Result<Self, NameError> {
                Self::new(&text)
            }
        }

        impl From<$type> for String {
            fn from(value: $type) -> String {
                value.0
            }
        }

        impl fmt::Display for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

name_type!(
    /// One segment: `[a-z][a-z0-9_]*`. Used for words, field names, link types and
    /// identifier schemes.
    Ident,
    is_ident,
    "a name matching [a-z][a-z0-9_]*"
);

name_type!(
    /// A dotted name: one or more segments separated by dots (ADR 0028).
    Name,
    |s| s.split('.').all(is_ident),
    "a dotted name of segments matching [a-z][a-z0-9_]*"
);

name_type!(
    /// A document-local entity key: `[a-z0-9][a-z0-9_.-]{0,63}`.
    Key,
    |s| {
        let mut bytes = s.bytes();
        s.len() <= 64
            && matches!(bytes.next(), Some(b'a'..=b'z' | b'0'..=b'9'))
            && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'))
    },
    "a key matching [a-z0-9][a-z0-9_.-]{0,63}"
);
