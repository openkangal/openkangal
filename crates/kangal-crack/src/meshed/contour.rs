// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a flat crack (docs/design/cracks.md, "In the mesh"): a
//! closed line of short pieces in its plane. What of it lies outside the part
//! does no harm, so a crack at a face is an ellipse around a point of it.
//! One that has turned out of its plane has a [`Fold`] beside it, and is no
//! longer the plane of its first outline.

use super::fold::{vertices, Fold, Look, Vertex};
use crate::error::CrackError;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Pieces of an ellipse.
const PIECES: usize = 360;
/// Pieces of an outline that has grown, at least.
const FINE: usize = 240;
/// Pieces that meet at a larger angle than this, radians, make a corner.
const CORNER: f64 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
    normal: DVec3,
    /// To the left the crack.
    points: Vec<DVec2>,
    /// The way along the line at which each piece starts, and its end.
    starts: Vec<f64>,
    /// The way out at both ends of each piece.
    outs: Vec<[DVec2; 2]>,
    /// One over the radius at each point, above zero for a round crack.
    bends: Vec<f64>,
    /// What it is now, once it has turned out of its plane.
    fold: Option<Arc<Fold>>,
}

/// The place of the outline next to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    /// How far the point is beyond the outline in its plane; below zero
    /// inside the crack.
    pub beyond: f64,
    /// The way along the outline.
    pub along: f64,
}

/// To the right of `v`.
fn right(v: DVec2) -> DVec2 {
    DVec2::new(v.y, -v.x)
}

impl Contour {
    /// `x` and `y` are square to each other; the points go around once,
    /// either way.
    pub fn new(
        origin: DVec3,
        x: DVec3,
        y: DVec3,
        mut points: Vec<DVec2>,
    ) -> Result<Contour, CrackError> {
        const BAD: CrackError = CrackError::Input("the outline of the crack");
        let square = x.is_normalized() && y.is_normalized() && x.dot(y).abs() < 1e-9;
        let known = origin.is_finite() && points.iter().all(|p| p.is_finite());
        if !square || !known || points.len() < 3 {
            return Err(BAD);
        }
        let turn = |p: &[DVec2]| -> f64 {
            let next = p.iter().cycle().skip(1);
            p.iter().zip(next).map(|(a, b)| a.perp_dot(*b)).sum()
        };
        if turn(&points) < 0.0 {
            points.reverse();
        }
        let count = points.len();
        let way = |i: usize| points[(i + 1) % count] - points[i % count];
        let mut starts = vec![0.0];
        for i in 0..count {
            let long = way(i).length();
            if long <= 0.0 {
                return Err(BAD);
            }
            starts.push(starts[i] + long);
        }
        // What is between piece i - 1 and piece i.
        let angle = |i: usize| way(i + count - 1).angle_to(way(i));
        let out = |i: usize, vertex: usize| {
            let own = way(i).normalize();
            if angle(vertex).abs() > CORNER {
                return right(own);
            }
            let other = if vertex == i { i + count - 1 } else { i + 1 };
            right((own + way(other).normalize()).normalize())
        };
        let bend = |i: usize| {
            let a = angle(i);
            let long = 0.5 * (way(i + count - 1).length() + way(i).length());
            if a.abs() > CORNER {
                0.0
            } else {
                a / long
            }
        };
        let outs = (0..count).map(|i| [out(i, i), out(i, i + 1)]).collect();
        let bends = (0..count).map(bend).collect();
        Ok(Contour {
            origin,
            x,
            y,
            normal: x.cross(y),
            points,
            starts,
            outs,
            bends,
            fold: None,
        })
    }

    /// An ellipse around `origin` with these halves of its axes.
    pub fn ellipse(origin: DVec3, x: DVec3, y: DVec3, half: DVec2) -> Result<Contour, CrackError> {
        let at = |i: usize| half * DVec2::from_angle(TAU * i as f64 / PIECES as f64);
        Contour::new(origin, x, y, (0..PIECES).map(at).collect())
    }

    pub fn rectangle(
        origin: DVec3,
        x: DVec3,
        y: DVec3,
        [from, to]: [DVec2; 2],
    ) -> Result<Contour, CrackError> {
        let points = vec![from, DVec2::new(to.x, from.y), to, DVec2::new(from.x, to.y)];
        Contour::new(origin, x, y, points)
    }

    pub(super) fn fold(&self) -> Option<&Fold> {
        self.fold.as_deref()
    }

    /// Has it left the plane it began in?
    pub fn is_folded(&self) -> bool {
        self.fold.is_some()
    }

    /// Square to the plane it began in.
    pub fn normal(&self) -> DVec3 {
        self.normal
    }

    /// All the way around.
    pub(crate) fn length(&self) -> f64 {
        let starts = self.starts();
        starts[starts.len() - 1]
    }

    fn starts(&self) -> &[f64] {
        self.fold().map_or(&self.starts, |f| f.starts())
    }

    /// Where `p` is, seen from the crack.
    pub(crate) fn look(&self, p: DVec3) -> Look {
        if let Some(f) = self.fold() {
            return f.look(p);
        }
        let near = self.near(p);
        Look {
            height: (p - self.origin).dot(self.normal),
            beyond: near.beyond,
            along: near.along,
            normal: self.normal,
        }
    }

    /// Square to the crack at the front.
    pub(crate) fn normal_along(&self, along: f64) -> DVec3 {
        let (i, t) = self.piece(along);
        self.fold().map_or(self.normal, |f| f.axes(i, t)[1])
    }

    pub(crate) fn height(&self, p: DVec3) -> f64 {
        match self.fold() {
            Some(f) => f.look(p).height,
            None => (p - self.origin).dot(self.normal),
        }
    }

    /// The place of `p` in the plane it began in, along its two axes.
    pub fn flat(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.x), d.dot(self.y))
    }

    pub fn near(&self, p: DVec3) -> Near {
        if let Some(f) = self.fold() {
            let look = f.look(p);
            return Near {
                beyond: look.beyond,
                along: look.along,
            };
        }
        let p = self.flat(p);
        let count = self.points.len();
        let mut least = (f64::INFINITY, 0.0);
        let mut inside = false;
        for i in 0..count {
            let (a, b) = (self.points[i], self.points[(i + 1) % count]);
            let way = b - a;
            let t = ((p - a).dot(way) / way.length_squared()).clamp(0.0, 1.0);
            let far = p.distance_squared(a + t * way);
            if far < least.0 {
                let long = self.starts[i + 1] - self.starts[i];
                least = (far, self.starts[i] + t * long);
            }
            // Pieces crossed on the way out along x.
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * way.x / way.y {
                inside = !inside;
            }
        }
        let far = least.0.sqrt();
        Near {
            beyond: if inside { -far } else { far },
            along: least.1,
        }
    }

    /// How far `p` is from the front, or from where it would go on.
    pub(crate) fn distance(&self, p: DVec3) -> f64 {
        let look = self.look(p);
        look.height.hypot(look.beyond)
    }

    /// The piece at `along`, and the part of it that is behind.
    fn piece(&self, along: f64) -> (usize, f64) {
        let along = along.rem_euclid(self.length());
        let starts = self.starts();
        let i = starts.partition_point(|s| *s <= along);
        let i = i.clamp(1, starts.len() - 1) - 1;
        let long = starts[i + 1] - starts[i];
        match long > 0.0 {
            true => (i, (along - starts[i]) / long),
            false => (i, 0.0),
        }
    }

    /// Away from the crack in its plane, square to the front.
    pub(crate) fn out(&self, along: f64) -> DVec3 {
        let (i, t) = self.piece(along);
        if let Some(f) = self.fold() {
            return f.axes(i, t)[0];
        }
        let [a, b] = self.outs[i];
        let out = a.lerp(b, t).normalize();
        out.x * self.x + out.y * self.y
    }

    /// One over the radius of the front.
    pub(crate) fn bend(&self, along: f64) -> f64 {
        let (i, t) = self.piece(along);
        if let Some(f) = self.fold() {
            let [a, b] = [f.bend(i), f.bend(i + 1)];
            return a + t * (b - a);
        }
        let next = self.bends[(i + 1) % self.bends.len()];
        self.bends[i] + t * (next - self.bends[i])
    }

    /// The shorter way from `from` to `to` along the outline, with its sign.
    pub(crate) fn way(&self, from: f64, to: f64) -> f64 {
        let whole = self.length();
        (to - from + 0.5 * whole).rem_euclid(whole) - 0.5 * whole
    }

    /// The value at `at` between those at the places `along` of the outline.
    fn between(&self, along: &[f64], values: &[f64], at: f64) -> f64 {
        // The nearest known places on both sides.
        let (mut before, mut after) = ((f64::INFINITY, 0.0), (f64::INFINITY, 0.0));
        for (place, value) in along.iter().zip(values) {
            let ahead = (place - at).rem_euclid(self.length());
            let behind = (at - place).rem_euclid(self.length());
            if ahead < after.0 {
                after = (ahead, *value);
            }
            if behind < before.0 {
                before = (behind, *value);
            }
        }
        let whole = before.0 + after.0;
        match whole > 0.0 {
            true => (before.1 * after.0 + after.1 * before.0) / whole,
            false => before.1,
        }
    }

    /// The points of the outline with what is between them, so that no piece
    /// is long, and where each is along it.
    fn pieces(&self) -> Vec<(f64, Vertex)> {
        let own: Vec<Vertex> = match self.fold() {
            Some(f) => f.front().to_vec(),
            None => {
                let count = self.points.len();
                let square = |i: usize| {
                    let way = self.points[(i + 1) % count] - self.points[i];
                    right(way.normalize())
                };
                let of = |i: usize| {
                    let (own, last) = (square(i), square((i + count - 1) % count));
                    // At a corner both sides move out.
                    let out = (own + last) / (1.0 + own.dot(last)).max(0.5);
                    let p = self.points[i];
                    Vertex {
                        at: self.origin + p.x * self.x + p.y * self.y,
                        out: out.x * self.x + out.y * self.y,
                        normal: self.normal,
                    }
                };
                (0..count).map(of).collect()
            }
        };
        let piece = self.length() / FINE as f64;
        let mut out = Vec::new();
        for (i, a) in own.iter().enumerate() {
            let b = own[(i + 1) % own.len()];
            let [start, end] = [self.starts()[i], self.starts()[i + 1]];
            let parts = ((end - start) / piece).ceil().max(1.0) as usize;
            for k in 0..parts {
                let t = k as f64 / parts as f64;
                let along = start + t * (end - start);
                let vertex = match k {
                    0 => *a,
                    _ => Vertex {
                        at: a.at.lerp(b.at, t),
                        out: self.out(along),
                        normal: self.normal_along(along),
                    },
                };
                out.push((along, vertex));
            }
        }
        out
    }

    /// The crack after its front moved by `far` at the places `along`, each
    /// turned by its angle in `turns`, radians, out of the crack towards its
    /// normal; evenly between them.
    pub(crate) fn turned(
        &self,
        along: &[f64],
        far: &[f64],
        turns: &[f64],
    ) -> Result<Contour, CrackError> {
        let (at, front): (Vec<f64>, Vec<Vertex>) = self.pieces().into_iter().unzip();
        let most = far.iter().copied().fold(0.0, kangal_field::larger);
        let mut places = Vec::with_capacity(front.len());
        let mut ways = Vec::with_capacity(front.len());
        for (at, v) in at.iter().zip(&front) {
            let far = self.between(along, far, *at);
            // What stays where it is has not turned.
            let turn = match far > 1e-3 * most {
                true => self.between(along, turns, *at),
                false => 0.0,
            };
            let way = turn.cos() * v.out + turn.sin() * v.normal;
            places.push(v.at + far * way);
            ways.push(way);
        }
        if !places.iter().all(|p| p.is_finite()) {
            return Err(CrackError::NoNumber);
        }
        let new = vertices(&places, &ways);
        Ok(Contour {
            fold: Some(Arc::new(Fold::on(self, &front, new))),
            ..self.clone()
        })
    }

    /// The outline after it moved outwards by `far` at the places `along` of
    /// it, evenly between them.
    pub(crate) fn grown(&self, along: &[f64], far: &[f64]) -> Result<Contour, CrackError> {
        if self.fold.is_some() {
            return self.turned(along, far, &vec![0.0; far.len()]);
        }
        let moves = |at: f64| self.between(along, far, at);
        let piece = self.length() / FINE as f64;
        let count = self.points.len();
        let mut points = Vec::new();
        for i in 0..count {
            let a = self.points[i];
            let way = self.points[(i + 1) % count] - a;
            let last = a - self.points[(i + count - 1) % count];
            let square = right(way.normalize());
            let turned = right(last.normalize());
            let parts = (way.length() / piece).ceil().max(1.0) as usize;
            for k in 0..parts {
                let t = k as f64 / parts as f64;
                // At a corner both sides move out.
                let out = match k {
                    0 => (square + turned) / (1.0 + square.dot(turned)).max(0.5),
                    _ => square,
                };
                let at = self.starts[i] + t * way.length();
                points.push(a + t * way + moves(at) * out);
            }
        }
        Contour::new(self.origin, self.x, self.y, points)
    }
}
