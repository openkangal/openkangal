// SPDX-License-Identifier: AGPL-3.0-or-later
//! Life under a random vibration from the root mean square of the stress, how
//! often it comes up through zero and how regular it is
//! (docs/design/fatigue.md, "Random vibration").
//!
//! The peaks of a narrow band are spread as J. W. S. Rayleigh found, one for
//! each time the stress comes up through zero. A wide band has fewer and
//! smaller cycles: P. H. Wirsching and M. C. Light, Journal of the Structural
//! Division 106 (1980), lower the damage by a factor of the regularity and the
//! slope of the S-N curve.

use crate::bands::{Node, PerCycle};
use crate::{
    compute, Below, Block, FatigueCase, FatigueError, Loading, Measure, Strength, StressLife,
};

/// The peaks are looked at in steps of so many times the root mean square.
const STEP: f64 = 0.1;

/// Of a random stress at each node.
#[derive(Clone, Copy, Debug)]
pub struct RandomStress<'a> {
    /// The root mean square, MPa.
    pub rms: &'a [f64],
    /// How often it comes up through zero, 1/s.
    pub pace: &'a [f64],
    /// How regular it is: that number over the number of its peaks. 1: a
    /// narrow band, smaller: wider.
    pub regular: &'a [f64],
    /// How its cycles are spread, `m1 / m0 sqrt(m2 / m4)` of the moments of its
    /// spectrum: for [`Count::Dirlik`] only, else it may be empty.
    pub middle: &'a [f64],
    /// A sine that is there at the same time.
    pub sine: Option<Sine<'a>>,
}

/// A sine in a random stress, which pulls where the random stress does: on the
/// safe side when they pull differently.
#[derive(Clone, Copy, Debug)]
pub struct Sine<'a> {
    /// Its amplitude at each node, MPa.
    pub size: &'a [f64],
    /// Hz.
    pub frequency: f64,
}

/// How the cycles of a random stress are counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Count {
    /// Every node has a narrow band: on the safe side.
    Narrow,
    /// The damage of a narrow band, less where the band is wide (P. H.
    /// Wirsching and M. C. Light).
    #[default]
    Lowered,
    /// The amplitudes of a band of any width after T. Dirlik.
    Dirlik,
}

/// Which cycles are counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RandomCycles {
    pub count: Count,
    /// Peaks up to so many times the root mean square.
    pub highest: f64,
}

/// The damage at a node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RandomDamage {
    /// For each second; failure at 1.
    pub each_second: f64,
    /// The factor the width of the band brought.
    pub band: f64,
}

/// The cycles of a narrow band whose root mean square is 1, as many as one.
pub fn rayleigh(highest: f64) -> Vec<Block> {
    let steps = (highest / STEP).ceil().max(1.0) as usize;
    let width = highest / steps as f64;
    let share = |a: f64| (-a * a / 2.0).exp();
    (0..steps)
        .map(|i| {
            let from = i as f64 * width;
            let middle = from + width / 2.0;
            Block {
                max: middle,
                min: -middle,
                cycles: share(from) - share(from + width),
            }
        })
        .collect()
}

/// The damage of a wide band over that of a narrow one with the same root mean
/// square and crossings; `slope`: the exponent of the S-N curve.
pub fn wirsching_light(regular: f64, slope: f64) -> f64 {
    let wide = (1.0 - regular.clamp(0.0, 1.0).powi(2)).sqrt();
    let least = (0.926 - 0.033 * slope).clamp(0.0, 1.0);
    // Below a slope of 1.5 the formula says nothing.
    let power = (1.587 * slope - 2.323).max(0.0);
    least + (1.0 - least) * (1.0 - wide).powf(power)
}

/// The damage of the random `stress` on what stands `strength`. The stress
/// swings about zero.
pub fn random_damage(
    stress: &RandomStress,
    strength: &Strength,
    cycles: RandomCycles,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<Vec<RandomDamage>, FatigueError> {
    const MORE: f64 = 1.02;
    let count = stress.rms.len();
    let sound = |v: &[f64]| v.len() == count && v.iter().all(|x| *x >= 0.0 && x.is_finite());
    let all = [stress.rms, stress.pace, stress.regular];
    if !all.into_iter().all(sound) {
        return Err(FatigueError::BadInput("the values of a random stress"));
    }
    if !(1.0..=20.0).contains(&cycles.highest) {
        return Err(FatigueError::BadInput(
            "the highest peak of a random stress",
        ));
    }
    if cycles.count == Count::Dirlik || stress.sine.is_some() {
        return by_node(stress, strength, cycles, progress);
    }
    let wide = cycles.count == Count::Lowered;
    let field: Vec<[f64; 6]> = (stress.rms.iter())
        .map(|s| [*s, 0.0, 0.0, 0.0, 0.0, 0.0])
        .collect();
    let mut case = FatigueCase {
        measure: Measure::SignedVonMises,
        wanted: 1.0,
        ..FatigueCase::new(
            &field,
            Loading::Blocks(rayleigh(cycles.highest)),
            strength.clone(),
        )
    };
    let once = compute(&case, &mut |p| progress(0.5 * p))?.damage;
    // How the damage rises with the stress is the slope that counts there.
    let (before, more) = match wide {
        true => {
            case.strength = going_on(strength);
            let before = compute(&case, &mut |p| progress(0.5 + 0.25 * p))?.damage;
            case.scale = MORE;
            let more = compute(&case, &mut |p| progress(0.75 + 0.25 * p))?.damage;
            (before, more)
        }
        false => (once.clone(), once.clone()),
    };
    let node = |n: usize| {
        let slope = (more[n] / before[n]).ln() / MORE.ln();
        let band = match wide && slope.is_finite() {
            true => wirsching_light(stress.regular[n], slope),
            false => 1.0,
        };
        RandomDamage {
            each_second: once[n] * stress.pace[n] * band,
            band,
        }
    };
    Ok((0..count).map(node).collect())
}

/// `strength` with an S-N curve whose last slope goes on. The factor of
/// Wirsching and Light holds for the slope of a straight line; the steep rise
/// of the damage at an endurance limit is none and would lower it too much.
pub(crate) fn going_on(strength: &Strength) -> Strength {
    match strength {
        Strength::Stress(s) => Strength::Stress(StressLife {
            below: Below::SameSlope,
            ..s.clone()
        }),
        Strength::Strain(_) => strength.clone(),
    }
}

/// The same where the cycles are spread differently at every node.
fn by_node(
    stress: &RandomStress,
    strength: &Strength,
    cycles: RandomCycles,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<Vec<RandomDamage>, FatigueError> {
    const LACKS: FatigueError =
        FatigueError::BadInput("how the cycles of a random stress are spread");
    let count = stress.rms.len();
    let sound = |v: &[f64]| v.len() == count && v.iter().all(|x| *x >= 0.0 && x.is_finite());
    if cycles.count == Count::Dirlik && !sound(stress.middle) {
        return Err(LACKS);
    }
    let sine = stress.sine;
    if sine.is_some_and(|s| !sound(s.size) || !(s.frequency > 0.0 && s.frequency.is_finite())) {
        return Err(FatigueError::BadInput("the sine in a random stress"));
    }
    let size = |n: usize| sine.map_or(0.0, |s| s.size[n]);
    let farthest = |n: usize| size(n) + 1.02 * cycles.highest * stress.rms[n];
    let largest = kangal_field::largest((0..count).map(farthest));
    let own = PerCycle::of(strength, largest, progress)?;
    let on = PerCycle::of(&going_on(strength), largest, progress)?;
    let node = |n: usize| {
        let node = Node {
            rms: stress.rms[n],
            pace: stress.pace[n],
            regular: stress.regular[n],
            middle: stress.middle.get(n).copied().unwrap_or(0.0),
        };
        let each_second = match sine {
            Some(s) => node.with_sine(&own, cycles.highest, s.size[n], s.frequency),
            None => node.wide(&own, &on, cycles.highest),
        };
        RandomDamage {
            each_second,
            band: 1.0,
        }
    };
    Ok((0..count).map(node).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rainflow, SnCurve};
    use std::f64::consts::TAU;

    /// `N = 1e6 (100 / S)^m`.
    fn straight(m: f64) -> Strength {
        let curve = SnCurve::slope(100.0, 1e6, m, None).unwrap();
        Strength::Stress(StressLife {
            below: Below::SameSlope,
            ..StressLife::new(curve, None, None)
        })
    }

    /// `(sqrt 2 s)^m Γ(1 + m/2)` for each crossing: Γ(3) = 2, Γ(4) = 6.
    #[test]
    fn a_narrow_band_has_its_closed_form() {
        for (m, gamma) in [(4.0, 2.0), (6.0, 6.0)] {
            let stress = RandomStress {
                rms: &[20.0, 0.0],
                pace: &[50.0, 50.0],
                regular: &[1.0, 1.0],
                middle: &[1.0, 1.0],
                sine: None,
            };
            for count in [Count::Narrow, Count::Lowered, Count::Dirlik] {
                let cycles = RandomCycles {
                    count,
                    highest: 9.0,
                };
                let own = random_damage(&stress, &straight(m), cycles, &mut |_| true).unwrap();
                let want = 50.0 * (2f64.sqrt() * 20.0 / 100.0).powf(m) * gamma / 1e6;
                let got = own[0].each_second;
                assert!((got / want - 1.0).abs() < 0.005, "{m}: {got} for {want}");
                assert_eq!(own[1].each_second, 0.0);
            }
        }
    }

    /// An endurance limit at four times the root mean square: the band counts
    /// by the slope of the curve, 5, not by the 16 with which the damage rises
    /// there. Cycles counted in made signals of an even band from 10 to 100 Hz
    /// gave 0.72 of the narrow band; the steep slope would give 0.39.
    #[test]
    fn a_limit_does_not_lower_the_damage_of_a_wide_band() {
        let curve = SnCurve::slope(100.0, 1e6, 5.0, None).unwrap();
        let limited = Strength::Stress(StressLife::new(curve, None, None));
        let of = |count, regular: f64, middle: f64| {
            let stress = RandomStress {
                rms: &[25.0],
                pace: &[50.0],
                regular: &[regular],
                middle: &[middle],
                sine: None,
            };
            let cycles = RandomCycles {
                count,
                highest: 6.0,
            };
            random_damage(&stress, &limited, cycles, &mut |_| true).unwrap()[0]
        };
        let own = of(Count::Lowered, 0.78, 0.0);
        let want = wirsching_light(0.78, 5.0);
        assert!((own.band - want).abs() < 1e-3, "{} for {want}", own.band);
        assert!((0.72..0.80).contains(&own.band));
        // Two humps far apart: after Dirlik not less than that either.
        let narrow = of(Count::Narrow, 0.4, 0.2).each_second;
        let wide = of(Count::Dirlik, 0.4, 0.2).each_second;
        assert!(wide > 0.99 * wirsching_light(0.4, 5.0) * narrow);
    }

    /// A made signal of many waves of an even band from 10 to 100 Hz: the cycles
    /// counted in it do the damage the formula says.
    #[test]
    fn a_wide_band_does_what_its_counted_cycles_do() {
        let (waves, seconds, step) = (400, 200.0, 1.0 / 2000.0);
        let mut dice = 12345u64;
        let mut throw = || {
            dice = dice
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (dice >> 11) as f64 / (1u64 << 53) as f64
        };
        let all: Vec<[f64; 2]> = (0..waves)
            .map(|i| {
                let f = 10.0 + 90.0 * (f64::from(i) + throw()) / f64::from(waves);
                [TAU * f, TAU * throw()]
            })
            .collect();
        // Each wave has the same share of the mean square, 1 in all.
        let size = (2.0 / f64::from(waves)).sqrt();
        let count = (seconds / step) as usize;
        let mut signal = vec![0.0; count];
        for [w, phase] in &all {
            let (mut s, mut c) = phase.sin_cos();
            let (ds, dc) = (w * step).sin_cos();
            for v in &mut signal {
                *v += size * s;
                (s, c) = (s * dc + c * ds, c * dc - s * ds);
            }
        }
        let moment = |k: i32| all.iter().map(|w| w[0].powi(k)).sum::<f64>() / f64::from(waves);
        let (m2, m4) = (moment(2), moment(4));
        let m = 4.0;
        let counted: f64 = rainflow::once(&signal)
            .iter()
            .map(|c| c.count * ((c.max - c.min) / 2.0).powf(m))
            .sum::<f64>()
            / seconds;
        let narrow = m2.sqrt() / TAU * 2f64.sqrt().powf(m) * 2.0;
        let share = wirsching_light(m2 / m4.sqrt(), m);
        assert!(share < 0.95, "{share}");
        // The same signal after Dirlik.
        let node = Node {
            rms: 1.0,
            pace: m2.sqrt() / TAU,
            regular: m2 / m4.sqrt(),
            middle: moment(1) * (m2 / m4).sqrt(),
        };
        let curve = SnCurve::slope(1000.0, 1e6, m, None).unwrap();
        let strength = Strength::Stress(StressLife {
            below: Below::SameSlope,
            ..StressLife::new(curve, None, None)
        });
        let own = PerCycle::of(&strength, 12.0, &mut |_| true).unwrap();
        let found = node.wide(&own, &own, 9.0) * 1e6 * 1000f64.powf(m);
        let after = counted / found - 1.0;
        assert!(after.abs() < 0.08, "{after}");
        let off = counted / (narrow * share) - 1.0;
        assert!(off.abs() < 0.12, "{counted} for {}", narrow * share);
    }
}
