//! The collector output document (ADR 0028).

use crate::datetime::Timestamp;
use crate::entity::Entity;
use crate::names::{Ident, Key};
use crate::text::PlainText;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A link between two entities of one document, by their document-local keys
/// (ADR 0005, ADR 0006).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    #[serde(rename = "type")]
    pub kind: Ident,
    pub from: Key,
    pub to: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOutput {
    module: PlainText,
    collection: PlainText,
    collected_at: Timestamp,
    #[serde(default)]
    data_time: Option<Timestamp>,
    entities: Vec<Entity>,
    #[serde(default)]
    links: Vec<Link>,
}

/// What a collector emits: entities, with what each carries, and the links between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawOutput")]
pub struct CollectorOutput {
    pub module: PlainText,
    pub collection: PlainText,
    pub collected_at: Timestamp,
    /// When the data itself was produced, set by the module when it knows (optional).
    /// The core compares it with `collected_at` to detect a source that answers with
    /// old data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_time: Option<Timestamp>,
    pub entities: Vec<Entity>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

impl TryFrom<RawOutput> for CollectorOutput {
    type Error = String;

    fn try_from(raw: RawOutput) -> Result<Self, String> {
        let mut keys = BTreeSet::new();
        for key in raw.entities.iter().filter_map(|e| e.key.as_ref()) {
            if !keys.insert(key) {
                return Err(format!("two entities carry the key `{key}`"));
            }
        }
        let mut seen = BTreeSet::new();
        for link in &raw.links {
            for end in [&link.from, &link.to] {
                if !keys.contains(end) {
                    return Err(format!("link `{}` names the key `{end}`, which no entity carries", link.kind));
                }
            }
            if link.from == link.to {
                return Err(format!("link `{}` goes from `{}` to itself", link.kind, link.from));
            }
            if !seen.insert(link) {
                return Err(format!(
                    "link `{}` from `{}` to `{}` is given twice",
                    link.kind, link.from, link.to
                ));
            }
        }
        Ok(CollectorOutput {
            module: raw.module,
            collection: raw.collection,
            collected_at: raw.collected_at,
            data_time: raw.data_time,
            entities: raw.entities,
            links: raw.links,
        })
    }
}
