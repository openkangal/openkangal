// SPDX-License-Identifier: AGPL-3.0-or-later
//! What particles do to a wall: the push and the rubbing on every triangle,
//! gathered over a time, in the directions of the wall as designed.

use super::{Pose, Wall};
use glam::DVec3;

/// What one triangle got.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriangleScore {
    /// N, the mean over the time.
    pub force: DVec3,
    /// Pa, square to the wall, whichever side it comes from.
    pub pressure: f64,
    /// Pa·m: the pressure times the way rubbed along under it, all together.
    pub rubbed: f64,
}

/// What a wall got, and over which time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scores {
    /// s.
    pub from: f64,
    pub to: f64,
    /// By the triangles of the wall.
    pub triangles: Vec<TriangleScore>,
}

/// What a single push does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub wall: u16,
    pub triangle: u32,
    /// Where, and the force on the wall there, in space.
    pub at: DVec3,
    pub force: DVec3,
    /// How hard it presses, N.
    pub press: f64,
    /// How fast it rubs along, m/s; 0 while it holds.
    pub rubs: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    push: DVec3,
    press: f64,
    rubbed: f64,
}

/// Adds up the hits on one wall.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tally {
    from: f64,
    time: f64,
    sums: Vec<Sum>,
    /// Of all triangles, in space, about the point `about`: N·s and N·m·s.
    pub push: DVec3,
    pub twist: DVec3,
}

impl Tally {
    pub fn new(wall: &Wall, from: f64) -> Tally {
        Tally {
            from,
            sums: vec![Sum::default(); wall.triangles.len()],
            ..Tally::default()
        }
    }

    /// The wall is at `pose` during `dt`.
    pub fn add(&mut self, hit: &Hit, pose: &Pose, about: DVec3, dt: f64) {
        let own = &mut self.sums[hit.triangle as usize];
        own.push += pose.turn.inverse() * hit.force * dt;
        own.press += hit.press * dt;
        own.rubbed += hit.press * hit.rubs * dt;
        self.push += hit.force * dt;
        self.twist += (hit.at - about).cross(hit.force) * dt;
    }

    pub fn pass(&mut self, dt: f64) {
        self.time += dt;
    }

    /// The mean force and moment so far.
    pub fn mean(&self) -> [DVec3; 2] {
        match self.time > 0.0 {
            true => [self.push / self.time, self.twist / self.time],
            false => [DVec3::ZERO; 2],
        }
    }

    pub fn join(&mut self, other: &Tally) {
        for (a, b) in self.sums.iter_mut().zip(&other.sums) {
            a.push += b.push;
            a.press += b.press;
            a.rubbed += b.rubbed;
        }
        self.time += other.time;
        self.push += other.push;
        self.twist += other.twist;
    }

    pub fn scores(&self, wall: &Wall) -> Scores {
        let time = if self.time > 0.0 { self.time } else { 1.0 };
        let of = |(t, s): (usize, &Sum)| {
            let [a, b, c] = wall.corners(t);
            let area = 0.5 * (b - a).cross(c - a).length();
            let over = if area > 0.0 { 1.0 / area } else { 0.0 };
            TriangleScore {
                force: s.push / time,
                pressure: s.press * over / time,
                rubbed: s.rubbed * over,
            }
        };
        Scores {
            from: self.from,
            to: self.from + self.time,
            triangles: self.sums.iter().enumerate().map(of).collect(),
        }
    }
}

impl Scores {
    /// J. F. Archard, Contact and rubbing of flat surfaces, J. Appl. Phys. 24
    /// (1953): the depth worn off triangle `t` is the pressure times the way
    /// times `rate`, m³ per N·m, a measured number of the two materials.
    pub fn worn(&self, t: usize, rate: f64) -> f64 {
        rate * self.triangles[t].rubbed
    }

    /// The force and the moment about `about` of all of it, N and N·m, in the
    /// directions of the wall as designed.
    pub fn whole(&self, wall: &Wall, about: DVec3) -> [DVec3; 2] {
        let mut out = [DVec3::ZERO; 2];
        for (t, s) in self.triangles.iter().enumerate() {
            let [a, b, c] = wall.corners(t);
            out[0] += s.force;
            out[1] += ((a + b + c) / 3.0 - about).cross(s.force);
        }
        out
    }
}
