// SPDX-License-Identifier: AGPL-3.0-or-later
//! Check Contacts (docs/design/analysis-bodies.md, "Check Contacts"): the
//! connections between faces as a study will find them on its meshes, with gap,
//! overlap and how each begins, before anything is computed. The gaps are drawn
//! in colours on the faces.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::NO_ANALYSIS;
use crate::analysis::Study;
use crate::analysis_make_mesh::make_mesh;
use crate::analysis_pairs::{self as pairs, Pairs};
use crate::analysis_state::{mesh_stamp, missing, Missing};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request};
use crate::i18n::{tr, Lang};
use crate::picture::Scale;
use crate::units::{NumberFormat, Quantity};
use kangal_analysis::AnalysisError;
use std::sync::Arc;

const PAIRS: &str = "f_ana_pairs";
const ALONE: &str = "f_ana_pairs_alone";
const TWICE: &str = "f_ana_pairs_twice";
const LOOK: &str = "f_ana_pairs_look";
/// The rows of the chosen pair.
const ROWS: [&str; 7] = [
    "f_ana_pair_start",
    "f_ana_pair_fault",
    "f_ana_pair_area",
    "f_ana_pair_gap",
    "f_ana_pair_drawn",
    "f_ana_pair_nodes",
    "f_ana_pair_sizes",
];

#[derive(Default)]
pub struct ContactCheck {
    cases: Cases,
    /// The mesh stamp of what was looked at last; empty: nothing.
    looked: String,
    /// `None`: the meshes are not made.
    found: Option<Pairs>,
    chosen: Option<usize>,
    fault: Option<String>,
    lang: Lang,
    format: NumberFormat,
}

/// A study of solids whose bodies hold on to each other.
fn fits(study: &Study) -> bool {
    study.needs_mesh() && study.kind.flowing().is_none()
}

impl ContactCheck {
    /// Looks at the pairs of the chosen study when its meshes are made and were
    /// not looked at yet.
    fn read(&mut self, cx: &Cx) {
        (self.lang, self.format) = (cx.options.language, cx.options.reading_format());
        let (Some(a), Some(source)) = (cx.doc.analysis(), &cx.analysis.source) else {
            return;
        };
        let Some(study) = self.cases.chosen().and_then(|id| a.study(id)) else {
            return;
        };
        let stamp = mesh_stamp(a, study, source);
        if self.looked == stamp {
            return;
        }
        self.looked = stamp;
        (self.found, self.chosen, self.fault) = (None, None, None);
        let Some(meshes) = pairs::meshes(a, study, &cx.analysis) else {
            return;
        };
        match pairs::look(a, study, &cx.analysis, &meshes) {
            Ok(own) => {
                self.chosen = (!own.names.is_empty()).then_some(0);
                self.found = Some(own);
            }
            Err(why) => self.fault = Some(why.to_string()),
        }
    }

    fn make(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let study = (self.cases.chosen().and_then(|id| a.study(id))).ok_or(NO_ANALYSIS)?;
        let id = study.id;
        let no_mesh = |m: &Missing| {
            matches!(
                m,
                Missing::Part
                    | Missing::PartNotFound(_)
                    | Missing::PartNotUpdated(_)
                    | Missing::Solid
                    | Missing::SolidFailed(_)
                    | Missing::NoBody
            )
        };
        if missing(a, study, &cx.analysis).iter().any(no_mesh) {
            return Err("err_ana_incomplete");
        }
        match make_mesh(cx, id, None) {
            Ok(()) => {
                self.looked.clear();
                self.read(cx);
            }
            Err(e) if e.why == AnalysisError::Stopped => return Err("err_ana_stopped"),
            Err(e) => self.fault = Some(e.why.to_string()),
        }
        Ok(())
    }

    fn pairs(&self) -> Option<&Pairs> {
        self.found.as_ref()
    }

    /// The rows of the chosen pair.
    fn said(&self) -> Vec<(&'static str, String)> {
        let of = || self.pairs()?.look.joints.get(self.chosen?);
        of().map_or_else(Vec::new, |p| pairs::said(p, self.lang, &self.format))
    }
}

impl Command for ContactCheck {
    fn id(&self) -> &'static str {
        "ana_contact_check"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_contact_check"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    /// The gaps are there to be looked at.
    fn needs_view(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        if a.bodies.len() < 2 {
            return Err("err_ana_one_body");
        }
        self.cases = Cases::of(cx, fits);
        if self.cases.is_empty() {
            return Err("err_ana_no_pairs_study");
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        if self.fault.is_some() {
            push("f_ana_status", FieldValue::Text);
        }
        let Some(own) = self.pairs() else {
            if self.fault.is_none() {
                push("f_ana_status", FieldValue::Info("ana_note_no_mesh"));
            }
            push(LOOK, FieldValue::Button { enabled: true });
            return out;
        };
        let list = |rows, selected| FieldValue::List { rows, selected };
        push(PAIRS, list(own.names.len(), self.chosen));
        for (key, _) in self.said() {
            push(key, FieldValue::Text);
        }
        for (key, rows) in [(ALONE, own.alone.len()), (TWICE, own.look.twice.len())] {
            if rows > 0 {
                push(key, list(rows, None));
            }
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == CASES {
            return self.cases.rows();
        }
        let Some(own) = self.pairs() else {
            return Vec::new();
        };
        match key {
            PAIRS => {
                let both = own.names.iter().zip(&own.look.joints);
                both.map(|(name, p)| {
                    text_row(format!("{name}\t{}", pairs::start(self.lang, p.start)))
                })
                .collect()
            }
            ALONE => own.alone.iter().cloned().map(text_row).collect(),
            TWICE => own.look.twice.iter().cloned().map(text_row).collect(),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        match key {
            PAIRS => ["ana_connection", "f_ana_pair_start"]
                .map(|k| tr(lang, k).to_owned())
                .into(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            CASES => {
                self.cases.select(row);
                self.read(cx);
            }
            PAIRS => self.chosen = row,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == LOOK {
            self.fault = None;
            self.make(cx)?;
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if key == "f_ana_status" {
            return self.fault.clone().unwrap_or_default();
        }
        debug_assert!(ROWS.contains(&key) || !key.starts_with("f_ana_pair_"));
        let own = self.said().into_iter().find(|r| r.0 == key);
        own.map_or_else(String::new, |r| r.1)
    }

    /// The gap in colours on the faces of the chosen pair, or of all of them.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(own) = self.pairs() else { return out };
        let all = own.look.joints.iter().enumerate();
        let shown = all.filter(|(i, _)| self.chosen.is_none_or(|c| c == *i));
        // Beside the common area there is no gap to tell.
        let pieces: Vec<_> = shown
            .flat_map(|(_, p)| &p.pieces)
            .filter_map(|(corners, gaps)| Some((*corners, [gaps[0]?, gaps[1]?, gaps[2]?])))
            .collect();
        let values = || pieces.iter().flat_map(|p| p.1);
        let least = values().fold(f64::INFINITY, f64::min);
        let most = values().fold(f64::NEG_INFINITY, f64::max);
        if least > most {
            return out;
        }
        // Red is where they press.
        let scale = Scale::even([least, most], true);
        let shaded = Arc::make_mut(&mut out.shaded);
        for (corners, gaps) in pieces {
            let middle = gaps.iter().sum::<f64>() / 3.0;
            shaded.push((corners, gaps.map(|g| scale.colour(g, middle))));
        }
        let title = tr(self.lang, "ana_pair_gap_title");
        out.legend = Some(scale.legend(title, Quantity::Length, &self.format));
        out
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
