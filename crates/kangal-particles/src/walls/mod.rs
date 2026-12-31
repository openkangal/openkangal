// SPDX-License-Identifier: AGPL-3.0-or-later
//! What particles run against: the triangles of a part, how it moves, and
//! what the particles do to it. A wall is never moved itself: a particle is
//! looked at from the wall, so the search among the triangles is built once.

mod crossing;
mod ledger;
mod nearest;
mod refine;
mod score;
mod search;
mod skin;
mod swing;
mod worn;

pub(crate) use ledger::Ledger;
pub use refine::refined;
pub(crate) use score::Hit;
use score::Tally;
pub use score::{Scores, TriangleScore};
pub(crate) use search::{Touch, WallGrid, BALL, LIQUID};
pub(crate) use skin::measured;
pub use swing::Hinge;
pub(crate) use swing::Swung;
pub use worn::worn_down;

use crate::error::ParticleError;
use glam::{DQuat, DVec3};
use std::f64::consts::TAU;

/// How a wall moves. Speeds in m/s and rad/s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    #[default]
    Still,
    /// It stays, but its surface runs along like the belt of a conveyor.
    Runs { velocity: DVec3 },
    /// All of it goes along: a pusher.
    Slides { velocity: DVec3 },
    /// About a line: a drum, a mixer, a screw.
    Turns {
        point: DVec3,
        axis: DVec3,
        speed: f64,
    },
    /// To and fro: a shaker, a tank that is moved. `way` is how far it goes
    /// to each side, m, `frequency` in Hz.
    Shakes { way: DVec3, frequency: f64 },
    /// On a hinge, by its weight and by the grains that push it: where it is
    /// only comes out of the run, and what is asked of the wall alone is
    /// where it hangs as designed.
    Swings(Hinge),
}

/// Where a wall is: turned, then moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub turn: DQuat,
    pub shift: DVec3,
}

impl Pose {
    pub const REST: Pose = Pose {
        turn: DQuat::IDENTITY,
        shift: DVec3::ZERO,
    };

    /// From the wall as designed to where it is now.
    pub fn out(&self, p: DVec3) -> DVec3 {
        self.turn * p + self.shift
    }

    /// The way back.
    pub fn back(&self, p: DVec3) -> DVec3 {
        self.turn.inverse() * (p - self.shift)
    }
}

/// A part as particles see it.
#[derive(Clone, Debug, Default)]
pub struct Wall {
    pub name: String,
    pub points: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The number of its material among those of the study.
    pub stuff: usize,
    pub motion: Motion,
    /// It stands still up to this time, s.
    pub starts: f64,
    /// It is gone from this time on, s: a gate that opens. `None`: it stays.
    pub gone: Option<f64>,
    /// Which outlet each triangle is, from 1; 0: none. Empty: it has none.
    /// What touches an outlet is taken away.
    pub outlets: Vec<u16>,
    /// No liquid sticks to it, whatever the study says: a plane of symmetry.
    pub slippery: bool,
}

impl Wall {
    pub fn is_there(&self, time: f64) -> bool {
        self.gone.is_none_or(|t| time < t)
    }

    /// How long it has been moving.
    fn moving(&self, time: f64) -> f64 {
        (time - self.starts).max(0.0)
    }

    pub fn pose(&self, time: f64) -> Pose {
        let t = self.moving(time);
        match self.motion {
            Motion::Still | Motion::Runs { .. } | Motion::Swings(_) => Pose::REST,
            Motion::Slides { velocity } => Pose {
                shift: velocity * t,
                ..Pose::REST
            },
            Motion::Turns { point, axis, speed } => {
                let turn = DQuat::from_axis_angle(axis, (speed * t) % TAU);
                Pose {
                    turn,
                    shift: point - turn * point,
                }
            }
            Motion::Shakes { way, frequency } => Pose {
                shift: way * (TAU * frequency * t).sin(),
                ..Pose::REST
            },
        }
    }

    /// How fast its surface goes at `p`, a place in space.
    pub fn velocity(&self, p: DVec3, time: f64) -> DVec3 {
        if time < self.starts {
            return DVec3::ZERO;
        }
        match self.motion {
            Motion::Still | Motion::Swings(_) => DVec3::ZERO,
            Motion::Runs { velocity } | Motion::Slides { velocity } => velocity,
            Motion::Turns { point, axis, speed } => (axis * speed).cross(p - point),
            Motion::Shakes { way, frequency } => {
                let fast = TAU * frequency;
                way * fast * (fast * self.moving(time)).cos()
            }
        }
    }

    /// How it turns, rad/s.
    pub(crate) fn turning(&self, time: f64) -> DVec3 {
        match self.motion {
            Motion::Turns { axis, speed, .. } if time >= self.starts => axis * speed,
            _ => DVec3::ZERO,
        }
    }

    /// How its surface speeds up at `p`: what a liquid beside it feels.
    pub(crate) fn acceleration(&self, p: DVec3, time: f64) -> DVec3 {
        if time < self.starts {
            return DVec3::ZERO;
        }
        match self.motion {
            Motion::Still | Motion::Runs { .. } | Motion::Slides { .. } | Motion::Swings(_) => {
                DVec3::ZERO
            }
            Motion::Turns { point, axis, speed } => {
                let arm = (p - point).reject_from_normalized(axis);
                -arm * speed * speed
            }
            Motion::Shakes { way, frequency } => {
                let fast = TAU * frequency;
                -way * fast * fast * (fast * self.moving(time)).sin()
            }
        }
    }

    /// The fastest its surface gets.
    pub fn fastest(&self) -> f64 {
        match self.motion {
            Motion::Still | Motion::Swings(_) => 0.0,
            Motion::Runs { velocity } | Motion::Slides { velocity } => velocity.length(),
            Motion::Turns { point, axis, speed } => {
                let far = |p: &DVec3| (*p - point).cross(axis).length();
                speed.abs() * self.points.iter().map(far).fold(0.0, kangal_field::larger)
            }
            Motion::Shakes { way, frequency } => way.length() * TAU * frequency,
        }
    }

    pub fn corners(&self, triangle: usize) -> [DVec3; 3] {
        self.triangles[triangle].map(|n| self.points[n as usize])
    }

    pub(crate) fn check(&self) -> Result<(), ParticleError> {
        let name = &self.name;
        let known = |t: &[u32; 3]| t.iter().all(|n| (*n as usize) < self.points.len());
        if !self.triangles.iter().all(known) || !self.points.iter().all(|p| p.is_finite()) {
            return ParticleError::input(format!("{name}: its triangles cannot be used"));
        }
        if !self.outlets.is_empty() && self.outlets.len() != self.triangles.len() {
            return ParticleError::input(format!("{name}: its outlets do not fit its triangles"));
        }
        if let Motion::Swings(h) = self.motion {
            h.check()?;
        }
        let good = match self.motion {
            Motion::Still | Motion::Swings(_) => true,
            Motion::Runs { velocity } | Motion::Slides { velocity } => velocity.is_finite(),
            Motion::Turns { point, axis, speed } => {
                point.is_finite() && axis.is_normalized() && speed.is_finite()
            }
            Motion::Shakes { way, frequency } => {
                way.is_finite() && frequency.is_finite() && frequency >= 0.0
            }
        };
        if good && self.starts.is_finite() {
            return Ok(());
        }
        ParticleError::input(format!("{name}: its motion cannot be used"))
    }
}

/// A flat plate for tests: two triangles, up when seen from +Z.
#[cfg(test)]
pub(crate) fn plate(half: f64, z: f64) -> Wall {
    Wall {
        name: "plate".into(),
        points: [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| DVec3::new(x * half, y * half, z))
            .to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Wall::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The velocity is the change of the pose, the acceleration that of the
    /// velocity.
    #[test]
    fn pose_velocity_and_acceleration_belong_together() {
        let motions = [
            Motion::Slides {
                velocity: DVec3::new(0.2, -0.1, 0.4),
            },
            Motion::Turns {
                point: DVec3::new(0.3, 0.1, -0.2),
                axis: DVec3::new(1.0, 2.0, 2.0) / 3.0,
                speed: 2.5,
            },
            Motion::Shakes {
                way: DVec3::new(0.0, 0.02, 0.01),
                frequency: 1.5,
            },
        ];
        let (p, t, dt) = (DVec3::new(0.5, 0.4, 0.3), 0.9, 1e-5);
        for motion in motions {
            let wall = Wall {
                motion,
                starts: 0.25,
                ..Wall::default()
            };
            let at = |t: f64| wall.pose(t).out(p);
            let fast = (at(t + dt) - at(t - dt)) / (2.0 * dt);
            assert!(fast.distance(wall.velocity(at(t), t)) < 1e-6, "{motion:?}");
            let faster = (at(t + dt) + at(t - dt) - 2.0 * at(t)) / (dt * dt);
            let told = wall.acceleration(at(t), t);
            assert!(faster.distance(told) < 1e-4, "{motion:?}");
            assert!(wall.pose(t).back(at(t)).distance(p) < 1e-12);
            assert_eq!(wall.pose(0.2), Pose::REST, "it has not started");
        }
        let gate = Wall {
            gone: Some(1.0),
            ..Wall::default()
        };
        assert!(gate.is_there(0.5) && !gate.is_there(1.0));
    }
}
