// SPDX-License-Identifier: AGPL-3.0-or-later
//! The intensity of a lamp as it was measured: over the angle from straight
//! ahead in several half planes about that axis, straight in between.

use crate::error::OpticsError;
use crate::random::Random;
use std::f64::consts::{PI, TAU};

const BAD: OpticsError = OpticsError::Value("the table of a lamp");
/// Degrees; two half planes closer than this are one.
const SAME: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    /// The half planes, rad, from 0 to a whole turn.
    turns: Vec<f64>,
    /// From the axis, rad.
    angles: Vec<f64>,
    /// cd, by half planes.
    candela: Vec<Vec<f64>>,
    /// The part of the light up to the end of each cell between four values.
    sums: Vec<f64>,
    lumens: f64,
}

/// The integral of the intensity from `a` to `b` over the angle from the
/// axis, `p` and `q` at the ends.
fn over_piece([a, b]: [f64; 2], [p, q]: [f64; 2]) -> f64 {
    let s = (q - p) / (b - a);
    let whole = a.cos() - b.cos();
    p * whole + s * ((b.sin() - b * b.cos()) - (a.sin() - a * a.cos()) - a * whole)
}

impl Measured {
    /// Rows of half plane and angle from the axis, degrees, and candela, one
    /// half plane after the other. One half plane alone holds all around.
    /// Those from 0 to 90 stand for four quarters, those from 0 to 180 or
    /// from 90 to 270 for two halves; else they go all around.
    pub fn of(rows: &[[f64; 3]]) -> Result<Measured, OpticsError> {
        let mut planes: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
        for [turn, angle, candela] in rows {
            let sound = (0.0..=360.0).contains(turn)
                && (0.0..=180.0).contains(angle)
                && *candela >= 0.0
                && candela.is_finite();
            if !sound {
                return Err(BAD);
            }
            match planes.last_mut() {
                Some((own, all)) if (own.to_owned() - turn).abs() < SAME => {
                    all.push([*angle, *candela]);
                }
                _ => planes.push((*turn, vec![[*angle, *candela]])),
            }
        }
        let angles: Vec<f64> = match planes.first() {
            Some((_, first)) => first.iter().map(|r| r[0]).collect(),
            None => return Err(BAD),
        };
        let alike = |all: &Vec<[f64; 2]>| {
            all.len() == angles.len()
                && all
                    .iter()
                    .zip(&angles)
                    .all(|(r, a)| (r[0] - a).abs() < SAME)
        };
        let rising = |all: Vec<[f64; 2]>| all.iter().all(|[a, b]| *b > a + SAME);
        let up = rising(angles.windows(2).map(|w| [w[0], w[1]]).collect());
        let round = rising(planes.windows(2).map(|w| [w[0].0, w[1].0]).collect());
        if angles.len() < 2 || !up || !round || !planes.iter().all(|p| alike(&p.1)) {
            return Err(BAD);
        }
        let mut all: Vec<(f64, Vec<f64>)> = planes
            .into_iter()
            .map(|(turn, own)| (turn, own.iter().map(|r| r[1]).collect()))
            .collect();
        close(&mut all);
        let (turns, candela): (Vec<f64>, Vec<Vec<f64>>) = all.into_iter().unzip();
        let rad = |all: Vec<f64>| -> Vec<f64> { all.into_iter().map(f64::to_radians).collect() };
        let mut out = Measured {
            turns: rad(turns),
            angles: rad(angles),
            candela,
            sums: Vec::new(),
            lumens: 0.0,
        };
        let mut sum = 0.0;
        for t in 0..out.turns.len() - 1 {
            for a in 0..out.angles.len() - 1 {
                sum += out.of_cell(t, a);
                out.sums.push(sum);
            }
        }
        if !(sum > 0.0 && sum.is_finite()) {
            return Err(BAD);
        }
        out.lumens = sum;
        out.sums.iter_mut().for_each(|s| *s /= sum);
        Ok(out)
    }

    /// lm in one cell.
    fn of_cell(&self, t: usize, a: usize) -> f64 {
        let between = [self.angles[a], self.angles[a + 1]];
        let one = |t: usize| over_piece(between, [self.candela[t][a], self.candela[t][a + 1]]);
        0.5 * (one(t) + one(t + 1)) * (self.turns[t + 1] - self.turns[t])
    }

    /// All its light, lm.
    pub fn lumens(&self) -> f64 {
        self.lumens
    }

    /// How many half planes there are all around, the first one twice.
    pub fn planes(&self) -> usize {
        self.turns.len()
    }

    /// cd at the angle `a` from the axis in the half plane `turn`, rad.
    pub fn at(&self, turn: f64, a: f64) -> f64 {
        let last = self.angles[self.angles.len() - 1];
        if a < self.angles[0] || a > last {
            return 0.0;
        }
        let place = |all: &[f64], x: f64| {
            let i = all.partition_point(|v| *v <= x).clamp(1, all.len() - 1) - 1;
            (i, ((x - all[i]) / (all[i + 1] - all[i])).clamp(0.0, 1.0))
        };
        let (t, u) = place(&self.turns, turn.rem_euclid(TAU));
        let (i, v) = place(&self.angles, a);
        let one = |t: usize| {
            let own = &self.candela[t];
            own[i] + (own[i + 1] - own[i]) * v
        };
        one(t) + (one(t + 1) - one(t)) * u
    }

    /// A direction, half plane and angle, and how much light the ray there
    /// carries against the mean one.
    pub(super) fn drawn(&self, chance: &mut Random) -> ([f64; 2], f64) {
        let part = chance.part();
        let cell = self.sums.partition_point(|s| *s <= part);
        let cell = cell.min(self.sums.len() - 1);
        let across = self.angles.len() - 1;
        let (t, a) = (cell / across, cell % across);
        let [from, to] = [self.angles[a], self.angles[a + 1]].map(f64::cos);
        let turn = self.turns[t] + (self.turns[t + 1] - self.turns[t]) * chance.part();
        let angle = (from + (to - from) * chance.part()).clamp(-1.0, 1.0).acos();
        let round = (from - to) * (self.turns[t + 1] - self.turns[t]);
        let mean = self.of_cell(t, a) / round;
        ([turn, angle], self.at(turn, angle) / mean)
    }

    /// The part of its light that goes back behind it.
    pub fn behind(&self) -> f64 {
        let mut sum = 0.0;
        for t in 0..self.turns.len() - 1 {
            for a in 0..self.angles.len() - 1 {
                if self.angles[a] >= 0.5 * PI - 1e-9 {
                    sum += self.of_cell(t, a);
                }
            }
        }
        sum / self.lumens
    }
}

/// Fills up what the half planes stand for, to a whole turn.
fn close(all: &mut Vec<(f64, Vec<f64>)>) {
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    if all.len() == 1 {
        all[0].0 = 0.0;
        all.push((360.0, all[0].1.clone()));
        return;
    }
    let (first, last) = (all[0].0, all[all.len() - 1].0);
    let mirror = |all: &mut Vec<(f64, Vec<f64>)>, about: f64| {
        let more: Vec<_> = all.iter().rev().skip(1).cloned().collect();
        all.extend(more.into_iter().map(|(t, own)| (2.0 * about - t, own)));
    };
    if near(first, 90.0) && near(last, 270.0) {
        // From 90 to 270 and on to 450, then from 0 on.
        mirror(all, 270.0);
        all.pop();
        for plane in all.iter_mut().filter(|p| p.0 >= 360.0 - SAME) {
            plane.0 = (plane.0 - 360.0).max(0.0);
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
    } else if near(first, 0.0) {
        if near(last, 90.0) {
            mirror(all, 90.0);
            mirror(all, 180.0);
        } else if near(last, 180.0) {
            mirror(all, 180.0);
        }
    }
    // All around: before the first one stands the last, behind the last the
    // first.
    let end = all[all.len() - 1].0;
    if !near(all[0].0, 0.0) {
        let (a, b) = (all[all.len() - 1].clone(), all[0].clone());
        let gap = b.0 + 360.0 - a.0;
        let part = if gap > SAME { (360.0 - a.0) / gap } else { 0.0 };
        let mixed: Vec<f64> = (a.1.iter().zip(&b.1))
            .map(|(p, q)| p + (q - p) * part)
            .collect();
        all.insert(0, (0.0, mixed));
    }
    if !near(end, 360.0) {
        all.push((360.0, all[0].1.clone()));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// `1000 cos g (1 + cos 2C / 2)` at 0, 45 and 90 degrees.
    pub(in crate::lamp) fn made() -> Vec<[f64; 3]> {
        let planes = [0.0, 45.0, 90.0f64];
        let of = |c: f64| {
            (0..19).map(move |i| {
                let g = 5.0 * f64::from(i);
                let v = 1000.0 * g.to_radians().cos() * (1.0 + 0.5 * (2.0 * c).to_radians().cos());
                [c, g, (v * 1e4).round() * 1e-4]
            })
        };
        planes.into_iter().flat_map(of).collect()
    }

    #[test]
    fn a_quarter_stands_for_the_whole() {
        let m = Measured::of(&made()).unwrap();
        assert_eq!(m.planes(), 9);
        // The true lamp has 1000 pi = 3141.593.
        assert!((m.lumens() - 3139.597).abs() < 2e-3, "{}", m.lumens());
        assert!((m.at(0.0, 0.0) - 1500.0).abs() < 1e-9);
        for turn in [45.0f64, 135.0, 225.0, 315.0] {
            let v = m.at(turn.to_radians(), 60f64.to_radians());
            assert!((v - 500.0).abs() < 1e-3, "{turn} {v}");
        }
        assert_eq!(m.at(1.0, 2.0), 0.0);
        assert!(m.behind() < 1e-12);
    }

    #[test]
    fn halves_and_whole_turns_are_closed() {
        let plane = |c: f64, v: f64| [[c, 0.0, 10.0], [c, 90.0, v]];
        let of = |all: &[[f64; 2]]| {
            let rows: Vec<_> = all.iter().flat_map(|[c, v]| plane(*c, *v)).collect();
            Measured::of(&rows).unwrap()
        };
        let far = |m: &Measured, turn: f64| m.at(turn.to_radians(), 90f64.to_radians());
        // Alike on both sides of the plane from 90 to 270.
        let m = of(&[[90.0, 1.0], [180.0, 2.0], [270.0, 3.0]]);
        for (turn, v) in [(0.0, 2.0), (90.0, 1.0), (180.0, 2.0), (270.0, 3.0)] {
            assert!((far(&m, turn) - v).abs() < 1e-9, "{turn}");
        }
        let m = of(&[[0.0, 1.0], [90.0, 2.0], [180.0, 3.0]]);
        assert!((far(&m, 270.0) - 2.0).abs() < 1e-9);
        let m = of(&[[0.0, 1.0], [120.0, 2.0], [240.0, 3.0]]);
        assert!((far(&m, 300.0) - 2.0).abs() < 1e-9);
        let m = of(&[[30.0, 1.0], [150.0, 2.0], [270.0, 3.0]]);
        assert!((far(&m, 330.0) - 2.0).abs() < 1e-9);
        assert!(Measured::of(&[[0.0, 0.0, 1.0]]).is_err());
        assert!(Measured::of(&[[0.0, 0.0, 0.0], [0.0, 90.0, 0.0]]).is_err());
    }

    /// The mean cosine of rays drawn: of `cos g` alone it is 2/3.
    #[test]
    fn rays_go_by_the_table() {
        let m = Measured::of(&made()).unwrap();
        let mut chance = Random::new(3);
        let n = 40_000;
        let (mut cos, mut side, mut weight) = (0.0, 0.0, 0.0);
        for _ in 0..n {
            let ([turn, angle], w) = m.drawn(&mut chance);
            cos += w * angle.cos();
            side += w * (2.0 * turn).cos();
            weight += w;
        }
        let n = f64::from(n);
        assert!((weight / n - 1.0).abs() < 5e-3, "{weight}");
        assert!((cos / n - 2.0 / 3.0).abs() < 5e-3, "{cos}");
        // The mean of cos 2C (1 + cos 2C / 2) is 1/4; straight between
        // planes of 45 degrees it is 8/pi^2 of that.
        assert!((side / n - 0.25 * 8.0 / (PI * PI)).abs() < 0.015, "{side}");
    }
}
