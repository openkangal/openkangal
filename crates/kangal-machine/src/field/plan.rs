// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the field is computed of: outlines with what fills them, on both
//! sides of the gap, and the part of the whole that is enough.

use crate::plane::{angle_of, dot, length, times, turned, Outline, P};
use kangal_electro::magnetic::BhCurve;
use std::sync::Arc;

/// A machine has three windings, a third of a period apart.
pub const PHASES: usize = 3;

#[derive(Clone, Debug)]
pub enum Law {
    /// Over that of empty space.
    Straight(f64),
    Curve(Arc<BhCurve>),
}

/// Which way a magnet is magnetised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Magnet {
    /// Everywhere the same, V·s/mm².
    Even(P),
    /// Away from the axis (or towards it below 0).
    Round(f64),
    /// Along the circles, to the left (or to the right below 0).
    Along(f64),
    /// A closed ring with `pairs` pairs of poles, the middle of a north pole at
    /// `at`: away from the axis there, then towards it.
    Poles {
        remanence: f64,
        pairs: usize,
        at: f64,
    },
    /// The same, but turning evenly along the ring, so that the field on one
    /// side is a sine (K. Halbach, Nucl. Instrum. Methods 169 (1980) 1); on the
    /// outer side when `outwards`.
    Turning {
        remanence: f64,
        pairs: usize,
        at: f64,
        outwards: bool,
    },
}

impl Magnet {
    /// The remanence at `p`, V·s/mm².
    pub fn at(&self, p: P) -> P {
        let r = length(p).max(1e-12);
        let out = times(1.0 / r, p);
        let along = [-out[1], out[0]];
        match *self {
            Magnet::Even(b) => b,
            Magnet::Round(b) => times(b, out),
            Magnet::Along(b) => times(b, along),
            Magnet::Poles {
                remanence,
                pairs,
                at,
            } => {
                let north = (pairs as f64 * (angle_of(p) - at)).cos() >= 0.0;
                times(if north { remanence } else { -remanence }, out)
            }
            Magnet::Turning {
                remanence,
                pairs,
                at,
                outwards,
            } => {
                let (s, c) = (pairs as f64 * (angle_of(p) - at)).sin_cos();
                let s = if outwards { -s } else { s };
                [0, 1].map(|k| remanence * (c * out[k] + s * along[k]))
            }
        }
    }

    /// The size of its remanence, V·s/mm².
    pub fn strength(&self) -> f64 {
        match *self {
            Magnet::Even(b) => length(b),
            Magnet::Round(b) | Magnet::Along(b) => b.abs(),
            Magnet::Poles { remanence, .. } | Magnet::Turning { remanence, .. } => remanence,
        }
    }

    /// As it is after its body was turned.
    pub fn turned(&self, angle: f64) -> Magnet {
        match *self {
            Magnet::Even(b) => Magnet::Even(turned(b, angle)),
            Magnet::Poles {
                remanence,
                pairs,
                at,
            } => Magnet::Poles {
                remanence,
                pairs,
                at: at + angle,
            },
            Magnet::Turning {
                remanence,
                pairs,
                at,
                outwards,
            } => Magnet::Turning {
                remanence,
                pairs,
                at: at + angle,
                outwards,
            },
            same => same,
        }
    }
}

/// What fills an outline.
#[derive(Clone, Debug)]
pub struct Filling {
    pub law: Law,
    pub magnet: Option<Magnet>,
    /// The conductors of each winding through it, out of the plane towards the
    /// eye when positive, all in series.
    pub turns: [f64; PHASES],
}

impl Filling {
    /// Like empty space.
    pub fn empty() -> Filling {
        Filling {
            law: Law::Straight(1.0),
            magnet: None,
            turns: [0.0; PHASES],
        }
    }

    pub fn iron(curve: Arc<BhCurve>) -> Filling {
        Filling {
            law: Law::Curve(curve),
            ..Filling::empty()
        }
    }

    pub fn magnet(permeability: f64, magnet: Magnet) -> Filling {
        Filling {
            law: Law::Straight(permeability),
            magnet: Some(magnet),
            ..Filling::empty()
        }
    }

    pub fn wound(turns: [f64; PHASES]) -> Filling {
        Filling {
            turns,
            ..Filling::empty()
        }
    }

    pub fn is_iron(&self) -> bool {
        matches!(self.law, Law::Curve(_)) || matches!(self.law, Law::Straight(m) if m > 10.0)
    }
}

#[derive(Clone, Debug)]
pub struct Region {
    pub outline: Outline,
    pub filling: Filling,
}

/// Both sides of the gap.
#[derive(Clone, Debug)]
pub struct Plan {
    pub inner: Vec<Region>,
    pub outer: Vec<Region>,
    /// The radii of the free ring between them, mm.
    pub gap: [f64; 2],
    /// Does the inner side turn?
    pub inner_turns: bool,
    /// So many parts are alike all round (1: it is computed whole), and in each
    /// the field is opposite to that of its neighbours or the same.
    pub sectors: usize,
    pub opposite: bool,
    /// Where the part that is computed begins on each side, rad.
    pub start: [f64; 2],
    /// The field is held in within this radius, mm.
    pub outside: f64,
    /// The largest triangles, mm.
    pub size: f64,
    /// How far the outlines may be off what was drawn, mm.
    pub off: f64,
    /// Triangles along the gap of the computed part; `None`: as many as the gap
    /// needs.
    pub along_gap: Option<usize>,
}

/// More along the gap makes the equations too full.
const MOST_ALONG: usize = 720;

impl Plan {
    pub fn span(&self) -> f64 {
        std::f64::consts::TAU / self.sectors as f64
    }

    pub(crate) fn thickness(&self) -> f64 {
        self.gap[1] - self.gap[0]
    }

    /// The circles where the ring without elements begins and ends.
    pub(crate) fn circles(&self) -> [f64; 2] {
        let g = self.thickness();
        [self.gap[0] + g / 3.0, self.gap[1] - g / 3.0]
    }

    pub(crate) fn elements_along(&self) -> usize {
        self.along_gap.unwrap_or_else(|| {
            let round = 0.5 * (self.gap[0] + self.gap[1]) * self.span();
            let wanted = (round / (0.75 * self.thickness())).ceil() as usize;
            let least = 48.max(360 / self.sectors);
            wanted.clamp(least, MOST_ALONG.max(least))
        })
    }

    /// Were the triangles along the gap held down?
    pub fn is_coarse_along_gap(&self) -> bool {
        let round = 0.5 * (self.gap[0] + self.gap[1]) * self.span();
        round / self.elements_along() as f64 > 2.0 * self.thickness()
    }
}

/// How much of `a` points along `b`.
pub(crate) fn part_along(a: P, b: P) -> f64 {
    dot(a, b) / length(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plane::polar;

    #[test]
    fn a_ring_of_poles_changes_its_way() {
        let m = Magnet::Poles {
            remanence: 1.0,
            pairs: 2,
            at: 0.3,
        };
        assert!(dot(m.at(polar(5.0, 0.3)), polar(1.0, 0.3)) > 0.99);
        let next = 0.3 + std::f64::consts::FRAC_PI_2;
        assert!(dot(m.at(polar(5.0, next)), polar(1.0, next)) < -0.99);
        let t = m.turned(0.2);
        assert!(dot(t.at(polar(5.0, 0.5)), polar(1.0, 0.5)) > 0.99);
    }
}
