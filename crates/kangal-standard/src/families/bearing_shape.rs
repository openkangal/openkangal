// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings and rolling elements of bearings. Bore, outside and width are
//! exact; the inside is drawn from proportions, without a cage. Balls and
//! rollers clear their raceways by a hair, so that no two parts touch.

use super::bearing_load::GROOVE;
use crate::family::Refusal;
use crate::shape::{Body, Outline};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;

/// The hair, over the diameter of the ball or roller.
const GAP: f64 = 0.01;

/// A ring of a ball bearing whose raceway opens to one side: `skin` is the
/// radius of its bore or outside, `floor` the radius the balls run on.
pub struct Race {
    pub skin: f64,
    pub width: f64,
    pub chamfer: f64,
    /// Radii of the shoulders at z = 0 and at the other end.
    pub shoulders: [f64; 2],
    /// Middle circle and diameter of the balls.
    pub circle: f64,
    pub ball: f64,
}

impl Race {
    pub fn body(&self, piece: u32) -> Result<Body, Refusal> {
        let radius = GROOVE * self.ball;
        // Inside or outside of the balls.
        let side = (0.5 * self.circle - self.skin).signum();
        // The groove's middle, so that its floor clears the ball.
        let middle = 0.5 * self.circle + side * (radius - 0.5 * self.ball * (1.0 + GAP));
        let [low, high] = self.shoulders;
        let z = 0.5 * self.width;
        let edge = |r: f64| (radius * radius - (middle - r).powi(2)).sqrt();
        let (c, s, w) = (self.chamfer, self.skin, self.width);
        let inner = side > 0.0;
        let outline = Outline::start(s, c)
            .line(s, w - c)
            .arc([s + side * c, w - c], !inner, s + side * c, w)
            .line(high, w)
            .line(high, z + edge(high))
            .arc([middle, z], inner, low, z - edge(low))
            .line(low, 0.0)
            .line(s + side * c, 0.0)
            .arc([s + side * c, c], !inner, s, c);
        Body::turned(piece, outline)
    }
}

/// The half plane through the axis at the angle `a`, from `origin` on the
/// circle, its y turned from Z outwards by `tilt`.
fn half_plane(a: f64, radius: f64, z: f64, tilt: f64) -> Plane {
    let out = DVec3::new(a.cos(), a.sin(), 0.0);
    let (sin, cos) = tilt.sin_cos();
    Plane {
        origin: out * radius + DVec3::Z * z,
        x: out * cos - DVec3::Z * sin,
        y: out * sin + DVec3::Z * cos,
    }
}

/// `count` balls around the axis.
pub fn balls(
    piece: u32,
    count: usize,
    circle: f64,
    z: f64,
    ball: f64,
) -> Result<Vec<Body>, Refusal> {
    let r = 0.5 * ball;
    let half = Outline::start(0.0, -r)
        .arc([0.0, 0.0], true, 0.0, r)
        .region();
    around(count, |a| {
        Body::revolved(piece, half.clone(), half_plane(a, 0.5 * circle, z, 0.0))
    })
}

/// `count` rollers around the axis, their middles at (circle/2, z), their
/// axes leaning outwards by `tilt`; `radii` at the lower and the upper end.
pub struct Rollers {
    pub count: usize,
    pub circle: f64,
    pub z: f64,
    pub tilt: f64,
    pub length: f64,
    pub radii: [f64; 2],
}

impl Rollers {
    pub fn bodies(&self, piece: u32) -> Result<Vec<Body>, Refusal> {
        let (h, [low, high]) = (0.5 * self.length, self.radii);
        let half = Outline::polygon(&[[0.0, -h], [low, -h], [high, h], [0.0, h]]).region();
        around(self.count, |a| {
            let plane = half_plane(a, 0.5 * self.circle, self.z, self.tilt);
            Body::revolved(piece, half.clone(), plane)
        })
    }
}

fn around(count: usize, one: impl Fn(f64) -> Result<Body, Refusal>) -> Result<Vec<Body>, Refusal> {
    let step = TAU / count as f64;
    (0..count).map(|k| one(step * k as f64)).collect()
}

/// How many rolling elements go on a circle with `room` diameters each.
pub fn count_around(circle: f64, element: f64, room: f64) -> usize {
    (TAU * 0.5 * circle / (room * element)).floor() as usize
}

/// The raceways and rollers of a tapered roller bearing; the cup rests on
/// z = 0, all cones have their tip on the axis below.
pub struct Tapered {
    pub d: f64,
    pub outside: f64,
    /// Overall width, of the cone, of the cup.
    pub t: f64,
    pub b: f64,
    pub c: f64,
    /// Contact angle, radians.
    pub angle: f64,
}

impl Tapered {
    pub fn body(&self) -> Result<Body, Refusal> {
        let circle = 0.5 * (self.d + self.outside);
        let roller = 0.25 * (self.outside - self.d);
        // Half the angle of a roller, whose tip is that of the raceways.
        let half = (roller / circle * self.angle.sin()).atan();
        let tilt = self.angle - half;
        let length = 0.72 * self.c.min(self.b);
        let z = 0.5 * self.c + 0.35 * (self.t - self.c);
        let mean = 0.5 * roller;
        let grow = 0.5 * length * half.tan();
        let rollers = Rollers {
            count: count_around(circle, roller, 1.2),
            circle,
            z,
            tilt,
            length,
            radii: [mean - grow, mean + grow],
        };
        let mut parts = vec![self.cone(0, &rollers)?, self.cup(1, &rollers)?];
        parts.extend(rollers.bodies(2)?);
        Ok(Body::beside(&parts))
    }

    /// A point beside a roller: `along` its axis from its middle, `out` of
    /// it (negative: towards the bearing's axis).
    fn beside(rollers: &Rollers, along: f64, out: f64) -> [f64; 2] {
        let axis = DVec2::from_angle(rollers.tilt);
        let at = DVec2::new(0.5 * rollers.circle, rollers.z)
            + DVec2::new(axis.y, axis.x) * along
            + DVec2::new(axis.x, -axis.y) * out;
        at.to_array()
    }

    fn cup(&self, piece: u32, rollers: &Rollers) -> Result<Body, Refusal> {
        let hair = GAP * 2.0 * rollers.radii[1];
        let h = 0.5 * rollers.length;
        let a = Tapered::beside(rollers, -h, rollers.radii[0] + hair);
        let b = Tapered::beside(rollers, h, rollers.radii[1] + hair);
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        let race = |z: f64| a[0] + slope * (z - a[1]);
        let out = 0.5 * self.outside;
        let cut = 0.05 * self.c;
        let outline = Outline::polygon(&[
            [race(0.0), 0.0],
            [out - cut, 0.0],
            [out, cut],
            [out, self.c],
            [race(self.c), self.c],
        ]);
        Body::turned(piece, outline)
    }

    fn cone(&self, piece: u32, rollers: &Rollers) -> Result<Body, Refusal> {
        let [low, high] = rollers.radii;
        let hair = GAP * 2.0 * high;
        let h = 0.5 * rollers.length + hair;
        let from = self.t - self.b;
        // The rib that guides the thick ends, and the low one below.
        let rib = Tapered::beside(rollers, h, -0.45 * high);
        let stop = Tapered::beside(rollers, -h, -0.7 * low);
        let bore = 0.5 * self.d;
        let cut = 0.05 * self.b;
        let mut points = vec![[bore, from + cut], [bore + cut, from]];
        if stop[1] > from {
            points.push([stop[0], from]);
            points.push(stop);
        }
        points.push(Tapered::beside(rollers, -h, -low - hair));
        points.push(Tapered::beside(rollers, h, -high - hair));
        points.push(rib);
        points.extend([[rib[0], self.t], [bore + cut, self.t], [bore, self.t - cut]]);
        Body::turned(piece, Outline::polygon(&points))
    }
}
