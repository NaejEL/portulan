//! Timestamps (RFC 3339, UTC) and dates of reduced precision (ISO 8601), validated
//! without a date crate.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A text that is not a valid date or timestamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateError(String);

impl fmt::Display for DateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn digits(s: &str, len: usize) -> Option<u32> {
    if s.len() == len && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn valid_year(s: &str) -> Option<u32> {
    digits(s, 4)
}

fn valid_month(s: &str) -> Option<u32> {
    digits(s, 2).filter(|m| (1..=12).contains(m))
}

fn valid_day(year: u32, month: u32, s: &str) -> bool {
    digits(s, 2).is_some_and(|d| d >= 1 && d <= days_in_month(year, month))
}

fn parse_date(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    match parts.as_slice() {
        [y] => valid_year(y).is_some(),
        [y, m] => valid_year(y).is_some() && valid_month(m).is_some(),
        [y, m, d] => match (valid_year(y), valid_month(m)) {
            (Some(y), Some(m)) => valid_day(y, m, d),
            _ => false,
        },
        _ => false,
    }
}

fn parse_timestamp(s: &str) -> bool {
    let Some(body) = s.strip_suffix('Z') else {
        return false;
    };
    let Some((date, time)) = body.split_once('T') else {
        return false;
    };
    if date.split('-').count() != 3 || !parse_date(date) {
        return false;
    }
    let (clock, fraction) = match time.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (time, None),
    };
    if let Some(fraction) = fraction
        && (fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let parts: Vec<&str> = clock.split(':').collect();
    match parts.as_slice() {
        [h, m, sec] => {
            digits(h, 2).is_some_and(|h| h < 24)
                && digits(m, 2).is_some_and(|m| m < 60)
                && digits(sec, 2).is_some_and(|s| s < 60)
        }
        _ => false,
    }
}

macro_rules! date_type {
    ($(#[$doc:meta])* $type:ident, $check:ident, $what:expr) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $type(String);

        impl $type {
            /// Checks the format and wraps the text.
            pub fn new(text: &str) -> Result<Self, DateError> {
                if $check(text) {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(DateError(format!("`{text}` is not {}", $what)))
                }
            }

            /// The text, as written.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $type {
            type Error = DateError;
            fn try_from(text: String) -> Result<Self, DateError> {
                Self::new(&text)
            }
        }

        impl From<$type> for String {
            fn from(value: $type) -> String {
                value.0
            }
        }
    };
}

date_type!(
    /// An RFC 3339 timestamp in UTC with a `Z` suffix and optional fractional seconds.
    Timestamp,
    parse_timestamp,
    "an RFC 3339 UTC timestamp ending in Z"
);

date_type!(
    /// An ISO 8601 calendar date: `YYYY-MM-DD`, `YYYY-MM` or `YYYY`.
    PartialDate,
    parse_date,
    "a date YYYY-MM-DD, YYYY-MM or YYYY"
);
