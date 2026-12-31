// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room around the bodies: a ball, or a round column between two flat
//! sides, cut by flat sides across the axes. A side with a flat wall is a
//! plane of symmetry or a real wall; where both sides along an axis are flat
//! the room is not round in that direction.

use glam::DVec3;
use std::f64::consts::TAU;

/// The shape of the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub centre: DVec3,
    pub radius: f64,
    /// The place along its axis of each flat side: -X, +X, -Y, +Y, -Z, +Z.
    pub walls: [Option<f64>; 6],
}

/// A piece of the outside of a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OuterSide {
    /// The flat side of this number in [`Room::walls`].
    Wall(u8),
    /// The rest.
    Round,
}

impl OuterSide {
    /// All of them, as they are numbered in the faces of points.
    pub(super) const ALL: [OuterSide; 7] = [
        OuterSide::Wall(0),
        OuterSide::Wall(1),
        OuterSide::Wall(2),
        OuterSide::Wall(3),
        OuterSide::Wall(4),
        OuterSide::Wall(5),
        OuterSide::Round,
    ];

    pub(super) fn number(self) -> u32 {
        match self {
            OuterSide::Wall(w) => u32::from(w),
            OuterSide::Round => 6,
        }
    }
}

/// Points this part of the radius off a surface lie on it.
const ON: f64 = 1e-9;

impl Room {
    /// Is the room round along this axis?
    pub fn is_free(&self, axis: usize) -> bool {
        self.walls[2 * axis].is_none() || self.walls[2 * axis + 1].is_none()
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if !(self.radius > 0.0 && self.radius.is_finite() && self.centre.is_finite()) {
            return Err("the room needs a size".into());
        }
        for axis in 0..3 {
            if let (Some(a), Some(b)) = (self.walls[2 * axis], self.walls[2 * axis + 1]) {
                if b <= a {
                    return Err("two flat sides of the room leave nothing between them".into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn sides(&self) -> impl Iterator<Item = OuterSide> + '_ {
        let round = (0..3).any(|a| self.is_free(a));
        let there = move |s: &OuterSide| match s {
            OuterSide::Wall(w) => self.walls[usize::from(*w)].is_some(),
            OuterSide::Round => round,
        };
        OuterSide::ALL.into_iter().filter(there)
    }

    /// The part of `p - centre` along the round directions.
    pub(super) fn round_part(&self, p: DVec3) -> DVec3 {
        let d = p - self.centre;
        let along = |k: usize| if self.is_free(k) { d[k] } else { 0.0 };
        DVec3::new(along(0), along(1), along(2))
    }

    /// How far `p` is beyond one side; negative on the side of the room.
    pub(super) fn beyond(&self, side: OuterSide, p: DVec3) -> f64 {
        match side {
            OuterSide::Round => self.round_part(p).length() - self.radius,
            OuterSide::Wall(w) => {
                let w = usize::from(w);
                let at = self.walls[w].unwrap_or(0.0);
                if w % 2 == 0 {
                    at - p[w / 2]
                } else {
                    p[w / 2] - at
                }
            }
        }
    }

    /// Below 0 inside, above 0 outside, and exactly 0 on the outside.
    pub(super) fn signed(&self, p: DVec3) -> f64 {
        let far = self
            .sides()
            .map(|s| self.beyond(s, p))
            .fold(f64::NEG_INFINITY, f64::max);
        if far.abs() <= ON * self.radius {
            0.0
        } else {
            far
        }
    }

    /// The sides `p` lies on.
    pub(super) fn sides_at(&self, p: DVec3) -> Vec<OuterSide> {
        self.sides()
            .filter(|s| self.beyond(*s, p).abs() <= 10.0 * ON * self.radius)
            .collect()
    }

    /// `p` moved onto all of `sides`.
    pub(super) fn onto(&self, sides: &[OuterSide], p: DVec3) -> DVec3 {
        let mut q = p;
        let mut held = [false; 3];
        for s in sides {
            if let OuterSide::Wall(w) = s {
                let w = usize::from(*w);
                q[w / 2] = self.walls[w].unwrap_or(q[w / 2]);
                held[w / 2] = true;
            }
        }
        if sides.contains(&OuterSide::Round) {
            let d = q - self.centre;
            let free = |k: &usize| self.is_free(*k);
            let fixed: f64 = (0..3)
                .filter(free)
                .filter(|k| held[*k])
                .map(|k| d[k] * d[k])
                .sum();
            let moving: f64 = (0..3)
                .filter(free)
                .filter(|k| !held[*k])
                .map(|k| d[k] * d[k])
                .sum();
            let wanted = self.radius * self.radius - fixed;
            if moving > 0.0 && wanted > 0.0 {
                let by = (wanted / moving).sqrt();
                for k in (0..3).filter(free).filter(|k| !held[*k]) {
                    q[k] = self.centre[k] + d[k] * by;
                }
            }
        }
        q
    }

    /// `p` moved onto the side nearest to it.
    pub(super) fn snapped(&self, p: DVec3) -> DVec3 {
        let nearest = self.sides().min_by(|a, b| {
            self.beyond(*a, p)
                .abs()
                .total_cmp(&self.beyond(*b, p).abs())
        });
        nearest.map_or(p, |s| self.onto(&[s], p))
    }

    /// The box around the room.
    pub(super) fn bounds(&self) -> [DVec3; 2] {
        let mut lo = self.centre - DVec3::splat(self.radius);
        let mut hi = self.centre + DVec3::splat(self.radius);
        for k in 0..3 {
            lo[k] = self.walls[2 * k].unwrap_or(lo[k]);
            hi[k] = self.walls[2 * k + 1].unwrap_or(hi[k]);
        }
        [lo, hi]
    }

    /// Does `p` belong to the room as far as the sides not in `but` say?
    pub(super) fn holds(&self, p: DVec3, but: &[OuterSide]) -> bool {
        self.sides()
            .filter(|s| !but.contains(s))
            .all(|s| self.beyond(s, p) <= ON * self.radius)
    }

    /// The line in which two sides meet, over the parameter 0 to 1, as if
    /// there were no others, and whether it closes. A round side and a flat
    /// one can meet in two lines.
    pub(super) fn lines(&self, a: OuterSide, b: OuterSide) -> Vec<(Line, bool)> {
        let [lo, hi] = self.bounds();
        match (a, b) {
            (OuterSide::Wall(v), OuterSide::Wall(w)) if v / 2 != w / 2 => {
                let along = 3 - usize::from(v / 2) - usize::from(w / 2);
                let mut from = self.onto(&[a, b], self.centre);
                let mut to = from;
                from[along] = lo[along];
                to[along] = hi[along];
                vec![(Line::Straight(from, to), false)]
            }
            (OuterSide::Wall(w), OuterSide::Round) => {
                let across = usize::from(w / 2);
                let rest = [(across + 1) % 3, (across + 2) % 3];
                let foot = self.onto(&[a], self.centre);
                let off = match self.is_free(across) {
                    true => foot[across] - self.centre[across],
                    false => 0.0,
                };
                let radius = (self.radius * self.radius - off * off).max(0.0).sqrt();
                if radius <= ON * self.radius {
                    return Vec::new();
                }
                let free: Vec<usize> = rest.into_iter().filter(|k| self.is_free(*k)).collect();
                match free[..] {
                    [_, _] => vec![(Line::Round(foot, rest, radius), true)],
                    [f] => {
                        let along = rest[0] + rest[1] - f;
                        [-1.0, 1.0]
                            .map(|way| {
                                let mut from = foot;
                                from[f] += way * radius;
                                let mut to = from;
                                from[along] = lo[along];
                                to[along] = hi[along];
                                (Line::Straight(from, to), false)
                            })
                            .to_vec()
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }
}

/// A line on the outside of the room.
#[derive(Clone, Copy, Debug)]
pub(super) enum Line {
    Straight(DVec3, DVec3),
    /// A circle about a point, in the plane of two axes.
    Round(DVec3, [usize; 2], f64),
}

impl Line {
    pub fn at(&self, t: f64) -> DVec3 {
        match *self {
            Line::Straight(a, b) => a.lerp(b, t),
            Line::Round(centre, [u, v], radius) => {
                let (s, c) = (TAU * t).sin_cos();
                let mut p = centre;
                p[u] += radius * c;
                p[v] += radius * s;
                p
            }
        }
    }

    pub fn length(&self) -> f64 {
        match *self {
            Line::Straight(a, b) => a.distance(b),
            Line::Round(_, _, radius) => TAU * radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quarter() -> Room {
        Room {
            centre: DVec3::ZERO,
            radius: 2.0,
            walls: [Some(0.0), None, Some(0.0), None, None, None],
        }
    }

    #[test]
    fn a_cut_ball_knows_its_sides() {
        let r = quarter();
        assert!(r.signed(DVec3::new(0.5, 0.5, 0.0)) < 0.0);
        assert!(r.signed(DVec3::new(-0.1, 0.5, 0.0)) > 0.0);
        assert_eq!(r.signed(DVec3::new(0.0, 0.5, 0.0)), 0.0);
        let both = r.onto(
            &[OuterSide::Wall(0), OuterSide::Round],
            DVec3::new(0.1, 0.7, 0.7),
        );
        assert_eq!(both.x, 0.0);
        assert!((both.length() - 2.0).abs() < 1e-12);
        assert_eq!(r.sides_at(both).len(), 2);
    }

    #[test]
    fn a_column_is_round_only_across() {
        let r = Room {
            centre: DVec3::ZERO,
            radius: 3.0,
            walls: [None, None, None, None, Some(-1.0), Some(1.0)],
        };
        assert!(r.signed(DVec3::new(2.9, 0.0, 0.9)) < 0.0);
        assert_eq!(r.beyond(OuterSide::Round, DVec3::new(0.0, 3.0, 0.7)), 0.0);
        let rims = r.lines(OuterSide::Wall(5), OuterSide::Round);
        assert_eq!(rims.len(), 1);
        assert!((rims[0].0.length() - 6.0 * std::f64::consts::PI).abs() < 1e-12);
    }
}
