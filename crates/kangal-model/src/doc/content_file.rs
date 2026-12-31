// SPDX-License-Identifier: AGPL-3.0-or-later
//! The file of a document that holds one content beside its name and
//! properties: an analysis, a design graph. The content's members stand in
//! `document` beside the name.

use super::{envelope, Document, LoadError};
use crate::identity::FileMeta;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The `document` member.
#[derive(Serialize, Deserialize)]
struct Body<T> {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    properties: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<crate::units::UnitSystem>,
    #[serde(flatten)]
    content: T,
}

/// The name of a format and the version this build writes.
#[derive(Clone, Copy)]
pub(crate) struct Format {
    pub name: &'static str,
    pub version: u32,
}

impl Format {
    /// `doc` with `content` as text, saved at `now`.
    pub(crate) fn write(
        self,
        doc: &Document,
        content: impl Serialize,
        now: Option<&str>,
    ) -> String {
        const ALWAYS: &str = "the content of a document is always serialisable";
        let mut file = Map::new();
        file.insert("format".into(), self.name.into());
        file.insert("version".into(), self.version.into());
        doc.meta.write_envelope(&mut file, now);
        let p = &doc.state.properties;
        let number = p.part_number.clone();
        let body = Body {
            name: doc.state.name.clone(),
            part_number: number.filter(|t| *t != doc.state.name && !t.trim().is_empty()),
            description: p.description.clone().filter(|t| !t.trim().is_empty()),
            properties: p.custom.clone(),
            units: doc.state.units,
            content,
        };
        file.insert(
            "document".into(),
            serde_json::to_value(&body).expect(ALWAYS),
        );
        serde_json::to_string_pretty(&Value::Object(file)).expect(ALWAYS)
    }

    /// Reads `text`: the content, and a document made by `new` of the name
    /// with everything but the content.
    pub(crate) fn read<T: DeserializeOwned>(
        self,
        text: &str,
        new: impl FnOnce(String) -> Document,
    ) -> Result<(T, Document), LoadError> {
        let mut file = envelope::open(text, self.name, self.version)?;
        let body: Body<T> =
            serde_json::from_value(file["document"].take()).map_err(|_| "err_file_format")?;
        let mut doc = new(body.name);
        if let Some(envelope) = file.as_object() {
            doc.meta = FileMeta::from_envelope(envelope);
        }
        doc.state.properties.part_number = body.part_number;
        doc.state.properties.description = body.description;
        doc.state.properties.custom = body.properties;
        doc.state.units = body.units;
        Ok((body.content, doc))
    }
}
