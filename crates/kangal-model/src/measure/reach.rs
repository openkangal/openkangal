// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far measured elements reach: the greatest distance between two of
//! them and their size along the axes (docs/design/general-options.md,
//! "Measuring"). On planes, cylinders, cones and extrusions both are found
//! on the boundary: along a straight ruling the greatest value is at an end.
//! Of other faces the greatest distance adds the corners of a fine
//! tessellation; the size is found on the faces (`kangal_kernel::extents`).

use super::Element;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::extents;
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::Closest;
use kangal_kernel::surface::Surface;

/// Pieces a curve is searched in, and segments per turn of a bulging face.
const PIECES: usize = 48;
const SEGMENTS: usize = 180;
/// Points of each element compared pair by pair for a start.
const STARTS: usize = 1200;

/// What bounds an element: its curves, and points of faces that bulge
/// beyond theirs.
struct Outline {
    curves: Vec<(Curve, [f64; 2])>,
    points: Vec<DVec3>,
    /// No point was taken from a tessellation.
    exact: bool,
}

impl Outline {
    /// `None` for an unbounded plane and an axis system.
    fn of(e: &Element) -> Option<Outline> {
        let mut o = Outline {
            curves: Vec::new(),
            points: Vec::new(),
            exact: true,
        };
        match e {
            Element::Point(p) => o.points.push(*p),
            Element::Curve { curve, range } => o.curves.push((curve.clone(), *range)),
            Element::Face { solid, face } => o.faces(solid, &[*face]),
            Element::Body(solid) => {
                o.points.extend(&solid.vertices);
                let all: Vec<usize> = (0..solid.faces.len()).collect();
                o.faces(solid, &all);
                for e in &solid.edges {
                    o.curves.push((e.curve.clone(), [e.t0, e.t1]));
                }
            }
            Element::Mesh(_) | Element::Plane(_) | Element::Axes(_) => return None,
        }
        (!o.points.is_empty() || !o.curves.is_empty()).then_some(o)
    }

    fn faces(&mut self, solid: &Solid, faces: &[usize]) {
        let mut bulging = Vec::new();
        for &f in faces {
            let Some(face) = solid.faces.get(f) else {
                continue;
            };
            // A whole body adds its edges itself.
            if let [_] = faces {
                for ce in face.loops.iter().flatten() {
                    let e = &solid.edges[ce.edge];
                    self.curves.push((e.curve.clone(), [e.t0, e.t1]));
                }
            }
            if !matches!(
                face.surface,
                Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_) | Surface::Extrusion(_)
            ) {
                bulging.push(f as u32);
            }
        }
        if !bulging.is_empty() {
            self.exact = false;
            let mesh = kangal_kernel::tess::tessellate_with(solid, SEGMENTS);
            let own = mesh.tris.iter().filter(|t| bulging.contains(&t.face));
            self.points.extend(own.flat_map(|t| t.p));
        }
    }

    /// The point where `value` is greatest.
    fn greatest(&self, value: impl Fn(DVec3) -> f64) -> DVec3 {
        let mut best = (f64::NEG_INFINITY, DVec3::ZERO);
        let mut take = |p: DVec3| {
            let v = value(p);
            if v > best.0 {
                best = (v, p);
            }
        };
        self.points.iter().for_each(|p| take(*p));
        for (curve, [t0, t1]) in &self.curves {
            let at = |t: f64| curve.eval(t);
            take(at(*t0));
            take(at(*t1));
            if matches!(curve, Curve::Line(_)) {
                continue;
            }
            let step = (t1 - t0) / PIECES as f64;
            let t = |k: usize| t0 + step * k as f64;
            let samples: Vec<f64> = (0..=PIECES).map(|k| value(at(t(k)))).collect();
            for k in 1..PIECES {
                if samples[k] >= samples[k - 1] && samples[k] >= samples[k + 1] {
                    take(at(peak(|x| value(at(x)), t(k - 1), t(k + 1))));
                }
            }
        }
        best.1
    }

    /// Points spread over the outline, at most about [`STARTS`].
    fn spread(&self) -> Vec<DVec3> {
        let mut out: Vec<DVec3> = self.points.clone();
        for (curve, [t0, t1]) in &self.curves {
            let n = if matches!(curve, Curve::Line(_)) {
                1
            } else {
                8
            };
            out.extend((0..=n).map(|k| curve.eval(t0 + (t1 - t0) * k as f64 / n as f64)));
        }
        let step = out.len().div_ceil(STARTS).max(1);
        out.into_iter().step_by(step).collect()
    }
}

/// The place of the greatest `value` in `[a, b]`, where it has one hump.
fn peak(value: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let g = (5f64.sqrt() - 1.0) / 2.0;
    let (mut x, mut y) = (b - g * (b - a), a + g * (b - a));
    let (mut vx, mut vy) = (value(x), value(y));
    for _ in 0..80 {
        if vx >= vy {
            (b, y, vy) = (y, x, vx);
            x = b - g * (b - a);
            vx = value(x);
        } else {
            (a, x, vx) = (x, y, vy);
            y = a + g * (b - a);
            vy = value(y);
        }
    }
    0.5 * (a + b)
}

/// The two points of `a` and `b` farthest from each other; `None` when one
/// has no bounds. From the farthest pair of many points each end moves in
/// turn to the farthest place from the other.
pub fn farthest(a: &Element, b: &Element) -> Option<Closest> {
    let (oa, ob) = (Outline::of(a)?, Outline::of(b)?);
    let (pa, pb) = (oa.spread(), ob.spread());
    let mut best = (-1.0, DVec3::ZERO, DVec3::ZERO);
    for p in &pa {
        for q in &pb {
            let d = p.distance_squared(*q);
            if d > best.0 {
                best = (d, *p, *q);
            }
        }
    }
    let (_, mut p, mut q) = best;
    let mut d = p.distance(q);
    for _ in 0..60 {
        p = oa.greatest(|x| x.distance_squared(q));
        q = ob.greatest(|x| x.distance_squared(p));
        let next = p.distance(q);
        let done = next <= d + 1e-12 * (1.0 + d);
        d = d.max(next);
        if done {
            break;
        }
    }
    let straight =
        |o: &Outline| o.exact && o.curves.iter().all(|(c, _)| matches!(c, Curve::Line(_)));
    Some(Closest {
        distance: p.distance(q),
        a: p,
        b: q,
        exact: straight(&oa) && straight(&ob),
    })
}

/// The size of an element along the axes of `frame`, and whether it is
/// exact; `None` for what has no bounds.
pub fn size(e: &Element, frame: &Frame) -> Option<(DVec3, bool)> {
    let axes = [frame.x, frame.y, frame.z];
    // Round and free-form faces reach farther than any points taken on them.
    let of_faces = match e {
        Element::Face { solid, face } => extents::faces_along(solid, &[*face], &axes),
        Element::Body(solid) => extents::along(solid, &axes),
        _ => None,
    };
    if let Some((spans, exact)) = of_faces {
        let [x, y, z] = [0, 1, 2].map(|k| spans[k][1] - spans[k][0]);
        return Some((DVec3::new(x, y, z), exact));
    }
    let o = Outline::of(e)?;
    let along = |d: DVec3| {
        let value = |p: DVec3| p.dot(d);
        value(o.greatest(value)) - value(o.greatest(|p| -value(p)))
    };
    // A circle's reach is in closed form; the search meets it to rounding.
    let known = |c: &Curve| matches!(c, Curve::Line(_) | Curve::Circle(_));
    Some((
        DVec3::new(along(frame.x), along(frame.y), along(frame.z)),
        o.exact && o.curves.iter().all(|(c, _)| known(c)),
    ))
}

/// The middle of a curve by its length.
pub fn middle(curve: &Curve, [t0, t1]: [f64; 2]) -> (DVec3, bool) {
    use kangal_kernel::measure::curve_length;
    if matches!(curve, Curve::Line(_) | Curve::Circle(_)) {
        return (curve.eval(0.5 * (t0 + t1)), true);
    }
    let half = 0.5 * curve_length(curve, t0, t1).value;
    let (mut lo, mut hi) = (t0, t1);
    for _ in 0..45 {
        let t = 0.5 * (lo + hi);
        if curve_length(curve, t0, t).value < half {
            lo = t;
        } else {
            hi = t;
        }
    }
    (curve.eval(0.5 * (lo + hi)), false)
}

/// The centre an element has: of a circle, an ellipse, a sphere or a torus;
/// on the axis of a cylinder or cone, beside the middle of its face; the
/// middle of another curve; else the centre of area or of gravity. `None`:
/// it has none.
pub fn center(e: &Element) -> Option<(DVec3, bool)> {
    use kangal_kernel::measure::face_properties;
    Some(match e {
        Element::Point(p) => (*p, true),
        Element::Curve { curve, range } => match curve {
            Curve::Circle(c) => (c.center, true),
            Curve::Ellipse(c) => (c.center, true),
            _ => middle(curve, *range),
        },
        Element::Face { solid, face } => {
            let f = solid.faces.get(*face)?;
            let p = face_properties(solid, *face)?;
            let axis = |frame: Frame| {
                let at = super::on_axis(frame.origin, frame.z, p.centroid);
                (at, p.exact)
            };
            match &f.surface {
                Surface::Sphere(s) => (s.frame.origin, true),
                Surface::Torus(t) => (t.frame.origin, true),
                Surface::Cylinder(c) => axis(c.frame),
                Surface::Cone(c) => axis(c.frame),
                _ => (p.centroid, p.exact),
            }
        }
        Element::Body(solid) => match super::solid_properties(solid) {
            Some(p) => (p.centroid, p.exact),
            None => {
                let p = super::sheet_properties(solid)?;
                (p.centroid, p.exact)
            }
        },
        Element::Mesh(m) => (m.centroid?, false),
        Element::Plane(_) | Element::Axes(_) => return None,
    })
}
