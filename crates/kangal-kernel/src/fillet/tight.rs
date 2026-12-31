// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillet over a flat face at corner rounds little wider than its ball, as
//! wide, or narrower (docs/design/fillet-corners.md §5).
//!
//! In a round no wider than twice the ball the centre comes nearer to the axis
//! than the radius: the surface is a part of a torus that as a whole runs
//! through itself. [`ring`] gives it as the sweep whose closed form is known
//! ([`crate::revolved_sweep`]), so that it is offset and intersected exactly.

use crate::brep::{EdgeId, Solid, VertexId};
use crate::bspline::Bspline;
use crate::curve::{Circle, Curve, Ellipse};
use crate::geom::Frame;
use crate::surface::{Sphere, Surface};
use crate::sweep::SweepSurface;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, TAU};
use std::sync::Arc;

/// How far a curve or surface through exact points may leave the exact one
/// between them (mm).
const FIT: f64 = 1e-8;

/// The quarter ring a ball of radius `r` runs through in a round about the axis
/// of `frame`, whose origin is at the height of its centre: from the wall at
/// the distance `at[0]` from the axis to the floor against `up`, met at the
/// distance `at[1]`. And whether its normal leaves the ball.
pub(super) fn ring(frame: &Frame, up: DVec3, at: [f64; 2], r: f64) -> Option<(Surface, bool)> {
    // A cubic through points of a circle is off by the fourth power of the
    // step over 384, times the radius.
    let step = (384.0 * FIT / at[0].max(1.0)).powf(0.25);
    let n = ((TAU / step).ceil() as usize).max(48);
    let turned = |k: usize| {
        let (s, c) = (TAU * k as f64 / n as f64).sin_cos();
        frame.x * c + frame.y * s
    };
    let sections: Vec<[DVec3; 3]> = (0..n)
        .map(|k| {
            let e = turned(k);
            let wall = frame.origin + e * at[0];
            [wall, wall - up * r, frame.origin + e * at[1] - up * r]
        })
        .collect();
    let params: Vec<f64> = (0..=n).map(|k| at[0] * TAU * k as f64 / n as f64).collect();
    let s = SweepSurface::interpolate(&params, &sections, &vec![FRAC_1_SQRT_2; n]).ok()?;
    s.revolved()?;
    let middle = DVec2::new(0.0, 0.5);
    let centre = frame.origin + frame.x * at[1];
    let outward = (s.eval(middle) - centre).dot(s.normal(middle)) > 0.0;
    Some((Surface::Sweep(Arc::new(s)), outward))
}

/// The ball about the origin of `frame` that touches a wall from the direction
/// `x` round to `span` towards `y` and the floor against `up`: its poles and its
/// seam are away from there.
pub(super) fn ball(frame: &Frame, up: DVec3, span: f64, r: f64) -> Surface {
    let (s, c) = (0.5 * span).sin_cos();
    let middle = frame.x * c + frame.y * s;
    let z = frame.y * c - frame.x * s;
    let x = (up - middle).normalize();
    Surface::Sphere(Sphere {
        frame: Frame {
            origin: frame.origin,
            x,
            y: z.cross(x),
            z,
        },
        radius: r,
    })
}

/// Where the fillets of two flat walls meet over a corner round narrower than
/// the ball.
#[derive(Clone, Debug)]
pub(super) struct RunOff {
    /// On the round, from the first wall up to the mitre and down again to the
    /// second wall.
    pub up: EdgeId,
    pub down: EdgeId,
    /// The mitre, from the round to the vertex `low` on the floor.
    pub mitre: EdgeId,
    pub low: VertexId,
}

/// The edges over the round `circle` of the rim of a flat face with normal
/// `up`: the walls beside it have the outward normals `walls`, and the ball of
/// radius `r` touches the edges of the round at the vertices `ends`.
pub(super) fn run_off(
    out: &mut Solid,
    circle: &Circle,
    up: DVec3,
    walls: [DVec3; 2],
    r: f64,
    ends: [VertexId; 2],
) -> Option<RunOff> {
    let [a, b] = walls;
    let radius = circle.radius;
    let half = 0.5 * a.angle_between(b);
    // From the axis to where the walls would meet, for each unit of radius.
    let to = (a + b) / (1.0 + a.dot(b));
    let corner = circle.center + to * radius;
    let sideways = (b - a * a.dot(b)).normalize();
    // The point of the round `angle` past the first wall, at the height where
    // the fillet of that wall is as deep.
    let deep = |angle: f64| 2.0 * radius * (0.5 * angle).sin().powi(2);
    let high = |angle: f64| {
        let root = (2.0 * radius).sqrt() * (0.5 * angle).sin();
        root * (2.0 * r - deep(angle)).sqrt() - r
    };
    let point = |from: DVec3, side: DVec3, angle: f64| {
        let (s, c) = angle.sin_cos();
        circle.center + (from * c + side * s) * radius + up * high(angle)
    };
    if !(half > 1e-6 && half < FRAC_PI_2 - 1e-6 && deep(half) < r) {
        return None;
    }
    let top = out.add_vertex(point(a, sideways, half));
    let low = out.add_vertex(corner - to * r);
    let mut rising = |f: &dyn Fn(f64) -> DVec3, ends: [VertexId; 2]| -> Option<EdgeId> {
        let (curve, range) = through(f, half)?;
        Some(out.add_edge(curve, range, ends[0], ends[1], false))
    };
    let other = (a - b * a.dot(b)).normalize();
    let up_edge = rising(&|t| point(a, sideways, t), [ends[0], top])?;
    let down = rising(&|t| point(b, other, half - t), [top, ends[1]])?;
    let arc = Curve::Ellipse(Ellipse {
        center: corner - (up + to) * r,
        x: to.normalize(),
        y: up,
        a: to.length() * r,
        b: r,
    });
    let from = (1.0 - deep(half) / r).acos();
    let mitre = out.add_edge(arc, [from, FRAC_PI_2], top, low, false);
    Some(RunOff {
        up: up_edge,
        down,
        mitre,
        low,
    })
}

/// The curve `f` on `[0, end]` through as many of its points as it takes.
fn through(f: &dyn Fn(f64) -> DVec3, end: f64) -> Option<(Curve, [f64; 2])> {
    let mut n = 24;
    while n <= 1536 {
        let params: Vec<f64> = (0..=n).map(|k| end * k as f64 / n as f64).collect();
        let points: Vec<DVec3> = params.iter().map(|&t| f(t)).collect();
        let curve = Bspline::interpolate_at(&points, &params, 5, false).ok()?;
        let off = params.windows(2).map(|w| {
            let t = 0.5 * (w[0] + w[1]);
            curve.eval(t).distance(f(t))
        });
        if off.fold(0.0, f64::max) <= FIT {
            return Some((Curve::Bspline(Arc::new(curve)), [0.0, end]));
        }
        n *= 2;
    }
    None
}
