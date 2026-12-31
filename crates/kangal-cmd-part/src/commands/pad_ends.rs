// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Pad and Pocket about their ends (docs/design/extrude-ends.md):
//! what the length of a mirrored extent means, where the extrusion begins, the
//! points its limits end at, what is outside the outline, and further faces.

use crate::command::{number_text, Cx, Field, FieldValue, Pick, SelItem, FIELD_DECIMALS};
use crate::doc::{ExtrudeEnds, Extrusion, Reference};
use crate::extrude::Kind;
use crate::transformation::{item_geometry, reference_of, Geometry};

const WHOLE: &str = "f_extrude_whole";
/// The row that says both lengths.
pub const SUM: &str = "f_extrude_sum";
const BEGIN: &str = "f_extrude_begin";
const OUTSIDE: &str = "f_extrude_outside";
/// The box of further faces.
pub const FACES: &str = "f_extrude_faces";
/// The boxes of the points the first and the second limit end at.
pub const POINTS: [&str; 2] = ["f_limit_point", "f_limit_point2"];

/// What the length of a mirrored extent is of.
const LENGTH_OF: &[&str] = &["ew_each_side", "ew_both_sides"];

/// The values of the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PadEnds {
    pub data: ExtrudeEnds,
}

impl PadEnds {
    pub fn of(ext: &Extrusion) -> PadEnds {
        PadEnds {
            data: ext.ends.clone(),
        }
    }

    pub fn write(&self, ext: &mut Extrusion) {
        ext.ends = self.data.clone();
        ext.ends.whole &= ext.mirrored;
        // Only a face has faces beside it.
        if ext.profile_in_sketch() {
            ext.ends.faces.clear();
        }
    }

    /// Is a row under More in use?
    pub fn refined(&self) -> bool {
        self.data.begin.is_some() || self.data.outside || !self.data.faces.is_empty()
    }

    pub fn points(&self) -> [Option<&Reference>; 2] {
        [self.data.point.as_ref(), self.data.point2.as_ref()]
    }

    pub fn point_mut(&mut self, second: bool) -> &mut Option<Reference> {
        match second {
            true => &mut self.data.point2,
            false => &mut self.data.point,
        }
    }

    /// The rows below Mirrored extent.
    pub fn whole_rows(&self) -> Vec<Field> {
        vec![
            Field {
                key: WHOLE,
                value: FieldValue::Choice {
                    options: LENGTH_OF,
                    selected: usize::from(self.data.whole),
                },
            },
            Field {
                key: SUM,
                value: FieldValue::Text,
            },
        ]
    }

    /// `40 mm: 20 + 20`, for the length typed.
    pub fn sum(&self, length: f64) -> String {
        let side = if self.data.whole {
            length / 2.0
        } else {
            length
        };
        let text = |v: f64| number_text(v, FIELD_DECIMALS);
        format!("{} mm: {} + {}", text(2.0 * side), text(side), text(side))
    }

    /// The rows under More. `on_face`: the profile is a face or a curve;
    /// `pick` and `active`: what the box of further faces shows.
    pub fn more_rows(
        &self,
        kind: Kind,
        on_face: bool,
        pick: Option<Pick>,
        active: bool,
    ) -> Vec<Field> {
        let mut rows = vec![Field {
            key: BEGIN,
            value: FieldValue::Length(self.data.begin.unwrap_or(0.0)),
        }];
        if kind == Kind::Pocket {
            rows.push(Field {
                key: OUTSIDE,
                value: FieldValue::Bool(self.data.outside),
            });
        }
        if on_face {
            rows.push(Field {
                key: FACES,
                value: FieldValue::Slot {
                    filled: pick,
                    active,
                },
            });
        }
        rows
    }

    /// Takes a row's new value; `false` when `key` is another row.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (WHOLE, FieldValue::Choice { selected, .. }) => self.data.whole = *selected == 1,
            (BEGIN, FieldValue::Length(v)) => self.data.begin = (*v != 0.0).then_some(*v),
            (OUTSIDE, FieldValue::Bool(v)) => self.data.outside = *v,
            _ => return false,
        }
        true
    }

    /// A planar face goes into the box of further faces, out of it when it is
    /// there already.
    pub fn take_face(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        use crate::naming::SubName;
        let flat = matches!(item_geometry(cx, item), Some(Geometry::Plane(_)));
        let face = reference_of(item)
            .filter(|r| flat && matches!(r, Reference::Sub(SubName::Face(_))))
            .ok_or("err_extrude_face_kind")?;
        let faces = &mut self.data.faces;
        match faces.iter().position(|f| *f == face) {
            Some(i) => {
                faces.remove(i);
            }
            None => faces.push(face),
        }
        Ok(())
    }
}

/// The point a picked object stands for, as the end of a limit.
pub fn point_of(cx: &Cx, item: &SelItem) -> Option<Reference> {
    match item_geometry(cx, item) {
        Some(Geometry::Point(_)) => reference_of(item),
        _ => None,
    }
}
