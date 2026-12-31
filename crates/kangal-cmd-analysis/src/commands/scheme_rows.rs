// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows for the reaction scheme of a flame (docs/design/reaction-schemes.md): one file with
//! the steps, a second one with the heats of the gases where the first does not have them.

use crate::analysis::{HeldScheme, Study, StudyKind};
use crate::command::{Cx, Field, FieldValue, FileRequest};
use kangal_burn::scheme::Scheme;

const STEPS: &str = "f_ana_scheme";
const STEPS_FILE: &str = "f_ana_scheme_file";
const HEATS: &str = "f_ana_scheme_heats";
const HEATS_FILE: &str = "f_ana_scheme_heats_file";
const PROBLEM: &str = "f_ana_scheme_problem";
const ENDINGS: &[&str] = &["dat", "inp", "txt", "mech", "chem", "therm"];

/// The scheme while its study is set up. One that is no longer asked for stays, should the
/// user go back to it.
#[derive(Default)]
pub(super) struct SchemeRows {
    held: Option<HeldScheme>,
    /// What the file of the heats is called.
    heats: String,
    /// In a line: its gases and steps, or why it cannot be read.
    read: Option<Result<String, String>>,
    /// The name of the file whose text comes next.
    file: Option<String>,
}

impl SchemeRows {
    pub(super) fn of(study: &Study) -> SchemeRows {
        let mut out = SchemeRows {
            held: study.scheme.clone(),
            ..SchemeRows::default()
        };
        out.look();
        out
    }

    fn look(&mut self) {
        self.read = self.held.as_ref().map(|h| {
            if !h.is_usable() {
                return Err("it is empty or too large".to_owned());
            }
            let s = Scheme::read(&h.text, &h.heats).map_err(|e| e.to_string())?;
            let count = [s.gases.len(), s.steps.len()];
            Ok(format!(
                "{}: {} gases, {} reactions",
                h.name, count[0], count[1]
            ))
        });
    }

    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        if !kind.asks_scheme() {
            return;
        }
        let mut push = |key, value| out.push(Field { key, value });
        let button = FieldValue::Button { enabled: true };
        push(STEPS, FieldValue::Text);
        push(STEPS_FILE, button);
        push(HEATS, FieldValue::Text);
        push(HEATS_FILE, button);
        if let Some(Err(_)) = self.read {
            push(PROBLEM, FieldValue::Text);
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        match key {
            STEPS => Some(match (&self.read, &self.held) {
                (Some(Ok(said)), _) => said.clone(),
                (Some(Err(_)), Some(h)) => h.name.clone(),
                _ => String::new(),
            }),
            HEATS => {
                let own = self.held.as_ref().is_some_and(|h| !h.heats.is_empty());
                Some(match (own, self.heats.is_empty()) {
                    (true, true) => "read".to_owned(),
                    (true, false) => self.heats.clone(),
                    (false, _) => String::new(),
                })
            }
            PROBLEM => self.read.as_ref()?.as_ref().err().cloned(),
            _ => None,
        }
    }

    pub(super) fn press(&self, cx: &mut Cx, key: &str) {
        let field = match key {
            STEPS_FILE => STEPS,
            HEATS_FILE => HEATS,
            _ => return,
        };
        cx.file_request = Some(FileRequest::Text {
            field,
            extensions: ENDINGS,
        });
    }

    /// The user chose the file at `location` for row `key`; its text follows.
    pub(super) fn file_chosen(&mut self, key: &str, location: &str) {
        if matches!(key, STEPS | HEATS) {
            let name = location.rsplit(['/', '\\']).next().unwrap_or("");
            self.file = Some(name.to_owned());
        }
    }

    /// The text of row `key`; false when it is another's.
    pub(super) fn set_text(&mut self, kind: StudyKind, key: &str, text: &str) -> bool {
        if !kind.asks_scheme() || !matches!(key, STEPS | HEATS) {
            return false;
        }
        let file = self.file.take().filter(|n| !n.is_empty());
        let held = self.held.get_or_insert_with(|| HeldScheme {
            name: String::new(),
            text: String::new(),
            heats: String::new(),
        });
        if key == STEPS {
            held.name = file.unwrap_or_else(|| "Scheme".to_owned());
            text.clone_into(&mut held.text);
        } else {
            self.heats = file.unwrap_or_default();
            text.clone_into(&mut held.heats);
        }
        if held.text.is_empty() && held.heats.is_empty() {
            self.held = None;
        }
        self.look();
        true
    }

    /// As it goes into a study of `kind`; one that is asked for has to be there and whole.
    pub(super) fn kept(&self, kind: StudyKind) -> Result<Option<HeldScheme>, &'static str> {
        match (kind.asks_scheme(), &self.read) {
            (true, None) => Err("err_ana_scheme_missing"),
            (true, Some(Err(_))) => Err("err_ana_scheme"),
            (true, Some(Ok(_))) => Ok(self.held.clone()),
            // Kept as it is, unless it cannot be stored.
            (false, _) => Ok(self.held.clone().filter(HeldScheme::is_usable)),
        }
    }
}
