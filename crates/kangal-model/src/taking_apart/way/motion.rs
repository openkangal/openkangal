// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places of the part that goes out, and whether it gets from one to another
//! without touching anything (docs/design/way-out.md, "A step that is free").

use super::tree::Tree;
use glam::{DQuat, DVec3};
use std::collections::VecDeque;

/// Where the part is: its middle, and how it is turned from where it began.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: DVec3,
    pub turn: DQuat,
}

/// From one place to another: the middle goes straight and evenly while the
/// part turns evenly about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub from: Pose,
    pub by: DVec3,
    /// One unit long.
    pub axis: DVec3,
    /// Radians, 0 to half a turn.
    pub angle: f64,
}

impl Move {
    pub fn between(from: Pose, to: Pose) -> Move {
        let turn = (to.turn * from.turn.conjugate()).normalize();
        // The same turn the shorter way round.
        let turn = if turn.w < 0.0 { -turn } else { turn };
        let (axis, angle) = turn.to_axis_angle();
        let turns = angle > 1e-9 && axis.is_normalized();
        Move {
            from,
            by: to.at - from.at,
            axis: if turns { axis } else { DVec3::Z },
            angle: if turns { angle } else { 0.0 },
        }
    }

    /// The place at the share `g` of it.
    pub fn at(&self, g: f64) -> Pose {
        let turn = DQuat::from_axis_angle(self.axis, self.angle * g);
        Pose {
            at: self.from.at + self.by * g,
            turn: (turn * self.from.turn).normalize(),
        }
    }

    /// No point within `reach` of the middle goes further than this.
    pub fn length(&self, reach: f64) -> f64 {
        self.by.length() + self.angle * reach
    }
}

/// The part, and all that stands still.
pub struct Scene {
    /// Its triangles from its middle, before it turns.
    pub part: Tree,
    pub rest: Tree,
    /// How far the part reaches from its middle.
    pub reach: f64,
    /// Nearer than this is not free.
    pub least: f64,
}

/// More places than this in one step, and it is taken as not free: it goes
/// along something too closely to be told in good time.
const MOST_PLACES: usize = 4000;

impl Scene {
    pub fn gap(&self, pose: &Pose, enough: f64) -> f64 {
        self.rest.gap(&self.part, pose, enough, self.least)
    }

    pub fn is_free(&self, pose: &Pose) -> bool {
        self.gap(pose, self.least) >= self.least
    }

    /// Does the part make the whole of `m` freely? With a gap d at one place,
    /// it is free as far to both sides as no point of the part goes further
    /// than d. What is left is looked at in its middle, the widest first, so
    /// that what is in the way is met soon. So nothing thin is jumped over.
    pub fn goes(&self, m: &Move) -> bool {
        let length = m.length(self.reach);
        if length <= 0.0 {
            return self.is_free(&m.from);
        }
        let mut open = VecDeque::from([(0.0, 1.0)]);
        let mut looked = 0;
        while let Some((a, b)) = open.pop_front() {
            looked += 1;
            if looked > MOST_PLACES {
                return false;
            }
            let (middle, half) = ((a + b) / 2.0, (b - a) / 2.0);
            let gap = self.gap(&m.at(middle), half * length + self.least);
            if gap < self.least {
                return false;
            }
            let sure = (gap - self.least) / length;
            if sure >= half {
                continue;
            }
            // At the very least a step: `least` itself is not used up.
            let sure = sure.max(0.5 * self.least / length);
            if middle - sure > a {
                open.push_back((a, middle - sure));
            }
            if middle + sure < b {
                open.push_back((middle + sure, b));
            }
        }
        true
    }

    /// How far the part gets from `from` along `d` (one unit long), `most` at
    /// the most.
    pub fn slides(&self, from: &Pose, d: DVec3, most: f64) -> f64 {
        let mut far = 0.0;
        for _ in 0..MOST_PLACES / 4 {
            let here = Pose {
                at: from.at + d * far,
                ..*from
            };
            let gap = self.gap(&here, most - far + self.least);
            let sure = gap - self.least;
            if sure <= 0.5 * self.least {
                break;
            }
            far += sure;
            if far >= most {
                return most;
            }
        }
        far
    }
}
