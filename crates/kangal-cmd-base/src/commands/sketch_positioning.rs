// SPDX-License-Identifier: AGPL-3.0-or-later
//! The positioning rows of the Sketch Positioning dialog (Positioned Sketch
//! and Change Sketch Support): type, origin, orientation and the Swap and
//! Reverse boxes (docs/design/sketch-positioning.md).

use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::doc::Reference;
use crate::sketch_positioning::Positioning;

const TYPES: [&str; 3] = ["pos_sliding", "pos_positioned", "pos_isolated"];
const SLIDING: usize = 0;
const POSITIONED: usize = 1;
const ISOLATED: usize = 2;

/// What the origin reference gives (i18n keys).
const ORIGINS: [&str; 4] = [
    "pos_origin_point",
    "pos_origin_middle",
    "pos_origin_cross",
    "pos_origin_centre",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Box_ {
    Origin,
    Along,
    Cross,
}

/// What the user has chosen about a sketch's positioning so far.
#[derive(Clone, Debug, Default)]
pub(super) struct PositionRows {
    /// An index into [`TYPES`].
    kind: usize,
    value: Positioning,
    /// What each box shows.
    shown: [Option<Pick>; 3],
    /// What the origin reference gives, an index into [`ORIGINS`].
    origin: usize,
    active: Option<Box_>,
    /// The orientation is given by a plane.
    along_plane: bool,
    /// The orientation is given by a face that is not flat.
    along_face: bool,
}

impl PositionRows {
    /// The rows of a new Positioned Sketch.
    pub fn positioned() -> Self {
        PositionRows {
            kind: POSITIONED,
            ..Default::default()
        }
    }

    /// The rows showing what a sketch has.
    pub fn of(positioning: Option<&Positioning>) -> Self {
        PositionRows {
            kind: match positioning {
                Some(p) if p.fixed.is_some() => ISOLATED,
                Some(_) => POSITIONED,
                None => SLIDING,
            },
            origin: match positioning {
                Some(p) if p.origin_cross.is_some() => 2,
                Some(p) if p.origin_middle => 1,
                Some(p) if p.origin_centre => 3,
                _ => 0,
            },
            value: positioning.cloned().unwrap_or_default(),
            along_plane: positioning.is_some_and(|p| p.along_trace),
            along_face: positioning.is_some_and(|p| p.along_normal),
            ..Default::default()
        }
    }

    /// The positioning to store: `None` for Sliding. An isolated sketch is
    /// not described here (`isolated`).
    pub fn value(&self) -> Option<Positioning> {
        (self.kind == POSITIONED).then(|| Positioning {
            fixed: None,
            ..self.value.clone()
        })
    }

    /// Is the sketch to stay where it is whatever changes?
    pub fn isolated(&self) -> bool {
        self.kind == ISOLATED
    }

    /// Does one of its boxes take the next click?
    pub fn picking(&self) -> bool {
        self.kind == POSITIONED && self.active.is_some()
    }

    /// Another box of the dialog takes the next click.
    pub fn leave(&mut self) {
        self.active = None;
    }

    /// Puts a clicked item into the active box.
    pub fn pick(&mut self, cx: &Cx, item: &SelItem) {
        let (Some(slot), Some(reference)) =
            (self.active, crate::transformation::reference_of(item))
        else {
            return;
        };
        let shown = crate::measure::pick_of(cx, item);
        match slot {
            Box_::Origin => {
                self.value.origin = Some(reference);
                self.shown[0] = shown;
                self.active = Some(if self.origin == 2 {
                    Box_::Cross
                } else {
                    Box_::Along
                });
            }
            Box_::Cross => {
                self.value.origin_cross = Some(reference);
                self.shown[2] = shown;
                self.active = Some(Box_::Along);
            }
            Box_::Along => {
                // A plane alone can be meant by its trace.
                let geometry = crate::transformation::item_geometry(cx, item);
                let plane = matches!(geometry, Some(crate::transformation::Geometry::Plane(_)));
                self.value.along_trace &= plane;
                self.along_plane = plane;
                let face = matches!(reference, Reference::Sub(crate::naming::SubName::Face(_)));
                self.along_face = face && !plane;
                // A face without an axis has only its normal to give.
                let no_axis = geometry.as_ref().and_then(|g| g.direction()).is_none();
                self.value.along_normal = self.along_face && (self.value.along_normal || no_axis);
                self.value.along = Some(reference);
                self.shown[1] = shown;
                self.active = None;
            }
        }
    }

    pub fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![row(
            "f_pos_type",
            FieldValue::Choice {
                options: &TYPES,
                selected: self.kind,
            },
        )];
        if self.kind != POSITIONED {
            return rows;
        }
        let slot = |key, shown: Option<Pick>, at, stored: &Option<Reference>| {
            row(
                key,
                FieldValue::Slot {
                    // A stored reference shows as its feature.
                    filled: shown.or_else(|| {
                        let f = *stored.as_ref()?.features().first()?;
                        Some(Pick::Feature(f))
                    }),
                    active: self.active == Some(at),
                },
            )
        };
        rows.push(slot(
            "f_pos_origin",
            self.shown[0],
            Box_::Origin,
            &self.value.origin,
        ));
        rows.push(row(
            "f_pos_origin_kind",
            FieldValue::Choice {
                options: &ORIGINS,
                selected: self.origin,
            },
        ));
        if self.origin == 2 {
            rows.push(slot(
                "f_pos_origin_cross",
                self.shown[2],
                Box_::Cross,
                &self.value.origin_cross,
            ));
        }
        rows.push(slot(
            "f_pos_along",
            self.shown[1],
            Box_::Along,
            &self.value.along,
        ));
        if self.along_plane {
            rows.push(row(
                "f_pos_along_trace",
                FieldValue::Bool(self.value.along_trace),
            ));
        }
        if self.along_face {
            rows.push(row(
                "f_pos_along_normal",
                FieldValue::Bool(self.value.along_normal),
            ));
        }
        for (key, on) in [
            ("f_pos_along_v", self.value.along_v),
            ("f_pos_swap", self.value.swap),
            ("f_pos_reverse_h", self.value.reverse_h),
            ("f_pos_reverse_v", self.value.reverse_v),
        ] {
            rows.push(row(key, FieldValue::Bool(on)));
        }
        rows
    }

    /// Takes the value of one of its rows; false for another row.
    pub fn set_field(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            ("f_pos_type", FieldValue::Choice { selected, .. }) => {
                self.kind = (*selected).min(TYPES.len() - 1);
                self.active = None;
            }
            ("f_pos_origin_kind", FieldValue::Choice { selected, .. }) => {
                self.origin = (*selected).min(ORIGINS.len() - 1);
                self.value.origin_middle = self.origin == 1;
                self.value.origin_centre = self.origin == 3;
                if self.origin != 2 {
                    self.value.origin_cross = None;
                    self.shown[2] = None;
                }
                let next = if self.origin == 2 && self.value.origin.is_some() {
                    Box_::Cross
                } else {
                    Box_::Origin
                };
                self.active = Some(next);
            }
            ("f_pos_along_trace", FieldValue::Bool(v)) => self.value.along_trace = *v,
            ("f_pos_along_normal", FieldValue::Bool(v)) => self.value.along_normal = *v,
            (
                "f_pos_origin" | "f_pos_along" | "f_pos_origin_cross",
                FieldValue::Slot { filled, active },
            ) => {
                let at = match key {
                    "f_pos_origin" => 0,
                    "f_pos_along" => 1,
                    _ => 2,
                };
                let slot = [Box_::Origin, Box_::Along, Box_::Cross][at];
                if filled.is_none() {
                    self.shown[at] = None;
                    match slot {
                        Box_::Origin => self.value.origin = None,
                        Box_::Along => self.value.along = None,
                        Box_::Cross => self.value.origin_cross = None,
                    }
                }
                if *active {
                    self.active = Some(slot);
                }
            }
            ("f_pos_along_v", FieldValue::Bool(v)) => self.value.along_v = *v,
            ("f_pos_swap", FieldValue::Bool(v)) => self.value.swap = *v,
            ("f_pos_reverse_h", FieldValue::Bool(v)) => self.value.reverse_h = *v,
            ("f_pos_reverse_v", FieldValue::Bool(v)) => self.value.reverse_v = *v,
            _ => return false,
        }
        true
    }
}
