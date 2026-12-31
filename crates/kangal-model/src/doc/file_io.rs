// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writing a document as `.kpart` text and reading one back
//! (docs/format/kpart.md).

use super::{envelope, DocState, Document, Problem, FORMAT_NAME, FORMAT_VERSION};
use crate::i18n::{tr, Lang};
use crate::identity::FileMeta;
use crate::platform;
use serde_json::{Map, Value};

impl Document {
    /// The document as `.kpart` text, stamped with the platform's clock.
    pub fn to_json(&self) -> String {
        self.to_json_at(platform::now_utc().as_deref())
    }

    /// The document as `.kpart` text, saved at `now` (RFC 3339 UTC).
    pub fn to_json_at(&self, now: Option<&str>) -> String {
        // A product is written in its own format.
        if self.is_product() {
            return crate::product::to_json_at(self, now);
        }
        if self.is_drawing() {
            return crate::drawing::to_json_at(self, now);
        }
        if self.is_analysis() {
            return crate::analysis::to_json_at(self, now);
        }
        if self.is_design_loop() {
            return crate::design_loop::to_json_at(self, now);
        }
        let mut file = Map::new();
        file.insert("format".into(), FORMAT_NAME.into());
        file.insert("version".into(), FORMAT_VERSION.into());
        self.meta.write_envelope(&mut file, now);
        file.insert(
            "document".into(),
            serde_json::to_value(&self.state).expect("document is always serialisable"),
        );
        serde_json::to_string_pretty(&Value::Object(file)).expect("document is always serialisable")
    }

    /// Reads `.kpart` text. On failure returns the i18n key of the error.
    pub fn from_json(json: &str) -> Result<Self, &'static str> {
        Self::read(json).map_err(|e| e.key)
    }

    /// Reads `.kpart` text and checks it ([`Document::check`]). On failure
    /// says why: the i18n key, and for a file that parses but does not hold
    /// together, the first problem found.
    pub fn read(json: &str) -> Result<Self, LoadError> {
        let json = crate::format::without_bom(json);
        // A product file is read by its own reader.
        if crate::product::format_of(json).as_deref() == Some(crate::product::FORMAT_NAME) {
            return crate::product::read(json);
        }
        if crate::product::format_of(json).as_deref() == Some(crate::drawing::FORMAT_NAME) {
            return crate::drawing::read(json);
        }
        if crate::product::format_of(json).as_deref() == Some(crate::analysis::FORMAT_NAME) {
            return crate::analysis::read(json);
        }
        if crate::product::format_of(json).as_deref() == Some(crate::design_loop::FORMAT_NAME) {
            return crate::design_loop::read(json);
        }
        let doc = Self::parse(json)?;
        doc.check().map_err(|problem| LoadError {
            key: "err_file_format",
            problem: Some(problem),
        })?;
        Ok(doc)
    }

    /// The part in `json`, not yet checked.
    fn parse(json: &str) -> Result<Self, LoadError> {
        let wrong = "err_file_format";
        let mut file = envelope::open(json, FORMAT_NAME, FORMAT_VERSION)?;
        let meta = FileMeta::from_envelope(file.as_object().ok_or(wrong)?);
        let mut state: DocState =
            serde_json::from_value(file["document"].take()).map_err(|_| wrong)?;
        // Constraints a writer left without a number get one.
        state.number_constraints();
        Ok(Document {
            clean: state.clone(),
            state,
            meta,
            undo: Vec::new(),
            redo: Vec::new(),
            dropped: 0,
            steps_taken: 0,
            order: Default::default(),
            lost_links: Vec::new(),
            link_states: Vec::new(),
            readings: Default::default(),
        })
    }
}

/// Why a file could not be opened: the i18n key of the notice, and what does
/// not hold together in a file that parses ([`Document::check`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadError {
    pub key: &'static str,
    pub problem: Option<Problem>,
}

impl From<&'static str> for LoadError {
    fn from(key: &'static str) -> Self {
        LoadError { key, problem: None }
    }
}

impl LoadError {
    /// The notice in `lang`: the message, then the problem.
    pub fn text(&self, lang: Lang) -> String {
        match &self.problem {
            // The message itself says where the detail goes.
            Some(problem @ Problem::Product { key, .. }) if *key == self.key => problem.text(lang),
            Some(problem) => format!("{} ({})", tr(lang, self.key), problem.text(lang)),
            None => tr(lang, self.key).to_owned(),
        }
    }
}
