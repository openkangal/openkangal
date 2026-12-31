// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that cut a part open for the view (docs/design/
//! analysis-options.md, "Section"): the plane square to an axis or to a
//! direction of one's own, where it is, and which side stays. Mesh Quality and Results share them.

use crate::analysis::CutAt;
use crate::command::{Field, FieldValue};
use glam::DVec3;

const PLANE: &str = "f_ana_cut";
const AT: &str = "f_ana_cut_at";
const OTHER: &str = "f_ana_cut_other";
const PLANES: &[&str] = &[
    "ana_cut_none",
    "ana_cut_x",
    "ana_cut_y",
    "ana_cut_z",
    "ana_cut_own",
];
/// The place of the last one.
const OWN: usize = 4;
const WAY: [&str; 3] = ["f_ana_cut_way_x", "f_ana_cut_way_y", "f_ana_cut_way_z"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cut {
    /// 0: none, else the axis the plane is square to, from 1; [`OWN`]: it is
    /// square to `way`.
    plane: usize,
    /// Of any length but 0 for a direction of one's own.
    way: DVec3,
    at: f64,
    /// What lies on the far side of the axis stays, not the near one.
    other: bool,
}

impl From<Option<CutAt>> for Cut {
    fn from(kept: Option<CutAt>) -> Cut {
        kept.map_or_else(Cut::default, |k| Cut {
            plane: k.normal.map_or(usize::from(k.axis) + 1, |_| OWN),
            way: k.normal.map_or(DVec3::ZERO, DVec3::from),
            at: k.at,
            other: k.far,
        })
    }
}

impl Cut {
    /// As a kept picture holds it.
    pub(crate) fn kept(&self) -> Option<CutAt> {
        let own = self.plane == OWN;
        Some(CutAt {
            axis: if own {
                0
            } else {
                self.plane.checked_sub(1)? as u8
            },
            at: self.at,
            far: self.other,
            normal: own.then(|| self.way.to_array()),
        })
    }

    /// Is the plane square to a direction of one's own?
    pub(crate) fn is_own(&self) -> bool {
        self.plane == OWN
    }

    /// The plane through `point` square to `way`.
    pub(crate) fn through(point: DVec3, way: DVec3) -> Option<Cut> {
        let unit = way.try_normalize().filter(|_| point.is_finite())?;
        Some(Cut {
            plane: OWN,
            way: unit,
            at: point.dot(unit),
            other: false,
        })
    }

    /// Puts it square to `way`, through `middle`.
    fn turn(&mut self, way: DVec3, middle: DVec3) {
        if let Some(turned) = Cut::through(middle, way) {
            // As it was typed, not made to a length of 1.
            (self.plane, self.way, self.at) = (OWN, way, turned.at);
        }
    }

    pub(crate) fn push_fields(&self, out: &mut Vec<Field>) {
        let plane = FieldValue::Choice {
            options: PLANES,
            selected: self.plane,
        };
        let mut push = |key, value| out.push(Field { key, value });
        push(PLANE, plane);
        if self.is_own() {
            for (key, v) in WAY.iter().zip(self.way.to_array()) {
                push(key, FieldValue::Number(v));
            }
        }
        if self.plane > 0 {
            push(AT, FieldValue::Length(self.at));
            push(OTHER, FieldValue::Bool(self.other));
        }
    }

    /// Row `key` changed; a new plane goes through the middle of `bounds`.
    /// False when the row is none of these.
    pub(crate) fn set(&mut self, key: &str, value: FieldValue, bounds: (DVec3, DVec3)) -> bool {
        let middle = (bounds.0 + bounds.1) / 2.0;
        match (key, value) {
            (PLANE, FieldValue::Choice { selected, .. }) if selected == OWN => {
                // From where it stands, for the person to turn it.
                if !self.is_own() {
                    let way = self
                        .plane
                        .checked_sub(1)
                        .map_or(DVec3::X, |k| DVec3::AXES[k]);
                    self.turn(way, middle);
                }
            }
            (key, FieldValue::Number(v)) if v.is_finite() && WAY.contains(&key) => {
                let mut way = self.way;
                way[WAY.iter().position(|k| *k == key).unwrap_or(0)] = v;
                // Three zeros are no direction: the plane stays.
                self.turn(way, middle);
            }
            (PLANE, FieldValue::Choice { selected, .. }) if selected < PLANES.len() => {
                if selected > 0 && selected != self.plane {
                    self.at = middle[selected - 1];
                }
                self.plane = selected;
            }
            (AT, FieldValue::Length(v)) if v.is_finite() => self.at = v,
            (OTHER, FieldValue::Bool(on)) => self.other = on,
            _ => return false,
        }
        true
    }

    /// A point of the plane and the direction taken away.
    pub(crate) fn plane(&self) -> Option<[DVec3; 2]> {
        Some(self.kept()?.plane())
    }
}
