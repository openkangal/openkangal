// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points held where two curves of the sketch cross, and at the foot of a
//! point on a curve: two more ways of the Equidistant Points window
//! (docs/design/sketch-options.md, "Points at crossings").

use super::constraint::picked_ref;
use crate::auto_constraint;
use crate::command::{Field, FieldValue, Pick, SelItem};
use crate::geom2;
use crate::sketch::{
    ConstraintKind, ElementRole, Geom, Part, Ref, Sketch, SketchEntity, INFINITE_HALF,
};
use glam::DVec2;

const CURVE: &str = "poc_curve";
const OTHER: &str = "poc_other";
const POINT: &str = "poc_point";
const NOTE: &str = "poc_held";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// Where the curve crosses another.
    Crossing,
    /// Where the curve is nearest to a point.
    Foot,
}

/// The two boxes of these ways.
#[derive(Default)]
pub(super) struct PointsAt {
    curve: Option<(Ref, SketchEntity)>,
    other: Option<(Ref, SketchEntity)>,
    point: Option<(Ref, DVec2)>,
    /// The second box takes the next pick.
    second: bool,
}

/// The curve `r` stands for, an axis as a long line.
fn curve_of(sketch: &Sketch, r: &Ref) -> Option<SketchEntity> {
    let axis = |d: DVec2| SketchEntity::Line {
        a: -d * INFINITE_HALF,
        b: d * INFINITE_HALF,
    };
    match r.geom {
        Geom::HAxis => Some(axis(DVec2::X)),
        Geom::VAxis => Some(axis(DVec2::Y)),
        Geom::Origin => None,
        Geom::Element(id) => {
            let curve = sketch.element(id)?.curve.clone();
            let is_one = r.part == Part::Curve && !matches!(curve, SketchEntity::Point { .. });
            is_one.then_some(curve)
        }
    }
}

/// The foot of `p` on the whole line or circle of `curve`, or the nearest
/// point of another curve.
fn foot(curve: &SketchEntity, p: DVec2) -> Option<DVec2> {
    match curve {
        SketchEntity::Line { a, b } => {
            let d = (*b - *a).try_normalize()?;
            Some(*a + d * (p - *a).dot(d))
        }
        SketchEntity::Circle { .. } | SketchEntity::Arc { .. } => {
            let (center, radius) = geom2::circle_of(curve)?;
            let away = p - center;
            (away.length() > geom2::EPS).then(|| center + away.normalize() * radius)
        }
        _ => Some(geom2::nearest_point(curve, p)),
    }
}

/// Is there a relation that keeps the foot square on the curve?
fn stays_square(curve: &SketchEntity) -> bool {
    matches!(
        curve,
        SketchEntity::Line { .. } | SketchEntity::Circle { .. } | SketchEntity::Arc { .. }
    )
}

impl PointsAt {
    /// Goes on with the curve the window holds already.
    pub fn start_with(&mut self, curve: Option<(Ref, SketchEntity)>) {
        if curve.is_some() {
            self.curve = curve;
        }
        self.second = self.curve.is_some();
    }

    pub fn rows(&self, way: Way) -> Vec<Field> {
        let slot = |key, r: Option<Ref>, active| Field {
            key,
            value: FieldValue::Slot {
                filled: r.map(Pick::Sketch),
                active,
            },
        };
        let first = slot(CURVE, self.curve.as_ref().map(|c| c.0), !self.second);
        let second = match way {
            Way::Crossing => slot(OTHER, self.other.as_ref().map(|c| c.0), self.second),
            Way::Foot => slot(POINT, self.point.map(|p| p.0), self.second),
        };
        let mut rows = vec![first, second];
        let loose = self.curve.as_ref().is_some_and(|c| !stays_square(&c.1));
        if way == Way::Foot && loose {
            rows.push(Field {
                key: NOTE,
                value: FieldValue::Info("poc_foot_loose"),
            });
        }
        rows
    }

    /// A click on one of the boxes; `true` when it is one of these.
    pub fn press(&mut self, key: &str, empties: bool) -> bool {
        match key {
            CURVE => self.second = false,
            OTHER | POINT => self.second = true,
            _ => return false,
        }
        if empties {
            match key {
                CURVE => self.curve = None,
                OTHER => self.other = None,
                _ => self.point = None,
            }
        }
        true
    }

    pub fn pick(&mut self, way: Way, sketch: &Sketch, item: &SelItem) {
        let Some(r) = picked_ref(item) else {
            return;
        };
        let curve = curve_of(sketch, &r);
        if !self.second {
            if let Some(c) = curve {
                self.curve = Some((r, c));
                self.second = true;
            }
            return;
        }
        match way {
            Way::Crossing => {
                let same = self.curve.as_ref().is_some_and(|c| c.0 == r);
                if let Some(c) = curve.filter(|_| !same) {
                    self.other = Some((r, c));
                }
            }
            Way::Foot => {
                if let Some(p) = sketch.point(&r).filter(|_| curve.is_none()) {
                    self.point = Some((r, p));
                }
            }
        }
    }

    /// The points to make, or why there are none.
    pub fn places(&self, way: Way) -> Result<Vec<DVec2>, &'static str> {
        let (_, curve) = self.curve.as_ref().ok_or("err_points_on_curve")?;
        match way {
            Way::Crossing => {
                let (_, other) = self.other.as_ref().ok_or("err_poc_other")?;
                match geom2::intersections(curve, other) {
                    none if none.is_empty() => Err("err_poc_no_crossing"),
                    all => Ok(all),
                }
            }
            Way::Foot => {
                let (_, p) = self.point.ok_or("err_poc_point")?;
                let at = foot(curve, p).ok_or("err_poc_no_foot")?;
                if at.distance(p) <= geom2::EPS || !geom2::contains(curve, at) {
                    return Err("err_poc_no_foot");
                }
                Ok(vec![at])
            }
        }
    }

    /// Makes the points and holds them.
    pub fn make(&self, way: Way, s: &mut Sketch, role: ElementRole) -> Result<(), &'static str> {
        let places = self.places(way)?;
        let Some((curve, shape)) = &self.curve else {
            return Err("err_points_on_curve");
        };
        for at in places {
            let id = s.add(SketchEntity::Point { p: at });
            s.set_role(id, role);
            let on = |curve: Ref| ConstraintKind::Coincident {
                a: Ref::start(id),
                b: curve,
            };
            s.constrain(on(*curve));
            if let (Way::Crossing, Some((other, _))) = (way, &self.other) {
                // Where they only touch, being on both says one thing twice.
                auto_constraint::add(s, on(*other));
            }
            if let (Way::Foot, Some((point, p)), true) = (way, self.point, stays_square(shape)) {
                square(s, (*curve, shape), (point, p), (Ref::start(id), at));
            }
        }
        Ok(())
    }
}

/// Holds the way from `point` to its foot square to the curve, by a
/// construction line between the two: square to a line, or through the centre
/// of a circle.
fn square(
    s: &mut Sketch,
    (curve, shape): (Ref, &SketchEntity),
    (point, p): (Ref, DVec2),
    (foot, at): (Ref, DVec2),
) {
    let way = s.add(SketchEntity::Line { a: p, b: at });
    s.set_role(way, ElementRole::Construction);
    for (a, b) in [(Ref::start(way), point), (Ref::end(way), foot)] {
        s.constrain(ConstraintKind::Coincident { a, b });
    }
    let kind = match (shape, curve.element()) {
        (SketchEntity::Line { .. }, _) => ConstraintKind::Perpendicular {
            a: curve,
            b: Ref::curve(way),
            ccw: true,
        },
        (_, Some(id)) => ConstraintKind::Coincident {
            a: Ref::center(id),
            b: Ref::curve(way),
        },
        _ => return,
    };
    // Not again where it is so already: the centre itself, a held line.
    auto_constraint::add(s, kind);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foot_on_a_line_and_a_circle() {
        let line = SketchEntity::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(10.0, 10.0),
        };
        let at = foot(&line, DVec2::new(8.0, 0.0)).unwrap();
        assert!(at.distance(DVec2::new(4.0, 4.0)) < 1e-12);
        let circle = SketchEntity::Circle {
            center: DVec2::new(1.0, 1.0),
            radius: 5.0,
        };
        let at = foot(&circle, DVec2::new(7.0, 9.0)).unwrap();
        assert!(at.distance(DVec2::new(4.0, 5.0)) < 1e-12);
        assert!(foot(&circle, DVec2::new(1.0, 1.0)).is_none(), "its centre");
    }
}
