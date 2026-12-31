// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal under cycles of load: the middle of its yield surface is the sum of
//! up to three parts that each run towards an end of their own (Armstrong and
//! Frederick 1966, Chaboche 1986). A step has one unknown, the plastic strain
//! it adds. Design: `docs/design/special-laws.md`, "Yield that drifts".

use crate::six::{add_outer, as_strain, double, elastic, equivalent, shape, symmetric, trace, Six};
use crate::{not_negative, Flow, Moduli};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// The most parts of the middle.
pub const MIDDLES: usize = 3;

/// One part of the middle: it moves by `2/3 stiffness` for the plastic strain
/// and forgets `forgets` of itself for the equivalent one. Its end is
/// `stiffness / forgets`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Middle {
    /// MPa.
    pub stiffness: f64,
    pub forgets: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drifting {
    pub moduli: Moduli,
    /// The half width of the yield surface: the curve of a pull less what the
    /// middles carry of it.
    pub flow: Flow,
    pub middles: [Middle; MIDDLES],
    /// The longest step: plastic strain times the largest `forgets`. The error
    /// of a loop falls with it in a straight line, 2 % at a half.
    pub longest: f64,
}

impl Drifting {
    pub const LONGEST: f64 = 0.5;
}

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const fn middle(name: &'static str) -> Number {
    Number { name, unit: "MPa" }
}

const NUMBERS: [Number; 25] = [
    strain("plastic strain xx"),
    strain("plastic strain yy"),
    strain("plastic strain zz"),
    strain("plastic strain yz"),
    strain("plastic strain xz"),
    strain("plastic strain xy"),
    middle("first middle xx"),
    middle("first middle yy"),
    middle("first middle zz"),
    middle("first middle yz"),
    middle("first middle xz"),
    middle("first middle xy"),
    middle("second middle xx"),
    middle("second middle yy"),
    middle("second middle zz"),
    middle("second middle yz"),
    middle("second middle xz"),
    middle("second middle xy"),
    middle("third middle xx"),
    middle("third middle yy"),
    middle("third middle zz"),
    middle("third middle yz"),
    middle("third middle xz"),
    middle("third middle xy"),
    strain("equivalent plastic strain"),
];
const GATHERED: usize = 24;
const ROUNDS: usize = 80;

/// The state of the search at a plastic strain `d` of the step.
struct Tried {
    /// From the middle to the stress.
    over: Six,
    /// Its equivalent size.
    size: f64,
    /// How `over` changes with `d`.
    change: Six,
    /// What is left of the balance, and how fast it falls.
    rest: f64,
    fall: f64,
}

impl Drifting {
    fn tried(&self, trial: &Six, before: &[Six; MIDDLES], gathered: f64, d: f64) -> Tried {
        let (mut over, mut change) = (*trial, [0.0; 6]);
        let (mut carried, mut stiff) = (0.0, 0.0);
        for (m, a) in self.middles.iter().zip(before) {
            let left = 1.0 / (1.0 + m.forgets * d);
            for k in 0..6 {
                over[k] -= left * a[k];
                change[k] += m.forgets * left * left * a[k];
            }
            carried += m.stiffness * d * left;
            stiff += m.stiffness * left * left;
        }
        let size = equivalent(&over);
        let shear = 3.0 * self.moduli.shear;
        let [now, slope] = self.flow.at(gathered + d);
        // How the size changes with `d`: 3/2 over : change / size.
        let turns = match size > 0.0 {
            true => 1.5 * double(&over, &change) / size,
            false => 0.0,
        };
        Tried {
            rest: size - now - shear * d - carried,
            fall: slope + shear + stiff - turns,
            over,
            size,
            change,
        }
    }

    /// The plastic strain of the step.
    fn flows(&self, trial: &Six, before: &[Six; MIDDLES], gathered: f64) -> Option<(f64, Tried)> {
        let mut now = self.tried(trial, before, gathered, 0.0);
        let first = self.flow.at(0.0)[0];
        // An end where nothing is left of the balance.
        let (mut low, mut high) = (0.0, now.size / (3.0 * self.moduli.shear));
        while self.tried(trial, before, gathered, high).rest > 0.0 {
            low = high;
            high *= 2.0;
            if !high.is_finite() {
                return None;
            }
        }
        let mut d = 0.0;
        for _ in 0..ROUNDS {
            if now.rest.abs() <= 1e-12 * first || high - low <= 1e-15 * high {
                return Some((d, now));
            }
            if now.rest > 0.0 {
                low = d;
            } else {
                high = d;
            }
            let next = d + now.rest / now.fall;
            d = match next > low && next < high {
                true => next,
                false => 0.5 * (low + high),
            };
            now = self.tried(trial, before, gathered, d);
        }
        (now.rest.abs() <= 1e-8 * first).then_some((d, now))
    }

    /// The energy the middles hold, given back when the metal flows back.
    fn held(&self, middles: &[Six; MIDDLES]) -> f64 {
        let own = |(m, a): (&Middle, &Six)| match m.stiffness > 0.0 {
            true => 0.75 * double(a, a) / m.stiffness,
            false => 0.0,
        };
        self.middles.iter().zip(middles).map(own).sum()
    }
}

fn middles_of(kept: &[f64]) -> [Six; MIDDLES] {
    std::array::from_fn(|m| std::array::from_fn(|k| kept[6 + 6 * m + k]))
}

impl PointLaw for Drifting {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            shares_volume: true,
            needs_time: false,
            // Its slope is off by some thousandths from that; the mean is
            // given and a balance takes a round more.
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let fine = |m: &Middle| not_negative(&[m.stiffness, m.forgets]);
        if !self.flow.is_usable() {
            Some("the first yield stress of its drifting law is not above zero, or its curve falls")
        } else if !self.middles.iter().all(fine) {
            Some("a stiffness or a rate of its drifting law is below zero")
        } else {
            None
        }
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let Moduli { shear, bulk } = self.moduli;
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let trial = shape(&own, shear);
        let before = middles_of(kept);
        let swell = trace(&step.strain);
        let whole = |deviator: &Six| -> Six {
            std::array::from_fn(|k| deviator[k] + if k < 3 { bulk * swell } else { 0.0 })
        };
        let elastic_energy = |s: &Six| double(s, s) / (4.0 * shear) + 0.5 * bulk * swell * swell;
        let start = self.tried(&trial, &before, kept[GATHERED], 0.0);
        if start.rest <= 0.0 {
            return Ok(PointAnswer {
                stress: whole(&trial),
                slope: step.slope.then(|| elastic(shear, bulk)),
                stored: elastic_energy(&trial) + self.held(&before),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        let (d, end) = self
            .flows(&trial, &before, kept[GATHERED])
            .ok_or(PointFault::Failed("its drifting yield finds no balance"))?;
        let quick = self.middles.iter().map(|m| m.forgets).fold(0.0, f64::max);
        if d * quick > self.longest {
            return Err(PointFault::TooLong(0.9 * self.longest / (d * quick)));
        }
        let root = 1.5f64.sqrt();
        let length = end.size / root;
        let n = end.over.map(|v| v / length);
        let stress: Six = std::array::from_fn(|k| trial[k] - 2.0 * shear * root * d * n[k]);
        let flow = as_strain(&n);
        for k in 0..6 {
            keeps[k] = kept[k] + root * d * flow[k];
        }
        let mut after = before;
        for (at, (m, a)) in self.middles.iter().zip(&mut after).enumerate() {
            let left = 1.0 / (1.0 + m.forgets * d);
            for k in 0..6 {
                a[k] = left * (a[k] + (2.0f64 / 3.0).sqrt() * m.stiffness * d * n[k]);
                keeps[6 + 6 * at + k] = a[k];
            }
        }
        keeps[GATHERED] = kept[GATHERED] + d;
        let held = self.held(&after);
        let slope = step.slope.then(|| {
            // How `n` turns with `d`, times the length of `over`.
            let along = double(&n, &end.change);
            let turns: Six = std::array::from_fn(|k| end.change[k] - n[k] * along);
            let back: Six = std::array::from_fn(|k| n[k] + d * turns[k] / length);
            let mut out = elastic(shear, bulk);
            let give = 2.0 * shear * root;
            add_outer(&mut out, -give * give / end.fall, &back, &n);
            // - give 2 G d / |X| (Pd - n nᵀ)
            let round = give * 2.0 * shear * d / length;
            let unit = elastic(0.5, 0.0);
            for (row, unit) in out.iter_mut().zip(&unit) {
                row.iter_mut().zip(unit).for_each(|(v, u)| *v -= round * u);
            }
            add_outer(&mut out, round, &n, &n);
            symmetric(&out)
        });
        Ok(PointAnswer {
            stress: whole(&stress),
            slope,
            stored: elastic_energy(&stress) + held,
            lost: root * d * double(&stress, &n) - (held - self.held(&before)),
            flowed: d,
            crept: 0.0,
        })
    }
}
