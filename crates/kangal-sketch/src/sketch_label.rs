// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a dimension's value sits, relative to what it measures
//! (docs/design/sketch-dimensions.md). A label the user placed is kept in the
//! frame of its measured geometry, so when the geometry moves (a parameter, a
//! formula, a drag, a solve) the value moves with it and its extension lines
//! keep their length.

use crate::sketch::{Constraint, ConstraintKind, Geom, Measure, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// A dimension's value position, relative to its measured geometry.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Label {
    /// A linear dimension (length, distance, directed distance, offset):
    /// `along` the measured direction from the middle of the two measured
    /// points and `across` it (positive to the left of the direction), mm.
    Linear { along: f64, across: f64 },
    /// A radius or diameter: `angle` (radians, counter-clockwise) from the
    /// circle's reference direction (an arc's middle; +X for a circle) and
    /// `beyond` the rim (mm, negative inside the circle).
    Radial { angle: f64, beyond: f64 },
    /// An angle: `radius` from the apex (mm) and `at`, where between the two
    /// lines it sits as a fraction of the angle swept from the first line to
    /// the second (0 on the first, 1 on the second).
    Angular { radius: f64, at: f64 },
}

/// The frame of a dimension's measured geometry, as it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Frame {
    Linear {
        mid: DVec2,
        dir: DVec2,
    },
    Radial {
        center: DVec2,
        radius: f64,
        reference: f64,
    },
    Angular {
        apex: DVec2,
        start: f64,
        sweep: f64,
    },
}

/// An angle brought into (-π, π].
fn wrap(a: f64) -> f64 {
    let mut a = a.rem_euclid(TAU);
    if a > PI {
        a -= TAU;
    }
    a
}

/// The two points of a line or an axis reference.
pub(crate) fn line_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, DVec2)> {
    let whole = match r.geom {
        Geom::HAxis => Some((DVec2::ZERO, DVec2::X)),
        Geom::VAxis => Some((DVec2::ZERO, DVec2::Y)),
        Geom::Element(id) if matches!(r.part, Part::Curve | Part::FarSide) => {
            match sketch.element(id)?.curve {
                SketchEntity::Line { a, b } => Some((a, b)),
                _ => None,
            }
        }
        _ => None,
    };
    // Backwards for the sector beside an angle.
    whole.map(|l| crate::constrain::angle_sector::along(r, l))
}

/// The circle of a circle or an arc reference, and its reference direction
/// (the arc's middle; +X for a whole circle).
fn circle_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, f64, f64)> {
    match sketch.element(r.element()?)?.curve {
        SketchEntity::Circle { center, radius } => Some((center, radius, 0.0)),
        SketchEntity::Arc { center, start, end } => {
            let mid = kangal_kernel::profile::arc_mid(center, start, end) - center;
            Some((center, start.distance(center), mid.y.atan2(mid.x)))
        }
        _ => None,
    }
}

/// The foot of the perpendicular from `p` onto the line `a b`.
fn foot(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let e = b - a;
    let t = if e.length_squared() > 0.0 {
        (p - a).dot(e) / e.length_squared()
    } else {
        0.0
    };
    a + e * t
}

/// A linear frame from the two measured points; `fallback` is the direction
/// when they coincide.
fn linear(p: DVec2, q: DVec2, fallback: DVec2) -> Frame {
    Frame::Linear {
        mid: (p + q) / 2.0,
        dir: (q - p)
            .try_normalize()
            .or_else(|| fallback.try_normalize())
            .unwrap_or(DVec2::X),
    }
}

/// The frame of a dimension, `None` for a constraint without a value or
/// geometry that is not there.
pub(crate) fn frame(sketch: &Sketch, kind: &ConstraintKind) -> Option<Frame> {
    use ConstraintKind::*;
    Some(match kind {
        // An arc's length and angle: placed around its circle.
        Length { line: r, .. } | ArcAngle { arc: r, .. } if line_of(sketch, r).is_none() => {
            let (center, radius, reference) = circle_of(sketch, r)?;
            Frame::Radial {
                center,
                radius,
                reference,
            }
        }
        ChainLength { elements, .. } => {
            let (mid, dir) = crate::constrain::chain_middle(sketch, elements)?;
            Frame::Linear { mid, dir }
        }
        Length { line, .. } => {
            let (a, b) = line_of(sketch, line)?;
            linear(a, b, DVec2::X)
        }
        DirectedDistance { a, b, dir, .. } => {
            let (p, q) = (sketch.point(a)?, sketch.point(b)?);
            let dir = match dir {
                Measure::Horizontal => DVec2::X,
                Measure::Vertical => DVec2::Y,
            };
            Frame::Linear {
                mid: (p + q) / 2.0,
                dir,
            }
        }
        Distance { .. } if crate::constrain::side_ends(sketch, kind).is_some() => {
            let (p, q) = crate::constrain::side_ends(sketch, kind)?;
            linear(p, q, DVec2::X)
        }
        Distance { a, b, .. } => match (sketch.point(a), sketch.point(b)) {
            (Some(p), Some(q)) => linear(p, q, DVec2::X),
            (Some(p), None) | (None, Some(p)) => {
                let l = if sketch.point(a).is_some() { b } else { a };
                let (s, e) = line_of(sketch, l)?;
                linear(p, foot(p, s, e), (e - s).perp())
            }
            (None, None) => {
                // Between lines: from the middle of a drawn line across to
                // the other (an axis has no middle), as the view draws it.
                let (la, lb) = (line_of(sketch, a)?, line_of(sketch, b)?);
                let (from, to) = if b.element().is_some() {
                    (lb, la)
                } else {
                    (la, lb)
                };
                let p = (from.0 + from.1) / 2.0;
                linear(p, foot(p, to.0, to.1), (to.1 - to.0).perp())
            }
        },
        SemiMajor { .. } | SemiMinor { .. } => {
            let (c, end) = sketch.semi_axis(kind)?;
            linear(c, end, DVec2::X)
        }
        Radius { circle, .. } | Diameter { circle, .. } => {
            let (center, radius, reference) = circle_of(sketch, circle)?;
            Frame::Radial {
                center,
                radius,
                reference,
            }
        }
        Angle { a, b, .. } => {
            let ((a1, a2), (b1, b2)) = (line_of(sketch, a)?, line_of(sketch, b)?);
            let (u, v) = (a2 - a1, b2 - b1);
            let denom = u.perp_dot(v);
            let apex = if denom.abs() > 1e-12 {
                a1 + u * ((b1 - a1).perp_dot(v) / denom)
            } else {
                (a1 + b1) / 2.0
            };
            let start = u.y.atan2(u.x);
            Frame::Angular {
                apex,
                start,
                sweep: wrap(v.y.atan2(v.x) - start),
            }
        }
        Offset { links, .. } => {
            // Across the gap between the first copy and its source.
            let link = links.first()?;
            if let Some((s, e)) = line_of(sketch, &link.source) {
                let (a, b) = line_of(sketch, &link.copy)?;
                let mid = (s + e) / 2.0;
                linear(mid, foot(mid, a, b), (e - s).perp())
            } else {
                let (c, r0, reference) = circle_of(sketch, &link.source)?;
                let (_, r1, _) = circle_of(sketch, &link.copy)?;
                let d = DVec2::from_angle(reference);
                linear(c + d * r0, c + d * r1, d)
            }
        }
        _ => return None,
    })
}

/// The sweep that turns an angle into a fraction: lines that are parallel sweep
/// nothing, so the fraction is then of one radian.
fn fraction_base(sweep: f64) -> f64 {
    if sweep.abs() < 1e-6 {
        1.0
    } else {
        sweep
    }
}

impl Label {
    /// The label of a dimension of `kind` whose value is shown at `p`
    /// (sketch coordinates), as its geometry stands; `None` when the
    /// constraint is not a dimension or its geometry is missing.
    pub fn at(sketch: &Sketch, kind: &ConstraintKind, p: DVec2) -> Option<Label> {
        Some(match frame(sketch, kind)? {
            Frame::Linear { mid, dir } => {
                let d = p - mid;
                Label::Linear {
                    along: d.dot(dir),
                    across: d.dot(dir.perp()),
                }
            }
            Frame::Radial {
                center,
                radius,
                reference,
            } => {
                let d = p - center;
                Label::Radial {
                    angle: if d.length() > 0.0 {
                        wrap(d.y.atan2(d.x) - reference)
                    } else {
                        0.0
                    },
                    beyond: d.length() - radius,
                }
            }
            Frame::Angular { apex, start, sweep } => {
                let d = p - apex;
                // Measured from the middle of the angle, so a label inside
                // it stays between 0 and 1.
                let theta = if d.length() > 0.0 {
                    sweep / 2.0 + wrap(d.y.atan2(d.x) - start - sweep / 2.0)
                } else {
                    sweep / 2.0
                };
                Label::Angular {
                    radius: d.length(),
                    at: theta / fraction_base(sweep),
                }
            }
        })
    }

    /// Where the label stands in sketch coordinates for `kind`'s geometry as
    /// it is now; `None` when the label does not fit the dimension's kind or
    /// its geometry is missing.
    pub fn point(&self, sketch: &Sketch, kind: &ConstraintKind) -> Option<DVec2> {
        Some(match (frame(sketch, kind)?, *self) {
            (Frame::Linear { mid, dir }, Label::Linear { along, across }) => {
                mid + dir * along + dir.perp() * across
            }
            (
                Frame::Radial {
                    center,
                    radius,
                    reference,
                },
                Label::Radial { angle, beyond },
            ) => center + DVec2::from_angle(reference + angle) * (radius + beyond),
            (Frame::Angular { apex, start, sweep }, Label::Angular { radius, at }) => {
                apex + DVec2::from_angle(start + at * fraction_base(sweep)) * radius
            }
            _ => return None,
        })
    }
}

impl Constraint {
    /// Where the user put the dimension's value, in sketch coordinates for
    /// the geometry as it stands; `None` lets the view choose.
    pub fn label_point(&self, sketch: &Sketch) -> Option<DVec2> {
        self.label?.point(sketch, &self.kind)
    }
}

impl Sketch {
    /// Shows the value of dimension `id` at `p` (sketch coordinates), kept
    /// relative to its geometry from now on. Returns whether it is a
    /// dimension that can hold a label.
    pub fn place_label(&mut self, id: crate::sketch::ConstraintId, p: DVec2) -> bool {
        let Some(label) = self
            .constraint(id)
            .and_then(|c| Label::at(self, &c.kind, p))
        else {
            return false;
        };
        match self.constraints.iter_mut().find(|c| c.id == id) {
            Some(c) => {
                c.label = Some(label);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refs::FeatureId;
    use crate::sketch::{OffsetJoint, OffsetLink, Support};

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn close(a: DVec2, b: DVec2) {
        assert!(a.distance(b) < 1e-9, "{a} != {b}");
    }

    fn line(s: &mut Sketch, a: DVec2, b: DVec2) -> crate::sketch::ElementId {
        s.add(SketchEntity::Line { a, b })
    }

    fn set_line(s: &mut Sketch, id: crate::sketch::ElementId, a: DVec2, b: DVec2) {
        s.elements.iter_mut().find(|e| e.id == id).unwrap().curve = SketchEntity::Line { a, b };
    }

    /// Every dimension kind: a label placed at `p` reads back at `p`, and
    /// after the geometry moves it stands where the same move takes it.
    #[test]
    fn a_label_reads_back_and_follows_a_moved_geometry_for_every_kind() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let l1 = line(&mut s, v(0.0, 0.0), v(40.0, 0.0));
        let l2 = line(&mut s, v(0.0, 10.0), v(40.0, 10.0));
        let l3 = line(&mut s, v(0.0, 0.0), v(0.0, 30.0));
        let c1 = s.add(SketchEntity::Circle {
            center: v(60.0, 20.0),
            radius: 8.0,
        });
        let a1 = s.add(SketchEntity::Arc {
            center: v(20.0, 40.0),
            start: v(30.0, 40.0),
            end: v(10.0, 40.0),
        });
        let c2 = s.add(SketchEntity::Circle {
            center: v(60.0, 20.0),
            radius: 10.0,
        });
        let kinds = [
            ConstraintKind::Length {
                line: Ref::curve(l1),
                value: 40.0,
            },
            ConstraintKind::Distance {
                a: Ref::start(l1),
                b: Ref::end(l2),
                value: 0.0,
                side: 1,
            },
            ConstraintKind::Distance {
                a: Ref::end(l3),
                b: Ref::curve(l1),
                value: 30.0,
                side: 1,
            },
            ConstraintKind::Distance {
                a: Ref::curve(l1),
                b: Ref::curve(l2),
                value: 10.0,
                side: 1,
            },
            ConstraintKind::DirectedDistance {
                a: Ref::start(l1),
                b: Ref::end(l2),
                value: 40.0,
                side: -1,
                dir: Measure::Horizontal,
            },
            ConstraintKind::Angle {
                a: Ref::curve(l1),
                b: Ref::curve(l3),
                value: PI / 2.0,
            },
            ConstraintKind::Radius {
                circle: Ref::curve(c1),
                value: 8.0,
            },
            ConstraintKind::Diameter {
                circle: Ref::curve(a1),
                value: 20.0,
            },
            ConstraintKind::Offset {
                links: vec![OffsetLink {
                    source: Ref::curve(c1),
                    copy: Ref::curve(c2),
                    reversed: false,
                    side: 1,
                    next: OffsetJoint::Open,
                }],
                value: 2.0,
            },
        ];
        let p = v(17.0, -9.0);
        for kind in &kinds {
            let label = Label::at(&s, kind, p).expect("a dimension");
            close(label.point(&s, kind).unwrap(), p);
        }
        // Everything moved by (5, 7): every label moved by (5, 7).
        let shift = v(5.0, 7.0);
        let mut moved = s.clone();
        for e in &mut moved.elements {
            e.curve = match e.curve.clone() {
                SketchEntity::Line { a, b } => SketchEntity::Line {
                    a: a + shift,
                    b: b + shift,
                },
                SketchEntity::Circle { center, radius } => SketchEntity::Circle {
                    center: center + shift,
                    radius,
                },
                SketchEntity::Arc { center, start, end } => SketchEntity::Arc {
                    center: center + shift,
                    start: start + shift,
                    end: end + shift,
                },
                c => c,
            };
        }
        for kind in &kinds {
            let label = Label::at(&s, kind, p).unwrap();
            close(label.point(&moved, kind).unwrap(), p + shift);
        }
    }

    #[test]
    fn a_length_label_keeps_its_offset_when_the_line_grows_and_turns() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let l = line(&mut s, v(0.0, 0.0), v(30.0, 0.0));
        let kind = ConstraintKind::Length {
            line: Ref::curve(l),
            value: 30.0,
        };
        // 12 mm above the middle.
        let label = Label::at(&s, &kind, v(15.0, 12.0)).unwrap();
        assert_eq!(
            label,
            Label::Linear {
                along: 0.0,
                across: 12.0
            }
        );
        set_line(&mut s, l, v(0.0, 0.0), v(50.0, 0.0));
        close(label.point(&s, &kind).unwrap(), v(25.0, 12.0));
        // Turned upright: still 12 mm to the left of the line's direction.
        set_line(&mut s, l, v(0.0, 0.0), v(0.0, 50.0));
        close(label.point(&s, &kind).unwrap(), v(-12.0, 25.0));
    }

    #[test]
    fn a_radius_label_keeps_its_distance_beyond_the_rim_and_an_angle_label_its_place() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let c = s.add(SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 10.0,
        });
        let kind = ConstraintKind::Radius {
            circle: Ref::curve(c),
            value: 10.0,
        };
        let label = Label::at(&s, &kind, v(0.0, 15.0)).unwrap();
        s.elements[0].curve = SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 20.0,
        };
        close(label.point(&s, &kind).unwrap(), v(0.0, 25.0));

        // An angle of 90°, its value half way at 30 mm; the second line
        // turns to 60°: the value stays half way, at 30°.
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let a = line(&mut s, v(0.0, 0.0), v(40.0, 0.0));
        let b = line(&mut s, v(0.0, 0.0), v(0.0, 40.0));
        let kind = ConstraintKind::Angle {
            a: Ref::curve(a),
            b: Ref::curve(b),
            value: PI / 2.0,
        };
        let p = DVec2::from_angle(PI / 4.0) * 30.0;
        let label = Label::at(&s, &kind, p).unwrap();
        assert!(matches!(label, Label::Angular { at, .. } if (at - 0.5).abs() < 1e-9));
        set_line(&mut s, b, v(0.0, 0.0), DVec2::from_angle(PI / 3.0) * 40.0);
        close(
            label.point(&s, &kind).unwrap(),
            DVec2::from_angle(PI / 6.0) * 30.0,
        );
    }

    #[test]
    fn constraints_without_a_value_take_no_label() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let l = line(&mut s, v(0.0, 0.0), v(30.0, 0.0));
        let id = s.constrain(ConstraintKind::Horizontal {
            line: Ref::curve(l),
        });
        assert!(!s.place_label(id, v(1.0, 1.0)));
        assert_eq!(s.constraint(id).unwrap().label, None);
    }
}
