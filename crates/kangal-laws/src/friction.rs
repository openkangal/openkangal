// SPDX-License-Identifier: AGPL-3.0-or-later
//! Soil, sand and rock: what they bear in shear rises with the pressure on
//! them (Drucker and Prager 1952). Design: `docs/design/special-laws.md`,
//! "Ground".

use crate::six::{add_outer, as_strain, elastic, equivalent, shape, symmetric, trace, Matrix, Six};
use crate::{not_negative, positive, Moduli};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// It yields where `q + rise m = holds + hardens p`, with the equivalent
/// stress `q` and the mean stress `m`, pull positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Friction {
    pub moduli: Moduli,
    pub rise: f64,
    /// MPa.
    pub holds: f64,
    /// The volume it gains for each plastic strain.
    pub opens: f64,
    /// MPa.
    pub hardens: f64,
    /// The largest mean pull, MPa; endless: only the point of the cone.
    pub pull: f64,
}

pub(crate) const NUMBERS: [Number; 7] = [
    strain("plastic strain xx"),
    strain("plastic strain yy"),
    strain("plastic strain zz"),
    strain("plastic strain yz"),
    strain("plastic strain xz"),
    strain("plastic strain xy"),
    strain("plastic strain gathered"),
];
const GATHERED: usize = 6;
/// The part of the bulk modulus that is told where nothing holds, so that
/// the equations have an answer.
const LEAST: f64 = 1e-6;

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

/// Where the stress ended.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Side,
    /// At the point of the cone, by the part of the bulk modulus left there.
    Point(f64),
    /// At the cut for pull; with the side as well?
    Cut {
        side: bool,
    },
}

impl Friction {
    /// From the friction angle, the angle of opening (both in radians) and
    /// the cohesion. `edge` 0: the strength of a pressed test piece; 1: that
    /// of a pulled one, which is the lower.
    pub fn of_angles(
        moduli: Moduli,
        [friction, opening]: [f64; 2],
        cohesion: f64,
        edge: f64,
    ) -> Friction {
        let below = |sin: f64| 3.0 - sin + 2.0 * edge * sin;
        let (s, o) = (friction.sin(), opening.sin());
        Friction {
            moduli,
            rise: 6.0 * s / below(s),
            holds: 6.0 * cohesion * friction.cos() / below(s),
            opens: 6.0 * o / below(o),
            hardens: 0.0,
            pull: f64::INFINITY,
        }
    }

    /// The cone through the strengths pressed one way and pressed two ways.
    pub fn of_strengths(moduli: Moduli, one: f64, both: f64, opens: f64) -> Friction {
        let rise = 3.0 * (both - one) / (2.0 * both - one);
        Friction {
            moduli,
            rise,
            holds: one * (1.0 - rise / 3.0),
            opens,
            hardens: 0.0,
            pull: f64::INFINITY,
        }
    }

    /// The mean stress at the point of the cone for the elastic one `pull`,
    /// and how it goes with that. A cone without friction has none.
    fn point(&self, pull: f64, holds: f64) -> [f64; 2] {
        if self.rise <= 0.0 {
            return [f64::INFINITY, 0.0];
        }
        // It hardens by the volume it opens; one that does not open stays.
        let hardens = match self.opens > 0.0 {
            true => self.hardens / self.opens,
            false => 0.0,
        };
        let stiff = self.rise * self.moduli.bulk;
        let part = stiff / (stiff + hardens);
        [pull - part * (pull - holds / self.rise), 1.0 - part]
    }
}

impl PointLaw for Friction {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            // It opens where it flows.
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        if !not_negative(&[self.rise, self.opens, self.hardens]) || !positive(&[self.holds]) {
            Some("the cohesion of its law has to be above zero, and its angles not below zero")
        } else if !(self.pull > 0.0) {
            Some("the pull it bears is not above zero")
        } else if self.opens > self.rise {
            Some("it opens by a larger angle than that of its friction")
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
        let holds = self.holds + self.hardens * kept[GATHERED];
        let trial = shape(&own, shear);
        let pull = bulk * trace(&own);
        let size = equivalent(&trial);
        let whole = |s: &Six, m: f64| -> Six {
            std::array::from_fn(|k| if k < 3 { s[k] + m } else { s[k] })
        };
        let stored = |q: f64, m: f64| q * q / (6.0 * shear) + 0.5 * m * m / bulk;
        let over = size + self.rise * pull - holds;
        if over <= 0.0 && pull <= self.pull {
            return Ok(PointAnswer {
                stress: whole(&trial, pull),
                slope: step.slope.then(|| elastic(shear, bulk)),
                stored: stored(size, pull),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        // Back to the side of the cone.
        let below = 3.0 * shear + bulk * self.rise * self.opens + self.hardens;
        let mut d = over.max(0.0) / below;
        let mut mean = pull - bulk * self.opens * d;
        let mut end = End::Side;
        let [tip, stays] = self.point(pull, holds);
        let past = size - 3.0 * shear * d < 0.0;
        if past && tip <= self.pull {
            // No shear is left there.
            (mean, d) = (tip, size / (3.0 * shear));
            end = End::Point(stays);
        } else if past || mean > self.pull {
            mean = self.pull;
            // What the side still takes when the mean stress stands.
            let beyond = size + self.rise * mean - holds;
            d = (beyond / (3.0 * shear + self.hardens)).max(0.0);
            end = End::Cut { side: d > 0.0 };
        }
        d = d.min(size / (3.0 * shear));
        let left = size - 3.0 * shear * d;
        let part = if size > 0.0 { left / size } else { 0.0 };
        let stress = whole(&trial.map(|s| part * s), mean);
        // The volume it opened by, and the strain that goes with it.
        let opened = (pull - mean) / bulk;
        let root = 1.5f64.sqrt();
        // The direction of the trial, of length 1.
        let n: Six = match size > 0.0 {
            true => trial.map(|s| root * s / size),
            false => [0.0; 6],
        };
        let flow = as_strain(&n);
        for k in 0..6 {
            let even = if k < 3 { opened / 3.0 } else { 0.0 };
            keeps[k] = kept[k] + root * d * flow[k] + even;
        }
        // At the point the cone gives the strain by the volume.
        let gained = match end {
            End::Point(_) if self.opens > 0.0 => opened / self.opens,
            _ => d,
        };
        keeps[GATHERED] = kept[GATHERED] + gained;
        let slope = step.slope.then(|| {
            let b = 1.0 - part;
            let give = 2.0 * shear * root;
            let mut out: Matrix = elastic(shear * (1.0 - b), 0.0);
            match end {
                End::Side => {
                    add_volume(&mut out, bulk);
                    add_outer(&mut out, 2.0 * shear * b, &n, &n);
                    let with = |rise: f64| -> Six {
                        std::array::from_fn(|k| give * n[k] + if k < 3 { bulk * rise } else { 0.0 })
                    };
                    let (left, right) = (with(self.opens), with(self.rise));
                    add_outer(&mut out, -1.0 / below, &left, &right);
                }
                End::Point(stays) => {
                    out = [[0.0; 6]; 6];
                    add_volume(&mut out, stays.max(LEAST) * bulk);
                }
                End::Cut { side } => {
                    let falls = match side && left > 0.0 {
                        true => give * give / (3.0 * shear + self.hardens),
                        false => 0.0,
                    };
                    if left > 0.0 {
                        add_outer(&mut out, 2.0 * shear * b - falls, &n, &n);
                    }
                    add_volume(&mut out, LEAST * bulk);
                }
            }
            symmetric(&out)
        });
        Ok(PointAnswer {
            stress,
            slope,
            stored: stored(left, mean),
            lost: left * d + mean * opened,
            flowed: gained,
            crept: 0.0,
        })
    }
}

fn add_volume(m: &mut Matrix, bulk: f64) {
    for row in &mut m[..3] {
        row[..3].iter_mut().for_each(|v| *v += bulk);
    }
}
