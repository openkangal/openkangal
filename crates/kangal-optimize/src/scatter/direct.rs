// SPDX-License-Identifier: AGPL-3.0-or-later
//! The direct way for small shares: the likeliest failure, the point of the
//! limit nearest to the middle (Hasofer and Lind 1974; Rackwitz and Fiessler
//! 1978, with the shortened steps of Zhang and Der Kiureghian 1995), and then
//! samples around that point, weighed by how likely they are (Melchers and
//! Beck, "Structural Reliability Analysis and Prediction").

use super::{all_usable, Law, Margin, NoShare};
use crate::normal::above;
use crate::random::Random;

/// Steps for the slopes, in spreads.
const STEP: f64 = 0.01;
/// The search ends when the point moves less than this, in spreads.
const NEAR: f64 = 1e-4;
/// And the margin there is this part of that in the middle.
const REACHED: f64 = 1e-4;
const ROUNDS: usize = 60;
/// A step is halved so often at the most.
const HALVED: usize = 8;

/// The likeliest failure.
#[derive(Clone, Debug, PartialEq)]
pub struct Likeliest {
    /// The values of the inputs there.
    pub at: Vec<f64>,
    /// Its distance from the middle in spreads; below 0: the middle fails.
    pub distance: f64,
    /// The share of failures when the limit is flat there. Exact only then:
    /// [`around`] counts what is there.
    pub share: f64,
    /// How much of the scatter that decides each input brings, 1 in all.
    pub parts: Vec<f64>,
    /// How often the margin was computed.
    pub runs: usize,
    /// In spreads.
    place: Vec<f64>,
}

/// A share counted around the likeliest failure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weighed {
    pub share: f64,
    /// 95 of 100 such counts have the true share within these.
    pub bounds: [f64; 2],
    pub samples: usize,
}

struct Space<'a> {
    laws: &'a [Law],
    margin: Margin<'a>,
    runs: usize,
}

impl Space<'_> {
    fn values(&self, place: &[f64]) -> Vec<f64> {
        self.laws.iter().zip(place).map(|(l, z)| l.at(*z)).collect()
    }

    fn margin(&mut self, place: &[f64]) -> Result<f64, NoShare> {
        self.runs += 1;
        let at = self.values(place);
        let own = (self.margin)(&at).filter(|v| v.is_finite());
        own.ok_or(NoShare::NoValue(at))
    }

    fn slopes(&mut self, place: &[f64]) -> Result<Vec<f64>, NoShare> {
        let mut out = Vec::with_capacity(place.len());
        for i in 0..place.len() {
            let mut beside = |step: f64| {
                let mut p = place.to_vec();
                p[i] += step;
                self.margin(&p)
            };
            out.push((beside(STEP)? - beside(-STEP)?) / (2.0 * STEP));
        }
        Ok(out)
    }
}

fn square(v: &[f64]) -> f64 {
    v.iter().map(|v| v * v).sum()
}

/// Looks for the likeliest failure: where `margin`, above 0 while the part
/// holds, comes to 0. A limit with several such places has only the one found
/// first.
pub fn likeliest(laws: &[Law], margin: Margin) -> Result<Likeliest, NoShare> {
    all_usable(laws)?;
    let mut space = Space {
        laws,
        margin,
        runs: 0,
    };
    let mut place = vec![0.0; laws.len()];
    let middle = space.margin(&place)?;
    let mut here = middle;
    for _ in 0..ROUNDS {
        let slopes = space.slopes(&place)?;
        let steep = square(&slopes);
        if !(steep.sqrt() > 1e-12 * middle.abs().max(f64::MIN_POSITIVE)) {
            return Err(NoShare::Flat);
        }
        let along: f64 = slopes.iter().zip(&place).map(|(s, p)| s * p).sum();
        let next: Vec<f64> = slopes.iter().map(|s| s * (along - here) / steep).collect();
        let away: Vec<f64> = next.iter().zip(&place).map(|(n, p)| n - p).collect();
        let left = square(&away).sqrt();
        let is_reached = |margin: f64| margin.abs() <= REACHED * middle.abs();
        // How bad a point is: its distance, and how far it is off the limit.
        let mut weight = 2.0 * (square(&place) / steep).sqrt();
        if !is_reached(here) {
            weight = weight.max(square(&next) / here.abs());
        }
        let bad = |p: &[f64], margin: f64| 0.5 * square(p) + weight * margin.abs();
        let before = bad(&place, here);
        let mut step = 1.0;
        for halved in 0..=HALVED {
            let there: Vec<f64> = (place.iter().zip(&away))
                .map(|(p, a)| p + step * a)
                .collect();
            let margin = space.margin(&there)?;
            if halved == HALVED || bad(&there, margin) <= before || here == 0.0 {
                (place, here) = (there, margin);
                break;
            }
            step *= 0.5;
        }
        if left < NEAR && is_reached(here) {
            let distance = square(&place).sqrt().copysign(middle);
            return Ok(Likeliest {
                at: space.values(&place),
                distance,
                share: above(distance),
                parts: slopes.iter().map(|s| s * s / steep).collect(),
                runs: space.runs,
                place,
            });
        }
    }
    Err(NoShare::NotSettled)
}

/// Counts failures among `samples` places around `centre`, each weighed by
/// how much likelier it is by itself than around there. Small shares need far
/// fewer places like this; the limit may be bent.
pub fn around(
    laws: &[Law],
    margin: Margin,
    centre: &Likeliest,
    samples: usize,
    seed: u64,
) -> Result<Weighed, NoShare> {
    all_usable(laws)?;
    if centre.place.len() != laws.len() {
        return Err(NoShare::NoInput);
    }
    let mut space = Space {
        laws,
        margin,
        runs: 0,
    };
    let mut random = Random::new(seed);
    let own = 0.5 * square(&centre.place);
    let (mut sum, mut squares, mut failed) = (0.0, 0.0, 0);
    for _ in 0..samples {
        let place: Vec<f64> = (centre.place.iter()).map(|c| c + random.normal()).collect();
        if space.margin(&place)? <= 0.0 {
            let along: f64 = place.iter().zip(&centre.place).map(|(p, c)| p * c).sum();
            let weight = (own - along).exp();
            sum += weight;
            squares += weight * weight;
            failed += 1;
        }
    }
    // Fewer failures say nothing of how far the sum may be off.
    if failed < 10 {
        return Err(NoShare::TooFewFailures);
    }
    let n = samples as f64;
    let share = sum / n;
    let off = 1.96 * ((squares / n - share * share).max(0.0) / n).sqrt();
    Ok(Weighed {
        share,
        bounds: [(share - off).max(0.0), (share + off).min(1.0)],
        samples,
    })
}
