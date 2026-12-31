// SPDX-License-Identifier: AGPL-3.0-or-later
//! The buttons of the Control Points dialog that make the net finer and keep
//! what was edited (docs/design/match-and-fill.md).

use super::*;
use crate::freeform::{new_knot, CpStage};

const ADD: [&str; 2] = ["f_ff_cp_add_u", "f_ff_cp_add_v"];
const RAISE: [&str; 2] = ["f_ff_cp_raise_u", "f_ff_cp_raise_v"];
const BACK: &str = "f_ff_cp_add_back";
const TOLD: &str = "f_ff_cp_net_now";

/// No degree is raised past this by hand.
const MOST_DEGREE: usize = 9;

impl FreeformCommand {
    fn degree(&self, dir: usize) -> usize {
        match &self.input {
            Some(Input::Curve(c)) => c.degree(),
            Some(Input::Surface(s, _)) => s.degree()[dir],
            None => 0,
        }
    }

    pub(super) fn stage_rows(&self, skin: bool) -> Vec<Field> {
        let button = |key, enabled| Field {
            key,
            value: FieldValue::Button { enabled },
        };
        let mut out = vec![Field {
            key: TOLD,
            value: FieldValue::Text,
        }];
        let ready = self.input.is_some();
        for d in 0..if skin { 2 } else { 1 } {
            out.push(button(ADD[d], ready));
            let more = ready && self.degree(d) < MOST_DEGREE;
            out.push(button(RAISE[d], more));
        }
        out.push(button(BACK, !self.points.stages.is_empty()));
        out
    }

    pub(super) fn stage_text(&self, key: &str) -> Option<String> {
        if key != TOLD {
            return None;
        }
        let net = self.input.as_ref().map(Input::net);
        Some(match (net, &self.input) {
            (Some([n, _]), Some(Input::Curve(c))) => format!("{n} ({})", c.degree()),
            (Some([n, m]), Some(Input::Surface(s, _))) => {
                let [p, q] = s.degree();
                format!("{n} × {m} ({p}, {q})")
            }
            _ => String::new(),
        })
    }

    /// One of the buttons here pressed; false for another.
    pub(super) fn press_stage(&mut self, key: &str) -> bool {
        if key == BACK {
            // The edits of the net before come back; those on the finer one go.
            if let Some(last) = self.points.stages.pop() {
                self.points.net = last.net;
                self.points.edits = last.edits;
                self.aimless = false;
            }
            return true;
        }
        let add = ADD.iter().position(|k| *k == key);
        let raise = RAISE.iter().position(|k| *k == key);
        let (Some(dir), Some(input)) = (add.or(raise), &self.input) else {
            return add.or(raise).is_some();
        };
        let mut stage = CpStage {
            net: input.net(),
            ..CpStage::default()
        };
        if raise.is_some() {
            stage.raise[dir] = 1;
        } else {
            let beside = self.points.edits.last().filter(|_| !self.aimless);
            let Some(t) = new_knot(input, dir, beside.map(|e| e.index[dir])) else {
                return true;
            };
            stage.knots[dir].push(t);
            // Both halves of a net that is edited alike stay alike.
            if self.points.symmetry.is_some() && (2.0 * t - 1.0).abs() > 1e-6 {
                stage.knots[dir].push(1.0 - t);
            }
        }
        stage.edits = std::mem::take(&mut self.points.edits);
        stage.edits.retain(CpEdit::moves);
        self.points.stages.push(stage);
        self.points.net = [0, 0];
        self.aimless = false;
        true
    }
}
