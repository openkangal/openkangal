// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kdraw` file, and the text a source document's fingerprint is
//! taken over. Reached as `drawing::read`, `drawing::to_json_at` and
//! `drawing::source_text`.

use crate::doc::{envelope, Document, LoadError, Problem};
use crate::drawing::{Drawing, FORMAT_NAME, FORMAT_VERSION};
use crate::identity::FileMeta;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Serialize, Deserialize)]
struct Body {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    properties: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    units: Option<crate::units::UnitSystem>,
    #[serde(flatten)]
    drawing: Drawing,
}

/// The drawing as `.kdraw` text, saved at `now`.
pub fn to_json_at(doc: &Document, now: Option<&str>) -> String {
    let mut file = Map::new();
    file.insert("format".into(), FORMAT_NAME.into());
    file.insert("version".into(), FORMAT_VERSION.into());
    doc.meta.write_envelope(&mut file, now);
    let p = &doc.state.properties;
    let body = Body {
        name: doc.state.name.clone(),
        part_number: p
            .part_number
            .clone()
            .filter(|t| *t != doc.state.name && !t.trim().is_empty()),
        description: p.description.clone().filter(|t| !t.trim().is_empty()),
        properties: p.custom.clone(),
        units: doc.state.units,
        drawing: doc.state.drawing.as_deref().cloned().unwrap_or_default(),
    };
    file.insert(
        "document".into(),
        serde_json::to_value(&body).expect("a drawing is always serialisable"),
    );
    serde_json::to_string_pretty(&Value::Object(file)).expect("a drawing is always serialisable")
}

/// Reads `.kdraw` text and checks it.
pub fn read(text: &str) -> Result<Document, LoadError> {
    let file = envelope::open(text, FORMAT_NAME, FORMAT_VERSION)?;
    let Some(envelope) = file.as_object() else {
        return Err("err_file_format".into());
    };
    let body: Body = serde_json::from_value(file["document"].clone())
        .map_err(|_| LoadError::from("err_file_format"))?;
    let mut doc = Document::new_drawing(body.name);
    doc.meta = FileMeta::from_envelope(envelope);
    doc.state.properties.part_number = body.part_number;
    doc.state.properties.description = body.description;
    doc.state.properties.custom = body.properties;
    body.drawing.check().map_err(|flaw| LoadError {
        key: "err_file_format",
        problem: Some(Problem::Product {
            key: flaw.key,
            detail: flaw.detail,
        }),
    })?;
    doc.state.drawing = Some(body.drawing.into());
    doc.set_units(body.units);
    doc.mark_saved();
    Ok(doc)
}

/// The text a source document's fingerprint is taken over: what decides its
/// geometry (its features, parameters and the play of its holes; a product's
/// components and placements), not its name or file facts.
pub fn source_text(doc: &Document) -> String {
    let s = &doc.state;
    let mut text = serde_json::to_string(&s.features).unwrap_or_default();
    text.push_str(&serde_json::to_string(&s.parameters).unwrap_or_default());
    text.push_str(&crate::shape_text::play_text(doc));
    if !s.notes.is_empty() {
        text.push_str(&serde_json::to_string(&s.notes).unwrap_or_default());
    }
    if let Some(p) = &s.product {
        // Another version, or a new one, leaves this one as it is.
        let mut p = (**p).clone();
        p.versions = None;
        text.push_str(&serde_json::to_string(&p).unwrap_or_default());
    }
    text
}
