// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a flat face or a sketch as DXF for a cutting machine
//! (docs/design/drawn-files.md): true size, arcs as arcs, splines as
//! splines, the outline, the holes and what is not closed on layers of their
//! own.

use super::{compose, Frame, Writer};
use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::draw2d::Pen;
use kangal_kernel::profile::{spline_points, Curve2};

/// Where a curve belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Round the material.
    Outline,
    /// Round an opening in it.
    Holes,
    /// Not part of a closed outline.
    Open,
    /// A help line of a sketch.
    Help,
}

impl Layer {
    pub fn name(self) -> &'static str {
        match self {
            Layer::Outline => "OUTLINE",
            Layer::Holes => "HOLES",
            Layer::Open => "OPEN",
            Layer::Help => "CONSTRUCTION",
        }
    }
}

const LAYERS: [(&str, &str, i32); 4] = [
    ("OUTLINE", "CONTINUOUS", 25),
    ("HOLES", "CONTINUOUS", 25),
    ("OPEN", "CONTINUOUS", 25),
    ("CONSTRUCTION", "DASHED", 18),
];

/// The curves of an outline, in millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub curves: Vec<(Layer, Curve2)>,
}

impl Outline {
    /// The corners of the box round the curves; zero when there are none.
    pub fn corners(&self) -> [DVec2; 2] {
        let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for (_, c) in &self.curves {
            for p in points_of(c) {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        if lo.is_finite() && hi.is_finite() {
            [lo, hi]
        } else {
            [DVec2::ZERO; 2]
        }
    }
}

/// Points along a curve, with the outermost ones of a circle and an arc.
fn points_of(c: &Curve2) -> Vec<DVec2> {
    match c {
        Curve2::Line { a, b } => vec![*a, *b],
        Curve2::Point { p } => vec![*p],
        Curve2::Circle { center, radius } => {
            vec![
                *center - DVec2::splat(*radius),
                *center + DVec2::splat(*radius),
            ]
        }
        Curve2::Arc { center, start, end } => {
            let r = start.distance(*center);
            let sweep = kangal_kernel::profile::arc_sweep(*center, *start, *end);
            let inside = |d: DVec2| {
                let p = *center + d * r;
                let own = kangal_kernel::profile::arc_sweep(*center, *start, p) <= sweep;
                own.then_some(p)
            };
            let four = [DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y];
            let mut out = vec![*start, *end];
            out.extend(four.into_iter().filter_map(inside));
            out
        }
        c => c.exact_curve().map_or_else(Vec::new, |c| spline_points(&c)),
    }
}

/// The DXF of `outline`. In inches with `inches`, else in millimetres.
/// `plain` writes splines and ellipses as chains of short lines, for a
/// machine that knows only lines and arcs.
pub fn write_outline(outline: &Outline, inches: bool, plain: bool) -> String {
    let k = if inches { 1.0 / 25.4 } else { 1.0 };
    let what = if inches {
        concat!(kangal_base::name::shown!(), " outline, inches")
    } else {
        concat!(kangal_base::name::shown!(), " outline, millimetres")
    };
    let frame = Frame {
        what,
        layers: &LAYERS,
        units: if inches { 1 } else { 4 },
        corners: outline.corners().map(|p| p * k),
    };
    compose(&frame, &[], |w, owner| {
        for (layer, curve) in &outline.curves {
            let curve = crate::import::drawn::scaled(curve, k, DVec2::ZERO);
            put(w, owner, layer.name(), &curve, plain);
        }
    })
}

fn put(w: &mut Writer, owner: &str, layer: &str, curve: &Curve2, plain: bool) {
    let start = |w: &mut Writer, kind: &str, class: &str| {
        w.entity(kind, owner, layer, &Pen::default(), false);
        w.pair(100, class);
    };
    let degrees = |v: DVec2| v.to_angle().to_degrees().rem_euclid(360.0);
    match curve {
        Curve2::Line { a, b } => {
            start(w, "LINE", "AcDbLine");
            w.point(10, *a);
            w.point(11, *b);
        }
        Curve2::Point { p } => {
            start(w, "POINT", "AcDbPoint");
            w.point(10, *p);
        }
        Curve2::Circle { center, radius } => {
            start(w, "CIRCLE", "AcDbCircle");
            w.point(10, *center);
            w.real(40, *radius);
        }
        Curve2::Arc {
            center,
            start: a,
            end: b,
        } => {
            start(w, "ARC", "AcDbCircle");
            w.point(10, *center);
            w.real(40, a.distance(*center));
            w.pair(100, "AcDbArc");
            w.real(50, degrees(*a - *center));
            w.real(51, degrees(*b - *center));
        }
        curve => {
            let Some(exact) = curve.exact_curve() else {
                return;
            };
            if plain {
                start(w, "LWPOLYLINE", "AcDbPolyline");
                let mut points = spline_points(&exact);
                let closed = curve.is_closed_curve();
                if closed {
                    points.pop();
                }
                w.pair(90, points.len());
                w.pair(70, i32::from(closed));
                for p in points {
                    w.real(10, p.x);
                    w.real(20, p.y);
                }
                return;
            }
            match (curve, curve.ellipse_range()) {
                (Curve2::Ellipse { arc, .. }, Some((f, t0, t1))) => {
                    // The first axis has to be the longer one.
                    let turned = f.b > f.a;
                    let (major, ratio, back) = if turned {
                        (f.v() * f.b, f.a / f.b, std::f64::consts::FRAC_PI_2)
                    } else {
                        (f.u * f.a, f.b / f.a, 0.0)
                    };
                    start(w, "ELLIPSE", "AcDbEllipse");
                    w.point(10, f.center);
                    w.point(11, major);
                    w.real(40, ratio);
                    let whole = arc.is_none();
                    let tau = std::f64::consts::TAU;
                    let a = (t0 - back).rem_euclid(tau);
                    let (a, b) = if whole { (0.0, tau) } else { (a, a + t1 - t0) };
                    w.fine(41, a);
                    w.fine(42, b);
                }
                _ => {
                    start(w, "SPLINE", "AcDbSpline");
                    spline(w, &exact);
                }
            }
        }
    }
}

fn spline(w: &mut Writer, c: &BsplineCurve2) {
    let (degree, points) = (c.degree(), c.points());
    // A closed curve is held with its period; written with its knots spelled
    // out it is an ordinary one.
    let rational = c.is_rational();
    let closed = i32::from(c.is_periodic());
    w.pair(70, 8 | closed | if rational { 4 } else { 0 });
    w.pair(71, degree);
    w.pair(72, c.knots().len());
    w.pair(73, points.len());
    w.pair(74, 0);
    for k in c.knots() {
        w.fine(40, *k);
    }
    if rational {
        for i in 0..points.len() {
            w.fine(41, c.weight(i));
        }
    }
    for p in points {
        w.point(10, *p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::drawn;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn sample() -> Outline {
        let spline = Curve2::Spline {
            points: vec![v(0.0, 0.0), v(5.0, 4.0), v(12.0, -3.0), v(20.0, 0.0)],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        Outline {
            curves: vec![
                (Layer::Outline, spline),
                (
                    Layer::Outline,
                    Curve2::Arc {
                        center: v(10.0, 0.0),
                        start: v(20.0, 0.0),
                        end: v(0.0, 0.0),
                    },
                ),
                (
                    Layer::Holes,
                    Curve2::Ellipse {
                        center: v(10.0, 5.0),
                        major: v(1.0, 0.0),
                        minor: 2.0,
                        arc: None,
                    },
                ),
            ],
        }
    }

    #[test]
    fn an_outline_reads_back_as_the_curves_it_was() {
        for (inches, unit) in [(false, 1.0), (true, 25.4)] {
            let text = write_outline(&sample(), inches, false);
            let back = drawn::read("a.dxf", text.as_bytes()).unwrap();
            assert_eq!(back.unit, drawn::Unit::Stated(unit));
            assert!(back.skipped.is_empty(), "{:?}", back.skipped);
            let mm = |c: &Curve2| drawn::scaled(c, unit, DVec2::ZERO);
            let arc = back.lines.iter().find_map(|l| match mm(&l.curve) {
                Curve2::Arc { center, start, .. } => Some((center, start)),
                _ => None,
            });
            let (c, s) = arc.unwrap();
            assert!(c.distance(v(10.0, 0.0)) < 1e-4 && s.distance(v(20.0, 0.0)) < 1e-4);
            let hole = back.lines.iter().find_map(|l| mm(&l.curve).ellipse_frame());
            let hole = hole.unwrap();
            assert!((hole.a.max(hole.b) - 2.0).abs() < 1e-4, "{hole:?}");
            let own = sample().curves[0].1.spline_curve().unwrap();
            let spline = back.lines.iter().find_map(|l| mm(&l.curve).spline_curve());
            let spline = spline.unwrap();
            for k in 0..=20 {
                let p = own.eval(k as f64 / 20.0);
                assert!(spline.closest(p).1.distance(p) < 1e-3);
            }
        }
    }

    #[test]
    fn layers_tell_outline_from_holes_and_plain_has_no_splines() {
        let text = write_outline(&sample(), false, true);
        assert!(!text.contains("\r\nSPLINE") && !text.contains("\r\nELLIPSE"));
        assert_eq!(text.matches("AcDbPolyline").count(), 2);
        for layer in ["OUTLINE", "HOLES"] {
            assert!(text.contains(&format!("  8\r\n{layer}\r\n")), "{layer}");
        }
        let [lo, hi] = sample().corners();
        assert!(lo.y < 0.0 && (hi.y - 10.0).abs() < 1e-12 && hi.x >= 20.0);
    }
}
