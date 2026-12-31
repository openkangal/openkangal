// SPDX-License-Identifier: AGPL-3.0-or-later
//! The DXF entities beyond lines, arcs, texts and blocks: ELLIPSE and SPLINE
//! as polylines, SOLID and TRACE as filled areas, HATCH with polyline
//! boundaries, LEADER, and DIMENSION by the block that is its picture.
//! Group codes: the published DXF reference (ELLIPSE, SPLINE), and for a
//! hatch what `dxf.rs` writes.

use super::{Reader, Record};
use crate::import::drawn::{conic_piece, sketch_spline};
use glam::{DAffine2, DVec2};
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::draw2d::{Pen, Prim};
use kangal_kernel::profile::Curve2;
use std::f64::consts::TAU;

/// The pieces a full ellipse, and each span of a spline, is drawn in.
const ELLIPSE_PIECES: f64 = 96.0;
const SPAN_PIECES: usize = 16;

/// The points whose x has group code `code`, in their order.
fn points(r: &Record, code: i32) -> Vec<DVec2> {
    let mut out = Vec::new();
    let mut x = None;
    for (c, value) in &r.pairs {
        let v: f64 = value.trim().parse().unwrap_or(0.0);
        if *c == code {
            x = Some(v);
        } else if *c == code + 10 {
            out.extend(x.take().map(|x| DVec2::new(x, v)));
        }
    }
    out
}

fn reals(r: &Record, code: i32) -> Vec<f64> {
    let own = r.pairs.iter().filter(|(c, _)| *c == code);
    own.filter_map(|(_, v)| v.trim().parse().ok()).collect()
}

/// Centre, the two half axes, where an ellipse starts and how far it goes.
fn axes(r: &Record) -> Option<([DVec2; 3], f64, f64)> {
    let (centre, major) = (r.point(10), r.point(11));
    let minor = major.perp() * r.real_or(40, 1.0);
    if major.length_squared() == 0.0 {
        return None;
    }
    let (start, end) = (r.real_or(41, 0.0), r.real_or(42, TAU));
    let sweep = crate::export::sheet2d::sweep(start, end);
    Some(([centre, major, minor], start, sweep))
}

fn ellipse(r: &Record) -> Option<(Vec<DVec2>, bool)> {
    let ([centre, major, minor], start, sweep) = axes(r)?;
    let whole = sweep >= TAU - 1e-9;
    let n = (sweep / TAU * ELLIPSE_PIECES).ceil().max(4.0) as usize;
    let last = if whole { n - 1 } else { n };
    let at = |k: usize| {
        let (sin, cos) = (start + sweep * k as f64 / n as f64).sin_cos();
        centre + major * cos + minor * sin
    };
    Some(((0..=last).map(at).collect(), whole))
}

/// The point of a rational B-spline at `t`, by de Boor's algorithm in
/// homogeneous coordinates; `span` holds `t`.
fn de_boor(degree: usize, knots: &[f64], poles: &[(DVec2, f64)], span: usize, t: f64) -> DVec2 {
    let mut d = poles[span - degree..=span].to_vec();
    for level in 1..=degree {
        for j in (level..=degree).rev() {
            let i = span - degree + j;
            let wide = knots[i + degree + 1 - level] - knots[i];
            let a = if wide > 0.0 {
                (t - knots[i]) / wide
            } else {
                0.0
            };
            let (p, w) = d[j - 1];
            d[j] = (p * (1.0 - a) + d[j].0 * a, w * (1.0 - a) + d[j].1 * a);
        }
    }
    d[degree].0 / d[degree].1
}

/// The points along a SPLINE; one with fit points only as the line through
/// them. `None`: its numbers do not fit together.
fn spline(r: &Record) -> Option<(Vec<DVec2>, bool)> {
    let closed = r.int(70).unwrap_or(0) & 1 == 1;
    let (poles, knots, weights) = (points(r, 10), reals(r, 40), reals(r, 41));
    let degree = usize::try_from(r.int(71)?).ok()?;
    if poles.is_empty() {
        let fit = points(r, 11);
        return (fit.len() > 1).then_some((fit, closed));
    }
    let rising = knots.windows(2).all(|k| k[0] <= k[1]);
    let sound = (1..=25).contains(&degree)
        && poles.len() > degree
        && knots.len() == poles.len() + degree + 1
        && rising
        && (weights.is_empty() || weights.len() == poles.len())
        && weights.iter().all(|w| *w > 0.0);
    if !sound {
        return None;
    }
    let weight = |i: usize| weights.get(i).copied().unwrap_or(1.0);
    let poles: Vec<(DVec2, f64)> = (poles.iter().enumerate())
        .map(|(i, p)| (*p * weight(i), weight(i)))
        .collect();
    let mut out = Vec::new();
    for span in degree..poles.len() {
        let (a, b) = (knots[span], knots[span + 1]);
        if b > a {
            let first = if out.is_empty() { 0 } else { 1 };
            out.extend((first..=SPAN_PIECES).map(|k| {
                let t = a + (b - a) * k as f64 / SPAN_PIECES as f64;
                de_boor(degree, &knots, &poles, span, t)
            }));
        }
    }
    // A closed one ends where it starts already.
    (out.len() > 1).then_some((out, false))
}

/// An ELLIPSE or SPLINE through `m` as the curve it is; `None` when its
/// numbers do not fit together.
fn exact(r: &Record, m: &DAffine2) -> Option<Curve2> {
    let on = |p: DVec2| m.transform_point2(p);
    if r.kind == "ELLIPSE" {
        let ([centre, major, minor], start, sweep) = axes(r)?;
        let turn = |v: DVec2| m.transform_vector2(v);
        return conic_piece(on(centre), turn(major), turn(minor), start, sweep);
    }
    let poles: Vec<DVec2> = points(r, 10).into_iter().map(on).collect();
    if poles.is_empty() {
        let mut fit: Vec<DVec2> = points(r, 11).into_iter().map(on).collect();
        fit.dedup();
        let closed = r.int(70).unwrap_or(0) & 1 == 1;
        if closed && fit.len() > 1 && fit.first() == fit.last() {
            fit.pop();
        }
        let made = Curve2::Spline {
            closed: closed && fit.len() > 2,
            points: fit,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        return made.spline_curve().is_some().then_some(made);
    }
    let degree = usize::try_from(r.int(71)?).ok()?;
    let weights = Some(reals(r, 41)).filter(|w| !w.is_empty());
    let curve = BsplineCurve2::new(degree, reals(r, 40), poles, weights).ok()?;
    sketch_spline(&curve)
}

/// The loops of a HATCH, when each is a polyline without arcs.
fn hatch_loops(r: &Record) -> Option<Vec<Vec<DVec2>>> {
    const POLYLINE: i64 = 2;
    let mut loops: Vec<Vec<DVec2>> = Vec::new();
    let mut wanted = r.int(91)?;
    let mut left = 0;
    let mut x = None;
    for (code, value) in r.pairs.iter().skip_while(|(c, _)| *c != 92) {
        let v: f64 = value.trim().parse().unwrap_or(0.0);
        match code {
            92 if wanted > 0 => {
                if v as i64 & POLYLINE == 0 {
                    return None;
                }
                wanted -= 1;
                loops.push(Vec::new());
            }
            93 => left = v as i64,
            10 if left > 0 => x = Some(v),
            20 if left > 0 => {
                loops.last_mut()?.extend(x.take().map(|x| DVec2::new(x, v)));
                left -= 1;
            }
            42 if v.abs() > 1e-12 => return None,
            75 => break,
            _ => {}
        }
    }
    let whole = wanted == 0 && !loops.is_empty() && loops.iter().all(|l| l.len() > 2);
    whole.then_some(loops)
}

impl Reader {
    fn polyline(&mut self, m: &DAffine2, points: &[DVec2], closed: bool, pen: Pen) {
        let points = points.iter().map(|p| m.transform_point2(*p)).collect();
        self.push(Prim::Polyline { points, closed }, pen);
    }

    fn area(&mut self, m: &DAffine2, loops: &[Vec<DVec2>], pattern: Option<(f64, f64)>, pen: Pen) {
        let on = |l: &Vec<DVec2>| l.iter().map(|p| m.transform_point2(*p)).collect();
        let loops = loops.iter().map(on).collect();
        self.push(Prim::Area { loops, pattern }, pen);
    }

    /// Reads `r` when it is one of the kinds of this file; false when it is
    /// not, or has something in it that is not read.
    pub(super) fn shape(&mut self, r: &Record, m: &DAffine2, pen: Pen, depth: usize) -> bool {
        match r.kind.as_str() {
            "ELLIPSE" | "SPLINE" if self.exact.is_some() => {
                let Some(curve) = exact(r, m) else {
                    return false;
                };
                self.push_exact(Some(curve), pen);
            }
            "ELLIPSE" | "SPLINE" => {
                let curve = if r.kind == "SPLINE" {
                    spline(r)
                } else {
                    ellipse(r)
                };
                let Some((points, closed)) = curve else {
                    return false;
                };
                self.polyline(m, &points, closed, pen);
            }
            "SOLID" | "TRACE" => {
                // Its corners go across, not round: 1, 2, 4, 3.
                let [a, b, c, d] = [10, 11, 12, 13].map(|code| r.point(code));
                let corners = match r.str(13) {
                    Some(_) if d != c => vec![a, b, d, c],
                    _ => vec![a, b, c],
                };
                self.area(m, &[corners], None, pen);
            }
            "HATCH" => {
                let Some(loops) = hatch_loops(r) else {
                    return false;
                };
                let turned = m.transform_vector2(DVec2::X);
                let scale = m.matrix2.determinant().abs().sqrt();
                // The first family of lines: its angle, and the way from
                // one line to the next.
                let apart = DVec2::new(r.real_or(45, 0.0), r.real_or(46, 0.0)).length();
                let pattern = (r.int(70) != Some(1) && apart > 0.0).then(|| {
                    let angle = r.real_or(53, 45.0).to_radians() + turned.y.atan2(turned.x);
                    (angle, apart * scale)
                });
                self.area(m, &loops, pattern, pen);
            }
            "LEADER" => {
                let vertices = points(r, 10);
                if vertices.len() < 2 {
                    return false;
                }
                self.polyline(m, &vertices, false, pen);
            }
            // Its picture is a block in the coordinates of the drawing.
            "DIMENSION" if depth < 16 => {
                let block = r.str(2).and_then(|name| self.blocks.get(name));
                let Some(picture) = block.map(|b| b.records.clone()) else {
                    return false;
                };
                self.records(&picture, *m, pen, depth + 1);
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::read;
    use super::*;

    fn drawing(blocks: &str, entities: &str) -> super::super::DxfDrawing {
        let lines = |t: &str| {
            t.split_whitespace()
                .map(|s| format!("{s}\n"))
                .collect::<String>()
        };
        let text = format!(
            "0\nSECTION\n2\nBLOCKS\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            lines(blocks),
            lines(entities)
        );
        read(text.as_bytes()).unwrap()
    }

    #[test]
    fn an_ellipse_and_a_spline_lie_on_their_curves() {
        // Half an ellipse 10 by 5 about (1, 2); the quarter of the unit
        // circle as a rational spline of degree 2.
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let d = drawing(
            "",
            &format!(
                "0 ELLIPSE 10 1 20 2 11 10 21 0 40 0.5 41 0 42 {} \
                 0 SPLINE 70 4 71 2 40 0 40 0 40 0 40 1 40 1 40 1 41 1 41 {w} 41 1 \
                 10 1 20 0 10 1 20 1 10 0 20 1",
                std::f64::consts::PI
            ),
        );
        assert!(d.skipped.is_empty());
        let points = |k: usize| match &d.strokes[k].prim {
            Prim::Polyline { points, closed } => (points.clone(), *closed),
            other => panic!("{other:?}"),
        };
        let (half, closed) = points(0);
        assert!(!closed && half[0].distance(DVec2::new(11.0, 2.0)) < 1e-12);
        assert!(half.last().unwrap().distance(DVec2::new(-9.0, 2.0)) < 1e-9);
        for p in &half {
            let q = (*p - DVec2::new(1.0, 2.0)) / DVec2::new(10.0, 5.0);
            assert!((q.length() - 1.0).abs() < 1e-12 && p.y > 2.0 - 1e-9);
        }
        let (quarter, _) = points(1);
        assert_eq!(quarter.len(), SPAN_PIECES + 1);
        assert!(quarter.iter().all(|p| (p.length() - 1.0).abs() < 1e-12));
    }

    #[test]
    fn a_solid_and_the_picture_of_a_dimension_are_drawn_and_the_rest_is_named() {
        let d = drawing(
            "0 BLOCK 2 *D1 10 0 20 0 0 LINE 10 0 20 5 11 40 21 5 0 ENDBLK",
            "0 SOLID 10 0 20 0 11 4 21 0 12 0 22 3 13 4 23 3 \
             0 DIMENSION 2 *D1 10 99 20 99 0 DIMENSION 2 *D2 0 3DFACE",
        );
        let Prim::Area { loops, pattern } = &d.strokes[0].prim else {
            panic!("{:?}", d.strokes[0]);
        };
        let [a, b, c, e] = loops[0][..] else {
            panic!("four corners");
        };
        assert_eq!((c - b, e - a), (DVec2::new(0.0, 3.0), DVec2::new(0.0, 3.0)));
        assert!(pattern.is_none());
        assert_eq!(d.max, DVec2::new(40.0, 5.0));
        let skipped = [("3DFACE".to_owned(), 1), ("DIMENSION".to_owned(), 1)];
        assert_eq!(d.skipped, skipped);
    }
}
