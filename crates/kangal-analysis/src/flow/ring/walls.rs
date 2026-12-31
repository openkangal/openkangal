// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of one passage and all that are like it: whatever place is asked for,
//! the answer is that of the first passage, turned.

use super::case::Leaves;
use super::outline::{Housing, Outline, Way};
use glam::{DMat3, DVec3};
use kangal_flow::{Joined, Nearest, Repeated, Walls};

/// A part of the wall that goes on straight before or behind the bodies.
#[derive(Clone, Copy, Debug)]
pub(super) struct Straight {
    pub radius: f64,
    /// It stands where the way along the axis is below or above this.
    pub from: f64,
    pub before: bool,
    /// The fluid is inside of it, as in a pipe, else around it, as around a shaft.
    pub is_pipe: bool,
    pub face: u32,
}

impl Straight {
    /// The way to it for places beside it.
    fn distance(&self, [q, r]: [f64; 2]) -> Option<f64> {
        let beside = if self.before {
            q <= self.from
        } else {
            q >= self.from
        };
        let out = if self.is_pipe {
            self.radius - r
        } else {
            r - self.radius
        };
        beside.then_some(out)
    }
}

pub(super) struct Passages {
    pub way: Way,
    pub turns: Repeated<Joined>,
    pub still: Option<(Joined, Housing)>,
    pub straight: Vec<Straight>,
}

impl Passages {
    /// How often `p` has to be turned back by a pitch to stand in the first passage.
    fn steps(&self, p: DVec3) -> f64 {
        (self.way.angle(p) / self.way.pitch).floor()
    }

    /// `p` in the first passage, and the turn that leads back from there.
    pub fn first(&self, p: DVec3) -> (DVec3, DMat3) {
        let angle = self.steps(p) * self.way.pitch;
        let back = DMat3::from_axis_angle(self.way.on, angle);
        let own = self.way.through + back.transpose() * (p - self.way.through);
        (own, back)
    }
}

impl Walls for Passages {
    fn nearest(&self, p: DVec3) -> Nearest {
        let (p, back) = self.first(p);
        let flat = self.way.flat(p);
        let mut best = self.turns.nearest(p);
        if let Some((walls, housing)) = &self.still {
            let mut own = walls.nearest(p);
            if own.distance > 0.0 && housing.is_beyond(flat, own.face) {
                own.distance = -own.distance;
            }
            if own.distance < best.distance {
                best = own;
            }
        }
        for s in &self.straight {
            let Some(distance) = s.distance(flat).filter(|d| *d < best.distance) else {
                continue;
            };
            let on_axis = self.way.through + self.way.on * flat[0];
            let out = (p - on_axis).normalize_or(self.way.zero);
            best = Nearest {
                distance,
                point: on_axis + out * s.radius,
                face: s.face,
            };
        }
        best.point = self.way.through + back * (best.point - self.way.through);
        best
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let own = self.turns.bounds();
        match &self.still {
            None => own,
            Some((walls, _)) => {
                let other = walls.bounds();
                (own.0.min(other.0), own.1.max(other.1))
            }
        }
    }
}

/// Where hub and housing go on; `first` is the number the pieces begin with, those of
/// the hub first.
pub(super) fn straight(
    o: &Outline,
    hub_goes_on: bool,
    leaves: Leaves,
    first: u32,
) -> (Vec<Straight>, u32) {
    let mut out = Vec::new();
    for (side, radius) in o.hub.into_iter().enumerate() {
        if hub_goes_on && radius > 0.0 {
            out.push(Straight {
                radius,
                from: o.ends[side],
                before: side == 0,
                is_pipe: false,
                face: first + out.len() as u32,
            });
        }
    }
    let turning = first + out.len() as u32;
    if let Some(h) = &o.housing {
        for (side, radius) in h.bores.into_iter().enumerate() {
            // Behind a wheel the fluid leaves outwards there is no pipe.
            let goes_on = side == 0 || leaves == Leaves::Along;
            if goes_on && radius.is_finite() {
                out.push(Straight {
                    radius,
                    from: h.ends[side],
                    before: side == 0,
                    is_pipe: true,
                    face: first + out.len() as u32,
                });
            }
        }
    }
    (out, turning)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_flow::Ball;

    fn five_balls() -> Passages {
        let way = Way {
            through: DVec3::ZERO,
            on: DVec3::Z,
            zero: DVec3::X,
            quarter: DVec3::Y,
            pitch: std::f64::consts::TAU / 5.0,
        };
        let ball = Ball {
            centre: DVec3::X,
            radius: 0.2,
            face: 3,
        };
        let one = Joined(vec![Box::new(ball)]);
        Passages {
            way,
            turns: Repeated::new(one, DVec3::ZERO, DVec3::Z, 5),
            still: None,
            straight: vec![Straight {
                radius: 1.5,
                from: 1.0,
                before: false,
                is_pipe: true,
                face: 9,
            }],
        }
    }

    #[test]
    fn every_passage_is_like_the_first() {
        let walls = five_balls();
        let turn = DMat3::from_axis_angle(DVec3::Z, walls.way.pitch);
        for p in [DVec3::new(1.3, 0.1, 0.1), DVec3::new(0.7, 0.9, -0.2)] {
            let (mut at, mut near) = (p, walls.nearest(p));
            for _ in 0..5 {
                at = turn * at;
                let next = walls.nearest(at);
                assert!((next.distance - near.distance).abs() < 1e-12);
                assert!((next.point - turn * near.point).length() < 1e-12);
                near = next;
            }
        }
    }

    #[test]
    fn a_pipe_goes_on_behind_its_end() {
        let walls = five_balls();
        let near = walls.nearest(DVec3::new(0.0, 1.4, 3.0));
        assert_eq!(near.face, 9);
        assert!((near.distance - 0.1).abs() < 1e-12);
        assert!((near.point - DVec3::new(0.0, 1.5, 3.0)).length() < 1e-12);
        assert_ne!(walls.nearest(DVec3::new(0.0, 1.4, 0.9)).face, 9);
    }
}
