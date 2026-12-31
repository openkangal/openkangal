// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the view dialogs.

use super::super::dim_rows::{choice, flag};
use super::super::view_set;
use super::{DetailShape, ViewCommand, Which, DETAIL_SHAPES, PLANES};
use crate::command::{Cx, Field, FieldValue, Pick};
use crate::drawing::{self, Direction};
use crate::view_pictures::CORNER_KEYS;

fn length(key: &'static str, v: f64) -> Field {
    Field {
        key,
        value: FieldValue::Length(v),
    }
}

impl ViewCommand {
    pub(super) fn dialog(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if self.has_parent_box() {
            out.push(Field {
                key: "f_drw_parent",
                value: FieldValue::Slot {
                    filled: self.parent.map(|id| Pick::Feature(drawing::item(id))),
                    active: true,
                },
            });
        }
        let lists_source =
            !self.has_parent_box() || (self.which == Which::Isometric && self.parent.is_none());
        if lists_source {
            out.push(Field {
                key: "f_drw_source",
                value: FieldValue::List {
                    rows: self.names.len(),
                    selected: self.source,
                },
            });
        }
        match self.which {
            Which::Front => {
                out.push(Field {
                    key: "f_drw_reference",
                    value: FieldValue::Slot {
                        filled: self
                            .reference
                            .as_ref()
                            .map(|_| Pick::Feature(drawing::reference_item())),
                        active: true,
                    },
                });
                out.push(Field {
                    key: "f_drw_plane",
                    value: FieldValue::Choice {
                        options: PLANES,
                        selected: self.plane,
                    },
                });
                if !self.view_names.is_empty() {
                    out.push(Field {
                        key: "f_drw_named",
                        value: FieldValue::List {
                            rows: self.view_names.len(),
                            selected: self.named_row(),
                        },
                    });
                }
            }
            Which::Projection => out.push(Field {
                key: "f_drw_direction",
                value: FieldValue::Choice {
                    options: Direction::KEYS,
                    selected: self.direction,
                },
            }),
            Which::Isometric => {
                out.push(choice("f_drw_corner", CORNER_KEYS, self.corner));
                out.push(choice(
                    "f_drw_axes_kind",
                    &["drw_axes_equal", "drw_axes_half_depth"],
                    self.half_depth as usize,
                ));
            }
            Which::Unfolded => out.push(flag("f_drw_other_side", self.flip)),
            Which::Auxiliary => {
                out.push(Field {
                    key: "f_drw_angle",
                    value: FieldValue::Angle(self.angle),
                });
                out.push(Field {
                    key: "f_drw_flip",
                    value: FieldValue::Bool(self.flip),
                });
            }
            Which::Section => {
                out.push(length("f_drw_from_x", self.from.x));
                out.push(length("f_drw_from_y", self.from.y));
                out.push(length("f_drw_to_x", self.to.x));
                out.push(length("f_drw_to_y", self.to.y));
                out.push(Field {
                    key: "f_drw_flip",
                    value: FieldValue::Bool(self.flip),
                });
                out.push(flag("f_drw_stepped", self.stepped));
                out.push(flag("f_drw_aligned", self.aligned));
                if self.stepped || self.aligned {
                    out.push(Field {
                        key: "f_drw_steps",
                        value: FieldValue::Count(self.steps.len()),
                    });
                }
            }
            Which::Detail => {
                out.push(choice(
                    "f_drw_detail_shape",
                    DETAIL_SHAPES,
                    self.shape as usize,
                ));
                if self.shape == DetailShape::Outline {
                    self.outline.fields(&mut out);
                } else {
                    out.push(length("f_drw_center_x", self.center.x));
                    out.push(length("f_drw_center_y", self.center.y));
                }
                match self.shape {
                    DetailShape::Circle => out.push(length("f_drw_radius", self.radius)),
                    DetailShape::Rectangle => out.extend([
                        length("f_drw_detail_width", 2.0 * self.half.x),
                        length("f_drw_detail_height", 2.0 * self.half.y),
                    ]),
                    DetailShape::Outline => {}
                }
            }
        }
        if matches!(
            self.which,
            Which::Front | Which::Unfolded | Which::Isometric
        ) {
            out.push(Field {
                key: "f_drw_turn",
                value: FieldValue::Angle(self.turn),
            });
        }
        out.push(Field {
            key: "f_drw_scale",
            value: FieldValue::Edit,
        });
        if !self.has_parent_box() {
            out.push(flag("f_drw_fit", self.fit));
        }
        if self.which == Which::Front {
            out.push(choice("f_drw_with", view_set::SET_KEYS, self.others));
        }
        self.room_rows(&mut out);
        self.rows.fields(&mut out);
        out
    }

    pub(super) fn set_row(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_parent", FieldValue::Slot { filled: None, .. }) => {
                self.parent = None;
                self.clicks = 0;
            }
            ("f_drw_reference", FieldValue::Slot { filled: None, .. }) => {
                self.reference = None;
                cx.drawing.picked = None;
            }
            ("f_drw_source", FieldValue::List { selected, .. }) => {
                self.source = selected.filter(|&i| i < cx.drawing.open.len());
                // Another document: the plane picked in the first is not its.
                self.reference = None;
                self.named = None;
            }
            ("f_drw_plane", FieldValue::Choice { selected, .. }) => {
                self.plane = selected.min(PLANES.len() - 1);
                self.reference = None;
                self.named = None;
            }
            ("f_drw_direction", FieldValue::Choice { selected, .. }) => {
                self.direction = selected.min(Direction::ALL.len() - 1)
            }
            ("f_drw_fit", FieldValue::Bool(b)) => self.fit = b,
            ("f_drw_with", FieldValue::Choice { selected, .. }) => {
                self.others = selected.min(view_set::SET_KEYS.len() - 1)
            }
            ("f_drw_angle", FieldValue::Angle(a)) => {
                self.angle = a;
                self.edge = None;
            }
            ("f_drw_flip" | "f_drw_other_side", FieldValue::Bool(b)) => self.flip = b,
            ("f_drw_from_x", FieldValue::Length(v)) => self.from.x = v,
            ("f_drw_from_y", FieldValue::Length(v)) => self.from.y = v,
            ("f_drw_to_x", FieldValue::Length(v)) => self.to.x = v,
            ("f_drw_to_y", FieldValue::Length(v)) => self.to.y = v,
            ("f_drw_center_x", FieldValue::Length(v)) => self.center.x = v,
            ("f_drw_center_y", FieldValue::Length(v)) => self.center.y = v,
            ("f_drw_radius", FieldValue::Length(v)) => self.radius = v,
            ("f_drw_detail_shape", FieldValue::Choice { selected, .. }) => {
                let all = [
                    DetailShape::Circle,
                    DetailShape::Rectangle,
                    DetailShape::Outline,
                ];
                self.shape = all[selected.min(2)];
                self.clicks = 0;
            }
            ("f_drw_detail_width", FieldValue::Length(v)) => self.half.x = v / 2.0,
            ("f_drw_detail_height", FieldValue::Length(v)) => self.half.y = v / 2.0,
            ("f_drw_stepped", FieldValue::Bool(b)) => {
                self.stepped = b;
                self.aligned &= !b;
                self.steps.clear();
                self.clicks = 0;
            }
            ("f_drw_aligned", FieldValue::Bool(b)) => {
                self.aligned = b;
                self.stepped &= !b;
                self.steps.clear();
                self.clicks = 0;
            }
            ("f_drw_outline_rounded", value) => {
                self.outline.set_field("f_drw_outline_rounded", value)
            }
            ("f_drw_turn", FieldValue::Angle(a)) => self.turn = a,
            ("f_drw_corner", FieldValue::Choice { selected, .. }) => {
                self.corner = selected.min(CORNER_KEYS.len() - 1)
            }
            ("f_drw_axes_kind", FieldValue::Choice { selected, .. }) => {
                self.half_depth = selected == 1
            }
            (_, value) => self.rows.set_field(key, value),
        }
    }
}
