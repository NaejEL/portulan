//! The software (freshness) item (ADR 0003, ADR 0028).

use crate::datetime::PartialDate;
use crate::names::Ident;
use crate::strict::present;
use crate::text::UntrustedText;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The four freshness levels of ADR 0003.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoftwareLevel {
    FirmwareOs,
    Package,
    Application,
    ContainerImage,
}

impl SoftwareLevel {
    /// Every level.
    pub const ALL: [SoftwareLevel; 4] = [
        SoftwareLevel::FirmwareOs,
        SoftwareLevel::Package,
        SoftwareLevel::Application,
        SoftwareLevel::ContainerImage,
    ];
}

/// Whether the installed release series is still maintained (ADR 0003).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maintenance {
    Maintained,
    /// The wire word is `end_of_life` (ADR 0003).
    #[serde(rename = "end_of_life")]
    Ended,
}

impl Maintenance {
    /// Both values.
    pub const ALL: [Maintenance; 2] = [Maintenance::Maintained, Maintenance::Ended];
}

/// A date of reduced precision, with an optional label written by the module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvidedDate {
    pub date: PartialDate,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// The release series of the installed version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub name: Option<UntrustedText>,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub maintenance: Option<Maintenance>,
}

/// The installed version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installed {
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version: Option<UntrustedText>,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version_published: Option<ProvidedDate>,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub installed_at: Option<ProvidedDate>,
}

/// The latest version on the same release channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Latest {
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version: Option<UntrustedText>,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub version_published: Option<ProvidedDate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSoftware {
    level: SoftwareLevel,
    name: UntrustedText,
    #[serde(default, deserialize_with = "present")]
    channel: Option<UntrustedText>,
    #[serde(default, deserialize_with = "present")]
    series: Option<Series>,
    #[serde(default, deserialize_with = "present")]
    installed: Option<Installed>,
    #[serde(default, deserialize_with = "present")]
    latest: Option<Latest>,
    #[serde(default)]
    newer_series: Vec<UntrustedText>,
    #[serde(default)]
    not_provided: Vec<String>,
}

/// One software item of an entity. Lag is not carried: it is computed later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawSoftware")]
pub struct Software {
    pub level: SoftwareLevel,
    pub name: UntrustedText,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<UntrustedText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Series>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed: Option<Installed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<Latest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub newer_series: Vec<UntrustedText>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_provided: Vec<String>,
}

impl Software {
    /// The providable paths, each with whether the field is present.
    fn providable(&self) -> [(&'static str, bool); 8] {
        let series = self.series.as_ref();
        let installed = self.installed.as_ref();
        let latest = self.latest.as_ref();
        [
            ("channel", self.channel.is_some()),
            ("series.name", series.is_some_and(|s| s.name.is_some())),
            ("series.maintenance", series.is_some_and(|s| s.maintenance.is_some())),
            ("installed.version", installed.is_some_and(|i| i.version.is_some())),
            (
                "installed.version_published",
                installed.is_some_and(|i| i.version_published.is_some()),
            ),
            ("installed.installed_at", installed.is_some_and(|i| i.installed_at.is_some())),
            ("latest.version", latest.is_some_and(|l| l.version.is_some())),
            (
                "latest.version_published",
                latest.is_some_and(|l| l.version_published.is_some()),
            ),
        ]
    }
}

/// A path is well formed when it is dot-separated segments of `[a-z][a-z0-9_]*`.
pub(crate) fn well_formed_path(path: &str) -> bool {
    path.split('.').all(|segment| Ident::new(segment).is_ok())
}

impl TryFrom<RawSoftware> for Software {
    type Error = String;

    fn try_from(raw: RawSoftware) -> Result<Self, String> {
        let item = Software {
            level: raw.level,
            name: raw.name,
            channel: raw.channel,
            series: raw.series,
            installed: raw.installed,
            latest: raw.latest,
            newer_series: raw.newer_series,
            not_provided: raw.not_provided,
        };
        let providable = item.providable();
        let mut listed = BTreeSet::new();
        for path in &item.not_provided {
            if !well_formed_path(path) {
                return Err(format!("not_provided: `{path}` is not a well-formed path"));
            }
            if !listed.insert(path.as_str()) {
                return Err(format!("not_provided: `{path}` is listed twice"));
            }
            match providable.iter().find(|(name, _)| *name == path.as_str()) {
                None => return Err(format!("not_provided: `{path}` is not a providable path")),
                Some((_, true)) => {
                    return Err(format!("not_provided: `{path}` is both present and listed"));
                }
                Some((_, false)) => {}
            }
        }
        for (name, present) in providable {
            if !present && !listed.contains(name) {
                return Err(format!("`{name}` is absent and not listed in not_provided"));
            }
        }
        Ok(item)
    }
}
