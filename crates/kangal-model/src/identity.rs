// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who and what a document is, as the file format records it (docs/format/kpart.md):
//! a permanent id, the program that wrote the file, timestamps, reserved
//! revision metadata and the standard properties. Track P of the plan (data
//! management) builds on these; the modeller only keeps them.

use crate::platform;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The name this program writes in `written_by.application`.
pub const APPLICATION: &str = crate::name::SHOWN;

/// The standard document properties (what a drawing title block and a vault
/// both read). Stored in the document, so changing them is an undoable edit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Properties {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The name of the part's material: written by Apply Material
    ///  (crate::material), which keeps the material itself in
    /// `DocState::materials`; read-only in Properties.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Nomenclature: the generic name of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nomenclature: Option<String>,
    /// The revision label shown in a title block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Definition: what the document is, in a sentence. A product keeps
    /// its own in the product document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    /// Source: made, bought or unknown. A product keeps its own in the
    /// product document.
    #[serde(
        default,
        skip_serializing_if = "crate::product::SourceKind::is_unknown"
    )]
    pub source: crate::product::SourceKind,
    /// Free key / value pairs for anything else.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom: BTreeMap<String, String>,
}

impl Properties {
    pub fn is_empty(&self) -> bool {
        *self == Properties::default()
    }
}

/// The program that last wrote the file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrittenBy {
    pub application: String,
    pub version: String,
}

impl WrittenBy {
    /// This build.
    pub fn this_build() -> WrittenBy {
        WrittenBy {
            application: APPLICATION.into(),
            version: crate::version::NUMBER.into(),
        }
    }
}

/// The program a file names in its `written_by`, for a person: "OpenKangal
/// 0.9.0"; one that names none was made by "another version".
pub fn maker(written_by: &Value) -> String {
    // It comes from a file: one short line, whatever stands there.
    let word = |key: &str| {
        let text = written_by.get(key)?.as_str()?;
        let shown = text.chars().filter(|c| !c.is_control()).take(40);
        let text: String = shown.collect();
        Some(text.trim().to_owned()).filter(|t| !t.is_empty())
    };
    match (word("application"), word("version")) {
        (program, Some(version)) => {
            format!("{} {version}", program.as_deref().unwrap_or(APPLICATION))
        }
        (_, None) => format!("another version of {APPLICATION}"),
    }
}

/// The part of the file envelope that is about the file, not the model. Not
/// part of the undo history.
#[derive(Clone, Debug, PartialEq)]
pub struct FileMeta {
    /// Permanent id of this document. Given at creation, kept by Save and
    /// Save As; a copy of the document gets a new one (`as_copy`).
    pub id: String,
    /// The id of the document this one was copied from.
    pub origin: Option<String>,
    pub written_by: Option<WrittenBy>,
    /// RFC 3339 UTC times; absent when the platform had no clock.
    pub created: Option<String>,
    pub modified: Option<String>,
    /// Reserved (label, author, date, comment, content_hash): kept verbatim,
    /// never interpreted.
    pub revision: Option<Value>,
    /// Envelope fields this version does not know, kept for writing back.
    pub extra: Map<String, Value>,
}

/// The envelope keys this version knows.
const KNOWN: [&str; 9] = [
    "format",
    "version",
    "id",
    "origin",
    "written_by",
    "created",
    "modified",
    "revision",
    "document",
];

impl FileMeta {
    /// The identity of a document created now.
    pub fn new() -> FileMeta {
        FileMeta {
            id: platform::new_uuid(),
            origin: None,
            written_by: None,
            created: platform::now_utc(),
            modified: None,
            revision: None,
            extra: Map::new(),
        }
    }

    /// Reads the envelope fields; a file without an id (written by
    /// hand or by a script) gets one now, which it keeps from then on.
    pub fn from_envelope(file: &Map<String, Value>) -> FileMeta {
        let text = |key: &str| file.get(key).and_then(Value::as_str).map(str::to_owned);
        FileMeta {
            id: text("id")
                .filter(|id| !id.is_empty())
                .unwrap_or_else(platform::new_uuid),
            origin: text("origin"),
            written_by: file
                .get("written_by")
                .and_then(|w| serde_json::from_value(w.clone()).ok()),
            created: text("created"),
            modified: text("modified"),
            revision: file.get("revision").filter(|r| !r.is_null()).cloned(),
            extra: file
                .iter()
                .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }

    /// The envelope fields as written now (`now`: the time of the save).
    pub fn write_envelope(&self, file: &mut Map<String, Value>, now: Option<&str>) {
        for (k, v) in &self.extra {
            file.insert(k.clone(), v.clone());
        }
        file.insert("id".into(), self.id.clone().into());
        let mut put = |key: &str, value: Option<Value>| {
            if let Some(v) = value {
                file.insert(key.into(), v);
            }
        };
        put("origin", self.origin.clone().map(Value::from));
        put(
            "written_by",
            serde_json::to_value(WrittenBy::this_build()).ok(),
        );
        put("created", self.created.clone().map(Value::from));
        put(
            "modified",
            now.map(Value::from)
                .or_else(|| self.modified.clone().map(Value::from)),
        );
        put("revision", self.revision.clone());
    }

    /// Notes that the file was written now by this build (after a save).
    pub fn record_save(&mut self, now: Option<String>) {
        self.written_by = Some(WrittenBy::this_build());
        if now.is_some() {
            self.modified = now;
        }
    }

    /// The identity of a copy of this document: a new id that remembers where
    /// it came from, and no revision. New From and Save As New Document use it.
    pub fn as_copy(&self) -> FileMeta {
        FileMeta {
            id: platform::new_uuid(),
            origin: Some(self.id.clone()),
            created: platform::now_utc(),
            modified: None,
            // A copy has no revision yet (docs/format/kpart.md, Revision).
            revision: None,
            ..self.clone()
        }
    }
}

impl Default for FileMeta {
    fn default() -> Self {
        FileMeta::new()
    }
}
