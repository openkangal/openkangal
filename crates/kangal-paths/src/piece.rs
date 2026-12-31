// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines and arcs in a plane, and closed rings of them.

use glam::DVec2;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line {
        a: DVec2,
        b: DVec2,
    },
    /// From `a` to `b`; the whole circle when they are one.
    Arc {
        a: DVec2,
        b: DVec2,
        centre: DVec2,
        /// Against the clock.
        ccw: bool,
    },
}

/// Pieces, each beginning where the one before ends, the first where the last
/// does.
pub type Ring = Vec<Piece>;

impl Piece {
    pub fn start(&self) -> DVec2 {
        let (Piece::Line { a, .. } | Piece::Arc { a, .. }) = self;
        *a
    }

    pub fn end(&self) -> DVec2 {
        let (Piece::Line { b, .. } | Piece::Arc { b, .. }) = self;
        *b
    }

    pub fn reversed(&self) -> Piece {
        match *self {
            Piece::Line { a, b } => Piece::Line { a: b, b: a },
            Piece::Arc { a, b, centre, ccw } => Piece::Arc {
                a: b,
                b: a,
                centre,
                ccw: !ccw,
            },
        }
    }

    /// How far an arc turns, above 0 to a whole turn; 0 of a line.
    pub fn sweep(&self) -> f64 {
        let Piece::Arc { a, b, centre, ccw } = self else {
            return 0.0;
        };
        let turn = (*b - *centre).to_angle() - (*a - *centre).to_angle();
        let turn = if *ccw { turn } else { -turn }.rem_euclid(TAU);
        if turn <= 1e-12 {
            TAU
        } else {
            turn
        }
    }

    pub fn length(&self) -> f64 {
        match self {
            Piece::Line { a, b } => a.distance(*b),
            Piece::Arc { a, centre, .. } => self.sweep() * a.distance(*centre),
        }
    }

    /// The point at the share `t` of its length.
    pub fn at(&self, t: f64) -> DVec2 {
        match self {
            Piece::Line { a, b } => a.lerp(*b, t),
            Piece::Arc { a, centre, ccw, .. } => {
                let turn = t * self.sweep();
                let turn = if *ccw { turn } else { -turn };
                *centre + DVec2::from_angle(turn).rotate(*a - *centre)
            }
        }
    }

    /// Where it goes at `t`, unit.
    pub fn heading(&self, t: f64) -> DVec2 {
        match self {
            Piece::Line { a, b } => (*b - *a).normalize_or_zero(),
            Piece::Arc { centre, ccw, .. } => {
                let out = (self.at(t) - *centre).normalize_or_zero();
                if *ccw {
                    out.perp()
                } else {
                    -out.perp()
                }
            }
        }
    }

    /// The share at which it passes `p`, a point on its line or circle: 0 to 1
    /// on the piece.
    pub fn share(&self, p: DVec2) -> f64 {
        match self {
            Piece::Line { a, b } => (p - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-300),
            Piece::Arc { a, centre, ccw, .. } => {
                let turn = (p - *centre).to_angle() - (*a - *centre).to_angle();
                let turn = if *ccw { turn } else { -turn }.rem_euclid(TAU);
                // Just before the start, not nearly a turn after it.
                let turn = if turn > TAU - 1e-9 { turn - TAU } else { turn };
                turn / self.sweep()
            }
        }
    }

    /// From share `from` to `to`.
    pub fn part(&self, from: f64, to: f64) -> Piece {
        let (a, b) = (self.at(from), self.at(to));
        match *self {
            Piece::Line { .. } => Piece::Line { a, b },
            Piece::Arc { centre, ccw, .. } => Piece::Arc { a, b, centre, ccw },
        }
    }

    pub fn distance(&self, p: DVec2) -> f64 {
        let ends = self.start().distance(p).min(self.end().distance(p));
        match self {
            Piece::Line { .. } => self.at(self.share(p).clamp(0.0, 1.0)).distance(p),
            Piece::Arc { a, centre, .. } => match self.share(p) {
                t if (0.0..=1.0).contains(&t) => {
                    let off = (p.distance(*centre) - a.distance(*centre)).abs();
                    off.min(ends)
                }
                _ => ends,
            },
        }
    }

    /// The corners of a box around it; of an arc around its circle.
    pub fn bounds(&self) -> [DVec2; 2] {
        match self {
            Piece::Line { a, b } => [a.min(*b), a.max(*b)],
            Piece::Arc { a, centre, .. } => {
                let r = DVec2::splat(a.distance(*centre));
                [*centre - r, *centre + r]
            }
        }
    }

    /// Points along it after its start, no farther than `sag` from it when
    /// joined.
    pub fn chords(&self, sag: f64) -> Vec<DVec2> {
        let Piece::Arc { a, centre, .. } = self else {
            return vec![self.end()];
        };
        let r = a.distance(*centre).max(1e-12);
        let step = 2.0 * (1.0 - (sag / r).min(1.0)).acos();
        let n = (self.sweep() / step.clamp(1e-3, PI / 4.0)).ceil().max(1.0) as usize;
        (1..=n).map(|i| self.at(i as f64 / n as f64)).collect()
    }
}

pub fn length(ring: &[Piece]) -> f64 {
    ring.iter().map(Piece::length).sum()
}

/// What a ring encloses: above 0 against the clock.
pub fn area(ring: &[Piece]) -> f64 {
    let of = |p: &Piece| {
        let straight = p.start().perp_dot(p.end()) / 2.0;
        match p {
            Piece::Line { .. } => straight,
            Piece::Arc { a, centre, ccw, .. } => {
                let w = p.sweep();
                let bow = a.distance_squared(*centre) * (w - w.sin()) / 2.0;
                straight + if *ccw { bow } else { -bow }
            }
        }
    };
    ring.iter().map(of).sum()
}

pub fn reversed(ring: &[Piece]) -> Ring {
    ring.iter().rev().map(Piece::reversed).collect()
}

/// The ring turned against the clock, or with it.
pub fn turned(ring: &[Piece], ccw: bool) -> Ring {
    match (area(ring) > 0.0) == ccw {
        true => ring.to_vec(),
        false => reversed(ring),
    }
}

/// The nearest of `rings` to `p`.
pub fn distance(rings: &[Ring], p: DVec2) -> f64 {
    let all = rings.iter().flatten();
    all.map(|s| s.distance(p)).fold(f64::MAX, f64::min)
}

/// The ring beginning at its point nearest to `p`.
pub fn from_nearest(ring: &[Piece], p: DVec2) -> Ring {
    let mut best = (f64::MAX, 0, 0.0);
    for (i, s) in ring.iter().enumerate() {
        let t = s.share(p).clamp(0.0, 1.0);
        for t in [t, 0.0] {
            let d = s.at(t).distance(p);
            if d < best.0 {
                best = (d, i, t);
            }
        }
    }
    let (_, i, t) = best;
    let mut out = Vec::with_capacity(ring.len() + 1);
    let Some(first) = ring.get(i) else {
        return out;
    };
    let long = first.length();
    let split = t * long > 1e-6 && (1.0 - t) * long > 1e-6;
    match split {
        true => out.push(first.part(t, 1.0)),
        false if t < 0.5 => out.push(*first),
        false => {}
    }
    out.extend(&ring[i + 1..]);
    out.extend(&ring[..i]);
    match split {
        true => out.push(first.part(0.0, t)),
        false if t >= 0.5 => out.push(*first),
        false => {}
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Straight lines from corner to corner.
    pub(crate) fn polygon(p: &[(f64, f64)]) -> Ring {
        let p: Vec<DVec2> = p.iter().map(|p| DVec2::from(*p)).collect();
        (0..p.len())
            .map(|i| Piece::Line {
                a: p[i],
                b: p[(i + 1) % p.len()],
            })
            .collect()
    }

    pub(crate) fn plate() -> Ring {
        polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 60.0), (0.0, 60.0)])
    }

    #[test]
    fn a_circle_is_one_piece() {
        let a = DVec2::new(5.0, 0.0);
        let round = Piece::Arc {
            a,
            b: a,
            centre: DVec2::ZERO,
            ccw: true,
        };
        assert!((round.length() - 10.0 * PI).abs() < 1e-12);
        assert!((area(&[round]) - 25.0 * PI).abs() < 1e-12);
        assert!((area(&reversed(&[round])) + 25.0 * PI).abs() < 1e-12);
        assert!((round.distance(DVec2::new(0.0, -7.0)) - 2.0).abs() < 1e-12);
        let half = round.part(0.0, 0.5);
        assert!(half.end().distance(DVec2::new(-5.0, 0.0)) < 1e-12);
    }

    #[test]
    fn a_ring_begins_where_it_is_nearest() {
        let ring = from_nearest(&plate(), DVec2::new(50.0, 70.0));
        assert!(ring[0].start().distance(DVec2::new(50.0, 60.0)) < 1e-12);
        assert_eq!(ring.len(), 5);
        assert!((length(&ring) - 320.0).abs() < 1e-9);
        let at_corner = from_nearest(&plate(), DVec2::new(120.0, 70.0));
        assert_eq!(at_corner.len(), 4);
        assert!(at_corner[0].start().distance(DVec2::new(100.0, 60.0)) < 1e-12);
    }
}
