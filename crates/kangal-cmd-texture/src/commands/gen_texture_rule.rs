// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a fill by a rule (docs/design/implicit-core.md, "Fills by a
//! rule"): the share of solid in place of a wall, faces without a skin, one
//! side of the sheet solid, cells round an axis, loose and flat struts. And
//! how a pattern stands on its faces (docs/design/surface-texture.md).

use super::{
    infill, length, number, placement, GenTextureCommand, GtTool, BOX_DIRECTION, BOX_OPEN,
    DIRECTION, RADIUS, SKIN, WALL,
};
use crate::body::Failure;
use crate::command::{Cx, Field, FieldValue, SelItem, Unit};
use crate::implicit::{
    Ends, Generator, Grade, Lattice, SurfacePattern, BRIDGE, ENDS, FLAT, LEAST_ROUND, ONE_SIDE,
    ROUND, ROUND_EVEN, SHARE,
};
use crate::naming::SubName;
use crate::surface_texture::{INVERTED, MIDDLE, ONCE, PATTERN_TURN};

/// What sets the wall or the radius: its size or the share ([`WALLS_BY`]).
pub const WALL_BY: &str = "f_gt_wall_by";
pub const GOAL: &str = "f_gt_share_goal";
/// The wall, or the radius, that leaves this share.
pub const WALL_USED: &str = "f_gt_wall_used";
pub const RADIUS_USED: &str = "f_gt_radius_used";
/// The box of the faces without a skin.
pub const OPEN: &str = "f_gt_open";
pub const ONE_SIDE_ROW: &str = "f_gt_one_side";
/// How the cells run ([`RUNS`]), how many make a turn, and where they are as
/// wide as asked.
pub const RUN: &str = "f_gt_run";
pub const ROUND_ROW: &str = "f_gt_round";
pub const TRUE_RADIUS: &str = "f_gt_true_radius";
pub const ENDS_ROW: &str = "f_gt_ends";
pub const FLAT_ROW: &str = "f_gt_flat";
pub const BRIDGE_ROW: &str = "f_gt_bridge";
/// Struts wholly inside, and those left out.
pub const STRUTS: &str = "f_gt_struts";
pub const LEFT_OUT: &str = "f_gt_struts_out";
pub const NET: &str = "f_gt_struts_net";
/// How a picture stands.
pub const ONCE_ROW: &str = "f_gt_once";
pub const MIDDLE_ROWS: [&str; 2] = ["f_gt_middle_u", "f_gt_middle_v"];
pub const INVERTED_ROW: &str = "f_gt_inverted";

pub const WALLS_BY: &[&str] = &["gt_wall_size", "gt_wall_share"];
pub const RUNS: &[&str] = &["gt_run_straight", "gt_run_round", "gt_run_round_even"];
/// The last only for cells of cube edges.
pub const ALL_ENDS: &[&str] = &["gt_ends_stay", "gt_ends_drop", "gt_ends_net"];
const FEW_ENDS: &[&str] = &["gt_ends_stay", "gt_ends_drop"];

/// What a new choice begins with: a fifth solid; about as many cells round as
/// a tube of 60 has cells of 10; the slope and the bridge printers manage.
const USUAL_SHARE: f64 = 20.0;
const USUAL_ROUND: f64 = 20.0;
const USUAL_BRIDGE: f64 = 5.0;

/// The parameter a row edits.
pub(super) fn name(key: &str) -> Option<&'static str> {
    Some(match key {
        GOAL => SHARE,
        ROUND_ROW => ROUND,
        FLAT_ROW => FLAT,
        BRIDGE_ROW => BRIDGE,
        _ => {
            return MIDDLE_ROWS
                .iter()
                .position(|k| *k == key)
                .map(|i| MIDDLE[i])
        }
    })
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    Field {
        key,
        value: FieldValue::Choice { options, selected },
    }
}

fn reading(key: &'static str, value: f64) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value,
            unit: Unit::Length,
            approx: true,
        },
    }
}

fn on(key: &'static str, value: bool) -> Field {
    Field {
        key,
        value: FieldValue::Bool(value),
    }
}

impl GenTextureCommand {
    fn is_fill(&self) -> bool {
        self.tool.grades() || self.tool == GtTool::VoronoiFill
    }

    /// Are faces without a skin chosen here?
    pub(super) fn opens(&self) -> bool {
        self.is_fill() && self.data.rule("Skin") > 0.0
    }

    /// Does a rule read the direction box?
    pub(super) fn rules_direct(&self) -> bool {
        self.tool.grades() && (self.data.is_round() || self.data.rule(FLAT) > 0.0)
    }

    /// Is a row under More set otherwise than it begins?
    pub(super) fn is_bent(&self) -> bool {
        [ONE_SIDE, ROUND, ENDS, FLAT]
            .iter()
            .any(|name| self.data.rule(name) > 0.0)
    }

    /// Does the cell grade along a direction? Not when it runs round an axis,
    /// nor with one side solid.
    pub(super) fn grades_cell(&self) -> bool {
        self.tool == GtTool::TpmsFill && !self.data.is_round() && self.data.rule(ONE_SIDE) == 0.0
    }

    /// The first rows of a fill, with the share in place of the wall when it
    /// is asked for.
    pub(super) fn with_share(&self, rows: Vec<Field>) -> Vec<Field> {
        if !self.is_fill() {
            return rows;
        }
        let by_share = self.data.rule(SHARE) > 0.0;
        let mut out = Vec::with_capacity(rows.len() + 3);
        for row in rows {
            let skin = row.key == SKIN;
            if row.key != WALL && row.key != RADIUS {
                out.push(row);
            } else {
                // A size read from a field says how thick, not how much.
                if self.data.grading.thickness != Grade::Stored {
                    out.push(choice(WALL_BY, WALLS_BY, usize::from(by_share)));
                }
                if by_share {
                    out.push(number(GOAL, self.data.rule(SHARE)));
                    let used = if row.key == WALL {
                        WALL_USED
                    } else {
                        RADIUS_USED
                    };
                    let made = self.outcome().and_then(|o| o.made());
                    out.extend(made.and_then(|p| p.size).map(|v| reading(used, v)));
                } else {
                    out.push(row);
                }
            }
            if skin && self.opens() {
                out.push(self.box_row(OPEN, BOX_OPEN));
            }
        }
        out
    }

    /// The rows under More of a TPMS or Lattice Fill.
    pub(super) fn rule_rows(&self) -> Vec<Field> {
        let rule = |name: &str| self.data.rule(name);
        let round = self.data.is_round();
        let mut rows = Vec::new();
        if self.tool == GtTool::TpmsFill {
            rows.push(on(ONE_SIDE_ROW, rule(ONE_SIDE) > 0.0));
        }
        let run = match (round, rule(ROUND_EVEN) > 0.0) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        rows.push(choice(RUN, RUNS, run));
        if round {
            rows.push(number(ROUND_ROW, rule(ROUND)));
            rows.extend(self.data.true_radius().map(|r| reading(TRUE_RADIUS, r)));
        } else if self.tool == GtTool::LatticeFill {
            rows.extend(self.strut_rows());
        }
        if self.rules_direct() && !self.data.grading.is_linear() {
            rows.push(self.box_row(DIRECTION, BOX_DIRECTION));
        }
        if !round {
            rows.extend(placement::rows(&self.data));
        }
        rows
    }

    fn strut_rows(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        if self.data.rule("Skin") <= 0.0 {
            let cubes = self.data.generator == Generator::LatticeFill(Lattice::Cubic);
            let options = if cubes { ALL_ENDS } else { FEW_ENDS };
            let selected = match self.data.ends() {
                Ends::Stay => 0,
                Ends::Drop => 1,
                Ends::Net => 2,
            };
            rows.push(choice(ENDS_ROW, options, selected.min(options.len() - 1)));
        }
        let flat = self.data.rule(FLAT);
        rows.push(Field {
            key: FLAT_ROW,
            value: FieldValue::Angle(flat),
        });
        if flat > 0.0 {
            rows.push(length(BRIDGE_ROW, self.data.rule(BRIDGE)));
        }
        let made = self.outcome().and_then(|o| o.made());
        if let Some(kept) = made.and_then(|p| p.struts.as_ref()) {
            let count = |key, n| Field {
                key,
                value: FieldValue::Count(n),
            };
            rows.push(count(STRUTS, kept.whole));
            let cut = match self.data.ends() {
                Ends::Drop => kept.cut,
                _ => 0,
            };
            rows.push(count(LEFT_OUT, kept.flat + kept.loose + cut));
            if kept.net > 0 {
                rows.push(count(NET, kept.net));
            }
        }
        rows
    }

    /// How a pattern stands on its faces.
    pub(super) fn stand_rows(&self) -> Vec<Field> {
        let rule = |name: &str| self.data.rule(name);
        let mut rows = Vec::new();
        // Voronoi cells have no direction.
        if self.data.generator != Generator::SurfaceTexture(SurfacePattern::Voronoi) {
            rows.push(Field {
                key: infill::TURN_ROW,
                value: FieldValue::Angle(rule(PATTERN_TURN)),
            });
        }
        if self.tool == GtTool::ImageTexture {
            let once = rule(ONCE) > 0.0;
            rows.push(on(INVERTED_ROW, rule(INVERTED) > 0.0));
            rows.push(on(ONCE_ROW, once));
            if once {
                rows.extend((0..2).map(|i| length(MIDDLE_ROWS[i], rule(MIDDLE[i]))));
            }
        }
        rows
    }

    /// Takes a row of this file; says whether it did.
    pub(super) fn set_rule_field(&mut self, key: &str, value: &FieldValue) -> bool {
        if self.tool.textures() {
            let (name, v) = match (key, value) {
                (infill::TURN_ROW, FieldValue::Angle(v)) => (PATTERN_TURN, *v),
                (ONCE_ROW, FieldValue::Bool(v)) => (ONCE, f64::from(*v)),
                (INVERTED_ROW, FieldValue::Bool(v)) => (INVERTED, f64::from(*v)),
                (_, FieldValue::Length(v)) if MIDDLE_ROWS.contains(&key) => {
                    (name(key).unwrap_or_default(), *v)
                }
                _ => return false,
            };
            self.data.set_rule(name, v);
            return true;
        }
        if !self.is_fill() {
            return false;
        }
        match (key, value) {
            (WALL_BY, FieldValue::Choice { selected, .. }) => self.set_wall_by(*selected == 1),
            // 0 would mean the size, which is a choice of its own.
            (GOAL, FieldValue::Number(v)) => {
                if *v > 0.0 {
                    self.data.set_rule(SHARE, *v);
                }
            }
            (ONE_SIDE_ROW, FieldValue::Bool(v)) => self.data.set_rule(ONE_SIDE, f64::from(*v)),
            (RUN, FieldValue::Choice { selected, .. }) => {
                let cells = match (*selected, self.data.is_round()) {
                    (0, _) => 0.0,
                    (_, true) => self.data.rule(ROUND),
                    (_, false) => USUAL_ROUND,
                };
                self.data.set_rule(ROUND_EVEN, f64::from(*selected == 2));
                self.data.set_rule(ROUND, cells);
            }
            (ROUND_ROW, FieldValue::Number(v)) => {
                self.data.set_rule(ROUND, v.round().max(LEAST_ROUND));
            }
            (ENDS_ROW, FieldValue::Choice { selected, .. }) => {
                self.data.set_rule(ENDS, (*selected).min(2) as f64);
            }
            (FLAT_ROW, FieldValue::Angle(v)) => {
                if self.data.param(BRIDGE).is_none() {
                    self.data.set_rule(BRIDGE, USUAL_BRIDGE);
                }
                self.data.set_rule(FLAT, v.max(0.0));
            }
            (BRIDGE_ROW, FieldValue::Length(v)) => self.data.set_rule(BRIDGE, v.max(0.0)),
            (OPEN, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.keep_out.open.clear();
                    self.data.regenerate();
                }
                if *active {
                    self.active = BOX_OPEN;
                }
            }
            _ => return false,
        }
        true
    }

    fn set_wall_by(&mut self, share: bool) {
        let now = self.data.rule(SHARE) > 0.0;
        if share && !now {
            self.data.set_rule(SHARE, USUAL_SHARE);
        } else if !share && now {
            // Goes on from the wall the share gave.
            let made = self.outcome().and_then(|o| o.made());
            if let Some(size) = made.and_then(|p| p.size) {
                let first = self.data.first_name();
                self.scale_sizes(size / self.data.rule(first));
            }
            self.data.set_rule(SHARE, 0.0);
        }
    }

    fn scale_sizes(&mut self, by: f64) {
        let first = self.data.first_name();
        for end in ["", "End", "Far"] {
            let name = format!("{first}{end}");
            if let Some(v) = self.data.param(&name) {
                self.data
                    .set_param(&name, (1000.0 * v * by).round() / 1000.0);
            }
        }
    }

    /// Another kind of cell: only cube edges can have a net.
    pub(super) fn settle_ends(&mut self) {
        let cubes = self.data.generator == Generator::LatticeFill(Lattice::Cubic);
        if !cubes && self.data.rule(ENDS) >= 2.0 {
            self.data.set_rule(ENDS, 1.0);
        }
    }

    /// A pick into the box of faces without a skin; a second takes it out.
    pub(super) fn pick_open(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub {
            name: SubName::Face(face),
            ..
        } = item
        else {
            return Err("err_gt_open_faces".into());
        };
        let body = cx.body_of_item(item).ok_or("err_gt_open_faces")?;
        match self.inputs[0] {
            None => self.inputs[0] = Some(body),
            Some(b) if b != body => return Err("err_other_body".into()),
            Some(_) => {}
        }
        let open = &mut self.data.keep_out.open;
        match open.iter().position(|f| f == face) {
            Some(i) => {
                open.remove(i);
            }
            None => open.push(*face),
        }
        self.data.regenerate();
        Ok(())
    }
}
