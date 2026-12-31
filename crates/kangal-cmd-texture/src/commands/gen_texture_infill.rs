// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Infill rows of the Generative Texture dialog (docs/design/infill.md):
//! the pattern, its density or cell, the build direction, the skins, how the
//! wall changes, and the density that came out.

use super::{
    length, number, GenTextureCommand, GtTool, BOX_DIRECTION, BOX_FACES, CELL, DIRECTION, FACES,
    GRADE, RANGE, TYPE, WALL, WALL_END, WALL_FAR, WALL_MOST,
};
use crate::command::{Cx, Field, FieldValue, Unit};
use crate::doc::FeatureId;
use crate::implicit::{
    self, FillShare, Grade, ImplicitBody, InfillPattern, Param, DENSITY, NEAR, SHARE, SKINS, TURN,
    WALL_NEAR,
};

/// What sets the cell: the density or its size ([`SIZES`]).
pub const SIZE_BY: &str = "f_gt_size_by";
pub const DENSITY_ROW: &str = "f_gt_density";
/// The cell a density gives.
pub const CELL_USED: &str = "f_gt_cell_used";
pub const TURN_ROW: &str = "f_gt_turn";
pub const SKIN_ROWS: [&str; 3] = ["f_gt_skin_side", "f_gt_skin_top", "f_gt_skin_bottom"];
pub const WALL_NEAR_ROW: &str = "f_gt_wall_near";
pub const NEAR_ROW: &str = "f_gt_near";
/// How much of the inside, and of the whole body, is solid, percent.
pub const SHARE_INSIDE: &str = "f_gt_share_inside";
pub const SHARE_PART: &str = "f_gt_share_part";

/// The patterns, in the order of [`InfillPattern::ALL`].
pub const PATTERNS: &[&str] = &[
    "gt_infill_lines",
    "gt_infill_grid",
    "gt_infill_triangles",
    "gt_infill_triangles_hexagons",
    "gt_infill_honeycomb",
    "gt_infill_wavy",
    "gt_infill_cross",
    "gt_infill_corner_cubes",
    "gt_infill_quarter_cubes",
    "gt_infill_space_honeycomb",
    "gt_infill_rings",
    "gt_infill_spiral",
    "gt_infill_tree",
];
pub const SIZES: &[&str] = &["gt_size_density", "gt_size_cell"];
/// How the wall changes; the last only when the feature keeps a field.
pub const WALLS: &[&str] = &[
    "gt_grade_constant",
    "gt_grade_linear",
    "gt_grade_faces",
    "gt_grade_near",
    "gt_grade_stored",
];
const WALLS_OWN: &[&str] = &[
    "gt_grade_constant",
    "gt_grade_linear",
    "gt_grade_faces",
    "gt_grade_near",
];
const NEAR_CHOICE: usize = 3;
/// The density and the depth a new choice begins with.
const USUAL_DENSITY: f64 = 20.0;
const USUAL_NEAR: f64 = 10.0;

pub(super) fn started() -> ImplicitBody {
    ImplicitBody::infill(InfillPattern::Honeycomb, None, USUAL_DENSITY, 1.0, 2.0)
}

/// The parameter row `key` edits.
pub(super) fn name(key: &str) -> Option<&'static str> {
    Some(match key {
        DENSITY_ROW => DENSITY,
        TURN_ROW => TURN,
        WALL_NEAR_ROW => WALL_NEAR,
        NEAR_ROW => NEAR,
        _ => return SKIN_ROWS.iter().position(|k| *k == key).map(|i| SKINS[i]),
    })
}

fn percent(key: &'static str, share: f64) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value: (1000.0 * share).round() / 10.0,
            unit: Unit::Of(crate::units::Quantity::Real),
            approx: true,
        },
    }
}

impl GenTextureCommand {
    fn infill_value(&self, name: &str) -> f64 {
        self.data.param(name).unwrap_or(0.0)
    }

    fn put_param(&mut self, name: &str, value: f64) {
        if !self.data.set_param(name, value) {
            self.data.params.push(Param {
                name: name.into(),
                value,
            });
        }
    }

    pub(super) fn infill_rows(&self) -> Vec<Field> {
        let p = |n: &str| self.infill_value(n);
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        let own = self.data.infill_pattern();
        let at = InfillPattern::ALL.iter().position(|x| Some(*x) == own);
        let by_density = p(DENSITY) != 0.0;
        let mut rows = vec![
            choice(TYPE, PATTERNS, at.unwrap_or(0)),
            choice(SIZE_BY, SIZES, usize::from(!by_density)),
        ];
        if by_density {
            rows.push(number(DENSITY_ROW, p(DENSITY)));
            rows.extend(self.data.infill_cell().map(|cell| Field {
                key: CELL_USED,
                value: FieldValue::Reading {
                    value: cell,
                    unit: Unit::Length,
                    approx: true,
                },
            }));
        } else {
            rows.push(length(CELL, p("Cell")));
        }
        rows.push(length(WALL, p("Wall")));
        rows.push(self.box_row(DIRECTION, BOX_DIRECTION));
        rows.push(Field {
            key: TURN_ROW,
            value: FieldValue::Angle(p(TURN)),
        });
        rows.extend((0..3).map(|i| length(SKIN_ROWS[i], p(SKINS[i]))));
        rows.extend(self.wall_rows());
        rows.extend(self.keep_rows());
        rows
    }

    fn wall_rows(&self) -> Vec<Field> {
        let p = |n: &str| self.infill_value(n);
        let near = p(NEAR) > 0.0;
        let selected = match self.data.grading.thickness {
            _ if near => NEAR_CHOICE,
            Grade::Constant => 0,
            Grade::Linear => 1,
            Grade::Faces => 2,
            Grade::Stored => 4,
        };
        let options = if self.data.has_stored_sizes() {
            WALLS
        } else {
            WALLS_OWN
        };
        let mut rows = vec![Field {
            key: GRADE,
            value: FieldValue::Choice { options, selected },
        }];
        match selected {
            1 => rows.push(length(WALL_END, p("WallEnd"))),
            2 => {
                rows.push(self.box_row(FACES, BOX_FACES));
                rows.push(length(WALL_FAR, p("WallFar")));
                rows.push(length(RANGE, p("Range")));
            }
            NEAR_CHOICE => {
                rows.push(length(WALL_NEAR_ROW, p(WALL_NEAR)));
                rows.push(length(NEAR_ROW, p(NEAR)));
            }
            4 => rows.push(length(WALL_MOST, p("WallMost"))),
            _ => {}
        }
        rows
    }

    pub(super) fn share_rows(&self) -> Vec<Field> {
        let made = self.outcome().and_then(|o| o.made());
        let Some(share) = made.and_then(|p| p.share) else {
            return Vec::new();
        };
        let mut rows: Vec<Field> = (share.inside.iter())
            .map(|v| percent(SHARE_INSIDE, *v))
            .collect();
        rows.push(percent(SHARE_PART, share.part));
        rows
    }

    /// Takes a row that is more than a number; says whether it did.
    pub(super) fn set_infill_field(&mut self, key: &str, value: &FieldValue) -> bool {
        if self.tool != GtTool::Infill {
            return false;
        }
        match (key, value) {
            (TYPE, FieldValue::Choice { selected, .. }) => {
                let all = InfillPattern::ALL;
                self.data.set_infill(all[(*selected).min(all.len() - 1)]);
            }
            (SIZE_BY, FieldValue::Choice { selected, .. }) => {
                let by_density = self.infill_value(DENSITY) != 0.0;
                if *selected == 1 && by_density {
                    // Goes on from the cell the density gave.
                    if let Some(cell) = self.data.infill_cell() {
                        self.put_param("Cell", (100.0 * cell).round() / 100.0);
                    }
                    self.put_param(DENSITY, 0.0);
                } else if *selected == 0 && !by_density {
                    self.put_param(DENSITY, USUAL_DENSITY);
                }
            }
            (DENSITY_ROW, FieldValue::Number(v)) => {
                // 0 would mean the cell, which is a choice of its own.
                if *v > 0.0 {
                    self.put_param(DENSITY, *v);
                }
            }
            (GRADE, FieldValue::Choice { selected, .. }) => self.set_wall_choice(*selected),
            (NEAR_ROW, FieldValue::Length(v)) => {
                if *v > 0.0 {
                    self.put_param(NEAR, *v);
                }
            }
            (k, FieldValue::Length(v) | FieldValue::Angle(v)) if name(k).is_some() => {
                self.put_param(name(k).unwrap_or_default(), *v);
            }
            _ => return false,
        }
        self.data.regenerate();
        true
    }

    fn set_wall_choice(&mut self, selected: usize) {
        let near = selected == NEAR_CHOICE;
        let wall = self.infill_value("Wall");
        if near {
            if self.data.param(WALL_NEAR).is_none() {
                self.put_param(WALL_NEAR, 2.0 * wall);
            }
            self.put_param(NEAR, USUAL_NEAR);
        } else if self.data.param(NEAR).is_some() {
            self.put_param(NEAR, 0.0);
        }
        let mut grading = self.data.grading.clone();
        grading.thickness = match selected {
            1 => Grade::Linear,
            2 => Grade::Faces,
            4 if self.data.has_stored_sizes() => Grade::Stored,
            _ => Grade::Constant,
        };
        self.data.set_grading(grading);
        if self.data.grading.thickness == Grade::Faces {
            self.active = BOX_FACES;
        }
    }

    /// The density of what the dialog makes now.
    pub(super) fn share_of(&self, cx: &Cx, data: &ImplicitBody) -> Option<FillShare> {
        // A fill set by its wall is not counted: that would slow its preview.
        let asked = self.tool.keeps() && data.rule(SHARE) > 0.0;
        if self.tool != GtTool::Infill && !asked {
            return None;
        }
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        implicit::fill_share(&cx.doc, &cx.build, data, &body)
    }
}
