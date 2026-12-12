//! The closed list of units (ADR 0028). The codes are borrowed from UCUM; UCUM itself
//! is not implemented (ADR 0010).

use serde::{Deserialize, Serialize};

/// A unit of the closed list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "1")]
    One,
    #[serde(rename = "%")]
    Percent,
    #[serde(rename = "By")]
    Byte,
    #[serde(rename = "KiBy")]
    Kibibyte,
    #[serde(rename = "MiBy")]
    Mebibyte,
    #[serde(rename = "GiBy")]
    Gibibyte,
    #[serde(rename = "By/s")]
    BytePerSecond,
    #[serde(rename = "s")]
    Second,
    #[serde(rename = "min")]
    Minute,
    #[serde(rename = "h")]
    Hour,
    #[serde(rename = "d")]
    Day,
    #[serde(rename = "Cel")]
    Celsius,
    #[serde(rename = "mCel")]
    Millicelsius,
    #[serde(rename = "/min{rpm}")]
    PerMinuteRpm,
}

impl Unit {
    /// Every unit of the list.
    pub const ALL: [Unit; 14] = [
        Unit::One,
        Unit::Percent,
        Unit::Byte,
        Unit::Kibibyte,
        Unit::Mebibyte,
        Unit::Gibibyte,
        Unit::BytePerSecond,
        Unit::Second,
        Unit::Minute,
        Unit::Hour,
        Unit::Day,
        Unit::Celsius,
        Unit::Millicelsius,
        Unit::PerMinuteRpm,
    ];

    /// The canonical unit of this unit's dimension.
    pub fn canonical(self) -> Unit {
        match self {
            Unit::Kibibyte | Unit::Mebibyte | Unit::Gibibyte => Unit::Byte,
            Unit::Minute | Unit::Hour | Unit::Day => Unit::Second,
            Unit::Millicelsius => Unit::Celsius,
            other => other,
        }
    }
}

/// Converts a value in a listed unit to the canonical unit of its dimension.
pub fn to_canonical(value: f64, unit: Unit) -> (f64, Unit) {
    let converted = match unit {
        Unit::Kibibyte => value * 1024.0,
        Unit::Mebibyte => value * 1_048_576.0,
        Unit::Gibibyte => value * 1_073_741_824.0,
        Unit::Minute => value * 60.0,
        Unit::Hour => value * 3600.0,
        Unit::Day => value * 86400.0,
        Unit::Millicelsius => value / 1000.0,
        _ => value,
    };
    (converted, unit.canonical())
}
