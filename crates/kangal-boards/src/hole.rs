// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of the copper in a plated hole (docs/design/boards.md, "Plated
//! holes"): the board grows in thickness more than its tube of copper, and
//! pulls it.

use crate::error::{bad, BoardError};
use std::f64::consts::PI;

/// Plated copper as a published study has it, in MPa and 1/K: 12, 0.1, 0.025
/// and 0.040 million psi, 30 %.
const YOUNG: f64 = 82_737.084;
/// Of its second line, beyond the yield point.
const SECOND: f64 = 689.475_7;
const YIELD: f64 = 172.368_9;
const STRENGTH: f64 = 275.790_3;
/// The strain at which it breaks.
const BREAKS: f64 = 0.3;
const GROWS: f64 = 17.6e-6;
/// The life is looked for up to this power of ten.
const MOST: f64 = 12.0;

/// The laminate in the direction of its thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laminate {
    /// 1/K, below and above the temperature at which its resin gets soft, °C.
    pub grows: [f64; 2],
    pub soft: f64,
    /// MPa.
    pub young: f64,
}

/// Holes of one kind; mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    /// The thickness of the board.
    pub height: f64,
    pub drill: f64,
    pub plating: f64,
    /// From the middle of a hole to that of the next one.
    pub pitch: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulled {
    /// Of the copper along the hole, MPa.
    pub stress: f64,
    /// The range of strain of a cycle, gathered as it is told to be.
    pub strain: f64,
    /// Cycles until half have failed; infinite above a million millions.
    pub half: f64,
}

impl Hole {
    /// How wide the ring of board is that pulls: half the height, but no more
    /// than half the way to the next hole.
    fn ring(&self) -> f64 {
        (0.5 * self.height).min(0.5 * (self.pitch - self.drill))
    }

    /// Between two temperatures, °C. `gathers`: the strain at the worst place
    /// over that of an even tube; 1 is the best there can be.
    pub fn life(&self, l: &Laminate, ends: [f64; 2], gathers: f64) -> Result<Pulled, BoardError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let sizes = above(self.height)
            && above(self.plating)
            && 2.0 * self.plating <= self.drill
            && self.pitch > self.drill;
        let sound = above(l.young)
            && l.grows.iter().all(|a| above(*a))
            && l.soft.is_finite()
            && ends.iter().all(|t| t.is_finite())
            && gathers >= 1.0
            && gathers.is_finite();
        if !(sizes && sound) {
            return Err(bad("the plated holes or the laminate round them"));
        }
        let circle = |d: f64| PI * d * d / 4.0;
        let copper = circle(self.drill) - circle(self.drill - 2.0 * self.plating);
        let round = circle(self.drill + 2.0 * self.ring()) - circle(self.drill);
        let [low, high] = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        let below = high.min(l.soft) - low.min(l.soft);
        let beyond = high.max(l.soft) - low.max(l.soft);
        let apart = l.grows[0] * below + l.grows[1] * beyond - GROWS * (high - low);
        let (stress, strain) = pulled(apart.abs(), round * l.young, copper);
        let strain = gathers * strain;
        Ok(Pulled {
            stress,
            strain,
            half: cycles(strain),
        })
    }
}

/// Stress and strain of the copper of section `copper` when the board round it,
/// a spring of `board` N, would grow by the strain `apart` more.
fn pulled(apart: f64, board: f64, copper: f64) -> (f64, f64) {
    let stress = apart * board * YOUNG / (board + copper * YOUNG);
    if stress <= YIELD {
        return (stress, stress / YOUNG);
    }
    let bent = YIELD - SECOND * YIELD / YOUNG;
    let strain = (board * apart - copper * bent) / (board + copper * SECOND);
    (YIELD + SECOND * (strain - YIELD / YOUNG), strain)
}

/// The range of strain that plated copper bears `10^power` times.
fn borne(power: f64) -> f64 {
    let bends = 10f64.powf(-0.6 * power) * BREAKS.powf(0.75);
    let steep = 0.1785 * (5.0 - power);
    bends + 0.9 * STRENGTH / YOUNG * (BREAKS.exp() / 0.36).powf(steep)
}

/// Cycles of the range `strain` until half have failed.
pub fn cycles(strain: f64) -> f64 {
    if strain <= borne(MOST) {
        return f64::INFINITY;
    }
    let [mut low, mut high] = [0.0, MOST];
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if borne(middle) > strain {
            low = middle;
        } else {
            high = middle;
        }
    }
    10f64.powf(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMINATE: Laminate = Laminate {
        grows: [65e-6, 65e-6],
        soft: 1000.0,
        young: 3500.0,
    };
    const HOLE: Hole = Hole {
        height: 1.6,
        drill: 0.3,
        plating: 0.025,
        pitch: 10.0,
    };

    fn near(got: f64, want: f64, by: f64) {
        assert!((got / want - 1.0).abs() < by, "{got} for {want}");
    }

    /// Two springs side by side, by hand; at 40 K the copper stays elastic.
    #[test]
    fn a_board_pulls_the_copper_of_its_holes() {
        let at = |warmer: f64, gathers: f64| {
            let ends = [20.0, 20.0 + warmer];
            HOLE.life(&LAMINATE, ends, gathers).unwrap()
        };
        let mild = at(40.0, 1.0);
        near(mild.stress, 132.415, 1e-5);
        near(mild.strain, 1.600_431e-3, 1e-5);
        let warm = at(100.0, 1.0);
        near(warm.stress, 173.933, 1e-5);
        near(warm.strain, 4.351_757e-3, 1e-5);
        near(warm.half, 26_053.0, 1e-3);
        let hot = at(165.0, 1.0);
        near(hot.strain, 7.428_022e-3, 1e-5);
        near(hot.half, 3251.7, 1e-3);
        // Gathered at a knee: a tenth of the life.
        near(at(165.0, 2.5).half, 303.6, 1e-3);
    }

    /// A published reading of the curve of plated copper.
    #[test]
    fn the_curve_of_plated_copper() {
        near(cycles(0.02), 258.2, 1e-3);
        assert!(cycles(1e-5).is_infinite());
        assert!(cycles(0.03) < cycles(0.02));
    }

    #[test]
    fn beyond_its_soft_point_the_laminate_grows_more() {
        let l = Laminate {
            grows: [65e-6, 260e-6],
            soft: 130.0,
            ..LAMINATE
        };
        let own = |l: &Laminate, ends| HOLE.life(l, ends, 1.0).unwrap();
        assert_eq!(own(&l, [20.0, 120.0]), own(&LAMINATE, [20.0, 120.0]));
        assert!(own(&l, [20.0, 160.0]).half < own(&LAMINATE, [20.0, 160.0]).half);
        // Close to the next hole there is less board to pull.
        let close = Hole { pitch: 0.5, ..HOLE };
        let r = close.life(&LAMINATE, [20.0, 120.0], 1.0).unwrap();
        assert!(r.strain < own(&LAMINATE, [20.0, 120.0]).strain);
        let none = Hole {
            plating: 0.0,
            ..HOLE
        };
        assert!(none.life(&LAMINATE, [20.0, 120.0], 1.0).is_err());
    }
}
