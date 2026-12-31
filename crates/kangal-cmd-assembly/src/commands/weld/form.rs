// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kind and the sizes of a weld as the dialog has them: every kind keeps
//! its own while another is looked at.

use crate::command::{Field, FieldValue};
use crate::welds::section::{fillet, leg_of, usual_throat, Groove};
use crate::welds::{Bead, Size};

const KIND: &str = "f_weld_kind";
const BY: &str = "f_weld_by";
const THROAT: &str = "f_weld_throat";
const LEG: &str = "f_weld_leg";
const FIRST: &str = "f_weld_leg_first";
const SECOND: &str = "f_weld_leg_second";
const GAP: &str = "f_weld_gap";
const LAND: &str = "f_weld_land";
const ANGLE: &str = "f_weld_angle";
const RADIUS: &str = "f_weld_radius";
const PARTLY: &str = "f_weld_partly";
const DEPTH: &str = "f_weld_depth";
pub(super) const RAISED: &str = "f_weld_raised";

const KINDS: &[&str] = &[
    "weld_fillet",
    "weld_square",
    "weld_v",
    "weld_double_v",
    "weld_half_v",
    "weld_j",
    "weld_u",
];
const SIZES: &[&str] = &["weld_by_throat", "weld_by_leg", "weld_by_legs"];

/// The i18n key of the kind of `bead`.
pub(super) fn kind_of(bead: &Bead) -> &'static str {
    match bead {
        Bead::Fillet { .. } => KINDS[0],
        Bead::Butt { groove, .. } => {
            let at = Groove::ALL.iter().position(|g| g == groove);
            KINDS[1 + at.unwrap_or(0)]
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Form {
    /// `None`: a fillet.
    groove: Option<Groove>,
    /// A place in [`SIZES`].
    by: usize,
    /// The throat or a leg, and the leg along the second part.
    size: f64,
    second: f64,
    raised: f64,
    gap: f64,
    land: f64,
    angle: f64,
    radius: f64,
    partly: bool,
    depth: f64,
    /// A size was typed: none is proposed any more.
    own: bool,
}

impl Default for Form {
    fn default() -> Form {
        Form {
            groove: None,
            by: 0,
            size: 3.0,
            second: 3.0,
            raised: 0.0,
            gap: 2.0,
            land: 1.0,
            angle: Groove::V.usual_angle(),
            radius: 6.0,
            partly: false,
            depth: 5.0,
            own: false,
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Form {
    pub fn read(bead: &Bead) -> Form {
        let mut f = Form {
            own: true,
            ..Form::default()
        };
        match *bead {
            Bead::Fillet { size, raised } => {
                f.raised = raised;
                (f.by, f.size, f.second) = match size {
                    Size::Throat(a) => (0, a, a),
                    Size::Leg(z) => (1, z, z),
                    Size::Legs(a, b) => (2, a, b),
                };
            }
            Bead::Butt {
                groove,
                gap,
                land,
                angle,
                radius,
                depth,
            } => {
                (f.groove, f.gap, f.partly) = (Some(groove), gap, depth.is_some());
                f.depth = depth.unwrap_or(f.depth);
                if f.has_land() {
                    f.land = land;
                }
                if groove != Groove::Square {
                    f.angle = angle;
                }
                if f.is_round() {
                    f.radius = radius;
                }
            }
        }
        f
    }

    fn has_land(&self) -> bool {
        !self.partly && self.groove.is_some_and(|g| g != Groove::Square)
    }

    fn is_round(&self) -> bool {
        matches!(self.groove, Some(Groove::J | Groove::U))
    }

    pub fn bead(&self) -> Bead {
        let when = |on: bool, v: f64| if on { v } else { 0.0 };
        match self.groove {
            None => Bead::Fillet {
                size: match self.by {
                    0 => Size::Throat(self.size),
                    1 => Size::Leg(self.size),
                    _ => Size::Legs(self.size, self.second),
                },
                raised: self.raised,
            },
            Some(groove) => Bead::Butt {
                groove,
                gap: self.gap,
                land: when(self.has_land(), self.land),
                angle: when(groove != Groove::Square, self.angle),
                radius: when(self.is_round(), self.radius),
                depth: self.partly.then_some(self.depth),
            },
        }
    }

    /// Takes the throat to start from for a plate `thickness` thick in a corner
    /// of `angle`. True when that changed the size.
    pub fn propose(&mut self, thickness: f64, angle: f64) -> bool {
        if self.own || self.groove.is_some() || thickness <= 0.0 {
            return false;
        }
        let a = usual_throat(thickness);
        let size = if self.by == 0 { a } else { leg_of(a, angle) };
        let changed = (size - self.size).abs() > 1e-9;
        (self.size, self.second) = (size, size);
        changed
    }

    pub fn is_fillet(&self) -> bool {
        self.groove.is_none()
    }

    pub fn raised(&self) -> f64 {
        self.raised
    }

    pub fn rows(&self) -> Vec<Field> {
        let at = |g: Groove| Groove::ALL.iter().position(|o| *o == g).unwrap_or(0);
        let kind = FieldValue::Choice {
            options: KINDS,
            selected: self.groove.map_or(0, |g| 1 + at(g)),
        };
        let mut out = vec![row(KIND, kind)];
        let mut add = |key, v| out.push(row(key, FieldValue::Length(v)));
        let Some(groove) = self.groove else {
            match self.by {
                0 => add(THROAT, self.size),
                1 => add(LEG, self.size),
                _ => {
                    add(FIRST, self.size);
                    add(SECOND, self.second);
                }
            }
            let by = FieldValue::Choice {
                options: SIZES,
                selected: self.by,
            };
            out.insert(1, row(BY, by));
            return out;
        };
        add(GAP, self.gap);
        if self.has_land() {
            add(LAND, self.land);
        }
        if self.is_round() {
            add(RADIUS, self.radius);
        }
        if groove != Groove::Square {
            out.push(row(ANGLE, FieldValue::Angle(self.angle)));
        }
        out.push(row(PARTLY, FieldValue::Bool(self.partly)));
        if self.partly {
            out.push(row(DEPTH, FieldValue::Length(self.depth)));
        }
        out
    }

    /// Takes a row; `angle` is that of the corner. False: it is not one of these.
    pub fn set(&mut self, key: &str, value: &FieldValue, angle: f64) -> bool {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                let groove = selected.checked_sub(1).and_then(|i| Groove::ALL.get(i));
                if self.groove != groove.copied() {
                    self.groove = groove.copied();
                    self.angle = groove.map_or(self.angle, |g| g.usual_angle());
                }
            }
            (BY, FieldValue::Choice { selected, .. }) => self.measure_by(*selected, angle),
            (THROAT | LEG | FIRST, FieldValue::Length(v)) => (self.size, self.own) = (*v, true),
            (SECOND, FieldValue::Length(v)) => (self.second, self.own) = (*v, true),
            (GAP, FieldValue::Length(v)) => self.gap = *v,
            (LAND, FieldValue::Length(v)) => self.land = *v,
            (RADIUS, FieldValue::Length(v)) => self.radius = *v,
            (DEPTH, FieldValue::Length(v)) => self.depth = *v,
            (RAISED, FieldValue::Length(v)) => self.raised = *v,
            (ANGLE, FieldValue::Angle(v)) => self.angle = *v,
            (PARTLY, FieldValue::Bool(b)) => self.partly = *b,
            _ => return false,
        }
        true
    }

    /// The same weld given by another size of it.
    fn measure_by(&mut self, by: usize, angle: f64) {
        let by = by.min(SIZES.len() - 1);
        match (self.by, by) {
            (0, 1 | 2) => {
                self.size = leg_of(self.size, angle);
                self.second = self.size;
            }
            (1, 2) => self.second = self.size,
            (1, 0) => self.size = fillet([self.size; 2], angle).throat,
            (2, 0) => self.size = fillet([self.size, self.second], angle).throat,
            _ => {}
        }
        self.by = by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_throat_becomes_a_leg_and_comes_back() {
        let mut f = Form::default();
        f.set(THROAT, &FieldValue::Length(5.0), FRAC_PI_2);
        f.measure_by(1, FRAC_PI_2);
        assert!((f.size - 7.0711).abs() < 1e-4);
        f.measure_by(0, FRAC_PI_2);
        assert!((f.size - 5.0).abs() < 1e-9);
        // A typed size stays.
        assert!(!f.propose(20.0, FRAC_PI_2));
    }

    #[test]
    fn every_kind_is_read_back() {
        let mut f = Form::default();
        for i in 0..KINDS.len() {
            let kind = FieldValue::Choice {
                options: KINDS,
                selected: i,
            };
            assert!(f.set(KIND, &kind, FRAC_PI_2));
            assert_eq!(kind_of(&f.bead()), KINDS[i]);
            assert_eq!(Form::read(&f.bead()).bead(), f.bead());
        }
    }
}
