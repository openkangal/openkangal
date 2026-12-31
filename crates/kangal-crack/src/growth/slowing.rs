// SPDX-License-Identifier: AGPL-3.0-or-later
//! A large load leaves a zone before the front that has yielded and presses
//! it shut: cycles after it grow the crack more slowly until the front has
//! gone through (O. E. Wheeler, Spectrum Loading and Crack Growth, Journal of
//! Basic Engineering 94, 1972; docs/design/cracks.md, "Unlike loads").
//!
//! A cycle whose own zone `r` ends before the edge `E` of the furthest one,
//! both from the front, grows `(r / E)^m` of what it would alone. Over a
//! block of like cycles that is integrated exactly.

use super::law::Law;
use super::run::Block;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slowing {
    /// Of Wheeler, from tests with a like mix of loads: 0 slows nothing.
    pub exponent: f64,
    /// MPa.
    pub yields: f64,
}

/// Walks through a repeat until what one leaves behind is what the next one
/// finds, so often at most.
const ROUNDS: usize = 40;
const SETTLED: f64 = 1e-9;

impl Slowing {
    pub(super) fn is_usable(&self) -> bool {
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        sound(self.exponent) && sound(self.yields) && self.yields > 0.0
    }

    /// How far before the front it yields, mm: to where the stress
    /// `K / sqrt(2 pi r)` before the front has fallen to the yield strength
    /// (G. R. Irwin), as at the face of a part. Inside a thick one the zone is
    /// smaller. That counts only after a rare large load: of loads that come
    /// again soon only the ratio of the zones slows.
    fn zone(&self, k: f64) -> f64 {
        (k.max(0.0) / self.yields).powi(2) / (2.0 * PI)
    }

    /// mm in one of many equal repeats of `blocks` where the load of the case
    /// gives `k`.
    pub(super) fn rate(&self, law: &Law, blocks: &[Block], k: f64) -> f64 {
        let mut edge = 0.0;
        for _ in 0..ROUNDS {
            let (mut grown, before) = (0.0, edge);
            for b in blocks {
                let each = law.growth(b.most * k, b.ratio);
                if !each.is_finite() {
                    return each;
                }
                let (more, left) = self.block(edge, self.zone(b.most * k), each, b.cycles);
                grown += more;
                edge = left;
            }
            if (edge - before).abs() <= SETTLED * edge {
                return grown;
            }
        }
        // They still differ a little: without the first ones, that is enough.
        let own = blocks.iter().fold((0.0, edge), |(grown, edge), b| {
            let each = law.growth(b.most * k, b.ratio);
            let (more, left) = self.block(edge, self.zone(b.most * k), each, b.cycles);
            (grown + more, left)
        });
        own.0
    }

    /// How far `cycles` cycles with the zone `own` that grow `each` alone
    /// come while the furthest zone ends at `edge`; and where it ends then.
    fn block(&self, edge: f64, own: f64, each: f64, cycles: f64) -> (f64, f64) {
        if own >= edge || each <= 0.0 {
            return (each * cycles, edge.max(own));
        }
        // dx/dn = each (own / (edge - x))^m.
        let power = self.exponent + 1.0;
        let work = each * own.powf(self.exponent);
        let out_of_it = (edge.powf(power) - own.powf(power)) / (power * work);
        if cycles >= out_of_it {
            return (edge - own + each * (cycles - out_of_it), own);
        }
        let share = power * work * cycles / edge.powf(power);
        let grown = -edge * ((-share).ln_1p() / power).exp_m1();
        (grown, edge - grown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: Slowing = Slowing {
        exponent: 1.5,
        yields: 300.0,
    };

    /// Cycle by cycle after one large load, into and out of its zone.
    #[test]
    fn a_block_is_the_sum_of_its_cycles() {
        let (edge, own, each) = (1.0, 0.25, 1e-4);
        for cycles in [100, 20_000, 60_000] {
            let (mut x, mut end): (f64, f64) = (0.0, edge);
            for _ in 0..cycles {
                let left = end - x;
                if own >= left {
                    end = x + own;
                }
                x += each * (own / (end - x)).powf(OWN.exponent);
            }
            let (grown, _) = OWN.block(edge, own, each, f64::from(cycles));
            assert!((grown / x - 1.0).abs() < 1e-3, "{cycles}: {grown} for {x}");
        }
    }

    /// K 600 and one load 1.67 times as large in steel that yields at 350 MPa:
    /// zones of 0.46772065 and 1.30442612 mm, and with the exponent 2 the
    /// first cycle after it grows 0.12856836 of its own.
    #[test]
    fn the_zones_are_those_of_a_thin_part() {
        let own = Slowing {
            exponent: 2.0,
            yields: 350.0,
        };
        let (small, large) = (own.zone(600.0), own.zone(1.67 * 600.0));
        assert!((small - 0.467_720_65).abs() < 1e-7 && (large - 1.304_426_12).abs() < 1e-7);
        let (grown, _) = own.block(large, small, 1e-6, 1.0);
        assert!((grown / 1e-6 - 0.128_568_36).abs() < 1e-5, "{grown}");
    }

    #[test]
    fn like_loads_do_not_slow_each_other() {
        let law = Law::paris(1.65e-11, 3.0);
        let same = Block {
            most: 1.0,
            ratio: 0.0,
            cycles: 7.0,
        };
        let got = OWN.rate(&law, &[same, same], 500.0);
        let want = 14.0 * law.growth(500.0, 0.0);
        assert!((got / want - 1.0).abs() < 1e-12);
    }

    #[test]
    fn an_exponent_of_nothing_slows_nothing() {
        let law = Law::paris(1.65e-11, 3.0);
        let of = |most: f64, cycles: f64| Block {
            most,
            ratio: 0.1,
            cycles,
        };
        let blocks = [of(1.0, 1.0), of(0.6, 500.0)];
        let none = Slowing {
            exponent: 0.0,
            ..OWN
        };
        let want: f64 = (blocks.iter())
            .map(|b| b.cycles * law.growth(b.most * 400.0, b.ratio))
            .sum();
        assert!((none.rate(&law, &blocks, 400.0) / want - 1.0).abs() < 1e-9);
        assert!(OWN.rate(&law, &blocks, 400.0) < 0.5 * want);
    }
}
