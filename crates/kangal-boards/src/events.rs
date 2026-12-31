// SPDX-License-Identifier: AGPL-3.0-or-later
//! A whole life of events (docs/design/boards.md, "A life of events"): every
//! event uses up a part of the life of every place that can fail (Miner), and
//! the places race (Weibull).

use std::f64::consts::LN_2;

/// A place that can fail in one way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    /// The share of the life used up in a year: the sum over the events of how
    /// often one comes a year over the cycles until half have failed.
    pub yearly: f64,
    /// How little lives scatter: the Weibull slope.
    pub slope: f64,
}

impl Wear {
    /// Of events that come so often a year and are borne so often until half
    /// have failed.
    pub fn of(events: impl IntoIterator<Item = [f64; 2]>, slope: f64) -> Wear {
        let yearly = events.into_iter().map(|[often, half]| often / half).sum();
        Wear { yearly, slope }
    }

    /// Years until the share `q` has failed; infinite when nothing wears it.
    pub fn until(&self, q: f64) -> f64 {
        self.after(-(-q).ln_1p() / LN_2)
    }

    /// Years until its part of the race is `part` times that of half.
    fn after(&self, part: f64) -> f64 {
        part.powf(self.slope.recip()) / self.yearly
    }
}

/// How far the race is after `years`: minus the logarithm of the share that
/// still works, over ln 2.
fn raced(all: &[Wear], years: f64) -> f64 {
    let own = |w: &Wear| (w.yearly * years).powf(w.slope);
    all.iter().map(own).sum()
}

/// The share of boards with at least one failure after `years`, when nothing
/// fails because something else has.
pub fn failed(all: &[Wear], years: f64) -> f64 {
    -(-LN_2 * raced(all, years)).exp_m1()
}

/// Years until the share `q` of the boards has a failure; infinite when
/// nothing wears them.
pub fn until(all: &[Wear], q: f64) -> f64 {
    let worn: Vec<Wear> = all.iter().filter(|w| w.yearly > 0.0).copied().collect();
    let part = -(-q).ln_1p() / LN_2;
    let first = |part: f64| {
        let each = worn.iter().map(|w| w.after(part));
        each.fold(f64::INFINITY, f64::min)
    };
    // The first one alone would take at least as long; were all as quick as
    // it, each would have an equal part.
    let [mut low, mut high] = [first(part / worn.len().max(1) as f64), first(part)];
    if !(high.is_finite() && low > 0.0) {
        return high;
    }
    for _ in 0..80 {
        let middle = (low * high).sqrt();
        if raced(&worn, middle) < part {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solder::{Alloy, Cycle, Joint, Soldered};

    fn near(got: f64, want: f64, by: f64) {
        assert!((got / want - 1.0).abs() < by, "{got} for {want}");
    }

    /// Switched on and off every day, and 50 days between winter and summer:
    /// worked out by hand.
    #[test]
    fn two_kinds_of_days_wear_one_joint() {
        let ball = Soldered {
            alloy: Alloy::Sac305,
            joint: Joint::Leadless { height: 0.25 },
            reach: 5.0,
            part: 6e-6,
            board: 14e-6,
            factor: 1.0,
        };
        let half = |both: [f64; 2], dwell: f64| {
            let c = Cycle {
                part: both,
                board: both,
                dwell,
            };
            ball.life(&c).unwrap().half
        };
        let (daily, seasons) = (half([20.0, 80.0], 480.0), half([-20.0, 60.0], 120.0));
        near(daily, 3133.9, 1e-4);
        near(seasons, 3984.2, 1e-4);
        let w = Wear::of([[365.0, daily], [50.0, seasons]], 4.0);
        near(w.yearly, 0.129_016, 1e-4);
        near(w.until(0.5), 7.751, 1e-3);
        near(until(&[w], 0.5), 7.751, 1e-3);
        near(until(&[w], 0.01), 2.690, 1e-3);
        near(failed(&[w], 10.0), 0.853_46, 1e-4);
    }

    #[test]
    fn places_that_race_fail_sooner_together() {
        // 2 % and 1 % after a year.
        let of = |q: f64| Wear {
            yearly: (-(-q).ln_1p() / LN_2).sqrt(),
            slope: 2.0,
        };
        let both = [of(0.02), of(0.01)];
        near(failed(&both, 1.0), 0.0298, 1e-9);
        near(until(&both, 0.0298), 1.0, 1e-9);
        assert!(until(&both, 0.5) < both[0].until(0.5));
        // One that nothing wears takes no part.
        let still = Wear {
            yearly: 0.0,
            slope: 4.0,
        };
        near(until(&[both[0], still], 0.02), 1.0, 1e-9);
        assert_eq!(until(&[still], 0.5), f64::INFINITY);
        assert_eq!(until(&[], 0.5), f64::INFINITY);
        assert_eq!(failed(&[still], 5.0), 0.0);
    }
}
