// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of the four sectors between two lines an angle dimension measures
//! (docs/design/sketch-dimensions.md, "Sector of an angle").
//!
//! An `Angle` runs from the direction of its first line to that of its second.
//! `Part::FarSide` on a line stands for the line run backwards, so the angle is
//! then the one of the next sector: 180 degrees less the value.

use super::measure;
use crate::sketch::{ConstraintKind, Part, Ref, Sketch};
use glam::DVec2;
use std::f64::consts::PI;

/// The two points of a line in the order `r` runs through them.
pub fn along<P>(r: &Ref, (a, b): (P, P)) -> (P, P) {
    if r.part == Part::FarSide {
        (b, a)
    } else {
        (a, b)
    }
}

/// `r` run the other way.
fn turned(r: Ref) -> Ref {
    let part = match r.part {
        Part::FarSide => Part::Curve,
        _ => Part::FarSide,
    };
    Ref { part, ..r }
}

/// `r` as the curve it stands for, whichever way it runs.
pub fn curve_of(r: Ref) -> Ref {
    match r.part {
        Part::FarSide => Ref {
            part: Part::Curve,
            ..r
        },
        _ => r,
    }
}

/// Is it the angle beside the one between the lines as drawn? `None` for what
/// is no angle between lines.
pub fn beside(kind: &ConstraintKind) -> Option<bool> {
    match kind {
        ConstraintKind::Angle { a, b, .. } => {
            Some((a.part == Part::FarSide) != (b.part == Part::FarSide))
        }
        _ => None,
    }
}

/// The dimension of the sector beside, for the same place of the lines.
pub fn supplement(kind: &ConstraintKind) -> ConstraintKind {
    let mut out = kind.clone();
    if let ConstraintKind::Angle { b, .. } = &mut out {
        *b = turned(*b);
        // From the first line to the second backwards it turns the other way.
        let value = kind.value().unwrap_or_default();
        out.set_value(value - PI);
    }
    out
}

/// The dimension of the sector the point `p` lies in; `None` when that is
/// the one it measures, or the lines are parallel.
pub fn at(sketch: &Sketch, kind: &ConstraintKind, p: DVec2) -> Option<ConstraintKind> {
    let ConstraintKind::Angle { a, b, .. } = kind else {
        return None;
    };
    let line = |r: &Ref| crate::sketch_label::line_of(sketch, r);
    let ((a1, a2), (b1, b2)) = (line(a)?, line(b)?);
    let (u, v) = (a2 - a1, b2 - b1);
    let cross = u.perp_dot(v);
    if cross.abs() <= 1.0e-9 * u.length() * v.length() {
        return None;
    }
    let apex = a1 + u * ((b1 - a1).perp_dot(v) / cross);
    let from = p - apex;
    let (s, t) = (from.perp_dot(v) / cross, u.perp_dot(from) / cross);
    if s >= 0.0 && t >= 0.0 {
        return None;
    }
    let mut out = kind.clone();
    if let ConstraintKind::Angle { a, b, .. } = &mut out {
        if s < 0.0 {
            *a = turned(*a);
        }
        if t < 0.0 {
            *b = turned(*b);
        }
    }
    let value = measure(sketch, &out)?;
    out.set_value(value);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refs::FeatureId;
    use crate::sketch::{SketchEntity, Support};

    #[test]
    fn the_place_of_the_value_chooses_the_sector() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let mut line = |a: DVec2, b: DVec2| s.add(SketchEntity::Line { a, b });
        let flat = line(DVec2::new(-10.0, 0.0), DVec2::new(10.0, 0.0));
        let steep = DVec2::from_angle(40_f64.to_radians()) * 10.0;
        let steep = line(-steep, steep);
        let mut kind = ConstraintKind::Angle {
            a: Ref::curve(flat),
            b: Ref::curve(steep),
            value: 0.0,
        };
        kind.set_value(measure(&s, &kind).unwrap());
        for (degrees, value) in [(20.0, 40.0), (110.0, 140.0), (200.0, 40.0), (290.0, 140.0)] {
            let p = DVec2::from_angle(f64::to_radians(degrees)) * 5.0;
            let there = at(&s, &kind, p).unwrap_or_else(|| kind.clone());
            assert!((there.value().unwrap() - f64::to_radians(value)).abs() < 1e-12);
            // It is what the geometry has, and stays where it is.
            assert!((measure(&s, &there).unwrap() - there.value().unwrap()).abs() < 1e-12);
            assert!(at(&s, &there, p).is_none());
            assert_eq!(beside(&there), Some(value > 90.0));
        }
        let other = supplement(&kind);
        assert!((other.value().unwrap() - 140_f64.to_radians()).abs() < 1e-12);
        assert!((measure(&s, &other).unwrap() - other.value().unwrap()).abs() < 1e-12);
        // Dimensioned at 120 degrees there, the lines stand at 60.
        let mut wide = other;
        wide.set_value(120_f64.to_radians());
        s.constrain(wide);
        crate::constrain::solve(&mut s, &[]);
        let now = measure(&s, &kind).unwrap();
        assert!((now.abs() - 60_f64.to_radians()).abs() < 1e-7, "{now}");
    }
}
