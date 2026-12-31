// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search for the critical plane: a coarse look over all directions,
//! then steps of half the size around the best one
//! (docs/design/fatigue.md, "Which stress").

use crate::events::{meet, Met};
use crate::history::Steps;
use crate::judge::{Judge, Judged};
use crate::measure::{largest, principals, traction};
use glam::DVec3;
use kangal_post::von_mises;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A plane and, for shear, the direction of slip in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub normal: DVec3,
    /// Square to the normal.
    pub slip: DVec3,
}

/// The angle between the planes of the coarse look.
const COARSE: f64 = PI / 12.0;

/// How often the angle is halved after it.
const HALVINGS: usize = 6;

/// Moves tried at most before the angle is halved.
const MOVES: usize = 4;

impl Plane {
    fn new(normal: DVec3) -> Plane {
        Plane {
            normal,
            slip: normal.any_orthonormal_vector(),
        }
    }

    /// The direction in the plane square to the slip.
    fn side(&self) -> DVec3 {
        self.normal.cross(self.slip)
    }

    /// The same plane with another direction of slip.
    fn slipping(&self, angle: f64) -> Plane {
        let slip = self.slip * angle.cos() + self.side() * angle.sin();
        Plane {
            normal: self.normal,
            slip: slip.normalize(),
        }
    }

    /// The plane tilted towards the slip and towards the side.
    fn tilted(&self, slip: f64, side: f64) -> Plane {
        let normal = (self.normal + self.slip * slip.tan() + self.side() * side.tan()).normalize();
        let slip = (self.slip - normal * normal.dot(self.slip)).normalize();
        Plane { normal, slip }
    }

    /// Damage on this plane: by its shear with the part `shear` of the normal
    /// stress, or by its normal stress.
    pub fn judge(&self, judge: &Judge, steps: &Steps, shear: Option<f64>, stretch: f64) -> Judged {
        let mut out = Judged::nothing();
        if steps.meets {
            self.met(judge, steps, shear, stretch, &mut out);
            return out;
        }
        let mut values = Vec::new();
        for (group, times) in steps.groups.iter().zip(steps.times) {
            values.clear();
            let Some(k) = shear else {
                values.extend(
                    group
                        .iter()
                        .map(|s| traction(s, self.normal).dot(self.normal)),
                );
                judge.history(&values, *times, stretch, &mut out);
                continue;
            };
            let mut normal = 0.0f64;
            for s in group {
                let t = traction(s, self.normal);
                normal = normal.max(t.dot(self.normal));
                values.push(t.dot(self.slip));
            }
            judge.shear(&values, normal, k, *times, &mut out);
        }
        out
    }

    /// The cycles of events that meet on this plane, with the damage of each,
    /// which is added to `out`.
    pub fn met(
        &self,
        judge: &Judge,
        steps: &Steps,
        shear: Option<f64>,
        stretch: f64,
        out: &mut Judged,
    ) -> (Vec<Met>, Vec<f64>) {
        let along = shear.map_or(self.normal, |_| self.slip);
        let values = |along: DVec3| -> Vec<Vec<f64>> {
            let one = |s: &[f64; 6]| traction(s, self.normal).dot(along);
            let of = |g: &Vec<[f64; 6]>| g.iter().map(one).collect();
            steps.groups.iter().map(of).collect()
        };
        let all = meet(&values(along), steps.times);
        let damage = match shear {
            None => judge.met(&all, stretch, None, out),
            Some(k) => {
                let most = |g: &Vec<f64>| g.iter().copied().fold(0.0, kangal_field::larger);
                let normal: Vec<f64> = values(self.normal).iter().map(most).collect();
                judge.met(&all, 1.0, Some((k, &normal)), out)
            }
        };
        (all, damage)
    }
}

/// The plane with the most damage.
pub(crate) fn critical(
    judge: &Judge,
    steps: &Steps,
    shear: Option<f64>,
    stretch: f64,
) -> (Judged, Plane) {
    let at = |p: &Plane| p.judge(judge, steps, shear, stretch);
    let mut best = (Judged::nothing(), Plane::new(DVec3::Z));
    let take = |p: Plane, best: &mut (Judged, Plane)| {
        let found = at(&p);
        let better = found.beats(&best.0);
        if better {
            *best = (found, p);
        }
        better
    };
    for plane in coarse(steps) {
        let turns = if shear.is_some() { 12 } else { 1 };
        for i in 0..turns {
            take(plane.slipping(i as f64 * COARSE), &mut best);
        }
    }
    let mut angle = 0.5 * COARSE;
    for _ in 0..HALVINGS {
        for _ in 0..MOVES {
            let mut moved = false;
            for next in around(best.1, angle, shear.is_some()) {
                moved |= take(next, &mut best);
            }
            if !moved {
                break;
            }
        }
        angle *= 0.5;
    }
    best
}

/// Planes all over half a sphere, and those of the principal stresses of the
/// largest state: exact for a normal stress under a single load.
fn coarse(steps: &Steps) -> Vec<Plane> {
    let peak = principals(&largest(&steps.groups, von_mises));
    let mut out: Vec<Plane> = peak.directions.map(Plane::new).into();
    let rings = (FRAC_PI_2 / COARSE).round() as usize;
    for ring in 0..=rings {
        let down = ring as f64 * COARSE;
        let count = ((TAU * down.sin() / COARSE).round() as usize).max(1);
        // Opposite planes are the same: half of the ring on the equator.
        let taken = if ring == rings { count / 2 } else { count };
        for i in 0..taken {
            let (sin, cos) = (TAU * i as f64 / count as f64).sin_cos();
            out.push(Plane::new(DVec3::new(
                down.sin() * cos,
                down.sin() * sin,
                down.cos(),
            )));
        }
    }
    out
}

fn around(p: Plane, angle: f64, shear: bool) -> Vec<Plane> {
    let mut out = Vec::with_capacity(10);
    for (a, b) in [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, -1.0)] {
        out.push(p.tilted(a * angle, b * angle));
        out.push(p.tilted(-a * angle, -b * angle));
    }
    if shear {
        out.push(p.slipping(angle));
        out.push(p.slipping(-angle));
    }
    out
}
