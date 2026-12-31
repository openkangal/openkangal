// SPDX-License-Identifier: AGPL-3.0-or-later
//! The design dimensions of a part: what its sketches and features say.

use super::faces::{self, Turning};
use super::{needed, tolerance, Anchor, DesignDim, DesignKind, Source};
use crate::build::Build;
use crate::doc::{
    ChamferMode, Document, Extrusion, FeatureId, FeatureKind, FilletOptions, HoleType, Limit,
    LimitType, PatternDirection, SpacingMode,
};
use crate::drawing_dim::StoredTolerance;
use crate::sketch::{ConstraintKind, Geom, Part, Ref, Sketch, SketchEntity, Tolerance};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

/// The sketch geometry a reference names, in the sketch's plane: a point
/// or a line (by two points).
enum Flat {
    Point(DVec2),
    Line(DVec2, DVec2),
}

fn flat(sketch: &Sketch, r: &Ref) -> Option<Flat> {
    match (r.geom, r.part) {
        (Geom::HAxis, _) => return Some(Flat::Line(DVec2::ZERO, DVec2::X)),
        (Geom::VAxis, _) => return Some(Flat::Line(DVec2::ZERO, DVec2::Y)),
        (Geom::Origin, _) => return Some(Flat::Point(DVec2::ZERO)),
        _ => {}
    }
    if matches!(r.part, Part::Curve | Part::FarSide) {
        return match sketch.element(r.element()?)?.curve {
            SketchEntity::Line { a, b } => Some(Flat::Line(a, b)),
            _ => None,
        };
    }
    sketch.point(r).map(Flat::Point)
}

fn circle_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, f64, bool)> {
    match sketch.element(r.element()?)?.curve {
        SketchEntity::Circle { center, radius } => Some((center, radius, true)),
        SketchEntity::Arc { center, start, .. } => Some((center, start.distance(center), false)),
        _ => None,
    }
}

fn foot2(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let d = (b - a).normalize_or_zero();
    a + d * (p - a).dot(d)
}

/// The diameter that distance `kind` of a profile turned about `turning`
/// stands for: one between the axis and something off it.
fn turned(kind: &DesignKind, turning: Turning) -> Option<DesignKind> {
    let DesignKind::Distance { a, b, dir } = *kind else {
        return None;
    };
    let square = dir.dot(turning.dir).abs() < 1e-9;
    let radius = |p: DVec3| p.distance(turning.across(p));
    let on_axis = |x: &Anchor| match *x {
        Anchor::Line(p, q) => radius(p) < 1e-9 && radius(q) < 1e-9,
        _ => false,
    };
    let off = match (on_axis(&a), on_axis(&b)) {
        (true, false) => b,
        (false, true) => a,
        _ => return None,
    };
    let (from, to) = match off {
        Anchor::Point(p) => (p, p),
        Anchor::Line(p, q) if (q - p).cross(turning.dir).length() < 1e-9 => (p, q),
        _ => return None,
    };
    square.then_some(DesignKind::Turned {
        axis: turning.dir,
        radius: radius(from),
        at: [from, to].map(|p| turning.across(p)),
    })
}

/// The tolerance `t` of a sketch dimension as a drawing writes it, on a
/// value `scale` times the dimension's.
fn written(t: &Tolerance, scale: f64) -> StoredTolerance {
    // Degrees out of radians and doubled radii leave no crumbs.
    let round = |v: f64| (v * scale * 1.0e9).round() / 1.0e9;
    let (upper, lower) = (round(t.upper), round(t.lower));
    if upper == 0.0 && lower == 0.0 {
        StoredTolerance::None
    } else if upper == -lower {
        StoredTolerance::Symmetric(upper)
    } else {
        StoredTolerance::Deviations { upper, lower }
    }
}

/// The features made of a sketch.
struct Users<'a> {
    built: &'a Build,
    all: Vec<FeatureId>,
    /// The axis a shaft or a groove among them turns the sketch about.
    turning: Option<Turning>,
    /// Where holes made later go through the plane of the sketch.
    holes: Vec<DVec2>,
}

/// The design dimensions of one sketch on `plane` that `users` are made of.
fn sketch_dims(
    name: &str,
    sketch: &Sketch,
    plane: &Plane,
    users: &Users,
    out: &mut Vec<DesignDim>,
) {
    let lift = |p: DVec2| plane.point(p, 0.0);
    let anchor = |f: &Flat| match f {
        Flat::Point(p) => Anchor::Point(lift(*p)),
        Flat::Line(a, b) => Anchor::Line(lift(*a), lift(*b)),
    };
    for c in &sketch.constraints {
        if c.deactivated {
            continue;
        }
        let kind = match &c.kind {
            ConstraintKind::Length { line, .. } => match flat(sketch, line) {
                Some(Flat::Line(a, b)) => DesignKind::Length {
                    a: lift(a),
                    b: lift(b),
                },
                _ => continue,
            },
            ConstraintKind::Distance { a, b, .. } => {
                let (Some(fa), Some(fb)) = (flat(sketch, a), flat(sketch, b)) else {
                    continue;
                };
                // The two points the distance runs between, in the plane.
                let (p, q) = match (&fa, &fb) {
                    (Flat::Point(p), Flat::Point(q)) => (*p, *q),
                    (Flat::Point(p), Flat::Line(a, b)) => (*p, foot2(*p, *a, *b)),
                    (Flat::Line(a, b), Flat::Point(q)) => (foot2(*q, *a, *b), *q),
                    (Flat::Line(a1, b1), Flat::Line(a2, b2)) => {
                        let m = (*a1 + *b1) / 2.0;
                        (m, foot2(m, *a2, *b2))
                    }
                };
                let Some(dir) = (lift(q) - lift(p)).try_normalize() else {
                    continue;
                };
                DesignKind::Distance {
                    a: anchor(&fa),
                    b: anchor(&fb),
                    dir,
                }
            }
            ConstraintKind::DirectedDistance { a, b, dir, .. } => {
                let (Some(Flat::Point(p)), Some(Flat::Point(q))) =
                    (flat(sketch, a), flat(sketch, b))
                else {
                    continue;
                };
                let d = match dir {
                    crate::sketch::Measure::Horizontal => plane.x,
                    crate::sketch::Measure::Vertical => plane.y,
                };
                DesignKind::Distance {
                    a: Anchor::Point(lift(p)),
                    b: Anchor::Point(lift(q)),
                    dir: d.normalize(),
                }
            }
            ConstraintKind::Radius { circle, .. } | ConstraintKind::Diameter { circle, .. } => {
                let Some((center, radius, _)) = circle_of(sketch, circle) else {
                    continue;
                };
                DesignKind::Round {
                    center: lift(center),
                    normal: plane.normal().normalize(),
                    radius,
                    diameter: matches!(c.kind, ConstraintKind::Diameter { .. }),
                }
            }
            ConstraintKind::Angle { a, b, .. } => {
                let (Some(Flat::Line(a1, b1)), Some(Flat::Line(a2, b2))) =
                    (flat(sketch, a), flat(sketch, b))
                else {
                    continue;
                };
                DesignKind::Angle {
                    a: (lift(a1), lift(b1)),
                    b: (lift(a2), lift(b2)),
                }
            }
            _ => continue,
        };
        let Some(value) = c.kind.value() else {
            continue;
        };
        let value = match c.kind {
            ConstraintKind::Angle { .. } => value.abs().to_degrees(),
            _ => value.abs(),
        };
        let kind = users.turning.and_then(|t| turned(&kind, t)).unwrap_or(kind);
        let mut dim = DesignDim::new(format!("{name}\\{}", c.name()), Source::Sketch, kind, value);
        dim.holds = needed::only_holds(sketch, &c.kind, &users.holes);
        if let Some(t) = &c.tolerance {
            let scale = match (&c.kind, kind) {
                (ConstraintKind::Angle { .. }, _) => 1.0_f64.to_degrees(),
                (_, DesignKind::Turned { .. }) => 2.0,
                _ => 1.0,
            };
            dim.tolerance = written(t, scale);
        }
        if let DesignKind::Round { .. } = kind {
            dim.also = faces::rounds(users.built, &users.all, &kind);
        }
        if let Some(t) = &c.tolerance {
            dim.tolerance = tolerance::of_constraint(t, &kind);
        }
        out.push(dim);
    }
    if users.all.is_empty() {
        return;
    }
    // The sizes of what the sketch gives by its places alone.
    for r in needed::unsized_rounds(sketch) {
        let (center, radius) = (lift(r.center), r.radius);
        let round = DesignKind::Round {
            center,
            normal: plane.normal().normalize(),
            radius,
            diameter: r.whole,
        };
        let kind = match users.turning {
            Some(t) => DesignKind::Ring {
                center: t.across(center),
                axis: t.dir,
                major: center.distance(t.across(center)),
                minor: radius,
            },
            None => round,
        };
        let value = if r.whole { 2.0 * radius } else { radius };
        // What is turned shows the section of its ring: a radius.
        let value = if users.turning.is_some() {
            radius
        } else {
            value
        };
        let mut dim = DesignDim::new(format!("{name}\\{}", r.name), Source::Sketch, kind, value);
        dim.also = faces::rounds(users.built, &users.all, &kind);
        out.push(dim);
    }
}

/// Where the holes of `doc` go through `plane`, square to it.
fn holes_through(doc: &Document, built: &Build, plane: &Plane) -> Vec<DVec2> {
    let square = |n: DVec3| {
        n.normalize_or_zero()
            .cross(plane.normal().normalize())
            .length()
    };
    let mut out = Vec::new();
    for f in doc.state.features.iter().filter(|f| !f.deactivated) {
        let FeatureKind::Hole(h) = &f.kind else {
            continue;
        };
        if let Ok((at, c)) = crate::hole::placement(doc, built, h) {
            if square(at.normal()) < 1e-9 {
                out.push(plane.project(at.point(c, 0.0)));
            }
        }
    }
    out
}

/// The features made of sketch `id`.
fn users_of<'a>(doc: &Document, built: &'a Build, id: FeatureId, plane: &Plane) -> Users<'a> {
    let mut all = Vec::new();
    let mut turned = Vec::new();
    for f in &doc.state.features {
        match &f.kind {
            FeatureKind::Pad(e) | FeatureKind::Pocket(e) if e.sketch == id => all.push(f.id),
            k if k.revolution().is_some_and(|r| r.sketch == id) => {
                all.push(f.id);
                turned.push(f.id);
            }
            _ => {}
        }
    }
    let turning = faces::turning(built, &turned);
    Users {
        built,
        all,
        turning,
        holes: holes_through(doc, built, plane),
    }
}

/// The spacing of a pattern's direction with an even one along a line.
fn step_of(d: &PatternDirection) -> Option<f64> {
    match d.mode {
        SpacingMode::InstancesSpacing | SpacingMode::SpacingLength => Some(d.spacing),
        SpacingMode::InstancesLength => Some(d.length / f64::from(d.instances.max(2) - 1)),
        SpacingMode::Unequal | SpacingMode::WholeCurve => None,
    }
    .filter(|s| d.reference.is_some() && *s > 1e-9)
}

/// The length of a limit that is one.
fn length_of(l: &Limit) -> Option<f64> {
    (l.kind == LimitType::Dimension).then_some(l.length)
}

/// The lengths of pad or pocket `name`: its first limit, and where it goes
/// to both sides of its sketch the whole and the second.
fn extrusion_dims(name: &str, e: &Extrusion, plane: &Plane, out: &mut Vec<DesignDim>) {
    let Some(dir) = plane.normal().try_normalize() else {
        return;
    };
    let extent = |base: DVec3| DesignKind::Extent { base, dir };
    // Both ends are measured from where the extrusion begins; which way that is
    // from the sketch the faces found tell only for one at the sketch.
    if e.ends.begin.is_some() {
        return;
    }
    let mut add = |what: &str, kind: DesignKind, value: f64, also: Vec<DesignKind>| {
        let name = format!("{name}\\{what}");
        let mut dim = DesignDim::new(name, Source::Feature, kind, value.abs());
        dim.also = also;
        out.push(dim);
    };
    let Some(first) = length_of(&e.first_limit()) else {
        return;
    };
    let second = if e.mirrored {
        Some(first)
    } else {
        length_of(&e.second)
    };
    let whole = first + second.unwrap_or(0.0);
    if let Some(second) = second.filter(|s| s.abs() > 1e-9 && whole.abs() > 1e-9) {
        // The way the first limit goes says where the second one ends;
        // which of the two that is, the edges found tell.
        let [a, b] = [dir, -dir].map(|side| extent(plane.origin - side * second));
        add("Length", a, whole, vec![b]);
        if !e.mirrored {
            add("SecondLimit", extent(plane.origin), second, Vec::new());
        }
    }
    add("FirstLimit", extent(plane.origin), first, Vec::new());
}

/// The design dimensions of part `doc` built as `built`, in the update
/// order: each sketch's dimensional constraints, then each feature's own
/// lengths. Empty for a product or a drawing.
pub fn design_dims(doc: &Document, built: &Build) -> Vec<DesignDim> {
    let mut out = Vec::new();
    if doc.is_drawing() || doc.is_product() {
        return out;
    }
    for f in &doc.state.features {
        if f.deactivated || built.failed(f.id) {
            continue;
        }
        match &f.kind {
            FeatureKind::Sketch(sketch) => {
                let Ok(plane) = crate::build::sketch_plane(doc, built, f.id) else {
                    continue;
                };
                // The sketch as the update left it (moved by its links).
                let moved = built
                    .sketch_updates
                    .iter()
                    .find(|(id, _)| *id == f.id)
                    .map(|(_, s)| s.as_ref());
                let users = users_of(doc, built, f.id, &plane);
                let sketch = moved.unwrap_or(sketch);
                sketch_dims(&f.name, sketch, &plane, &users, &mut out);
            }
            FeatureKind::Pad(e) | FeatureKind::Pocket(e) => {
                if e.direction.is_some() {
                    continue;
                }
                let Ok(plane) = crate::build::sketch_plane(doc, built, e.sketch) else {
                    continue;
                };
                extrusion_dims(&f.name, e, &plane, &mut out);
            }
            FeatureKind::Hole(h) => {
                let Ok((plane, c)) = crate::hole::placement(doc, built, h) else {
                    continue;
                };
                let Some(normal) = plane.normal().try_normalize() else {
                    continue;
                };
                let center = plane.point(c, 0.0);
                let round = |radius: f64| DesignKind::Round {
                    center,
                    normal,
                    radius,
                    diameter: true,
                };
                let mut add = |what: &str, kind: DesignKind, value: f64| {
                    let name = format!("{}\\{what}", f.name);
                    let mut dim = DesignDim::new(name, Source::Feature, kind, value);
                    dim.also = faces::rounds(built, &[f.id], &kind);
                    if what == "Diameter" {
                        dim.tolerance = tolerance::of_hole(h);
                    }
                    out.push(dim);
                };
                add("Diameter", round(h.diameter / 2.0), h.diameter);
                if matches!(
                    h.kind,
                    HoleType::Counterbored | HoleType::Counterdrilled | HoleType::Countersunk
                ) {
                    let head = round(h.head_diameter / 2.0);
                    add("HeadDiameter", head, h.head_diameter);
                }
                let along = DesignKind::Extent {
                    base: center,
                    dir: normal,
                };
                if matches!(h.kind, HoleType::Counterbored | HoleType::Counterdrilled) {
                    add("HeadDepth", along, h.head_depth);
                }
                if let Some(depth) = length_of(&h.limit) {
                    add("Depth", along, depth.abs());
                }
            }
            FeatureKind::EdgeFillet(e)
                if e.variable.is_none() && e.options == FilletOptions::default() =>
            {
                let name = format!("{}\\Radius", f.name);
                out.extend(faces::fillet(built, f.id, name, e.radius));
            }
            FeatureKind::Chamfer(c) => {
                if matches!(c.mode, ChamferMode::LengthAngle | ChamferMode::TwoLengths) {
                    let name = format!("{}\\Length1", f.name);
                    out.extend(faces::chamfer(built, f.id, name, c.length1));
                }
            }
            FeatureKind::RectPattern(p) => {
                for (what, d) in [("FirstSpacing", &p.first), ("SecondSpacing", &p.second)] {
                    if let Some(step) = step_of(d) {
                        let first = format!("{}\\FirstSpacing", f.name);
                        let taken = out.iter().find(|d| d.name == first);
                        let name = format!("{}\\{what}", f.name);
                        let dim = faces::spacing(built, &p.objects, name, step, taken);
                        out.extend(dim);
                    }
                }
            }
            _ => {}
        }
    }
    out
}
