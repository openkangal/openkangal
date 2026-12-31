// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stiff bodies the flow itself moves (docs/design/flow-structure.md, "Bodies the flow moves"):
//! their balance of forces in time, by the weights the flow uses for its own.

use super::Moves;
use crate::flow::PER_MM;
use glam::{DMat3, DQuat, DVec3};
use kangal_flow::Pose;

/// What a body has that the flow pushes. SI units but for places.
#[derive(Clone, Debug, PartialEq)]
pub struct Pushed {
    /// kg
    pub mass: f64,
    /// About its centre of mass, as drawn, kg m².
    pub inertia: DMat3,
    /// As drawn, mm.
    pub centre: DVec3,
    /// What pulls it, less that of the fluid whose place it takes, N: the pressure of the flow
    /// is told without the weight of the fluid.
    pub weight: DVec3,
    /// N/m, or N m/rad; none for a body that is free in all ways.
    pub spring: f64,
    /// Where the spring is loose, from where the body is drawn, mm or rad.
    pub loose_at: f64,
    /// N s/m, or N m s/rad.
    pub damping: f64,
    /// It goes no farther than these, mm or rad.
    pub stops: [Option<f64>; 2],
    /// The part of its speed it comes back from a stop with.
    pub bounce: f64,
}

/// Where a body is and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Along or about one line: m or rad, and that a second.
    One { at: f64, speed: f64 },
    Any {
        at: DVec3,
        turned: DQuat,
        speed: DVec3,
        /// The moment of its motion about its centre, kg m²/s.
        spin: DVec3,
    },
}

/// The push of the flow, N, and its moment about a place, N m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Push {
    pub force: DVec3,
    pub moment: DVec3,
}

/// The weights of the new value and the last two, 1/s.
pub(super) type Weights = (f64, [f64; 2]);

/// A body that is pushed, step by step. A motion to try is told as lengths, m: one, or six with
/// those of the turning at the rim of the body.
pub(super) struct Loose<'c> {
    pub own: &'c Pushed,
    moves: Moves,
    /// How far out the body reaches, m.
    reach: f64,
    /// Mass, or moment of inertia about the line.
    heavy: f64,
    /// The newest first.
    past: Vec<State>,
}

/// What a step ended with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Ended {
    /// mm or rad; of a body free in all ways how far its centre is.
    pub far: f64,
    /// m/s or rad/s.
    pub speed: f64,
    /// With what a stop holds it, N or N m.
    pub held: f64,
}

impl<'c> Loose<'c> {
    /// `rim`: the farthest place of its skin from its line or its centre, mm.
    pub fn new(own: &'c Pushed, moves: Moves, rim: f64) -> Loose<'c> {
        let heavy = match moves {
            Moves::About(through, axis) => {
                let axis = axis.normalize_or(DVec3::Z);
                let out = (own.centre - through) * PER_MM;
                let out = out - axis * out.dot(axis);
                axis.dot(own.inertia * axis) + own.mass * out.length_squared()
            }
            _ => own.mass,
        };
        let first = match moves {
            Moves::Freely => State::Any {
                at: DVec3::ZERO,
                turned: DQuat::IDENTITY,
                speed: DVec3::ZERO,
                spin: DVec3::ZERO,
            },
            _ => State::One {
                at: 0.0,
                speed: 0.0,
            },
        };
        Loose {
            own,
            moves,
            reach: (rim * PER_MM).max(1e-9),
            heavy,
            past: vec![first],
        }
    }

    /// Of `mm` or rad, as the document says it, in m or rad.
    fn told(&self, far: f64) -> f64 {
        match self.moves {
            Moves::Along(_) => far * PER_MM,
            _ => far,
        }
    }

    /// A length to try for each m or rad.
    fn scale(&self) -> f64 {
        match self.moves {
            Moves::About(..) => self.reach,
            _ => 1.0,
        }
    }

    fn stops(&self) -> [f64; 2] {
        let [low, high] = self.own.stops;
        [
            low.map_or(f64::NEG_INFINITY, |v| self.told(v)),
            high.map_or(f64::INFINITY, |v| self.told(v)),
        ]
    }

    /// Where its speed brings it in a step.
    pub fn expected(&self, step: f64) -> Vec<f64> {
        match self.past[0] {
            State::One { at, speed } => {
                let [low, high] = self.stops();
                vec![(at + step * speed).clamp(low, high) * self.scale()]
            }
            State::Any {
                at,
                turned,
                speed,
                spin,
            } => {
                let turn = self.turns(turned, spin) * (step * self.reach);
                let to = at + speed * step;
                [to.to_array(), turn.to_array()].concat()
            }
        }
    }

    /// How fast it turns, rad/s.
    fn turns(&self, turned: DQuat, spin: DVec3) -> DVec3 {
        let r = DMat3::from_quat(turned);
        r * (self.own.inertia.inverse() * (r.transpose() * spin))
    }

    fn pose_of(&self, at: DVec3, turned: DQuat) -> Pose {
        Pose {
            turn: DMat3::from_quat(turned),
            about: self.own.centre * PER_MM,
            shift: at,
        }
    }

    fn standing(&self, state: &State) -> Pose {
        match (*state, self.moves) {
            (State::One { at, .. }, Moves::About(through, axis)) => Pose {
                turn: DMat3::from_axis_angle(axis.normalize_or(DVec3::Z), at),
                about: through * PER_MM,
                ..Pose::DRAWN
            },
            (State::One { at, .. }, Moves::Along(way)) => Pose {
                shift: way.normalize_or_zero() * at,
                ..Pose::DRAWN
            },
            (State::One { .. }, Moves::Freely) => Pose::DRAWN,
            (State::Any { at, turned, .. }, _) => self.pose_of(at, turned),
        }
    }

    /// Standing so far, mm or rad, along or about its line.
    pub fn at(&self, far: f64) -> Pose {
        self.standing(&State::One {
            at: self.told(far),
            speed: 0.0,
        })
    }

    /// What is left of all that pushes it there while it rests, N or N m.
    pub fn left(&self, far: f64, push: &Push) -> f64 {
        let own = self.own;
        let at = self.told(far);
        self.along(at, push) - own.spring * (at - self.told(own.loose_at))
    }

    /// Of the last steps.
    pub fn before(&self) -> Vec<Pose> {
        self.past.iter().map(|s| self.standing(s)).collect()
    }

    /// With the motion `x`.
    pub fn pose(&self, x: &[f64]) -> Pose {
        match self.past[0] {
            State::One { .. } => self.standing(&State::One {
                at: x[0] / self.scale(),
                speed: 0.0,
            }),
            State::Any { turned, .. } => {
                let (at, turn) = self.both(x);
                self.pose_of(at, (DQuat::from_scaled_axis(turn) * turned).normalize())
            }
        }
    }

    /// Way and turn since the last step.
    fn both(&self, x: &[f64]) -> (DVec3, DVec3) {
        (
            DVec3::from_slice(&x[..3]),
            DVec3::from_slice(&x[3..6]) / self.reach,
        )
    }

    /// The place the moment of the push counts about, m.
    pub fn about(&self, pose: &Pose) -> DVec3 {
        match self.moves {
            Moves::About(through, _) => through * PER_MM,
            Moves::Along(_) => DVec3::ZERO,
            Moves::Freely => pose.place(self.own.centre * PER_MM),
        }
    }

    /// Of flow and weight along or about its line while it stands at `at`.
    fn along(&self, at: f64, push: &Push) -> f64 {
        match self.moves {
            Moves::About(through, axis) => {
                let axis = axis.normalize_or(DVec3::Z);
                let out = DQuat::from_axis_angle(axis, at) * ((self.own.centre - through) * PER_MM);
                (push.moment + out.cross(self.own.weight)).dot(axis)
            }
            Moves::Along(way) => (push.force + self.own.weight).dot(way.normalize_or_zero()),
            Moves::Freely => 0.0,
        }
    }

    /// The motion it would make under `push`, found while it was given `x`.
    pub fn wants(&self, (new, old): Weights, x: &[f64], push: &Push) -> Vec<f64> {
        match self.past[0] {
            State::One { .. } => {
                let [low, high] = self.stops();
                let at = self.free((new, old), x[0] / self.scale(), push);
                vec![at.clamp(low, high) * self.scale()]
            }
            State::Any { turned, .. } => {
                let (_, turn) = self.both(x);
                let mut at = DVec3::ZERO;
                let mut spun = push.moment;
                let mut pulled = push.force + self.own.weight;
                let mut round = DVec3::ZERO;
                for (state, w) in self.past.iter().zip(old) {
                    if let State::Any {
                        at: was,
                        turned: q,
                        speed,
                        spin,
                    } = state
                    {
                        at += *was * w;
                        pulled += *speed * (w * self.own.mass);
                        spun += *spin * w;
                        // The turn from there to the last step is one back.
                        round -= (turned * q.conjugate()).to_scaled_axis() * w;
                    }
                }
                let speed = pulled / (self.own.mass * new);
                let now = (DQuat::from_scaled_axis(turn) * turned).normalize();
                let turns = self.turns(now, spun / new);
                let at = (speed + at) / new;
                let turn = (turns + round) / new * self.reach;
                [at.to_array(), turn.to_array()].concat()
            }
        }
    }

    /// Where it would be without stops: m a = push - c (q - q0) - b v, with all of them at the
    /// end of the step.
    fn free(&self, (new, old): Weights, tried: f64, push: &Push) -> f64 {
        let own = self.own;
        let (mut was, mut moved) = (0.0, 0.0);
        for (state, w) in self.past.iter().zip(old) {
            if let State::One { at, speed } = state {
                was += at * w;
                moved += speed * w;
            }
        }
        let pushes = self.along(tried, push) + own.spring * self.told(own.loose_at);
        let whole = pushes + (self.heavy * new + own.damping) * was + self.heavy * moved;
        whole / (self.heavy * new * new + own.damping * new + own.spring)
    }

    /// Ends the step with the motion `x`, agreed upon under `push`.
    pub fn take(&mut self, (new, old): Weights, step: f64, x: &[f64], push: &Push) -> Ended {
        let mut out = Ended::default();
        match self.past[0] {
            State::One { .. } => {
                let at = x[0] / self.scale();
                let mut was = 0.0;
                for (state, w) in self.past.iter().zip(old) {
                    if let State::One { at, .. } = state {
                        was += at * w;
                    }
                }
                let speed = at * new - was;
                let own = self.own;
                let [low, high] = self.stops();
                let free = self.free((new, old), at, push);
                let hair = 1e-9 * (1.0 + at.abs());
                let on = [(low, -1.0), (high, 1.0)]
                    .into_iter()
                    .find(|(stop, out)| (at - stop).abs() <= hair && (free - at) * out >= 0.0);
                out.far = match self.moves {
                    Moves::Along(_) => at / PER_MM,
                    _ => at,
                };
                if let Some((stop, side)) = on {
                    let pulls = self.along(at, push)
                        - own.damping * speed
                        - own.spring * (at - self.told(own.loose_at));
                    // It hits, or it stands: then nothing but what pulls it moves it on.
                    let hits = free * new - was;
                    let least = 2.0 * step * pulls.abs() / self.heavy;
                    let back = match hits * side > least {
                        true => -own.bounce * hits,
                        false => 0.0,
                    };
                    let came = match self.past[0] {
                        State::One { speed, .. } => speed,
                        State::Any { .. } => 0.0,
                    };
                    out.held = (pulls - self.heavy * (back - came) / step).abs();
                    out.speed = back;
                    // It leaves as if it had always come from the stop.
                    self.past = vec![
                        State::One {
                            at: stop,
                            speed: back,
                        },
                        State::One {
                            at: stop - back * step,
                            speed: back,
                        },
                    ];
                    return out;
                }
                out.speed = speed;
                self.past.insert(0, State::One { at, speed });
            }
            State::Any { turned, .. } => {
                let (at, turn) = self.both(x);
                let (mut speed, mut spin) = (at * new, push.moment);
                for (state, w) in self.past.iter().zip(old) {
                    if let State::Any {
                        at: was, spin: had, ..
                    } = state
                    {
                        speed -= *was * w;
                        spin += *had * w;
                    }
                }
                let turned = (DQuat::from_scaled_axis(turn) * turned).normalize();
                (out.far, out.speed) = (at.length() / PER_MM, speed.length());
                self.past.insert(
                    0,
                    State::Any {
                        at,
                        turned,
                        speed,
                        spin: spin / new,
                    },
                );
            }
        }
        self.past.truncate(2);
        out
    }
}

#[cfg(test)]
#[path = "pushed_tests.rs"]
mod tests;
