// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints on curves (docs/design/kinematics.md "Joints on curves"): a point of
//! one body on a curve of another, and two curves of one plane that touch and
//! roll on each other.
//!
//! The place on a curve is counted by its length. It is no unknown of the
//! system: it follows from the poses, as the nearest place to the one it had
//! last. At that place the distance does not change with it, so the equations
//! have the derivatives of those with the tangent there.

use crate::rigid::{across, add, cross, dot, scale, sub, unit, At, Pose, Rigid, V3};
use crate::rigid_rates::Rate;
use std::fmt::Debug;
use std::sync::Arc;

/// A place on a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub point: V3,
    /// The unit tangent, the way the length grows.
    pub tangent: V3,
    /// How the tangent changes with the length.
    pub bend: V3,
}

/// A smooth curve in the coordinates of its body, by its length. Of a closed
/// one any length is a place; an open one goes on straight past its ends.
pub trait Track: Debug + Send + Sync {
    fn at(&self, s: f64) -> Spot;
    fn length(&self) -> f64;
    fn closed(&self) -> bool;
}

/// Newton steps at most, and the share of the curve one may go.
const ROUNDS: usize = 60;
const STRIDE: f64 = 0.1;
/// Places a curve is looked at to begin with.
const LOOKS: usize = 256;
/// Tangents that lean to each other by less may touch near there.
const LEANS: f64 = 0.05;

/// The place of `track` where the way to `q` (in its body) is square to it,
/// from `near` on.
fn foot(track: &dyn Track, q: V3, near: f64) -> f64 {
    let long = track.length();
    let mut s = near;
    for _ in 0..ROUNDS {
        let here = track.at(s);
        let d = sub(here.point, q);
        // Beyond the middle of its bend the slope is no guide.
        let slope = (1.0 + dot(d, here.bend)).max(0.2);
        let step = (-dot(d, here.tangent) / slope).clamp(-STRIDE * long, STRIDE * long);
        s += step;
        if step.abs() <= 1e-12 * long.max(1.0) {
            break;
        }
    }
    s
}

/// The places looked at of `track`.
fn looks(track: &dyn Track) -> impl Iterator<Item = f64> + '_ {
    (0..=LOOKS).map(move |k| track.length() * k as f64 / LOOKS as f64)
}

/// A point of one body on the curve of another.
#[derive(Clone, Debug)]
pub struct OnTrack {
    pub a: At,
    /// The body of the curve.
    pub b: usize,
    pub track: Arc<dyn Track>,
    /// The length it had last.
    pub near: f64,
}

impl OnTrack {
    /// From the nearest place of the whole curve.
    pub fn new(a: At, b: usize, track: Arc<dyn Track>, poses: &[Pose]) -> OnTrack {
        let q = poses[b].local(poses[a.0].point(a.1));
        let off = |s: &f64| {
            let d = sub(track.at(*s).point, q);
            dot(d, d)
        };
        let near = looks(&*track).min_by(|x, y| off(x).total_cmp(&off(y)));
        let near = near.unwrap_or(0.0);
        OnTrack { a, b, track, near }
    }

    /// The length of the curve up to the point; past an open end more or less.
    pub fn value(&self, poses: &[Pose]) -> f64 {
        let q = poses[self.b].local(poses[self.a.0].point(self.a.1));
        foot(&*self.track, q, self.near)
    }

    /// How fast that changes while the bodies move at `rates`.
    pub fn rate(&self, poses: &[Pose], rates: &[Rate]) -> f64 {
        let (_, tangent) = self.line(poses);
        let point = poses[self.a.0].point(self.a.1);
        let of = |body: usize| rates[body].at(sub(point, poses[body].t));
        dot(tangent, sub(of(self.a.0), of(self.b)))
    }

    /// The tangent at the point's place: a point of it and its direction.
    pub(crate) fn line(&self, poses: &[Pose]) -> (V3, V3) {
        self.line_at(poses, self.value(poses))
    }

    /// The same at length `s`.
    pub(crate) fn line_at(&self, poses: &[Pose], s: f64) -> (V3, V3) {
        let (at, pose) = (self.track.at(s), &poses[self.b]);
        (pose.point(at.point), pose.direction(at.tangent))
    }
}

/// Two curves in one plane that touch.
#[derive(Clone, Debug)]
pub struct Touching {
    /// The bodies of the curves.
    pub bodies: [usize; 2],
    pub tracks: [Arc<dyn Track>; 2],
    /// The normal of the plane, in the second body.
    pub normal: V3,
    /// The lengths up to the contact they had last.
    pub near: [f64; 2],
}

/// Where two curves touch, in space.
pub(crate) struct Contact {
    pub at: [f64; 2],
    /// From the second curve to the first.
    pub apart: V3,
    pub tangent: V3,
    /// Across the second curve in the plane.
    pub normal: V3,
    /// 1 when both lengths grow the same way, else -1.
    pub sense: f64,
}

impl Touching {
    /// From the places nearest to each other of all that run alike there.
    /// `None`: two straight curves, or none that run alike.
    pub fn new(
        bodies: [usize; 2],
        tracks: [Arc<dyn Track>; 2],
        normal: V3,
        poses: &[Pose],
    ) -> Option<Touching> {
        let spots = [0, 1].map(|i| {
            let pose = &poses[bodies[i]];
            let spot = |s: f64| {
                let at = tracks[i].at(s);
                (s, pose.point(at.point), pose.direction(at.tangent))
            };
            looks(&*tracks[i]).map(spot).collect::<Vec<_>>()
        });
        let z = unit(poses[bodies[1]].direction(normal));
        let mut best: Option<(f64, [f64; 2])> = None;
        for (u, p, t) in &spots[0] {
            for (v, q, w) in &spots[1] {
                if dot(cross(*t, *w), z).abs() > LEANS {
                    continue;
                }
                let d = sub(*p, *q);
                let d = sub(d, scale(z, dot(d, z)));
                let far = dot(d, d);
                if best.is_none_or(|(least, _)| far < least) {
                    best = Some((far, [*u, *v]));
                }
            }
        }
        let out = Touching {
            bodies,
            tracks,
            normal,
            near: best?.1,
        };
        out.contact(poses).is_some().then_some(out)
    }

    /// The contact from the last one on: the tangents run alike and the way
    /// between the two places is square to them. `None`: it is lost.
    pub(crate) fn contact(&self, poses: &[Pose]) -> Option<Contact> {
        let [pa, pb] = self.bodies.map(|b| &poses[b]);
        let z = unit(pb.direction(self.normal));
        let long = self.tracks.each_ref().map(|t| t.length());
        let [mut u, mut v] = self.near;
        for _ in 0..ROUNDS {
            let (a, b) = (self.tracks[0].at(u), self.tracks[1].at(v));
            let (t1, k1) = (pa.direction(a.tangent), pa.direction(a.bend));
            let (t2, k2) = (pb.direction(b.tangent), pb.direction(b.bend));
            let d = sub(pa.point(a.point), pb.point(b.point));
            let f = [dot(cross(t1, t2), z), dot(d, t2)];
            // How both change with u and with v.
            let m = [
                [dot(cross(k1, t2), z), dot(cross(t1, k2), z)],
                [dot(t1, t2), dot(d, k2) - 1.0],
            ];
            let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
            // Bent alike they touch everywhere, or nowhere.
            if !(det.abs() > 1e-9 / long[0].max(long[1])) {
                return None;
            }
            let du = (m[0][1] * f[1] - m[1][1] * f[0]) / det;
            let dv = (m[1][0] * f[0] - m[0][0] * f[1]) / det;
            // Both cut by the same share: the step keeps its direction.
            let over = (du.abs() / (STRIDE * long[0])).max(dv.abs() / (STRIDE * long[1]));
            let cut = if over > 1.0 { 1.0 / over } else { 1.0 };
            u += cut * du;
            v += cut * dv;
            if du.abs().max(dv.abs()) <= 1e-12 * long[0].max(long[1]).max(1.0) {
                let sense = if dot(t1, t2) < 0.0 { -1.0 } else { 1.0 };
                return Some(Contact {
                    at: [u, v],
                    apart: d,
                    tangent: t2,
                    normal: unit(cross(z, t2)),
                    sense,
                });
            }
        }
        None
    }

    /// How far the curves are apart across them.
    pub(crate) fn gap(&self, poses: &[Pose]) -> f64 {
        let c = self.contact(poses);
        c.map_or(f64::NAN, |c| dot(c.apart, c.normal))
    }

    /// The way the first contact made less that of the second: rolling
    /// without slip it stays the same.
    pub fn rolled(&self, poses: &[Pose]) -> f64 {
        let c = self.contact(poses);
        c.map_or(f64::NAN, |c| c.at[0] - c.sense * c.at[1])
    }

    /// The least length left before the end of an open curve, less than nought
    /// past one.
    pub fn room(&self, poses: &[Pose]) -> f64 {
        let Some(c) = self.contact(poses) else {
            return f64::INFINITY;
        };
        let left = |i: usize| match self.tracks[i].closed() {
            true => f64::INFINITY,
            false => c.at[i].min(self.tracks[i].length() - c.at[i]),
        };
        left(0).min(left(1))
    }
}

/// What a system knows of its curves; relations have the number of theirs.
#[derive(Clone, Debug, Default)]
pub struct Curves {
    pub on: Vec<OnTrack>,
    pub touching: Vec<Touching>,
}

/// One equation's derivative: for a body, with its translation and turn.
type Row = Vec<(usize, V3, V3)>;

/// The row of `e . (point of a - q)`, where `e` and `q` go with body `b`.
fn row(poses: &[Pose], (a, point): (usize, V3), (b, q): (usize, V3), e: V3) -> Row {
    let (ra, rb) = (sub(point, poses[a].t), sub(q, poses[b].t));
    let turn = add(cross(e, rb), cross(e, sub(point, q)));
    vec![(a, e, cross(ra, e)), (b, scale(e, -1.0), turn)]
}

/// A relation on a curve, with its number in [`Curves`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curved {
    /// The point of `Curves::on` lies on its curve (2 equations).
    On(usize),
    /// It is at this length (1 equation).
    At(usize, f64),
    /// The curves of `Curves::touching` touch (1 equation).
    Touch(usize),
    /// They roll without slip: [`Touching::rolled`] stays at this (1 equation).
    Roll(usize, f64),
}

impl Curved {
    pub(crate) fn count(self) -> usize {
        match self {
            Curved::On(_) => 2,
            _ => 1,
        }
    }

    /// The directions across the curve the first kind is measured along.
    pub(crate) fn basis(self, c: &Curves, poses: &[Pose]) -> Option<(V3, V3)> {
        match self {
            Curved::On(i) => Some(across(c.on[i].line(poses).1)),
            _ => None,
        }
    }

    pub(crate) fn residuals(
        self,
        c: &Curves,
        poses: &[Pose],
        basis: Option<(V3, V3)>,
        push: &mut dyn FnMut(f64),
    ) {
        match self {
            Curved::On(i) => {
                let on = &c.on[i];
                let (e1, e2) = basis.expect("a basis");
                let d = sub(poses[on.a.0].point(on.a.1), on.line(poses).0);
                push(dot(e1, d));
                push(dot(e2, d));
            }
            Curved::At(i, s) => {
                let on = &c.on[i];
                let (q, t) = on.line_at(poses, s);
                push(dot(t, sub(poses[on.a.0].point(on.a.1), q)));
            }
            Curved::Touch(i) => push(c.touching[i].gap(poses)),
            Curved::Roll(i, v) => push(c.touching[i].rolled(poses) - v),
        }
    }

    pub(crate) fn rows(
        self,
        c: &Curves,
        poses: &[Pose],
        basis: Option<(V3, V3)>,
        out: &mut Vec<Row>,
    ) {
        match self {
            Curved::On(i) => {
                let on = &c.on[i];
                let (e1, e2) = basis.expect("a basis");
                let (point, q) = (poses[on.a.0].point(on.a.1), on.line(poses).0);
                out.extend([e1, e2].map(|e| row(poses, (on.a.0, point), (on.b, q), e)));
            }
            Curved::At(i, s) => {
                let on = &c.on[i];
                let (q, t) = on.line_at(poses, s);
                let point = poses[on.a.0].point(on.a.1);
                out.push(row(poses, (on.a.0, point), (on.b, q), t));
            }
            Curved::Touch(i) | Curved::Roll(i, _) => {
                let k = &c.touching[i];
                let [a, b] = k.bodies;
                let Some(at) = k.contact(poses) else {
                    out.push(Row::new());
                    return;
                };
                let q = poses[b].point(k.tracks[1].at(at.at[1]).point);
                // Where the curves touch, rolling is that the two bodies do not
                // move along them against each other.
                let e = match self {
                    Curved::Roll(..) => scale(at.tangent, -at.sense),
                    _ => at.normal,
                };
                out.push(row(poses, (a, add(q, at.apart)), (b, q), e));
            }
        }
    }
}

impl Rigid {
    /// The place on each curve becomes the one it is looked for from.
    pub(crate) fn remember_curves(&mut self, poses: &[Pose]) {
        for on in &mut self.curves.on {
            on.near = on.value(poses);
        }
        for t in &mut self.curves.touching {
            if let Some(c) = t.contact(poses) {
                t.near = c.at;
            }
        }
    }
}

#[cfg(test)]
#[path = "track_tests.rs"]
mod tests;
