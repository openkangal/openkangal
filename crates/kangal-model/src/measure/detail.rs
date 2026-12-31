// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Measure Item says of an element under More (docs/design/measure.md):
//! the second moments of area of a flat face, and what a curve, a face or a
//! sheet is made of, read off its representation.

use super::{info, point, reading, Element};
use crate::command::{Field, Unit};
use crate::units::Quantity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::curve::Curve;
use kangal_kernel::curve_marks::curve_marks;
use kangal_kernel::geom::Frame;
use kangal_kernel::gsd_ops::most_bent::most_bent_face;
use kangal_kernel::measure::area_moments;
use kangal_kernel::surface::Surface;
use kangal_kernel::tol;
use std::f64::consts::TAU;

fn number(key: &'static str, n: usize) -> Field {
    reading(key, n as f64, Unit::Of(Quantity::Real), true)
}

fn yes_no(key: &'static str, yes: bool) -> Field {
    info(key, if yes { "yes" } else { "no" })
}

/// Has the element a flat face with holes, which its area moments may be
/// told without?
pub fn has_holes(e: &Element) -> bool {
    let Element::Face { solid, face } = e else {
        return false;
    };
    let face = solid.faces.get(*face);
    face.is_some_and(|f| f.plane().is_some() && f.loops.len() > 1)
}

/// The rows under More for `e`, directions in `axes`; `filled`: a flat face
/// is taken as if it had no holes.
pub fn details(e: &Element, axes: Option<Frame>, filled: bool) -> Vec<Field> {
    match e {
        Element::Curve { curve, range } => of_curve(curve, *range),
        Element::Face { solid, face } => {
            let mut rows = moments(solid, *face, axes, filled);
            rows.extend(least_radius(solid, *face));
            rows.extend(of_face(solid, *face));
            rows
        }
        Element::Body(solid) if solid.kind() == Some(BodyKind::Sheet) => {
            let points = solid.faces.iter().map(|f| match &f.surface {
                Surface::Bspline(b) => rows_of(b).into_iter().product::<usize>(),
                _ => 0,
            });
            vec![
                number("f_m_faces", solid.faces.len()),
                number("f_m_points_all", points.sum::<usize>()),
            ]
        }
        _ => Vec::new(),
    }
}

/// The second moments of area of a flat face.
fn moments(solid: &Solid, face: usize, axes: Option<Frame>, filled: bool) -> Vec<Field> {
    let Some(m) = area_moments(solid, face, !filled) else {
        return Vec::new();
    };
    let turned = |v: DVec3| match axes {
        Some(f) => DVec3::new(v.dot(f.x), v.dot(f.y), v.dot(f.z)),
        None => v,
    };
    let moment = |key, v| reading(key, v, Unit::Of(Quantity::SecondMoment), m.exact);
    let mut rows = Vec::new();
    if filled {
        rows.push(reading("f_m_area_filled", m.area, Unit::Area, m.exact));
    }
    rows.extend([
        moment("f_m_moment_1", m.main[0]),
        point("f_m_moment_axis_1", turned(m.axes[0]), m.exact),
        moment("f_m_moment_2", m.main[1]),
        point("f_m_moment_axis_2", turned(m.axes[1]), m.exact),
        moment("f_m_moment_polar", m.polar),
    ]);
    rows
}

/// The spans of a row of knots within `domain`: the pieces between knots
/// that differ.
fn spans(knots: &[f64], [lo, hi]: [f64; 2]) -> usize {
    let within = knots.windows(2);
    within
        .filter(|w| w[1] > w[0] && w[0] >= lo && w[1] <= hi)
        .count()
}

/// The smallest radius a curve of points bends with, and where.
fn least_radius_of(curve: &Curve, range: [f64; 2]) -> Vec<Field> {
    let (lo, hi) = (range[0].min(range[1]), range[0].max(range[1]));
    let most = curve_marks(curve, lo, hi).most;
    most.map_or_else(Vec::new, |m| {
        radius_rows(1.0 / m.curvature, curve.eval(m.t))
    })
}

/// The smallest radius a face bends with, and where. One that bends ever more
/// towards a point has none, and no number stands for one not read to its end.
fn least_radius(solid: &Solid, face: usize) -> Vec<Field> {
    // The others have their radius told as what they are.
    let shaped = solid.faces.get(face).is_some_and(|f| {
        use Surface::{Bspline, Extrusion, Sweep};
        matches!(f.surface, Bspline(_) | Extrusion(_) | Sweep(_))
    });
    if !shaped {
        return Vec::new();
    }
    let found = most_bent_face(solid, face);
    if found.without_value > 0 {
        return vec![info("f_m_radius_least", "m_radius_to_a_point")];
    }
    if found.unread > 0 {
        return vec![info("f_m_radius_least", "m_radius_unread")];
    }
    found
        .most
        .map_or_else(Vec::new, |m| radius_rows(1.0 / m.bend, m.at))
}

fn radius_rows(radius: f64, at: DVec3) -> Vec<Field> {
    vec![
        reading("f_m_radius_least", radius, Unit::Length, false),
        point("f_m_radius_least_at", at, false),
    ]
}

fn of_curve(curve: &Curve, range: [f64; 2]) -> Vec<Field> {
    // Degree, points (a closed one repeats its first ones), spans, weights,
    // closed as a whole, domain.
    let (degree, points, spans, rational, closed, domain) = match curve {
        Curve::Bspline(b) => (
            b.degree(),
            b.points().len() - if b.is_periodic() { b.degree() } else { 0 },
            spans(b.knots(), b.domain()),
            b.is_rational(),
            b.is_closed(),
            b.domain(),
        ),
        Curve::Spline(s) => {
            let b = &s.curve;
            (
                b.degree(),
                b.points().len() - if b.is_periodic() { b.degree() } else { 0 },
                spans(b.knots(), b.domain()),
                b.is_rational(),
                b.is_closed(),
                b.domain(),
            )
        }
        Curve::Circle(_) | Curve::Ellipse(_) => {
            let whole = (range[1] - range[0]).abs() >= TAU - 1e-9;
            return vec![yes_no("f_m_closed", whole), yes_no("f_m_trimmed", !whole)];
        }
        Curve::Line(_) | Curve::Intersection(_) => return Vec::new(),
    };
    let whole = domain[1] - domain[0];
    let trimmed = (range[1] - range[0]).abs() < whole * (1.0 - 1e-9);
    let mut rows = least_radius_of(curve, range);
    rows.extend([
        number("f_m_degree", degree),
        number("f_m_points", points),
        number("f_m_spans", spans),
        yes_no("f_m_weights", rational),
        yes_no("f_m_closed", closed && !trimmed),
        yes_no("f_m_trimmed", trimmed),
    ]);
    rows
}

/// The rows of points along u and along v; a closed direction repeats its
/// first ones, which are not counted twice.
fn rows_of(b: &BsplineSurface) -> [usize; 2] {
    let (count, degree, periodic) = (b.count(), b.degree(), b.periodic());
    [0, 1].map(|k| count[k] - if periodic[k] { degree[k] } else { 0 })
}

/// Whether the surface meets itself along direction `dir`: it is stored as a
/// closed one, or its two borders are the same curve, as those of a tube with
/// open knots.
fn closes(b: &BsplineSurface, dir: usize) -> bool {
    if b.periodic()[dir] {
        return true;
    }
    let ([from, to], [lo, hi]) = (b.domain()[dir], b.domain()[1 - dir]);
    // Two curves of these pieces that agree at so many places are one.
    let across = 1 - dir;
    let places = (b.degree()[across] + 1) * spans(b.knots(across), [lo, hi]).max(1) * 2;
    let (mut apart, mut wide) = (0.0_f64, 0.0_f64);
    let first = b.eval(on(dir, from, lo));
    for k in 0..=places {
        let t = lo + (hi - lo) * k as f64 / places as f64;
        let (p, q) = (b.eval(on(dir, from, t)), b.eval(on(dir, to, t)));
        apart = apart.max(p.distance(q));
        wide = wide.max(p.distance(first));
        wide = wide.max(p.distance(b.eval(on(dir, 0.5 * (from + to), t))));
    }
    // One with no width at all closes nothing.
    apart <= tol::LINEAR && wide > tol::LINEAR
}

/// The parameters with `along` in direction `dir` and `across` in the other.
fn on(dir: usize, along: f64, across: f64) -> DVec2 {
    match dir {
        0 => DVec2::new(along, across),
        _ => DVec2::new(across, along),
    }
}

fn of_face(solid: &Solid, face: usize) -> Vec<Field> {
    let Some(Surface::Bspline(b)) = solid.faces.get(face).map(|f| &f.surface) else {
        return Vec::new();
    };
    let (degree, points, domain) = (b.degree(), rows_of(b), b.domain());
    let closed = [0, 1].map(|k| closes(b, k));
    vec![
        number("f_m_degree_u", degree[0]),
        number("f_m_degree_v", degree[1]),
        number("f_m_points_u", points[0]),
        number("f_m_points_v", points[1]),
        number("f_m_spans_u", spans(b.knots(0), domain[0])),
        number("f_m_spans_v", spans(b.knots(1), domain[1])),
        yes_no("f_m_weights", b.is_rational()),
        yes_no("f_m_closed_u", closed[0]),
        yes_no("f_m_closed_v", closed[1]),
        yes_no("f_m_trimmed", trimmed(solid, face, b)),
    ]
}

/// Whether the face is less than its whole surface: an edge of it leaves the
/// borders of the surface.
fn trimmed(solid: &Solid, face: usize, b: &BsplineSurface) -> bool {
    let domain = b.domain();
    let edges = solid.faces[face].loops.iter().flatten();
    edges.map(|ce| &solid.edges[ce.edge]).any(|e| {
        if e.seam {
            return false;
        }
        let places = [0.0, 0.25, 0.5, 0.75, 1.0];
        let uv = places.map(|s| b.project(e.eval(e.t0 + (e.t1 - e.t0) * s)));
        let runs_along = |k: usize, border: f64| {
            let near = 1e-6 * (domain[k][1] - domain[k][0]);
            uv.iter().all(|q| (q[k] - border).abs() <= near)
        };
        !(0..2).any(|k| domain[k].iter().any(|border| runs_along(k, *border)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::FieldValue;
    use kangal_kernel::bspline::{skin, BsplineCurve, Section, SkinSpec};
    use kangal_kernel::gsd_surface::grid_sheet;
    use kangal_kernel::primitive::{make_box, make_cylinder};
    use std::sync::Arc;

    fn num(rows: &[Field], key: &str) -> f64 {
        match rows.iter().find(|f| f.key == key).map(|f| f.value) {
            Some(FieldValue::Reading { value, .. }) => value,
            other => panic!("{key}: {other:?} in {rows:?}"),
        }
    }

    #[test]
    fn a_drilled_plate_with_and_without_its_hole() {
        let hole = Frame {
            origin: DVec3::new(10.0, 20.0, -1.0),
            ..Frame::WORLD
        };
        let plate = kangal_kernel::boolean::subtract(
            &make_box(&Frame::WORLD, 20.0, 40.0, 5.0).unwrap(),
            &make_cylinder(&hole, 6.0, 8.0).unwrap(),
        )
        .unwrap();
        let solid = plate.solid().unwrap().clone();
        let face = (0..solid.faces.len())
            .find(|&f| solid.faces[f].loops.len() == 2)
            .unwrap();
        let e = Element::Face { solid, face };
        assert!(has_holes(&e));
        let filled = details(&e, None, true);
        assert!((num(&filled, "f_m_moment_1") - 106_666.666_666_67).abs() < 1e-6);
        assert!((num(&filled, "f_m_moment_2") - 26_666.666_666_67).abs() < 1e-6);
        assert!((num(&filled, "f_m_area_filled") - 800.0).abs() < 1e-9);
        let bare = details(&e, None, false);
        let disc = std::f64::consts::PI / 4.0 * 6f64.powi(4);
        assert!((num(&bare, "f_m_moment_1") - (106_666.666_666_67 - disc)).abs() < 1e-6);
        // In axes turned a quarter about Z the axis X is -Y.
        let turned = Frame {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: -DVec3::X,
            z: DVec3::Z,
        };
        let rows = details(&e, Some(turned), false);
        let axis = rows.iter().find(|f| f.key == "f_m_moment_axis_1").unwrap();
        let FieldValue::ReadingPoint { v, .. } = axis.value else {
            panic!("{axis:?}")
        };
        assert!(DVec3::from_array(v).distance(-DVec3::Y) < 1e-9, "{v:?}");
    }

    fn yes(rows: &[Field], key: &str) -> bool {
        match rows.iter().find(|f| f.key == key).map(|f| f.value) {
            Some(FieldValue::Info(text)) => text == "yes",
            other => panic!("{key}: {other:?}"),
        }
    }

    /// Two points at an inner knot make it count once among the pieces: three,
    /// not the four that points less degree would give.
    #[test]
    fn curves_have_their_points_and_pieces() {
        let knots = vec![0.0, 0.0, 0.0, 0.0, 2.0, 5.0, 5.0, 9.0, 9.0, 9.0, 9.0];
        let points = (0..7).map(|k| DVec3::new(f64::from(k), f64::from(k * k), 0.0));
        let open = BsplineCurve::new(3, knots, points.collect(), None).unwrap();
        let rows = of_curve(&Curve::Bspline(Arc::new(open)), [0.0, 9.0]);
        assert_eq!(num(&rows, "f_m_points"), 7.0);
        assert_eq!(num(&rows, "f_m_spans"), 3.0);
        assert!(!yes(&rows, "f_m_closed"));

        let knots: Vec<f64> = (0..=10).map(f64::from).collect();
        let round = (0..10).map(|k| {
            let a = TAU * f64::from(k) / 10.0;
            DVec3::new(20.0 * a.cos(), 20.0 * a.sin(), 0.0)
        });
        let closed = BsplineCurve::periodic(3, &knots, round.collect(), None).unwrap();
        let rows = of_curve(&Curve::Bspline(Arc::new(closed)), [0.0, 10.0]);
        assert_eq!(num(&rows, "f_m_points"), 10.0);
        assert_eq!(num(&rows, "f_m_spans"), 10.0);
        assert!(yes(&rows, "f_m_closed"));
    }

    /// `y = x^2 / 20` bends most at its top, with the radius 10.
    #[test]
    fn a_curve_has_its_least_radius() {
        let points = [[-10.0, 5.0], [0.0, -5.0], [10.0, 5.0]];
        let points = points.map(|[x, y]| DVec3::new(x, y, 0.0)).to_vec();
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let c = BsplineCurve::new(2, knots, points, None).unwrap();
        let rows = of_curve(&Curve::Bspline(Arc::new(c)), [0.0, 1.0]);
        assert!((num(&rows, "f_m_radius_least") - 10.0).abs() < 1e-6);
        let at = rows.iter().find(|f| f.key == "f_m_radius_least_at");
        let Some(FieldValue::ReadingPoint { v, .. }) = at.map(|f| f.value) else {
            panic!("{at:?}")
        };
        assert!(DVec3::from_array(v).length() < 1e-3, "{v:?}");
    }

    /// A sheet of 5 x 6 pieces, degree 4 x 3, bent along x like `x^2 / 100`.
    #[test]
    fn a_sheet_has_its_points_and_its_least_radius() {
        let knots = |degree: usize, pieces: usize| {
            let mut out = vec![0.0; degree];
            out.extend((0..=pieces).map(|k| k as f64));
            out.extend(vec![pieces as f64; degree]);
            out
        };
        let (ku, kv) = (knots(4, 5), knots(3, 6));
        // The points of x^2 / 100 with x = 10 (u - 2.5): the products of two
        // knots stand for the square.
        let mut points = Vec::new();
        for i in 0..9 {
            let own: Vec<f64> = ku[i + 1..i + 5].iter().map(|k| 10.0 * (k - 2.5)).collect();
            let x = own.iter().sum::<f64>() / 4.0;
            let pairs = (0..4).flat_map(|a| (a + 1..4).map(move |b| (a, b)));
            let square = pairs.map(|(a, b)| own[a] * own[b]).sum::<f64>() / 6.0;
            for j in 0..9 {
                let y = kv[j + 1..j + 4].iter().sum::<f64>() / 3.0;
                points.push(DVec3::new(x, 10.0 * y, square / 100.0));
            }
        }
        let b = BsplineSurface::new([4, 3], [ku, kv], [9, 9], points, None).unwrap();
        assert_eq!((closes(&b, 0), closes(&b, 1)), (false, false));
        let sheet = grid_sheet(&[vec![b]], false, false).unwrap();
        let rows = details(
            &Element::Face {
                solid: sheet.clone(),
                face: 0,
            },
            None,
            false,
        );
        assert_eq!(num(&rows, "f_m_points_u"), 9.0);
        assert_eq!(num(&rows, "f_m_points_v"), 9.0);
        assert_eq!(num(&rows, "f_m_spans_u"), 5.0);
        assert_eq!(num(&rows, "f_m_spans_v"), 6.0);
        // z = x^2 / 100: the radius at the bottom is 50.
        assert!((num(&rows, "f_m_radius_least") - 50.0).abs() < 1e-5);
        let whole = details(&Element::Body(sheet), None, false);
        assert_eq!(num(&whole, "f_m_points_all"), 81.0);
    }

    /// A tube made through rings keeps open knots: its borders meet all the
    /// same.
    #[test]
    fn a_tube_with_open_knots_is_closed_round_and_open_along() {
        let ring = |r: f64, z: f64| {
            let place = |k: i32| {
                let a = TAU * f64::from(k) / 12.0;
                DVec3::new(r * a.cos(), r * a.sin(), z)
            };
            let points: Vec<DVec3> = (0..12).map(place).collect();
            Section::new(vec![
                BsplineCurve::interpolate_with(&points, true, &[]).unwrap()
            ])
        };
        let rings = [ring(10.0, 0.0), ring(8.0, 5.0)];
        let tube = skin(&rings, &SkinSpec::default()).unwrap().surface;
        assert_eq!(tube.periodic(), [false, false]);
        assert_eq!((closes(&tube, 0), closes(&tube, 1)), (true, false));
        let stored = tube.closed_in_u().unwrap();
        assert_eq!((closes(&stored, 0), closes(&stored, 1)), (true, false));
    }
}
