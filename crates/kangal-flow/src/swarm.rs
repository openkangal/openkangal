// SPDX-License-Identifier: AGPL-3.0-or-later
//! Eddies that are made (docs/design/flow-large-eddies.md, "Eddies that are made").
//!
//! After N. Jarrin and others, A synthetic-eddy method for generating inflow conditions for
//! large-eddy simulations, International Journal of Heat and Fluid Flow 27 (2006): bumps at
//! chance places, each of chance sign in each direction. What they add up to swings by one
//! about nothing in each direction, and independently of the other two.

use crate::read::Chance;
use glam::{DVec3, UVec3};

/// The length along a line over which the speed of these eddies goes together is this part of
/// their half.
pub(crate) const LONG: f64 = 0.75;
/// More would fill the memory: they are made larger then.
const MOST: f64 = 4e6;

struct Bump {
    at: DVec3,
    sign: DVec3,
}

pub(crate) struct Swarm {
    low: DVec3,
    size: DVec3,
    /// Half the size of each.
    half: f64,
    bumps: Vec<Bump>,
    /// How strong each is.
    strong: f64,
    chance: Chance,
    /// Those in each box; a box is no smaller than a half.
    boxes: Vec<Vec<u32>>,
    count: UVec3,
}

impl Swarm {
    /// For places between `low` and `high`.
    pub fn new([low, high]: [DVec3; 2], mut half: f64, chance: Chance) -> Swarm {
        let size = |half: f64| high - low + DVec3::splat(2.0 * half);
        let many = |half: f64| size(half).element_product() / half.powi(3);
        while many(half) > MOST {
            half *= 1.25;
        }
        let number = many(half).round().max(1.0);
        let boxes = (size(half) / half)
            .floor()
            .clamp(DVec3::ONE, DVec3::splat(400.0));
        let mut out = Swarm {
            low: low - DVec3::splat(half),
            size: size(half),
            half,
            bumps: Vec::new(),
            strong: (many(half) / number).sqrt(),
            chance,
            boxes: Vec::new(),
            count: boxes.as_uvec3(),
        };
        out.bumps = (0..number as usize).map(|_| out.bump()).collect();
        out.sort();
        out
    }

    fn bump(&mut self) -> Bump {
        let mut parts = || DVec3::from_array([(); 3].map(|()| self.chance.part()));
        let (at, sign) = (parts(), parts());
        Bump {
            at: self.low + at * self.size,
            sign: DVec3::from_array(sign.to_array().map(|v| if v > 0.5 { 1.0 } else { -1.0 })),
        }
    }

    fn of(&self, p: DVec3) -> UVec3 {
        let at = ((p - self.low) / self.size * self.count.as_dvec3()).max(DVec3::ZERO);
        at.as_uvec3().min(self.count - UVec3::ONE)
    }

    fn number(&self, at: UVec3) -> usize {
        (at.x + self.count.x * (at.y + self.count.y * at.z)) as usize
    }

    fn sort(&mut self) {
        let mut boxes = vec![Vec::new(); self.count.element_product() as usize];
        for (i, b) in self.bumps.iter().enumerate() {
            boxes[self.number(self.of(b.at))].push(i as u32);
        }
        self.boxes = boxes;
    }

    /// The swing at a place between `low` and `high`.
    pub fn at(&self, p: DVec3) -> DVec3 {
        let here = self.of(p);
        let first = here.saturating_sub(UVec3::ONE);
        let last = (here + UVec3::ONE).min(self.count - UVec3::ONE);
        let mut out = DVec3::ZERO;
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    for i in &self.boxes[self.number(UVec3::new(x, y, z))] {
                        let b = &self.bumps[*i as usize];
                        let far = ((p - b.at) / self.half).abs();
                        if far.max_element() < 1.0 {
                            out += b.sign * (DVec3::ONE - far).element_product();
                        }
                    }
                }
            }
        }
        // The square of a tent of height one is 2/3 of its half on the mean.
        out * (self.strong * 1.5f64.powf(1.5))
    }

    /// All go on by `way`; one that leaves comes in again on the other side, at a chance place
    /// and with chance signs.
    pub fn goes_on(&mut self, way: DVec3) {
        for i in 0..self.bumps.len() {
            let at = self.bumps[i].at + way;
            let part = (at - self.low) / self.size;
            let left = (0..3).find(|k| !(0.0..1.0).contains(&part[*k]));
            self.bumps[i].at = at;
            if let Some(k) = left {
                let mut new = self.bump();
                new.at[k] = self.low[k] + part[k].rem_euclid(1.0) * self.size[k];
                self.bumps[i] = new;
            }
        }
        self.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DMat3;

    /// The stresses of a channel, brought in by their root, come out again: 4000 states at 25
    /// places. Between two of them all leave, by a little more than their box: by just the box
    /// each would come back to the same place along the way, and 72 chance places are no mean.
    #[test]
    fn they_swing_as_they_are_asked_to() {
        // Rows (2.7324, -0.72737, 0), (., 0.95179, 0), (., ., 1.4206) by Cholesky.
        let xx = 2.7324f64.sqrt();
        let yx = -0.72737 / xx;
        let root = DMat3::from_cols(
            DVec3::new(xx, yx, 0.0),
            DVec3::Y * (0.95179f64 - yx * yx).sqrt(),
            DVec3::Z * 1.4206f64.sqrt(),
        );
        let high = DVec3::new(0.0, 4.0, 4.0);
        let mut swarm = Swarm::new([DVec3::ZERO, high], 1.0, Chance::of(7, 0));
        assert_eq!(swarm.bumps.len(), 72);
        let (mut sum, mut number) = (DMat3::ZERO, 0.0);
        for _ in 0..4000 {
            for k in 0..25 {
                let p = DVec3::new(0.0, f64::from(k % 5), f64::from(k / 5));
                let u = root * swarm.at(p);
                sum += DMat3::from_cols(u * u.x, u * u.y, u * u.z);
                number += 1.0;
            }
            // All leave.
            swarm.goes_on(DVec3::X * 2.618);
        }
        let found = sum * (1.0 / number);
        for (found, asked) in [
            (found.x_axis.x, 2.7324),
            (found.y_axis.y, 0.95179),
            (found.z_axis.z, 1.4206),
            (found.x_axis.y, -0.72737),
            (found.x_axis.z, 0.0),
        ] {
            assert!((found - asked).abs() < 0.08, "{found} {asked}");
        }
    }

    /// Two places a half apart go together by the overlap of the tents.
    #[test]
    fn they_are_as_long_as_they_are_asked_to() {
        let mut swarm = Swarm::new([DVec3::ZERO, DVec3::Z * 2.0], 1.0, Chance::of(3, 0));
        let mut along = [0.0; 9];
        const STATES: usize = 20_000;
        for _ in 0..STATES {
            let first = swarm.at(DVec3::ZERO).x;
            for (k, sum) in along.iter_mut().enumerate() {
                *sum += first * swarm.at(DVec3::Z * (0.25 * k as f64)).x / STATES as f64;
            }
            swarm.goes_on(DVec3::X * 2.0);
        }
        let inner: f64 = along[1..8].iter().sum();
        let long = 0.25 * (0.5 * (along[0] + along[8]) + inner) / along[0];
        assert!((long - LONG).abs() < 0.05, "{long}");
    }

    #[test]
    fn the_same_seed_makes_the_same_eddies() {
        let of = |seed| Swarm::new([DVec3::ZERO, DVec3::ONE], 0.3, Chance::of(seed, 0));
        let p = DVec3::splat(0.4);
        assert_eq!(of(1).at(p), of(1).at(p));
        assert_ne!(of(1).at(p), of(2).at(p));
    }
}
