// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cast iron with flakes: it yields by each main pull and, several times
//! later, by the equivalent stress when pressed. Both surfaces have a curve of
//! their own. Design: `docs/design/special-laws.md`, "Cast iron".

use crate::pulls::split;
use crate::six::{elastic, inverse, symmetric, times, work, Six};
use crate::small::{solve, Four};
use crate::{Flow, Moduli};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

#[derive(Clone, Debug, PartialEq)]
pub struct CastIron {
    pub moduli: Moduli,
    /// The yield stress over the plastic strain of a pulled bar.
    pub pulled: Flow,
    /// And of a pressed one.
    pub pressed: Flow,
}

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 8] = [
    strain("plastic strain xx"),
    strain("plastic strain yy"),
    strain("plastic strain zz"),
    strain("plastic strain yz"),
    strain("plastic strain xz"),
    strain("plastic strain xy"),
    strain("plastic strain by pull"),
    strain("plastic strain by push"),
];
const PULLED: usize = 6;
const PRESSED: usize = 7;

/// The surfaces: a pull along each main direction, then the push.
const SURFACES: usize = 4;
const PUSH: usize = 3;

const LOST: PointFault = PointFault::Failed("cast iron finds no balance between pull and push");
const ROUNDS: usize = 60;

/// The state for what every surface gave.
struct Tried {
    main: [f64; 3],
    /// How far each surface is overstepped, MPa.
    over: Four,
    /// How each of them falls with what every surface gives.
    falls: [Four; SURFACES],
}

impl CastIron {
    fn tried(&self, trial: &[f64; 3], [pull, push]: [f64; 2], given: &Four) -> Tried {
        let Moduli { shear, bulk } = self.moduli;
        let mean = trial.iter().sum::<f64>() / 3.0;
        let sum: f64 = given[..PUSH].iter().sum();
        // The shape before the push shortens it.
        let shape: [f64; 3] =
            std::array::from_fn(|i| trial[i] - mean - 2.0 * shear * (given[i] - sum / 3.0));
        let size = (1.5 * shape.iter().map(|s| s * s).sum::<f64>()).sqrt();
        let left = size - 3.0 * shear * given[PUSH];
        let (part, n) = match size > 0.0 {
            true => (left / size, shape.map(|s| s / size)),
            false => (1.0, [0.0; 3]),
        };
        let mean = mean - bulk * sum;
        let main: [f64; 3] = std::array::from_fn(|i| part * shape[i] + mean);
        let [yields, hard] = self.pulled.at(pull + sum);
        let [bears, harder] = self.pressed.at(push + given[PUSH]);
        let mut over = [0.0; SURFACES];
        let mut falls = [[0.0; SURFACES]; SURFACES];
        for i in 0..PUSH {
            over[i] = main[i] - yields;
            for j in 0..PUSH {
                let same = if i == j { 1.0 } else { 0.0 };
                falls[i][j] = 2.0 * shear * part * (same - 1.0 / 3.0)
                    + 3.0 * shear * (1.0 - part) * n[i] * n[j]
                    + bulk
                    + hard;
            }
            falls[i][PUSH] = 3.0 * shear * n[i];
            falls[PUSH][i] = 3.0 * shear * n[i];
        }
        over[PUSH] = left - bears;
        falls[PUSH][PUSH] = 3.0 * shear + harder;
        Tried { main, over, falls }
    }

    /// What the surfaces `on` give so that none of them is overstepped.
    fn solved(
        &self,
        trial: &[f64; 3],
        kept: [f64; 2],
        on: &[bool; SURFACES],
        from: Four,
        tiny: f64,
    ) -> Option<Four> {
        let mut given = from;
        for k in 0..SURFACES {
            if !on[k] {
                given[k] = 0.0;
            }
        }
        for _ in 0..ROUNDS {
            let now = self.tried(trial, kept, &given);
            let off = (0..SURFACES).filter(|k| on[*k]).map(|k| now.over[k].abs());
            if kangal_field::largest(off) <= tiny {
                return Some(given);
            }
            // The surfaces that are off stand as equations of their own.
            let mut m = now.falls;
            let mut right = now.over;
            for k in 0..SURFACES {
                if !on[k] {
                    m[k] = [0.0; SURFACES];
                    m.iter_mut().for_each(|row| row[k] = 0.0);
                    m[k][k] = 1.0;
                    right[k] = 0.0;
                }
            }
            let more = solve(m, right)?;
            // Corners of the curves: a part of the way when it gets worse.
            let size = |g: &Four| {
                let t = self.tried(trial, kept, g);
                (0..SURFACES)
                    .filter(|k| on[*k])
                    .map(|k| t.over[k] * t.over[k])
                    .sum::<f64>()
            };
            let worst = size(&given);
            let mut part = 1.0;
            let next = loop {
                let next: Four = std::array::from_fn(|k| given[k] + part * more[k]);
                if part < 1e-3 || size(&next) < worst {
                    break next;
                }
                part *= 0.5;
            };
            given = next;
        }
        None
    }
}

impl PointLaw for CastIron {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            // Pulled, its flakes open.
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        if !(self.pulled.is_usable() && self.pressed.is_usable()) {
            Some("a curve of the cast iron does not begin above zero, or it falls")
        } else if self.pulled.at(0.0)[0] > self.pressed.at(0.0)[0] {
            Some("the cast iron would yield earlier pressed than pulled")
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
        let whole = elastic(self.moduli.shear, self.moduli.bulk);
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let start = times(&whole, &own);
        let axes = split(&start);
        let trial = axes.sizes;
        let before = [kept[PULLED], kept[PRESSED]];
        let first = self.pulled.at(before[0])[0];
        let tiny = 1e-10 * first;
        let mut given = [0.0; SURFACES];
        let mut now = self.tried(&trial, before, &given);
        if now.over.iter().all(|o| *o <= tiny) {
            return Ok(PointAnswer {
                stress: start,
                slope: step.slope.then_some(whole),
                stored: 0.5 * work(&start, &own),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        // Which surfaces give: those overstepped first, then one in or out.
        let mut on = now.over.map(|o| o > tiny);
        let mut settled = false;
        for _ in 0..ROUNDS {
            given = self.solved(&trial, before, &on, given, tiny).ok_or(LOST)?;
            let back = (0..SURFACES)
                .filter(|k| on[*k] && given[*k] < 0.0)
                .min_by(|a, b| given[*a].total_cmp(&given[*b]));
            if let Some(k) = back {
                on[k] = false;
                continue;
            }
            now = self.tried(&trial, before, &given);
            let most = (0..SURFACES)
                .filter(|k| !on[*k] && now.over[*k] > tiny)
                .max_by(|a, b| now.over[*a].total_cmp(&now.over[*b]));
            match most {
                Some(k) => on[k] = true,
                None => {
                    settled = true;
                    break;
                }
            }
        }
        if !settled {
            return Err(LOST);
        }
        let stress = axes.join(now.main);
        let soft = inverse(&whole).ok_or(LOST)?;
        let held = times(&soft, &stress);
        let gone: Six = std::array::from_fn(|k| own[k] - held[k]);
        for k in 0..6 {
            keeps[k] = kept[k] + gone[k];
        }
        let pulls: f64 = given[..PUSH].iter().sum();
        keeps[PULLED] = before[0] + pulls;
        keeps[PRESSED] = before[1] + given[PUSH];
        let slope = match step.slope {
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        Ok(PointAnswer {
            stress,
            slope,
            stored: 0.5 * work(&stress, &held),
            lost: work(&stress, &gone),
            flowed: pulls + given[PUSH],
            crept: 0.0,
        })
    }
}
