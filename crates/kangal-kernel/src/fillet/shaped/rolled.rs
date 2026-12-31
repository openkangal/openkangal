// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners of three straight fillets that the ball closes by itself, though
//! their radii differ (docs/design/fillet-setback.md §3a). A patch between
//! setbacks takes more than any ball does; these take what the balls do.
//!
//! - **Ball.** All three of one radius: the sphere.
//! - **Ring.** One larger than the two others: it runs through, and a ball goes
//!   round it from one of the others to the other, its radius changing smoothly
//!   from the one's to the other's.
//! - **Crease.** Two of one radius and a smaller one square to the face they
//!   share: the two meet in a crease, down which the smaller ball rolls until
//!   the crease has run out on that face.

use super::super::general::GeneralError;
use super::super::three_planes;
use super::cutter::{Cutter, Patch};
use super::ribbon::OpenEnd;
use super::setback::{sides, Lines};
use crate::brep::{CoEdge, EdgeId, VertexId};
use crate::bspline::{Bspline, BsplineSurface};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::Frame;
use crate::surface::{Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
use std::sync::Arc;

/// Radii and directions nearer than this are the same.
const SAME: f64 = 1e-8;
/// How far the surface along a crease may leave the balls (mm).
const FIT: f64 = 1e-9;
/// How far that surface goes on past the crease's ends and past the contacts
/// (radians): its face keeps clear of its sides.
const BEYOND: [f64; 2] = [0.1, 0.2];
/// Points along a crease, tried in turn.
const POINTS: [usize; 5] = [16, 32, 64, 128, 256];

const ODD: GeneralError =
    GeneralError::Unsupported("the corner between the fillets could not be laid on its faces");

/// How the balls close a corner; the numbers count its fillets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    Ball,
    Ring { large: usize },
    Crease { small: usize },
}

/// A corner the balls close.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rolled {
    form: Form,
    vertex: DVec3,
    /// 1 where the balls lie in the material, -1 where outside.
    sign: f64,
    /// Per fillet: its radius, its edge out of the corner, and the normal of
    /// the face between it and the next fillet.
    radii: [f64; 3],
    out: [DVec3; 3],
    normals: [DVec3; 3],
}

/// The radius of the ball that touches both faces of `line` at its contacts,
/// negative outside the material; `None` when no ball does.
fn ball_of(line: &Lines) -> Option<f64> {
    let [(p, n, _), (q, m, _)] = line.side;
    let r = (p - q).dot(n - m) / (n - m).length_squared();
    let there = r.is_finite() && (p - q).distance((n - m) * r) <= SAME;
    there.then_some(r)
}

/// Whether the least `setback` of the fillet `at` is where its contact on the
/// face it shares with the fillet `large` meets that one's: there its ball goes
/// over from the face to the larger fillet.
fn goes_over(at: &Lines, setback: f64, large: &Lines) -> bool {
    let shared = at.side.iter().find_map(|s| {
        let other = large.side.iter().find(|o| o.2 == s.2)?;
        Some(s.0 - other.0)
    });
    shared.is_some_and(|off| (off + at.out * setback).cross(large.out).length() <= 10.0 * SAME)
}

/// How the balls close the corner at `vertex` between the circular fillets
/// `lines` along straight edges between planes, in the order of the corner,
/// each with whether its chain ends there and its least setback; `None`: it
/// takes a patch.
pub(super) fn rolled(vertex: DVec3, lines: &[(&Lines, bool, f64)]) -> Option<Rolled> {
    let [a, b, c] = lines else {
        return None;
    };
    let lines = [a, b, c];
    let radii: Vec<f64> = (lines.iter())
        .map(|l| ball_of(l.0))
        .collect::<Option<_>>()?;
    let sign = radii[0].signum();
    if radii.iter().any(|r| r * sign <= 0.0) {
        return None;
    }
    let mut out = Rolled {
        form: Form::Ball,
        vertex,
        sign,
        radii: [0, 1, 2].map(|k| radii[k].abs()),
        out: lines.map(|l| l.0.out),
        normals: lines.map(|l| l.0.side[sides(l.1).1].1),
    };
    let r = out.radii;
    // Fillet `k` runs square to the face between the two others.
    let square = |k: usize| out.normals[(k + 1) % 3].cross(out.out[k]).length() <= SAME;
    let most = r[0].max(r[1]).max(r[2]);
    let large: Vec<usize> = (0..3).filter(|&k| most - r[k] <= SAME).collect();
    out.form = match large[..] {
        [_, _, _] => Form::Ball,
        [k] => {
            let over = |i: usize| goes_over(lines[i].0, lines[i].2, lines[k].0);
            if !over((k + 1) % 3) || !over((k + 2) % 3) {
                return None;
            }
            Form::Ring { large: k }
        }
        [i, j] if square(3 - i - j) => Form::Crease { small: 3 - i - j },
        _ => return None,
    };
    Some(out)
}

/// The run of the corner's boundary along the end of a fillet.
fn run(end: &(OpenEnd, bool)) -> CoEdge {
    CoEdge {
        edge: end.0.edge,
        reversed: !end.1,
    }
}

/// The vertex where the corner's boundary arrives at the end of a fillet and
/// the one where it leaves it.
fn ends_of(end: &(OpenEnd, bool)) -> [VertexId; 2] {
    let (arrives, leaves) = sides(end.1);
    [end.0.v[arrives], end.0.v[leaves]]
}

impl Rolled {
    /// The centre of the ball of radius `r` that touches all three faces.
    fn centre(&self, r: f64) -> Result<DVec3, GeneralError> {
        let at = |k: usize| self.vertex - self.normals[k] * (self.sign * r);
        three_planes([at(0), at(1), at(2)], self.normals).ok_or(ODD)
    }

    /// The faces that close the corner between `ends`. The fillets that run
    /// on into it are drawn out among `patches`.
    pub fn close(
        &self,
        cutter: &mut Cutter,
        ends: &[(OpenEnd, bool)],
        patches: &mut [Patch],
    ) -> Result<Patch, GeneralError> {
        match self.form {
            Form::Ball => self.ball(ends),
            Form::Ring { large } => self.ring(cutter, ends, patches, large),
            Form::Crease { small } => self.crease(cutter, ends, patches, small),
        }
    }

    fn ball(&self, ends: &[(OpenEnd, bool)]) -> Result<Patch, GeneralError> {
        let r = self.radii[0];
        let origin = self.centre(r)?;
        // Poles and seam away from the corner.
        let out = self.out;
        let z = (out[0] - out[1]).normalize();
        let sum = out[0] + out[1] + out[2];
        let x = sum.reject_from_normalized(z).normalize();
        let y = z.cross(x);
        let outward = (self.normals[0] + self.normals[1] + self.normals[2]).normalize();
        Ok(Patch {
            surface: Surface::Sphere(Sphere {
                frame: Frame { origin, x, y, z },
                radius: r,
            }),
            at: origin + outward * (self.sign * r),
            outward,
            loops: vec![ends.iter().map(run).collect()],
        })
    }

    fn ring(
        &self,
        cutter: &mut Cutter,
        ends: &[(OpenEnd, bool)],
        patches: &mut [Patch],
        large: usize,
    ) -> Result<Patch, GeneralError> {
        let (one, two) = ((large + 1) % 3, (large + 2) % 3);
        let big = self.radii[large];
        let turn = Turn {
            axis: Line {
                origin: self.centre(big)?,
                dir: self.out[large],
            },
            from: self.normals[large] * self.sign,
            to: self.normals[two] * self.sign,
            face: self.vertex,
            down: self.normals[one] * self.sign,
            big,
            radii: [self.radii[one], self.radii[two]],
        };
        let [from, to] = [ends_of(&ends[one]), ends_of(&ends[two])];
        let (curve, range) = turn.row(0)?;
        let along = cutter.out.add_edge(curve, range, from[0], to[1], false);
        let along = CoEdge::rev(along);
        let face = ends[one].0.faces[sides(ends[one].1).1];
        let (curve, range) = turn.row(2)?;
        let over = CoEdge::fwd(cutter.draw(face, curve, range, from[1], to[0]));
        cutter.cut(over);
        run_on(cutter, patches, &ends[large], along, [to[1], from[0]])?;
        let surface = turn.surface()?;
        let at = turn.middle();
        Ok(Patch {
            surface,
            at: at.0,
            outward: at.1 * self.sign,
            loops: vec![vec![along, run(&ends[one]), over, run(&ends[two])]],
        })
    }

    fn crease(
        &self,
        cutter: &mut Cutter,
        ends: &[(OpenEnd, bool)],
        patches: &mut [Patch],
        small: usize,
    ) -> Result<Patch, GeneralError> {
        let (one, two) = ((small + 1) % 3, (small + 2) % 3);
        let (big, r) = (self.radii[one], self.radii[small]);
        let up = -self.out[small];
        let walls = [self.normals[small], self.normals[two]].map(|n| n * self.sign);
        let slide = Slide {
            centre: self.centre(big)?,
            up,
            walls,
            path: big - r,
            r,
        };
        let [start, tip] = [ends_of(&ends[small]), ends_of(&ends[one])];
        let tip = tip[1];
        if ends_of(&ends[two])[0] != tip {
            return Err(ODD);
        }
        let mut contact = |k: usize, from: VertexId| -> EdgeId {
            let (curve, range) = slide.contact(k);
            cutter.out.add_edge(curve, range, from, tip, false)
        };
        let (on_one, on_two) = (contact(0, start[1]), contact(1, start[0]));
        let first = CoEdge::fwd(on_one);
        let second = CoEdge::rev(on_two);
        run_on(cutter, patches, &ends[one], first, [start[1], tip])?;
        run_on(cutter, patches, &ends[two], second, [tip, start[0]])?;
        let (surface, at, outward) = slide.surface()?;
        Ok(Patch {
            surface,
            at,
            outward: outward * self.sign,
            loops: vec![vec![run(&ends[small]), first, second]],
        })
    }
}

/// Lets the fillet of `end` run on to the line `new`, run as the corner's
/// boundary from vertex `ways[0]` to `ways[1]`, in place of its end.
fn run_on(
    cutter: &mut Cutter,
    patches: &mut [Patch],
    end: &(OpenEnd, bool),
    new: CoEdge,
    ways: [VertexId; 2],
) -> Result<(), GeneralError> {
    let old = ends_of(end);
    let mut found = None;
    for lp in patches.iter_mut().flat_map(|p| &mut p.loops) {
        if let Some(k) = lp.iter().position(|ce| ce.edge == end.0.edge) {
            found = Some((lp, k));
        }
    }
    let (lp, k) = found.ok_or(ODD)?;
    let n = lp.len();
    // The fillet runs along its end the other way round.
    let rows = [lp[(k + 1) % n].edge, lp[(k + n - 1) % n].edge];
    for ((row, from), to) in rows.into_iter().zip(old).zip(ways) {
        if from != to && !cutter.lengthen(row, from, to) {
            return Err(ODD);
        }
    }
    lp[k] = CoEdge {
        edge: new.edge,
        reversed: !new.reversed,
    };
    Ok(())
}

/// The product of two polynomials in Bernstein form, the second one of points.
fn product(f: &[f64], g: &[DVec3]) -> Vec<DVec3> {
    let choose = |n: usize, k: usize| (0..k).fold(1.0, |a, i| a * (n - i) as f64 / (i + 1) as f64);
    let (m, n) = (f.len() - 1, g.len() - 1);
    let mut out = vec![DVec3::ZERO; m + n + 1];
    for (i, x) in f.iter().enumerate() {
        for (j, y) in g.iter().enumerate() {
            out[i + j] += *y * (x * choose(m, i) * choose(n, j) / choose(m + n, i + j));
        }
    }
    out
}

/// A ball that goes round a larger fillet, over the face between the others.
struct Turn {
    /// The axis of the larger fillet.
    axis: Line,
    /// From the axis to where the larger fillet begins and ends.
    from: DVec3,
    to: DVec3,
    /// A point of the face and the way from the ball to it.
    face: DVec3,
    down: DVec3,
    big: f64,
    /// The radius at the start and at the end.
    radii: [f64; 2],
}

/// Control points and weights along a turn.
type Controls = (Vec<DVec3>, Vec<f64>);

/// The degree, the knots and the three rows along a turn.
type Rows = (usize, Vec<f64>, [Controls; 3]);

impl Turn {
    /// The cosine of half the angle of the turn, and the point where the
    /// tangents at its ends meet, seen from the axis.
    fn middle_way(&self) -> (f64, DVec3) {
        let c = self.from.dot(self.to);
        ((0.5 * (1.0 + c)).sqrt(), (self.from + self.to) / (1.0 + c))
    }

    fn even(&self) -> bool {
        (self.radii[0] - self.radii[1]).abs() <= SAME
    }

    /// The axis stands square on the face.
    fn square(&self) -> bool {
        self.axis.dir.cross(self.down).length() <= SAME
    }

    /// The ball at the share `u` of the turn: its centre, the way from it to
    /// the larger fillet, and its radius, a smooth step without slope and bend
    /// at both ends.
    fn ball(&self, u: f64) -> (DVec3, DVec3, f64) {
        let (c, middle) = self.middle_way();
        let [f, g, h] = [(1.0 - u) * (1.0 - u), 2.0 * c * u * (1.0 - u), u * u];
        let e = (self.from * f + middle * g + self.to * h) / (f + g + h);
        let [a, b] = self.radii;
        let r = a + (b - a) * u.powi(3) * (10.0 - 15.0 * u + 6.0 * u * u);
        let aside = self.axis.origin + e * (self.big - r);
        let rise = (self.face - aside).dot(self.down) - r;
        let along = rise / self.axis.dir.dot(self.down);
        (aside + self.axis.dir * along, e, r)
    }

    /// The contact with the larger fillet (0), the corner the two tangents of
    /// the section make (1) and the contact with the face (2), with the weight
    /// of each.
    fn place(&self, k: usize, u: f64) -> (DVec3, f64) {
        let (centre, e, r) = self.ball(u);
        let c = e.dot(self.down);
        match k {
            0 => (centre + e * r, 1.0),
            1 => {
                let corner = (e + self.down) / (1.0 + c);
                (centre + corner * r, (0.5 * (1.0 + c)).sqrt())
            }
            _ => (centre + self.down * r, 1.0),
        }
    }

    /// The control points along the turn of the three rows of [`Turn::place`].
    fn rows(&self) -> Result<Rows, GeneralError> {
        if self.square() {
            return Ok((7, clamped(7), [0, 1, 2].map(|k| self.exact(k))));
        }
        POINTS.iter().find_map(|&n| self.fitted(n)).ok_or(ODD)
    }

    /// [`Turn::rows`] through `n + 1` places; `None` when they leave the ball.
    fn fitted(&self, n: usize) -> Option<Rows> {
        let at: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
        let fit = |f: &dyn Fn(f64) -> DVec3| {
            let points: Vec<DVec3> = at.iter().map(|&u| f(u)).collect();
            Bspline::interpolate_at(&points, &at, 5, false).ok()
        };
        let mut knots = Vec::new();
        let mut rows = Vec::new();
        for k in 0..3 {
            let points = fit(&|u| {
                let (p, w) = self.place(k, u);
                p * w
            })?;
            let weights = fit(&|u| DVec3::splat(self.place(k, u).1))?;
            for i in 0..n {
                let u = (i as f64 + 0.5) / n as f64;
                let there = points.eval(u) / weights.eval(u).x;
                if there.distance(self.place(k, u).0) > FIT {
                    return None;
                }
            }
            let w: Vec<f64> = weights.points().iter().map(|w| w.x).collect();
            let p = points.points().iter().zip(&w).map(|(p, w)| *p / *w);
            rows.push((p.collect(), w.clone()));
            knots = points.knots().to_vec();
        }
        Some((5, knots, rows.try_into().ok()?))
    }

    /// Row `k` where the axis stands square on the face: the angle is that of a
    /// rational arc and the radius a quintic of its parameter, so the row is
    /// one of degree seven.
    fn exact(&self, k: usize) -> Controls {
        let (c, middle) = self.middle_way();
        let around = [self.from, middle * c, self.to];
        let weight = [1.0, c, 1.0].map(DVec3::splat);
        let origin = self.axis.origin;
        let foot = origin + self.down * (self.face - origin).dot(self.down);
        let [a, b] = self.radii;
        let radius = [a, a, a, b, b, b];
        let out = radius.map(|r| if k == 2 { self.big - r } else { self.big });
        let up = radius.map(|r| if k == 0 { r } else { 0.0 });
        let w = product(&[1.0; 6], &weight);
        let e = product(&out, &around);
        let d = product(&up, &weight);
        let share = if k == 1 { FRAC_1_SQRT_2 } else { 1.0 };
        let points = (0..w.len())
            .map(|i| foot + (e[i] - self.down * d[i].x) / w[i].x)
            .collect();
        (points, w.iter().map(|w| w.x * share).collect())
    }

    /// The contact `k` of [`Turn::place`], from the first fillet to the
    /// second.
    fn row(&self, k: usize) -> Result<(Curve, [f64; 2]), GeneralError> {
        if self.even() && self.square() {
            let shrunk = if k == 2 { self.radii[0] } else { 0.0 };
            let radius = self.big - shrunk;
            let circle = Circle {
                center: self.place(k, 0.0).0 - self.from * radius,
                x: self.from,
                y: self.to.reject_from_normalized(self.from).normalize(),
                radius,
            };
            let angle = self.from.angle_between(self.to);
            return Ok((Curve::Circle(circle), [0.0, angle]));
        }
        let (degree, knots, rows) = self.rows()?;
        let (points, weights) = rows[k].clone();
        let curve = Bspline::new(degree, knots, points, Some(weights)).map_err(|_| ODD)?;
        Ok((Curve::Bspline(Arc::new(curve)), [0.0, 1.0]))
    }

    fn surface(&self) -> Result<Surface, GeneralError> {
        let r = self.radii[0];
        if self.even() && self.square() && self.big - r > r + tol::LINEAR {
            let (x, z) = (-(self.from + self.to).normalize(), self.down);
            let origin = self.ball(0.0).0 - self.from * (self.big - r);
            return Ok(Surface::Torus(Torus {
                frame: Frame {
                    origin,
                    x,
                    y: z.cross(x),
                    z,
                },
                major: self.big - r,
                minor: r,
            }));
        }
        let (degree, knots, rows) = self.rows()?;
        let n = rows[0].0.len();
        let of = |i: usize| [0, 1, 2].map(|k: usize| (rows[k].0[i], rows[k].1[i]));
        let (points, weights) = (0..n).flat_map(of).unzip();
        let knots = [knots, clamped(2)];
        BsplineSurface::new([degree, 2], knots, [n, 3], points, Some(weights))
            .map(|s| Surface::Bspline(Arc::new(s)))
            .map_err(|_| ODD)
    }

    /// A point well inside the surface, and the way from the ball's centre to
    /// it.
    fn middle(&self) -> (DVec3, DVec3) {
        let (centre, e, r) = self.ball(0.5);
        let way = (e + self.down).normalize();
        (centre + way * r, way)
    }
}

/// The knots of one piece of `degree`.
fn clamped(degree: usize) -> Vec<f64> {
    [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat()
}

/// A ball that rolls down the crease of two fillets of one larger radius.
struct Slide {
    /// The centre of the ball that would touch all three faces.
    centre: DVec3,
    /// From there to the face the two fillets share.
    up: DVec3,
    /// From there to the two other faces.
    walls: [DVec3; 2],
    /// The larger radius less the ball's own.
    path: f64,
    r: f64,
}

impl Slide {
    /// Where the ball's centre stands off the axes of both fillets when it
    /// begins, for each unit of `path`.
    fn out(&self) -> DVec3 {
        let [a, b] = self.walls;
        (a + b) / (1.0 + a.dot(b))
    }

    /// The contact with fillet `k`, from the beginning of the crease to its
    /// tip: a quarter of an ellipse.
    fn contact(&self, k: usize) -> (Curve, [f64; 2]) {
        let x = self.out() * self.path + self.walls[k] * self.r;
        let ellipse = Ellipse {
            center: self.centre,
            x: x.normalize(),
            y: self.up,
            a: x.length(),
            b: self.path + self.r,
        };
        (Curve::Ellipse(ellipse), [0.0, FRAC_PI_2])
    }

    /// The surface the ball leaves, a point of it and the way there from the
    /// ball's centre. It goes on past the crease all round, for at the tip the
    /// two contacts are one point.
    fn surface(&self) -> Result<(Surface, DVec3, DVec3), GeneralError> {
        let out = self.out();
        let far = out.length();
        let ahead = out / far;
        let across = (self.walls[0] - self.walls[1]).normalize();
        let half = 0.5 * self.walls[0].angle_between(self.walls[1]);
        let wide = half + BEYOND[1].min(0.5 * (FRAC_PI_2 - half));
        // The ball's centre, and the way it is pushed out, square to its path.
        let ball = |t: f64| {
            let (s, c) = t.sin_cos();
            let centre = self.centre + (self.up * s + out * c) * self.path;
            (centre, (self.up * (s * far) + ahead * c).normalize())
        };
        let row = |k: usize, t: f64| {
            let (c, g) = ball(t);
            c + match k {
                0 => (g * wide.cos() + across * wide.sin()) * self.r,
                1 => g * (self.r / wide.cos()),
                _ => (g * wide.cos() - across * wide.sin()) * self.r,
            }
        };
        let (a, b) = (-BEYOND[0], FRAC_PI_2 + BEYOND[0]);
        for n in POINTS {
            let at: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
            let fit = |k: usize| {
                let points: Vec<DVec3> = at.iter().map(|&t| row(k, t)).collect();
                Bspline::interpolate_at(&points, &at, 5, false).map_err(|_| ODD)
            };
            let rows = [fit(0)?, fit(1)?, fit(2)?];
            let off = at.windows(2).flat_map(|w| {
                let t = 0.5 * (w[0] + w[1]);
                let rows = &rows;
                (0..3).map(move |k| (k, t, rows[k].eval(t)))
            });
            if off
                .map(|(k, t, p)| p.distance(row(k, t)))
                .fold(0.0, f64::max)
                > FIT
            {
                continue;
            }
            let count = rows[0].points().len();
            let points = (0..count).flat_map(|i| [0, 1, 2].map(|k| rows[k].points()[i]));
            let weights = [1.0, wide.cos(), 1.0].repeat(count);
            let knots = [rows[0].knots().to_vec(), clamped(2)];
            let s = BsplineSurface::new([5, 2], knots, [count, 3], points.collect(), Some(weights))
                .map_err(|_| ODD)?;
            let t = 0.25 * FRAC_PI_2;
            let at = s.eval(DVec2::new(t, 0.5));
            return Ok((Surface::Bspline(Arc::new(s)), at, ball(t).1));
        }
        Err(ODD)
    }
}
