// SPDX-License-Identifier: AGPL-3.0-or-later
//! Force and moment through cuts (docs/design/analysis-cut-forces.md): the
//! rows of Values along a Path that read them, and the line Results shows
//! for the plane that cuts its picture open.

use super::super::analysis_cut::Cut;
use super::numbers::push_table;
use super::Results;
use crate::analysis::{Cuts, ItemId, PathValues};
use crate::command::{Chart, Cx, Field, FieldValue};
use crate::cut_forces::{along, has_stress, of_picture, CutForces, Held};
use crate::picture::{Solved, Words};
use crate::table::{Cell, Table};
use glam::DVec3;

const READ: &str = "f_ana_path_read";
const READS: &[&str] = &["ana_read_value", "ana_read_cuts"];
const COUNT: &str = "f_ana_cut_count";
const PIECE: &str = "f_ana_cut_piece";
const AXES: &str = "f_ana_cut_axes";
const AXES_OF: &[&str] = &["ana_cut_axes_own", "ana_cut_axes_part"];
const ABOUT: &str = "f_ana_cut_about";
const ABOUTS: &[&str] = &["ana_cut_about_middle", "ana_cut_about_point"];
const POINT: [&str; 3] = [
    "f_ana_cut_about_x",
    "f_ana_cut_about_y",
    "f_ana_cut_about_z",
];
const BODIES: &str = "f_ana_cut_bodies";
const FORCES: &str = "f_ana_cut_forces";
const MOMENTS: &str = "f_ana_cut_moments";
const TABLE: &str = "f_ana_cut_table";
const DIRECTIONS: &str = "f_ana_cut_directions";
const OFF: &str = "f_ana_cut_off";
const STRESS: &str = "f_ana_cut_stress";
/// The line of Results.
pub(super) const PICTURED: &str = "f_ana_cut_through";

/// What Values along a Path knows of the cuts.
pub(super) struct CutRows {
    /// Are cuts read, not a value?
    on: bool,
    how: Cuts,
    pub(super) count: u32,
    /// Can they be read at all: has the step a stress?
    can: bool,
    held: Option<Held>,
    found: Option<CutForces>,
    table: Table,
    bodies: Table,
    charts: [Chart; 2],
    said: [Option<String>; 3],
}

impl Default for CutRows {
    fn default() -> Self {
        CutRows {
            on: false,
            how: Cuts::default(),
            count: 21,
            can: false,
            held: None,
            found: None,
            table: Table::default(),
            bodies: Table::default(),
            charts: Default::default(),
            said: Default::default(),
        }
    }
}

/// What the restraints of `study` carry and where.
fn held(cx: &Cx, study: Option<ItemId>, solved: Option<&Solved>) -> Option<Held> {
    let a = cx.doc.analysis()?;
    Held::of(a, a.study(study?)?, solved?)
}

impl CutRows {
    pub(super) fn is_on(&self) -> bool {
        self.on && self.can
    }

    /// As it is kept with the path.
    pub(super) fn kept(&self) -> Option<Cuts> {
        self.is_on().then(|| self.how.clone())
    }

    pub(super) fn load(&mut self, kept: &PathValues) {
        self.on = kept.cuts.is_some();
        if let Some(cuts) = &kept.cuts {
            (self.how, self.count) = (cuts.clone(), kept.count);
        }
    }

    /// Another study, or the same one computed again.
    pub(super) fn read(&mut self, cx: &Cx, study: Option<ItemId>, solved: Option<&Solved>) {
        self.held = held(cx, study, solved);
    }

    /// Works out the cuts of `path`.
    pub(super) fn update(
        &mut self,
        solved: &Solved,
        path: &PathValues,
        words: &Words,
    ) -> Result<(), &'static str> {
        (self.found, self.table) = (None, Table::default());
        (self.charts, self.said) = Default::default();
        let found = along(solved, path, self.held.as_ref())?;
        self.table = found.table(words);
        self.charts = [false, true].map(|moments| found.chart(words, moments));
        self.said = [
            found.directions_said(words),
            found.off_said(words),
            found.stress_said(words),
        ];
        self.found = Some(found);
        Ok(())
    }

    /// What the study on show offers: its bodies, and a stress or none.
    pub(super) fn offer(&mut self, solved: Option<&Solved>, step: usize, adds_up: bool) {
        self.can = adds_up && solved.is_some_and(|s| has_stress(s, step));
        let parts = solved.map_or(&[][..], |s| &s.parts);
        let known = |b: &ItemId| parts.iter().any(|p| p.body == Some(*b));
        self.how.bodies.retain(known);
        let names = parts.iter().filter(|_| parts.len() > 1);
        let counted = &self.how.bodies;
        let hidden: Vec<bool> = parts
            .iter()
            .map(|p| !counted.is_empty() && !p.body.is_some_and(|b| counted.contains(&b)))
            .collect();
        self.bodies = Table {
            heads: Vec::new(),
            rows: names.map(|p| vec![Cell::text(&p.name)]).collect(),
        }
        .with_marks(&hidden);
    }

    /// Body `row` counts or no longer counts; the last one stays.
    fn turn_body(&mut self, solved: &Solved, row: usize) {
        let all: Vec<ItemId> = solved.parts.iter().filter_map(|p| p.body).collect();
        let Some(own) = all.get(row) else { return };
        let mut counted = match self.how.bodies.is_empty() {
            true => all.clone(),
            false => std::mem::take(&mut self.how.bodies),
        };
        match counted.iter().position(|b| b == own) {
            Some(i) if counted.len() > 1 => {
                counted.remove(i);
            }
            Some(_) => {}
            None => counted.push(*own),
        }
        let whole = counted.len() == all.len();
        self.how.bodies = if whole { Vec::new() } else { counted };
    }

    /// Value or cuts: the first row under the study.
    pub(super) fn push_choice(&self, out: &mut Vec<Field>) {
        if self.can {
            let value = FieldValue::Choice {
                options: READS,
                selected: usize::from(self.on),
            };
            out.push(Field { key: READ, value });
        }
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let [min, max] = Cuts::COUNT.map(i64::from);
        let value = self.count.into();
        push(COUNT, FieldValue::Integer { value, min, max });
        push(PIECE, FieldValue::Bool(self.how.piece));
        let choice = |options, second| FieldValue::Choice {
            options,
            selected: usize::from(second),
        };
        push(AXES, choice(AXES_OF, self.how.part_axes));
        push(ABOUT, choice(ABOUTS, self.how.about.is_some()));
        for (key, v) in POINT.iter().zip(self.how.about.into_iter().flatten()) {
            push(key, FieldValue::Length(v));
        }
        push_table(out, BODIES, &self.bodies, None);
    }

    pub(super) fn push_found(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        for (key, said) in [DIRECTIONS, OFF, STRESS].into_iter().zip(&self.said) {
            if said.is_some() {
                push(key, FieldValue::Text);
            }
        }
        if self.table.rows.len() > 1 {
            push(FORCES, FieldValue::Chart);
            push(MOMENTS, FieldValue::Chart);
        }
        push_table(out, TABLE, &self.table, None);
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        let i = [DIRECTIONS, OFF, STRESS].iter().position(|k| *k == key)?;
        self.said[i].clone()
    }

    pub(super) fn table(&self, key: &str) -> Option<&Table> {
        match key {
            TABLE => Some(&self.table),
            BODIES => Some(&self.bodies),
            _ => None,
        }
    }

    /// The cuts, while they are read.
    pub(super) fn found_table(&self) -> Option<&Table> {
        self.is_on().then_some(&self.table)
    }

    pub(super) fn chart(&self, key: &str) -> Option<&Chart> {
        match key {
            FORCES => Some(&self.charts[0]),
            MOMENTS => Some(&self.charts[1]),
            _ => None,
        }
    }

    /// False when `key` is no list of these.
    pub(super) fn select(
        &mut self,
        solved: Option<&Solved>,
        key: &str,
        row: Option<usize>,
    ) -> bool {
        if key != BODIES {
            return false;
        }
        if let (Some(solved), Some(row)) = (solved, row) {
            self.turn_body(solved, row);
        }
        true
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let typed = POINT.iter().position(|k| *k == key);
        match (key, value) {
            (READ, FieldValue::Choice { selected, .. }) => self.on = selected == 1,
            (COUNT, FieldValue::Integer { value, .. }) => {
                let [least, most] = Cuts::COUNT.map(i64::from);
                self.count = value.clamp(least, most) as u32;
            }
            (PIECE, FieldValue::Bool(on)) => self.how.piece = on,
            (AXES, FieldValue::Choice { selected, .. }) => self.how.part_axes = selected == 1,
            (ABOUT, FieldValue::Choice { selected, .. }) => {
                self.how.about = (selected == 1).then(|| self.how.about.unwrap_or_default());
            }
            (_, FieldValue::Length(v)) if v.is_finite() => match (typed, &mut self.how.about) {
                (Some(i), Some(about)) => about[i] = v,
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    /// The path the cuts stand on, and the middle of each.
    pub(super) fn middles(&self) -> Vec<DVec3> {
        let all = self.found.iter().flat_map(|f| &f.cuts);
        all.filter_map(|c| Some(c.through?.middle)).collect()
    }

    /// The line the cuts stand on.
    pub(super) fn line(&self) -> Vec<DVec3> {
        let all = self.found.iter().flat_map(|f| &f.cuts);
        all.map(|c| c.at).collect()
    }
}

impl Results {
    /// What passes through the plane that cuts the picture open, as a table
    /// of one line; empty when it is not cut or its stress adds up to nothing.
    pub(super) fn through_picture(&self, cx: &Cx) -> Table {
        let plane = Cut::from(self.picture.cut).plane();
        let (Some(plane), Some(solved)) = (plane, &self.solved) else {
            return Table::default();
        };
        if !self.shows().has_forces() {
            return Table::default();
        }
        let held = held(cx, self.cases.chosen(), Some(solved));
        let step = self.picture.step;
        let found = of_picture(solved, step, plane, &self.picture.bodies, held.as_ref());
        found.map_or_else(Table::default, |f| f.table(&self.words()))
    }
}
