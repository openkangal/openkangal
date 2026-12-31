// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest places in Solution Quality: their list, the one marked on the
//! part, and "Is this peak real?" for it (docs/design/solution-quality.md).

use crate::analysis::{HighPlace, ItemId, StressPeaks, Tried};
use crate::analysis_fields::Fields;
use crate::command::{Cx, Field, FieldValue, Overlay, RowSign};
use crate::commands::analysis_setup::write;
use crate::i18n::tr;
use crate::picture::Words;
use crate::solution_quality::peaks::{table, Stretch};
use crate::solution_quality::trial::try_place;
use crate::table::Table;
use crate::units::Quantity as Q;
use glam::DVec3;
use std::sync::Arc;

pub(super) const HIGH: &str = "f_ana_high_places";
/// The button; a long operation (`progress::is_long_button`).
pub(super) const TRY: &str = "f_ana_peak_try";
const MESHES: &str = "f_ana_peak_meshes";

/// The highest places of the judged case.
#[derive(Default)]
pub(super) struct High {
    peaks: StressPeaks,
    fields: Arc<Fields>,
    pub(super) table: Table,
    marked: Option<usize>,
    /// The marked place and the size of the elements there.
    at: Option<(DVec3, f64)>,
    /// What is written beside each on the part.
    names: Vec<String>,
    /// The meshes the marked one was tried on.
    meshes: String,
}

impl High {
    pub(super) fn of(
        a: &crate::analysis::Analysis,
        peaks: &StressPeaks,
        fields: Arc<Fields>,
        words: &Words,
    ) -> High {
        let name = |p: &HighPlace| {
            let value = words.format.result(Q::Pressure, p.von_mises);
            match p.is_false() {
                true => format!("{value}{}", tr(words.lang, "ana_mark_false")),
                false => value,
            }
        };
        High {
            table: table(a, peaks, words),
            names: peaks.highest.iter().map(name).collect(),
            peaks: peaks.clone(),
            fields,
            ..High::default()
        }
    }

    /// Marks place `row`, or none when it is marked already.
    pub(super) fn mark(&mut self, row: Option<usize>, words: &Words) {
        let known = row.filter(|r| *r < self.peaks.highest.len());
        self.marked = known.filter(|r| Some(*r) != self.marked);
        self.at = self.place().and_then(|p| {
            let at = DVec3::from(p.at);
            Some((at, Stretch::whole(&self.fields).size_at(&self.fields, at)?))
        });
        let trial = self.place().and_then(|p| p.trial.as_ref());
        let mesh = |m: &[f64; 2]| {
            let [size, value] = [(Q::Length, m[0]), (Q::Pressure, m[1])];
            let [size, value] = [size, value].map(|(q, v)| words.format.result(q, v));
            format!("{size}: {value}")
        };
        self.meshes = trial.map_or_else(String::new, |t| {
            t.meshes.iter().map(mesh).collect::<Vec<_>>().join(", ")
        });
    }

    pub(super) fn unmark(&mut self) {
        (self.marked, self.at) = (None, None);
        self.meshes.clear();
    }

    fn place(&self) -> Option<&HighPlace> {
        self.peaks.highest.get(self.marked?)
    }

    pub(super) fn marked_at(&self) -> Option<(DVec3, f64)> {
        self.at
    }

    /// `fresh`: the mesh is still the one of the solution.
    pub(super) fn push_rows(&self, fresh: bool, out: &mut Vec<Field>) {
        let rows = self.table.rows.len();
        if rows == 0 {
            return;
        }
        let selected = self.marked;
        let mut push = |key, value| out.push(Field { key, value });
        push(HIGH, FieldValue::List { rows, selected });
        let enabled = selected.is_some() && fresh;
        push(TRY, FieldValue::Button { enabled });
        if !self.meshes.is_empty() {
            push(MESHES, FieldValue::Text);
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        (key == MESHES).then(|| self.meshes.clone())
    }

    pub(super) fn sign(&self, row: usize) -> Option<RowSign> {
        let place = self.peaks.highest.get(row)?;
        let settled = matches!(
            place.trial.as_ref().map(|t| t.found),
            Some(Tried::Settled { .. })
        );
        match (place.is_false(), settled) {
            (true, _) => Some(RowSign::Warning),
            (false, true) => Some(RowSign::Good),
            (false, false) => None,
        }
    }

    pub(super) fn overlay(&self, out: &mut Overlay) {
        let marked = self
            .marked
            .and_then(|r| Some((self.place()?, self.names.get(r)?)));
        if let Some((place, name)) = marked {
            let at = DVec3::from(place.at);
            out.points.push(at);
            out.labels.push((at, name.clone()));
        }
    }

    /// Computes `study` on finer meshes around the marked place and keeps
    /// what they say with its solution. The row it was.
    pub(super) fn try_marked(&self, cx: &mut Cx, study: ItemId) -> Result<usize, &'static str> {
        let row = self.marked.ok_or("err_ana_no_spot")?;
        let place = self.place().ok_or("err_ana_no_spot")?;
        let trial = try_place(cx, study, place, &self.fields)?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let solution = next.study_mut(study).and_then(|s| s.solution.as_mut());
        let solution = solution.ok_or("err_ana_no_result")?;
        // Where they were not looked at, it has none yet.
        let peaks = solution.peaks.get_or_insert_with(|| self.peaks.clone());
        let own = peaks.highest.get_mut(row).ok_or("err_ana_no_spot")?;
        own.trial = Some(trial);
        write(cx, next);
        Ok(row)
    }
}
