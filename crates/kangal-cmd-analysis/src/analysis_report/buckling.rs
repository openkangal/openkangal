// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the report says of a buckling case (docs/design/study-kinds.md,
//! "Buckling"): does the part give way, and is that before the material does?

use super::{note, Of, Report};
use crate::analysis::BucklingValues;
use crate::analysis_sensors::safety;
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

/// Below this the factor is no comfort: real parts are never quite straight.
const SMALL: f64 = 3.0;

impl Report<'_> {
    pub(super) fn buckling_summary(&self, of: &Of, v: &BucklingValues) -> Block {
        let Some(first) = v.first() else {
            return Block::Text(self.t("ana_note_no_buckling").to_owned());
        };
        let number = |v| self.f.result_number(Q::Real, v);
        let mut text = self.with("ana_rep_buckling", &[&number(first)]);
        let yields = of.solved.as_ref().map_or(0.0, |s| s.yields());
        if let Some(at) = safety(yields, v.max_von_mises).filter(|at| *at < first) {
            text += " ";
            text += &self.with("ana_rep_yields_first", &[&number(at)]);
        }
        let level = match first {
            f if f < 1.0 => Level::Critical,
            f if f < SMALL => Level::Warning,
            _ => Level::Note,
        };
        note(level, text)
    }
}
