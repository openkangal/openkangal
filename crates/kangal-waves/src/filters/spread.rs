// SPDX-License-Identifier: AGPL-3.0-or-later
//! How many of many circuits do what is wanted when their parts are not quite
//! what is written on them, and which part matters.

use super::{Circuit, Element, Quality};
use crate::decibel;

/// What has to hold at one frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    /// Hz.
    pub frequency: f64,
    /// dB: held back at the most, or at the least.
    pub most: bool,
    pub level: f64,
}

/// How values lie about what they should be; the number is a part of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    /// Anywhere within it alike.
    Even(f64),
    /// By the bell curve with this deviation.
    Normal(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Yield {
    /// The part of all circuits that hold every limit, and how far off the
    /// count may be.
    pub good: f64,
    pub error: f64,
    /// For each value in turn, how many dB more are held back at each limit
    /// when it is larger by one part of 1.
    pub slopes: Vec<Vec<f64>>,
}

/// Sebastiano Vigna's generator: the same numbers in every run.
struct Chance(u64);

impl Chance {
    /// From 0 to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) as f64 / u64::MAX as f64
    }

    fn drawn(&mut self, spread: Spread) -> f64 {
        match spread {
            Spread::Even(by) => 1.0 + by * (2.0 * self.next() - 1.0),
            Spread::Normal(by) => {
                let size = (-2.0 * self.next().max(1e-300).ln()).sqrt();
                1.0 + by * size * (std::f64::consts::TAU * self.next()).cos()
            }
        }
    }
}

/// Every value of the circuit times what `by` says of it.
fn changed(c: &Circuit, by: &mut dyn FnMut() -> f64) -> Circuit {
    let mut out = c.clone();
    for b in &mut out.branches {
        b.element = match b.element {
            Element::Coil(l) => Element::Coil(l * by()),
            Element::Capacitor(c) => Element::Capacitor(c * by()),
            Element::InSeries(l, c) => Element::InSeries(l * by(), c * by()),
            Element::SideBySide(l, c) => Element::SideBySide(l * by(), c * by()),
        };
    }
    out
}

/// The values of a circuit: each coil and each capacitor.
pub fn values(c: &Circuit) -> usize {
    let mut count = 0;
    changed(c, &mut || {
        count += 1;
        1.0
    });
    count
}

pub fn yields(
    c: &Circuit,
    quality: &Quality,
    spread: Spread,
    limits: &[Limit],
    draws: usize,
) -> Yield {
    let held = |c: &Circuit, l: &Limit| -decibel(c.at(l.frequency, quality).at(1, 0));
    let holds = |c: &Circuit| {
        limits.iter().all(|l| match l.most {
            true => held(c, l) <= l.level,
            false => held(c, l) >= l.level,
        })
    };
    let mut chance = Chance(1);
    let good = (0..draws)
        .filter(|_| holds(&changed(c, &mut || chance.drawn(spread))))
        .count();
    let part = good as f64 / draws.max(1) as f64;
    const STEP: f64 = 1e-5;
    let slope = |k: usize| {
        let mut at = 0;
        let more = changed(c, &mut || {
            at += 1;
            1.0 + if at == k + 1 { STEP } else { 0.0 }
        });
        let of = |l: &Limit| (held(&more, l) - held(c, l)) / STEP;
        limits.iter().map(of).collect()
    };
    Yield {
        good: part,
        error: (part * (1.0 - part) / draws.max(1) as f64).sqrt(),
        slopes: (0..values(c)).map(slope).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::{Filter, Pass, Response};
    use std::f64::consts::TAU;

    /// 1, 2, 1, each within 10 %: 0.779 of them lose less than 3.5 dB at the
    /// edge.
    #[test]
    fn a_count_of_circuits() {
        let filter = Filter {
            response: Response::Flat,
            order: 3,
            pass: Pass::Below(1.0 / TAU),
            resistance: 1.0,
            starts_across: true,
        };
        let c = filter.circuit().unwrap();
        let limit = Limit {
            frequency: 1.0 / TAU,
            most: true,
            level: 3.5,
        };
        let q = Quality::default();
        let y = yields(&c, &q, Spread::Even(0.1), &[limit], 20_000);
        assert!((y.good - 0.779).abs() < 4.0 * y.error, "{y:?}");
        assert!(y.error < 0.004);
        for (s, known) in y.slopes.iter().zip([2.1715, 8.6859, 2.1715]) {
            assert!((s[0] - known).abs() < 1e-3, "{y:?}");
        }
        assert_eq!(values(&c), 3);
        let none = yields(&c, &q, Spread::Normal(1e-9), &[limit], 100);
        assert_eq!((none.good, none.error), (1.0, 0.0));
    }
}
