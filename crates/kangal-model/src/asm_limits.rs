// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refinements of the assembly constraints (docs/design/
//! product-drawing-options.md): an Offset or Angle that lets its value be
//! anything between two limits, and the kind of contact of round faces that
//! touch along a line. Between its limits a constraint takes no freedom of
//! the value away; pushed past one, it holds the value there.

use crate::asm_constraint::{
    geometric, shown_in, AngleMode, ConstraintId, ConstraintKind, Element,
};
use crate::asm_relations::measure;
use kangal_kernel::transform::Transform;
use kangal_solve::rigid::Relation;
use serde::{Deserialize, Serialize};

/// Which side of each other two round faces in contact are on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tangent {
    #[default]
    Outside,
    Inside,
}

impl Tangent {
    /// The choices of a Contact: the faces fit, or touch along a line.
    pub const KEYS: &'static [&'static str] = &[
        "asm_contact_fit",
        "asm_contact_outside",
        "asm_contact_inside",
    ];

    pub fn index(t: Option<Tangent>) -> usize {
        match t {
            None => 0,
            Some(Tangent::Outside) => 1,
            Some(Tangent::Inside) => 2,
        }
    }

    pub fn from_index(i: usize) -> Option<Tangent> {
        [None, Some(Tangent::Outside), Some(Tangent::Inside)][i.min(2)]
    }

    /// How far apart the axes of radii `a` and `b` are.
    pub fn apart(self, a: f64, b: f64) -> f64 {
        match self {
            Tangent::Outside => a + b,
            Tangent::Inside => (a - b).abs(),
        }
    }
}

/// A constraint with limits in the solver's model: its elements by body,
/// each in the body's own coordinates.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Limited {
    pub id: ConstraintId,
    pub kind: ConstraintKind,
    pub limits: [f64; 2],
    pub sides: Vec<(usize, Element)>,
}

/// A value this near a limit is at it, mm or radians.
const AT_LIMIT: f64 = 1e-9;

impl Limited {
    /// The limit its value is past, with the bodies placed as `world` says.
    pub fn past(&self, world: &dyn Fn(usize) -> Option<Transform>) -> Option<f64> {
        let placed: Vec<Element> = self
            .sides
            .iter()
            .filter_map(|(b, e)| Some(e.moved(&world(*b)?)))
            .collect();
        let v = value(&self.kind, &placed)?;
        past(self.limits, &self.kind, v)
    }
}

/// The limit of `limits` that value `v` is past. An angle counts with the
/// whole turns that bring it nearest their middle.
fn past(limits: [f64; 2], kind: &ConstraintKind, v: f64) -> Option<f64> {
    let [lo, hi] = [limits[0].min(limits[1]), limits[0].max(limits[1])];
    let v = match kind {
        ConstraintKind::Angle { .. } => {
            let (middle, turn) = ((lo + hi) / 2.0, std::f64::consts::TAU);
            v - ((v - middle) / turn).round() * turn
        }
        _ => v,
    };
    if v < lo - AT_LIMIT {
        Some(lo)
    } else if v > hi + AT_LIMIT {
        Some(hi)
    } else {
        None
    }
}

/// The value the elements have now, as the constraint shows it (an angle in
/// its sector; a Planar one signed about its axis, the third element).
pub fn value(kind: &ConstraintKind, elements: &[Element]) -> Option<f64> {
    let (a, b) = (elements.first()?, elements.get(1)?);
    match *kind {
        ConstraintKind::Angle {
            mode: AngleMode::Planar,
            sector,
            ..
        } => {
            let k = elements.get(2)?.direction()?.try_normalize()?;
            let across = |e: &Element| {
                let d = e.direction()?;
                (d - k * d.dot(k)).try_normalize()
            };
            let (da, db) = (across(a)?, across(b)?);
            let theta = db.cross(da).dot(k).atan2(da.dot(db));
            Some(shown_in(theta, sector))
        }
        ConstraintKind::Angle { sector, .. } => Some(shown_in(measure(kind, a, b)?, sector)),
        _ => measure(kind, a, b),
    }
}

/// `kind` with its value `v`.
pub(crate) fn with_value(mut kind: ConstraintKind, v: f64) -> ConstraintKind {
    match &mut kind {
        ConstraintKind::Offset { distance, .. } => *distance = v,
        ConstraintKind::Angle { angle, .. } => *angle = v,
        _ => {}
    }
    kind
}

/// What is left of a constraint's relations while its value is free: that
/// planes stay parallel, not how far apart; nothing of an angle.
pub(crate) fn without_value(list: Vec<Relation>) -> Vec<Relation> {
    list.into_iter()
        .filter(|r| match r {
            Relation::Parallel { .. } => true,
            // Across the plane's normal: a line stays parallel to it.
            Relation::Cosine { cos, .. } => *cos == 0.0,
            _ => false,
        })
        .collect()
}

/// Are these limits a range this kind can have?
pub fn check(kind: &ConstraintKind, limits: [f64; 2]) -> Result<(), &'static str> {
    if !(limits[0].is_finite() && limits[1].is_finite()) || limits[0] >= limits[1] {
        return Err("err_asm_limits_order");
    }
    if let ConstraintKind::Angle { mode, sector, .. } = kind {
        // The angle between two directions is 0 to a half turn, shown in
        // the sector; about an axis a range is less than a turn.
        if *mode == AngleMode::Angle {
            let ends = limits.map(|v| geometric(v, *sector));
            let fits = |v: f64| (-1e-9..=std::f64::consts::PI + 1e-9).contains(&v);
            if !ends.into_iter().all(fits) {
                return Err("err_asm_limits_angle");
            }
        } else if limits[1] - limits[0] >= std::f64::consts::TAU {
            return Err("err_asm_limits_angle");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm_constraint::Orientation;
    use glam::DVec3;
    use std::f64::consts::PI;

    #[test]
    fn a_value_between_its_limits_is_free_and_past_one_is_that_one() {
        let offset = ConstraintKind::Offset {
            distance: 0.0,
            orientation: Orientation::Undefined,
        };
        assert_eq!(past([5.0, 20.0], &offset, 12.0), None);
        assert_eq!(past([5.0, 20.0], &offset, 20.0 + 1e-12), None);
        assert_eq!(past([5.0, 20.0], &offset, 25.0), Some(20.0));
        assert_eq!(past([20.0, 5.0], &offset, 1.0), Some(5.0));
        let angle = ConstraintKind::Angle {
            mode: AngleMode::Planar,
            angle: 0.0,
            sector: 0,
        };
        // 350 degrees is 10 below nil: between -30 and 30.
        assert_eq!(
            past([-PI / 6.0, PI / 6.0], &angle, 350f64.to_radians()),
            None
        );
    }

    #[test]
    fn a_planar_angle_is_signed_about_its_axis() {
        let kind = ConstraintKind::Angle {
            mode: AngleMode::Planar,
            angle: 0.0,
            sector: 0,
        };
        let line = |dir| Element::Line {
            origin: DVec3::ZERO,
            dir,
        };
        let lid = line(DVec3::new(0.0, -1.0, 0.5));
        let v = value(&kind, &[lid, line(DVec3::X), line(DVec3::Z)]).unwrap();
        assert!((v + PI / 2.0).abs() < 1e-12, "{v}");
    }

    #[test]
    fn limits_out_of_order_or_range_are_refused() {
        let kind = ConstraintKind::Angle {
            mode: AngleMode::Angle,
            angle: 0.0,
            sector: 0,
        };
        assert!(check(&kind, [0.0, PI / 2.0]).is_ok());
        assert_eq!(check(&kind, [1.0, 1.0]), Err("err_asm_limits_order"));
        assert_eq!(check(&kind, [0.0, 4.0]), Err("err_asm_limits_angle"));
    }
}
