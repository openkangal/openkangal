// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers, tables and curves of a described kind as the document keeps
//! them, and the forms that say what they are.

use super::{Form, StudyForm};
use crate::command::readable;
use crate::implicit::StoredGrid;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A table that comes out of a study.
pub struct TableForm {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// The text key of its name.
    pub name: &'static str,
    /// The text key of the head of each column and what its numbers are.
    pub columns: &'static [(&'static str, Quantity)],
    /// Is there a row for each step of the pictures? A click then shows it.
    pub of_steps: bool,
}

/// A chart that comes out of a study.
pub struct ChartForm {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// The text key of its name.
    pub name: &'static str,
    /// The text keys of the axes and what they measure.
    pub x: (&'static str, Quantity),
    pub y: (&'static str, Quantity),
    /// Even steps along the axis are even factors.
    pub logarithmic: [bool; 2],
}

/// What stands in one place of a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FormCell {
    Number(f64),
    Text(String),
}

impl From<f64> for FormCell {
    fn from(v: f64) -> FormCell {
        FormCell::Number(v)
    }
}

impl From<String> for FormCell {
    fn from(text: String) -> FormCell {
        FormCell::Text(text)
    }
}

/// A line of a chart: its name in words, such as `4 waves`, and its points
/// by rising x.
pub type Line = (String, Vec<[f64; 2]>);

/// What came out. Made with [`FormValues::of`] and the calls after it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FormValues {
    /// The name of the form.
    pub form: String,
    /// By the names in its `gives`; one that has no value is left out.
    pub numbers: BTreeMap<String, Vec<f64>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tables: BTreeMap<String, Vec<Vec<FormCell>>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub charts: BTreeMap<String, Vec<Line>>,
    /// What it means, the most important first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<Said>,
    /// The step a picture shows first.
    #[serde(default, skip_serializing_if = "is_first")]
    pub step: usize,
    /// The surface of a body that was worked out, in the coordinates of the
    /// part: what goes on into it. Distances, or as a field what the distance
    /// to the body changes by.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<StoredGrid>,
    /// Results as another program reads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<GivenFile>,
}

/// A text file that comes out of a study.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GivenFile {
    /// Without the dot; one of [`GivenFile::KNOWN`].
    pub extension: String,
    pub text: String,
}

impl GivenFile {
    /// The endings a file can have: scattering parameters by their ports,
    /// pictures, and matrices.
    pub const KNOWN: [&'static str; 22] = [
        "s1p", "s2p", "s3p", "s4p", "s5p", "s6p", "s7p", "s8p", "s9p", "s10p", "s11p", "s12p",
        "s13p", "s14p", "s15p", "s16p", "s17p", "s18p", "s19p", "s20p", "svg", "mtx",
    ];

    /// Its ending; none when it is not known.
    pub fn known(&self) -> Option<&'static str> {
        GivenFile::KNOWN.into_iter().find(|e| *e == self.extension)
    }
}

/// How much a sentence weighs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weight {
    Good,
    Note,
    Warning,
    Critical,
}

/// A sentence about the result, in words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub weight: Weight,
    pub text: String,
}

fn is_first(step: &usize) -> bool {
    *step == 0
}

impl FormValues {
    pub fn of(form: &StudyForm) -> FormValues {
        FormValues {
            form: form.id.to_owned(),
            ..FormValues::default()
        }
    }

    /// Number `id`. One that is not finite is left out: there is none.
    #[must_use]
    pub fn number(self, id: &str, v: f64) -> FormValues {
        self.numbers(id, vec![v])
    }

    #[must_use]
    pub fn numbers(mut self, id: &str, all: Vec<f64>) -> FormValues {
        if !all.is_empty() && all.iter().all(|v| v.is_finite()) {
            self.numbers.insert(id.to_owned(), all);
        }
        self
    }

    #[must_use]
    pub fn table(mut self, id: &str, rows: Vec<Vec<FormCell>>) -> FormValues {
        self.tables.insert(id.to_owned(), rows);
        self
    }

    #[must_use]
    pub fn chart(mut self, id: &str, lines: Vec<Line>) -> FormValues {
        self.charts.insert(id.to_owned(), lines);
        self
    }

    #[must_use]
    pub fn say(mut self, weight: Weight, text: impl Into<String>) -> FormValues {
        let text = readable(&text.into()).into_owned();
        self.said.push(Said { weight, text });
        self
    }

    #[must_use]
    pub fn first_shown(mut self, step: usize) -> FormValues {
        self.step = step;
        self
    }

    #[must_use]
    pub fn with_body(mut self, surface: StoredGrid) -> FormValues {
        self.body = Some(surface);
        self
    }

    #[must_use]
    pub fn with_file(mut self, extension: &str, text: String) -> FormValues {
        self.file = Some(GivenFile {
            extension: extension.to_owned(),
            text,
        });
        self
    }

    /// The form they are of, when this version knows it.
    pub fn known(&self) -> Option<&'static StudyForm> {
        StudyForm::find(&self.form)
    }

    /// Do they have only what `form` names, in the shape it says?
    pub fn fits(&self, form: &StudyForm) -> bool {
        let numbers = self.numbers.iter().all(|(id, all)| {
            let given = form.kind.gives.numbers.iter().find(|g| g.id == *id);
            given.is_some_and(|g| g.several || all.len() == 1)
        });
        let tables = self.tables.iter().all(|(id, rows)| {
            let own = form.tables.iter().find(|t| t.id == *id);
            // Columns come only behind the others: files saved before have shorter rows.
            own.is_some_and(|t| rows.iter().all(|r| r.len() <= t.columns.len()))
        });
        let charts = (self.charts.keys()).all(|id| form.charts.iter().any(|c| c.id == *id));
        self.form == form.id && numbers && tables && charts
    }
}
