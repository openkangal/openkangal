// SPDX-License-Identifier: AGPL-3.0-or-later
//! A metal that breaks by the state of stress it flows in: damage adds up
//! share by share, and from 1 on the point lets go, at once or over the
//! energy of a crack. It goes around any law that flows. Design:
//! `docs/design/special-laws.md`, "Breaking by the state of stress".

use crate::positive;
use crate::six::{state, symmetric, trace, Six};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, OwnLaw, PointAnswer, PointFault, PointLaw, PointStep,
    MOST_NUMBERS,
};

/// `[mean stress over the equivalent one, plastic strain at break]`, straight
/// between, the ends held.
type Points = Vec<[f64; 2]>;

/// The plastic strain at break by the state of stress.
#[derive(Clone, Debug, PartialEq)]
pub enum BreakRule {
    /// Points for bars pulled, for shear, and for bars pressed; between them
    /// by the shape of the stress.
    Points {
        pulled: Points,
        sheared: Points,
        pressed: Points,
    },
    /// `(d1 + d2 exp(d3 eta)) (1 + d4 ln(v / speed)) (1 + d5 hot)`, `hot` the
    /// temperature from that of the values (0) to melting (1).
    Formula { d: [f64; 5], speed: f64, hot: f64 },
    /// It breaks on the plane where the shear and `friction` times the pull
    /// on it reach `strength`; the metal flows by `flows p^exponent`.
    Plane {
        friction: f64,
        strength: f64,
        flows: f64,
        exponent: f64,
    },
}

fn on(points: &Points, x: f64) -> f64 {
    let next = points.partition_point(|p| p[0] <= x);
    match (next.checked_sub(1).map(|k| points[k]), points.get(next)) {
        (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]),
        (Some(one), None) => one[1],
        (None, Some(one)) => one[1],
        (None, None) => f64::INFINITY,
    }
}

impl BreakRule {
    /// For the mean stress over the equivalent one, the shape of the stress
    /// (1 pulled, 0 sheared, -1 pressed) and the speed of the plastic strain;
    /// endless: it does not break so.
    pub fn strain(&self, [eta, shape]: [f64; 2], speed: f64) -> f64 {
        let out = match self {
            BreakRule::Points {
                pulled,
                sheared,
                pressed,
            } => {
                let middle = on(sheared, eta);
                let end = on(if shape > 0.0 { pulled } else { pressed }, eta);
                middle + shape.abs() * (end - middle)
            }
            BreakRule::Formula {
                d,
                speed: from,
                hot,
            } => {
                let by_speed = 1.0 + d[3] * (speed / from).max(1.0).ln();
                (d[0] + d[1] * (d[2] * eta).exp()) * by_speed * (1.0 + d[4] * hot)
            }
            BreakRule::Plane {
                friction,
                strength,
                flows,
                exponent,
            } => {
                let used = plane(*friction, [eta, shape]);
                match used > 0.0 {
                    true => (flows / strength * used).powf(-1.0 / exponent),
                    false => f64::INFINITY,
                }
            }
        };
        // Written so that what is no number breaks nothing in silence: the
        // answer is refused.
        if out <= 0.0 {
            f64::INFINITY
        } else {
            out
        }
    }

    fn is_usable(&self) -> bool {
        let sound = |points: &Points| {
            !points.is_empty()
                && points.windows(2).all(|w| w[1][0] > w[0][0])
                && points.iter().all(|p| p[0].is_finite() && positive(&[p[1]]))
        };
        match self {
            BreakRule::Points {
                pulled,
                sheared,
                pressed,
            } => sound(pulled) && sound(sheared) && sound(pressed),
            BreakRule::Formula { d, speed, hot } => {
                d.iter().all(|v| v.is_finite()) && positive(&[*speed]) && hot.is_finite()
            }
            BreakRule::Plane {
                friction,
                strength,
                flows,
                exponent,
            } => *friction >= 0.0 && positive(&[*strength, *flows, *exponent]),
        }
    }
}

/// The shear and `friction` times the pull on the worst plane, over the
/// equivalent stress.
fn plane(friction: f64, [eta, shape]: [f64; 2]) -> f64 {
    let turn = shape * std::f64::consts::PI / 6.0;
    let wide = ((1.0 + friction * friction) / 3.0).sqrt();
    wide * turn.cos() + friction * (eta + turn.sin() / 3.0)
}

/// `law` with an end.
#[derive(Clone, Debug)]
pub struct Breaking {
    law: OwnLaw,
    pub rule: BreakRule,
    /// It never breaks where the mean stress over the equivalent one is below
    /// this; minus endless: everywhere.
    pub none_below: f64,
    /// The energy a crack takes by its area, N/mm; 0: it lets go at once.
    pub energy: f64,
    /// The size of the elements the strains were found with, mm, and the
    /// plastic strain at which a neck begins: beyond that the strain at break
    /// goes with the size.
    pub fitted: Option<[f64; 2]>,
    numbers: &'static [Number],
}

/// Behind the numbers of the law itself.
const MORE: [Number; 4] = [
    Number {
        name: "damage",
        unit: "",
    },
    Number {
        name: "plastic strain since it lets go",
        unit: "",
    },
    Number {
        name: "strength where it let go",
        unit: "MPa",
    },
    Number {
        name: "share let go",
        unit: "",
    },
];
const DAMAGE: usize = 0;
const SINCE: usize = 1;
const STRENGTH: usize = 2;
const GONE: usize = 3;

/// The share that is let go at most: the rest goes with the element.
const LAST: f64 = 0.99;
/// The share it may let go in one step of a study with equations.
const LONGEST: f64 = 0.1;

impl Breaking {
    /// `None`: `law` keeps too much already, or lets go by itself.
    pub fn new(law: OwnLaw, rule: BreakRule) -> Option<Breaking> {
        let own = law.about().numbers;
        if own.len() + MORE.len() > MOST_NUMBERS || law.about().lets_go.is_some() {
            return None;
        }
        // The names stand as long as the program: some hundred bytes for a
        // body of a run.
        let numbers = Vec::leak([own, &MORE[..]].concat());
        Some(Breaking {
            law,
            rule,
            none_below: f64::NEG_INFINITY,
            energy: 0.0,
            fitted: None,
            numbers,
        })
    }

    /// The plastic strain at break in an element of this size.
    fn ends_at(&self, state: [f64; 2], speed: f64, size: f64) -> f64 {
        if state[0] < self.none_below {
            return f64::INFINITY;
        }
        let strain = self.rule.strain(state, speed);
        match self.fitted {
            Some([fitted, neck]) if size > 0.0 && strain > neck => {
                neck + (strain - neck) * fitted / size
            }
            _ => strain,
        }
    }
}

impl PointLaw for Breaking {
    fn about(&self) -> About {
        About {
            numbers: self.numbers,
            lets_go: Some(self.law.about().numbers.len() + GONE),
            ..self.law.about()
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let fitted = |[size, neck]: [f64; 2]| positive(&[size]) && neck >= 0.0 && neck.is_finite();
        if let Some(why) = self.law.unusable() {
            Some(why)
        } else if !self.rule.is_usable() {
            Some("a value of how it breaks by the state of stress is not usable")
        } else if !(self.energy >= 0.0 && self.energy.is_finite()) {
            Some("the energy of a crack is below zero")
        } else if !self.fitted.is_none_or(fitted) || self.none_below.is_nan() {
            Some("the size of element its strains at break were found with is not usable")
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
        let about = self.law.about();
        let count = about.numbers.len();
        let (inner, more) = kept.split_at(count);
        let (inner_keeps, own) = keeps.split_at_mut(count);
        let mut out = self.law.answer(step, inner, inner_keeps)?;
        let mean = trace(&out.stress) / 3.0;
        let now = state(&out.stress, step.mean.unwrap_or(mean));
        let speed = match step.seconds > 0.0 {
            true => out.flowed / step.seconds,
            false => 0.0,
        };
        let mut since = more[SINCE];
        if let Some(state) = now.filter(|_| out.flowed > 0.0) {
            let ends = self.ends_at(state, speed, step.size);
            let before = more[DAMAGE];
            own[DAMAGE] = before + out.flowed / ends;
            if before >= 1.0 {
                since += out.flowed;
            } else if own[DAMAGE] >= 1.0 {
                // The rest of the step after it was used up.
                since = out.flowed * (own[DAMAGE] - 1.0) / (own[DAMAGE] - before);
                own[STRENGTH] = step_size(&out.stress);
            }
        }
        own[SINCE] = since;
        if self.energy == 0.0 {
            own[GONE] = own[DAMAGE];
            return Ok(out);
        }
        if own[STRENGTH] == 0.0 {
            return Ok(out);
        }
        if !(step.size > 0.0) {
            return Err(PointFault::Failed(
                "to let go over an energy it needs the size of the element",
            ));
        }
        let way = 2.0 * self.energy / own[STRENGTH];
        own[GONE] = (step.size * since / way / LAST).min(1.0);
        let (share, before) = (LAST * own[GONE], LAST * more[GONE]);
        if step.slope && share - before > LONGEST {
            return Err(PointFault::TooLong(0.9 * LONGEST / (share - before)));
        }
        // Where the change of volume is shared its mean stress stays until the
        // element goes.
        let stays = if about.shares_volume { mean } else { 0.0 };
        let left = 1.0 - share;
        for (k, s) in out.stress.iter_mut().enumerate() {
            let even = if k < 3 { stays } else { 0.0 };
            *s = left * (*s - even) + even;
        }
        let swell = trace(&step.strain);
        let even = match about.shares_volume {
            true => 0.5 * about.bulk * swell * swell,
            false => 0.0,
        };
        let shape = out.stored - even;
        out.stored = left * shape + even;
        out.lost = out.lost * (1.0 - 0.5 * (share + before)) + (share - before) * shape;
        if step.slope {
            out.slope = match (out.slope, share > before) {
                (Some(own), false) => Some(softer(&own, left, about)),
                _ => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            };
        }
        Ok(out)
    }
}

/// The equivalent stress.
fn step_size(stress: &Six) -> f64 {
    let mean = trace(stress) / 3.0;
    let shape = std::array::from_fn(|k| if k < 3 { stress[k] - mean } else { stress[k] });
    crate::six::equivalent(&shape)
}

/// The slope with the part `left`, that of a shared change of volume whole.
fn softer(slope: &[[f64; 6]; 6], left: f64, about: About) -> [[f64; 6]; 6] {
    let bulk = if about.shares_volume { about.bulk } else { 0.0 };
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let even = if i < 3 && j < 3 { bulk } else { 0.0 };
            left * (slope[i][j] - even) + even
        })
    })
}

#[cfg(test)]
#[path = "breaking_tests.rs"]
mod tests;
