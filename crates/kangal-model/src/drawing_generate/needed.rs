// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which dimensions of a sketch a workshop can use (docs/design/drafting.md,
//! section 12). A sketch is also held by what nobody makes or measures: its
//! construction, the centre of a small arc, the point where two curves run
//! smoothly into each other. And the sizes a sketch leaves out because its
//! places say them: the radius of an arc given by its centre and ends.

use crate::sketch::{ConstraintKind, Element, ElementRole, Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use std::f64::consts::{PI, TAU};

const NEAR: f64 = 1e-6;
/// Two curves meet smoothly when the sine between them is below this.
const SMOOTH: f64 = 1e-4;

/// The angle an arc goes round.
fn span(center: DVec2, start: DVec2, end: DVec2) -> f64 {
    let angle = |p: DVec2| (p - center).to_angle();
    (angle(end) - angle(start)).rem_euclid(TAU)
}

/// Whether something round is centred at `p` that has a place of its own: a
/// whole circle, the end of a slot (half a turn or more), a hole of a later
/// feature at one of `holes`.
fn is_middle(sketch: &Sketch, holes: &[DVec2], p: DVec2) -> bool {
    let round = |e: &Element| match e.curve {
        SketchEntity::Circle { center, .. } => center.distance(p) < NEAR,
        SketchEntity::Arc { center, start, end } => {
            center.distance(p) < NEAR && span(center, start, end) > PI - 1e-3
        }
        _ => false,
    };
    let mut own = (sketch.elements.iter()).filter(|e| e.role == ElementRole::Standard);
    own.any(round) || holes.iter().any(|h| h.distance(p) < NEAR)
}

/// The directions in which the curves of the profile leave `p`, those of
/// arcs marked; `None` for a curve that is neither line nor arc.
fn leaving(sketch: &Sketch, p: DVec2) -> Vec<Option<(DVec2, bool)>> {
    let mut out = Vec::new();
    for e in &sketch.elements {
        if e.role != ElementRole::Standard {
            continue;
        }
        match e.curve {
            SketchEntity::Line { a, b } => {
                if a.distance(p) < NEAR || b.distance(p) < NEAR {
                    out.push(Some(((b - a).normalize_or_zero(), false)));
                }
            }
            SketchEntity::Arc { center, start, end } => {
                if start.distance(p) < NEAR || end.distance(p) < NEAR {
                    out.push(Some(((p - center).perp().normalize_or_zero(), true)));
                }
            }
            SketchEntity::Circle { .. } => {}
            _ => {
                let at = |part| {
                    sketch.point(&Ref {
                        geom: Geom::Element(e.id),
                        part,
                    })
                };
                let ends = [at(Part::Start), at(Part::End)];
                if ends.into_iter().flatten().any(|q| q.distance(p) < NEAR) {
                    out.push(None);
                }
            }
        }
    }
    out
}

/// Whether `p` is where an arc runs smoothly into the next curve, and
/// nothing to measure along `dir`: only where the curve turns back does it
/// have a size there (the narrowest place of a neck).
fn is_smooth_joint(sketch: &Sketch, p: DVec2, dir: DVec2) -> bool {
    match leaving(sketch, p)[..] {
        [Some((a, x)), Some((b, y))] => {
            (x || y) && a.perp_dot(b).abs() < SMOOTH && a.dot(dir).abs() > SMOOTH
        }
        _ => false,
    }
}

/// The direction a distance is measured in, in the sketch.
fn measured_along(sketch: &Sketch, kind: &ConstraintKind) -> Option<DVec2> {
    let line = |r: &Ref| match (r.geom, r.part) {
        (Geom::HAxis, _) => Some(DVec2::X),
        (Geom::VAxis, _) => Some(DVec2::Y),
        (_, Part::Curve | Part::FarSide) => match sketch.element(r.element()?)?.curve {
            SketchEntity::Line { a, b } => (b - a).try_normalize(),
            _ => None,
        },
        _ => None,
    };
    match kind {
        ConstraintKind::DirectedDistance { dir, .. } => Some(match dir {
            crate::sketch::Measure::Horizontal => DVec2::X,
            crate::sketch::Measure::Vertical => DVec2::Y,
        }),
        ConstraintKind::Distance { a, b, .. } => match line(a).or_else(|| line(b)) {
            Some(d) => Some(d.perp()),
            None => (sketch.point(b)? - sketch.point(a)?).try_normalize(),
        },
        _ => None,
    }
}

/// Whether the dimension `kind` only holds the sketch: it measures
/// construction, an axis that ends anywhere, the centre of an arc that is no
/// middle of anything, or a point where curves run into each other.
pub(super) fn only_holds(sketch: &Sketch, kind: &ConstraintKind, holes: &[DVec2]) -> bool {
    let along = measured_along(sketch, kind);
    kind.refs().iter().any(|r| {
        let Some(e) = r.element().and_then(|id| sketch.element(id)) else {
            return false;
        };
        let whole = matches!(r.part, Part::Curve | Part::FarSide);
        match e.role {
            ElementRole::Construction => return true,
            ElementRole::Axis => return !whole,
            ElementRole::Standard => {}
        }
        if whole {
            return false;
        }
        let Some(p) = sketch.point(r) else {
            return false;
        };
        match r.part {
            Part::Center => !is_middle(sketch, holes, p),
            _ => along.is_some_and(|d| is_smooth_joint(sketch, p, d)),
        }
    })
}

/// A circle or an arc of the profile whose size no dimension gives.
pub(super) struct Unsized {
    /// `Arc.3`.
    pub name: String,
    pub center: DVec2,
    pub radius: f64,
    pub whole: bool,
}

/// The circles and arcs of the profile without a radius or a diameter.
pub(super) fn unsized_rounds(sketch: &Sketch) -> Vec<Unsized> {
    let given = |e: &Element| {
        sketch.constraints.iter().any(|c| match &c.kind {
            ConstraintKind::Radius { circle, .. } | ConstraintKind::Diameter { circle, .. } => {
                !c.deactivated && circle.element() == Some(e.id)
            }
            _ => false,
        })
    };
    let own = (sketch.elements.iter()).filter(|e| e.role == ElementRole::Standard && !given(e));
    own.filter_map(|e| {
        let (kind, center, radius, whole) = match e.curve {
            SketchEntity::Circle { center, radius } => ("Circle", center, radius, true),
            SketchEntity::Arc { center, start, .. } => {
                ("Arc", center, center.distance(start), false)
            }
            _ => return None,
        };
        Some(Unsized {
            name: format!("{kind}.{}", e.id.0),
            center,
            radius,
            whole,
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::{ElementId, Support};

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn to_axis(geom: Geom, id: ElementId, part: Part) -> ConstraintKind {
        ConstraintKind::Distance {
            a: Ref {
                geom: Geom::Element(id),
                part,
            },
            b: Ref {
                geom,
                part: Part::Curve,
            },
            value: 1.0,
            side: 1,
        }
    }

    /// A neck: a line to (10, 5), an arc about (14, 5) down to the narrowest
    /// place (14, 1) and on to (18, 5), then a line.
    #[test]
    fn a_neck_keeps_its_width_and_its_corners() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        s.add(SketchEntity::Line {
            a: v(0.0, 5.0),
            b: v(10.0, 5.0),
        });
        let first = s.add(SketchEntity::Arc {
            center: v(14.0, 5.0),
            start: v(10.0, 5.0),
            end: v(14.0, 1.0),
        });
        s.add(SketchEntity::Arc {
            center: v(14.0, 5.0),
            start: v(14.0, 1.0),
            end: v(18.0, 5.0),
        });
        let holds = |k: ConstraintKind| only_holds(&s, &k, &[]);
        // Its centre: no; the corner it starts at: yes; the narrowest place
        // to the axis: yes, along it: no.
        assert!(holds(to_axis(Geom::VAxis, first, Part::Center)));
        assert!(!holds(to_axis(Geom::VAxis, first, Part::Start)));
        assert!(!holds(to_axis(Geom::HAxis, first, Part::End)));
        assert!(holds(to_axis(Geom::VAxis, first, Part::End)));
        // A hole made at the centre later gives it a place.
        let k = to_axis(Geom::VAxis, first, Part::Center);
        assert!(!only_holds(&s, &k, &[v(14.0, 5.0)]));
        let rounds = unsized_rounds(&s);
        let sizes: Vec<(f64, bool)> = rounds.iter().map(|r| (r.radius, r.whole)).collect();
        assert_eq!(sizes, [(4.0, false), (4.0, false)]);
    }

    #[test]
    fn a_slot_keeps_the_places_of_its_ends_and_construction_goes() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let end = s.add(SketchEntity::Arc {
            center: v(20.0, 0.0),
            start: v(20.0, -5.0),
            end: v(20.0, 5.0),
        });
        let help = s.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(30.0, 10.0),
        });
        s.set_role(help, ElementRole::Construction);
        assert!(!only_holds(
            &s,
            &to_axis(Geom::VAxis, end, Part::Center),
            &[]
        ));
        assert!(only_holds(&s, &to_axis(Geom::VAxis, help, Part::End), &[]));
        assert_eq!(unsized_rounds(&s).len(), 1);
    }
}
