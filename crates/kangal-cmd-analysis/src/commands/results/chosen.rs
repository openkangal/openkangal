// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study, the mode and the value that Values at Points and Values along
//! a Path read, and the rows that choose them.

use super::super::analysis_cases::{Cases, KEY as CASES};
use super::super::analysis_setup::write;
use super::picture_rows::{fitting, known_in};
use super::{directions, shown_of, shown_row};
use crate::analysis::{FieldId, ItemId, KeptResult, Shown, Shows, SystemAxes, Values, LIFE_TURN};
use crate::analysis_state::{current_solution, solved};
use crate::command::{Cx, Field, FieldValue};
use crate::i18n::Lang;
use crate::picture::{Solved, Words};
use crate::units::NumberFormat;

pub(super) const NAME: &str = "f_ana_picture_name";
/// Which of the steps is read, by what they are.
const MODE: &str = "f_ana_mode_number";
const STATE: &str = "f_ana_state_number";
const MOMENT: &str = "f_ana_moment_number";

#[derive(Default)]
pub(super) struct Chosen {
    /// The kept values that are changed, and their name.
    pub(super) editing: Option<(ItemId, String)>,
    cases: Cases,
    pub(super) solved: Option<Solved>,
    shows: Shows,
    pub(super) shown: Shown,
    pub(super) step: usize,
    /// The one a study is first looked at for.
    telling: usize,
    step_key: &'static str,
    /// The directions of components; none: the axes of the part.
    pub(super) system: Option<SystemAxes>,
    pub(super) format: NumberFormat,
    pub(super) lang: Lang,
}

impl Chosen {
    /// Starts on the current study, or on what Definition was called on:
    /// that comes back.
    pub(super) fn begin(&mut self, cx: &mut Cx) -> Result<Option<KeptResult>, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let first = solved(a, &cx.analysis).ok_or("err_ana_no_result")?;
        let edited = cx.analysis.edit.take();
        self.cases = Cases::of(cx, |s| current_solution(a, s, &cx.analysis).is_some());
        self.cases.choose(first);
        let found = edited.and_then(|id| {
            let mut all = a.studies.iter();
            all.find_map(|s| Some((s.id, s.kept_of(id)?.clone())))
        });
        let kept = found.map(|(study, kept)| {
            self.cases.choose(study);
            self.editing = Some((kept.id, kept.name));
            kept.what
        });
        self.read(cx);
        if self.solved.is_none() {
            return Err("err_ana_no_result");
        }
        if kept.is_none() {
            self.step = self.telling;
            self.show_known();
        }
        Ok(kept)
    }

    /// Reads a value the step has, where a study is first looked at.
    fn show_known(&mut self) {
        let steps = self.solved.as_ref().map(|s| &s.fields.steps);
        let step = steps.and_then(|all| all.get(self.step));
        self.shown = known_in(self.shown, self.shows, step);
    }

    /// Reads the solution as it is now: nothing once it is out of date.
    pub(super) fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let a = cx.doc.analysis();
        let study = a.and_then(|a| Some((a, a.study(self.cases.chosen()?)?)));
        self.solved = study.and_then(|(a, s)| Solved::of(a, s, &cx.analysis));
        self.shows = study.map_or(Shows::Stress, |(_, s)| s.kind.about().shows);
        let values = study.and_then(|(_, s)| Some(&s.solution.as_ref()?.values));
        self.telling = values.map_or(0, |v| v.telling_step());
        self.step_key = match values {
            Some(Values::Nonlinear(_)) => STATE,
            Some(Values::Heat(_) | Values::Impact(_) | Values::Flow(_)) => MOMENT,
            _ => MODE,
        };
        self.step = self.step.min(self.steps().saturating_sub(1));
        let steps = self.solved.as_ref().map(|s| &s.fields.steps);
        let shown = steps.and_then(|all| all.get(self.step));
        if shown.is_some_and(|s| !s.voltage.is_empty()) {
            self.shows = Shows::HeatOfCurrent;
        }
        if shown.is_some_and(|s| s.form(FieldId(&LIFE_TURN)).is_some()) {
            self.shows = Shows::LifeTurning;
        }
        self.shown = fitting(self.shown, self.shows);
    }

    /// The study that is read.
    pub(super) fn study(&self) -> Option<ItemId> {
        self.cases.chosen()
    }

    fn steps(&self) -> usize {
        self.solved.as_ref().map_or(1, |s| s.fields.steps.len())
    }

    pub(super) fn words(&self) -> Words<'_> {
        Words {
            lang: self.lang,
            format: &self.format,
        }
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        self.push_study_rows(out);
        self.push_value_rows(out);
    }

    /// Does the stress of the study add up to forces?
    pub(super) fn has_forces(&self) -> bool {
        self.shows.has_forces()
    }

    /// The study and its step.
    pub(super) fn push_study_rows(&self, out: &mut Vec<Field>) {
        if self.editing.is_some() {
            out.push(Field {
                key: NAME,
                value: FieldValue::Edit,
            });
        } else {
            self.cases.push_field(out);
        }
        if self.steps() > 1 {
            out.push(Field {
                key: self.step_key,
                value: FieldValue::Integer {
                    value: self.step as i64 + 1,
                    min: 1,
                    max: self.steps() as i64,
                },
            });
        }
    }

    /// The value that is read, and the directions of a component.
    pub(super) fn push_value_rows(&self, out: &mut Vec<Field>) {
        out.push(shown_row(self.shown, self.shows, true));
        if let Some(s) = self.solved.as_ref().filter(|_| self.shown.is_component()) {
            directions::push_rows(self.system, &s.reference, out);
        }
    }

    pub(super) fn rows(&self, key: &str) -> Vec<crate::command::ListRow> {
        match (key, &self.solved) {
            (directions::SYSTEM, Some(s)) => directions::rows(&s.reference, self.lang),
            _ => self.cases.rows(),
        }
    }

    /// False when `key` is no list of these.
    pub(super) fn select(&mut self, cx: &Cx, key: &str, row: Option<usize>) -> bool {
        if let (directions::SYSTEM, Some(i), Some(s)) = (key, row, &self.solved) {
            directions::choose(&mut self.system, &s.reference, i);
            return true;
        }
        if key != CASES {
            return false;
        }
        self.cases.select(row);
        self.read(cx);
        self.step = self.telling.min(self.steps().saturating_sub(1));
        self.show_known();
        true
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&mut self, key: &str, value: FieldValue) -> bool {
        if let Some(shown) = shown_of(key, value, self.shows) {
            self.shown = shown;
            return true;
        }
        if directions::set(&mut self.system, key, value) {
            return true;
        }
        if let (MODE | STATE | MOMENT, FieldValue::Integer { value, .. }) = (key, value) {
            self.step = value.clamp(1, self.steps() as i64) as usize - 1;
            return true;
        }
        false
    }

    pub(super) fn name(&self) -> String {
        self.editing
            .as_ref()
            .map_or_else(String::new, |e| e.1.clone())
    }

    pub(super) fn set_name(&mut self, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        if text.is_empty() {
            return Err("err_ana_no_name");
        }
        if let Some(editing) = &mut self.editing {
            text.clone_into(&mut editing.1);
        }
        Ok(())
    }

    /// Keeps `what` in the tree, in place of what is changed.
    pub(super) fn keep(&self, cx: &mut Cx, what: KeptResult) -> Result<(), &'static str> {
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        match &self.editing {
            Some((id, name)) => {
                let mut all = next.studies.iter_mut().flat_map(|s| &mut s.kept);
                if let Some(kept) = all.find(|k| k.id == *id) {
                    kept.name.clone_from(name);
                    kept.what = what;
                }
            }
            None => {
                let study = self.cases.chosen().ok_or("err_ana_no_result")?;
                next.keep(study, what);
            }
        }
        write(cx, next);
        Ok(())
    }
}
