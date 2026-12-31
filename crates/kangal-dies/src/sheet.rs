// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hot sheet blown or drawn into a mould, by formula: the free bubble is even in its
//! thickness and sticks where it touches, so each ring of the wall keeps what the bubble
//! had when it came there. And the pressure of a balloon of rubber.

use crate::{positive, DieError};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mould {
    /// Down to its tip; half of the angle between its walls, radians, and the radius of
    /// its mouth, mm.
    Cone { half: f64, mouth: f64 },
    /// Long, with upright walls: its width and depth, mm.
    Trough { wide: f64, deep: f64 },
}

/// A place of the wall and what is left there of the thickness of the sheet, as a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// Of a cone: the radius; of a trough: how far down its wall, mm.
    pub at: f64,
    pub left: f64,
}

impl Mould {
    pub fn check(&self) -> Result<(), DieError> {
        match *self {
            Mould::Cone { half, mouth } => {
                positive(mouth, "the mouth")?;
                match half > 0.0 && half < 0.5 * PI {
                    true => Ok(()),
                    false => Err(DieError::Value("the angle of the cone")),
                }
            }
            Mould::Trough { wide, deep } => {
                positive(wide, "the width")?;
                positive(deep, "the depth")?;
                // The first free half round has to fit.
                match deep >= 0.5 * wide {
                    true => Ok(()),
                    false => Err(DieError::Value("a trough less deep than half its width")),
                }
            }
        }
    }

    /// Of the wall of a cone at a radius: `(1 + sin b)/2 (r/R)^(1/sin b - 1)`. Down the wall
    /// of a trough: `2/π exp(-4 y/(π w))`, as far as the free half round comes.
    pub fn wall(&self, at: f64) -> f64 {
        match *self {
            Mould::Cone { half, mouth } => {
                let s = half.sin();
                0.5 * (1.0 + s) * (at / mouth).powf(1.0 / s - 1.0)
            }
            Mould::Trough { wide, .. } => 2.0 / PI * (-4.0 * at / (PI * wide)).exp(),
        }
    }

    /// Where the free half round of a trough meets the floor, down the wall, mm.
    pub fn meets_floor(&self) -> Option<f64> {
        match *self {
            Mould::Cone { .. } => None,
            Mould::Trough { wide, deep } => Some(deep - 0.5 * wide),
        }
    }

    /// In the corner of a trough that is left round with this radius, mm.
    pub fn corner(&self, round: f64) -> Option<f64> {
        let Mould::Trough { wide, .. } = *self else {
            return None;
        };
        let floor = self.wall(self.meets_floor()?);
        let half = 0.5 * wide;
        (round > 0.0 && round <= half).then(|| floor * (round / half).powf(4.0 / PI - 1.0))
    }

    /// Along the wall, `count` places from the mouth on.
    pub fn along(&self, count: usize) -> Vec<Laid> {
        let last = count.max(2) - 1;
        let of = |i: usize| {
            let part = i as f64 / last as f64;
            let at = match *self {
                // The tip itself has no thickness.
                Mould::Cone { mouth, .. } => mouth * (1.0 - 0.98 * part),
                Mould::Trough { .. } => part * self.meets_floor().unwrap_or(0.0),
            };
            Laid {
                at,
                left: self.wall(at),
            }
        };
        (0..=last).map(of).collect()
    }
}

/// A thin ball of rubber, `W = first (I1 - 3) + second (I2 - 3)`, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balloon {
    pub first: f64,
    pub second: f64,
    /// Unblown, mm.
    pub thick: f64,
    pub radius: f64,
}

/// Balloons are looked at up to this stretch.
const FAR: f64 = 8.0;

impl Balloon {
    pub fn check(&self) -> Result<(), DieError> {
        positive(self.first, "the first constant of the rubber")?;
        positive(self.thick, "the thickness")?;
        positive(self.radius, "the radius")?;
        match self.second >= 0.0 && self.second.is_finite() {
            true => Ok(()),
            false => Err(DieError::Value("the second constant of the rubber")),
        }
    }

    /// The pull in the skin at `x` times the radius, MPa.
    pub fn stress(&self, x: f64) -> f64 {
        2.0 * (x * x - x.powi(-4)) * (self.first + self.second * x * x)
    }

    /// The pressure inside, MPa.
    pub fn pressure(&self, x: f64) -> f64 {
        2.0 * self.thick / (self.radius * x.powi(3)) * self.stress(x)
    }

    /// Where the pressure is highest, and the lowest it falls to after that: `(stretch,
    /// MPa)`. Without the second constant it falls for ever; with much of it there is no
    /// highest either.
    pub fn turns(&self) -> [Option<(f64, f64)>; 2] {
        const STEP: f64 = 0.005;
        let count = ((FAR - 1.0) / STEP) as usize;
        let p = |i: usize| self.pressure(1.0 + STEP * i as f64);
        let turn = |from: usize, up: f64| {
            let peak = |i: &usize| up * p(*i) >= up * p(i - 1) && up * p(*i) > up * p(i + 1);
            let i = (from.max(1)..count).find(peak)?;
            let middle = 1.0 + STEP * i as f64;
            let x = self.finest([middle - STEP, middle + STEP], up);
            Some((i, (x, self.pressure(x))))
        };
        let Some((i, highest)) = turn(1, 1.0) else {
            return [None, None];
        };
        [Some(highest), turn(i + 1, -1.0).map(|t| t.1)]
    }

    fn finest(&self, [mut a, mut b]: [f64; 2], up: f64) -> f64 {
        const GOLD: f64 = 0.381_966_011_250_105;
        for _ in 0..60 {
            let (c, d) = (a + GOLD * (b - a), b - GOLD * (b - a));
            match up * self.pressure(c) > up * self.pressure(d) {
                true => b = d,
                false => a = c,
            }
        }
        0.5 * (a + b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cone_keeps_less_towards_its_tip() {
        let known = [
            (30.0, [0.5625, 0.375, 0.1875]),
            (45.0, [0.757_669, 0.640_531, 0.480_673]),
            (60.0, [0.892_400, 0.838_143, 0.752_920]),
        ];
        for (half, left) in known {
            let own = Mould::Cone {
                half: f64::to_radians(half),
                mouth: 80.0,
            };
            for (part, left) in [0.75, 0.5, 0.25].into_iter().zip(left) {
                let found = own.wall(80.0 * part);
                assert!((found - left).abs() < 1e-6, "{half} {part}: {found}");
            }
        }
    }

    /// All of the sheet lies on the wall in the end.
    #[test]
    fn a_cone_takes_the_whole_sheet() {
        let own = Mould::Cone {
            half: 0.5,
            mouth: 1.0,
        };
        let n = 20_000;
        let ring = |i: usize| {
            let r = (i as f64 + 0.5) / n as f64;
            own.wall(r) * 2.0 * r / 0.5_f64.sin() / n as f64
        };
        let all: f64 = (0..n).map(ring).sum();
        assert!((all - 1.0).abs() < 1e-7, "{all}");
    }

    #[test]
    fn a_trough_is_thinnest_in_its_corners() {
        let own = Mould::Trough {
            wide: 100.0,
            deep: 75.0,
        };
        own.check().unwrap();
        assert!((own.wall(0.0) - 0.636_620).abs() < 1e-6);
        assert!((own.wall(own.meets_floor().unwrap()) - 0.463_063).abs() < 1e-6);
        for (round, left) in [(25.0, 0.383_166), (10.0, 0.298_300), (5.0, 0.246_831)] {
            assert!((own.corner(round).unwrap() - left).abs() < 1e-6);
        }
        assert_eq!(own.corner(60.0), None);
        let flat = Mould::Trough {
            wide: 100.0,
            deep: 40.0,
        };
        assert!(flat.check().is_err());
    }

    #[test]
    fn a_balloon_has_a_highest_pressure() {
        let own = Balloon {
            first: 0.2,
            second: 0.02,
            thick: 1.0,
            radius: 50.0,
        };
        for (x, p) in [
            (1.5, 0.011_919_524_5),
            (2.0, 0.011_025),
            (3.0, 0.010_119_433_0),
        ] {
            assert!((own.pressure(x) - p).abs() < 1e-10, "{x}");
        }
        let [highest, lowest] = own.turns().map(Option::unwrap);
        assert!((highest.0 - 1.476_070).abs() < 1e-5, "{highest:?}");
        assert!((highest.1 - 0.011_924_940_4).abs() < 1e-10);
        assert!((lowest.0 - 3.142_621).abs() < 1e-5, "{lowest:?}");
        assert!((lowest.1 - 0.010_108_980_0).abs() < 1e-10);
        let plain = Balloon { second: 0.0, ..own };
        let [highest, lowest] = plain.turns();
        assert!((highest.unwrap().0 - 7f64.powf(1.0 / 6.0)).abs() < 1e-5);
        assert_eq!(lowest, None);
    }
}
