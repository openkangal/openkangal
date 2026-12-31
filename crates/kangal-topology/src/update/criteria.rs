// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffest part of a given volume: every number grows or shrinks until
//! a bit of material is worth the same everywhere (the optimality criteria
//! of Bendsøe, "Optimal shape design as a material distribution problem",
//! 1989).

/// Numbers grow by factors: from 0 as if from here, or they never would.
const SEED: f32 = 1e-3;

/// New numbers from `x`. `gain`: how much the compliance falls with each,
/// `cost`: how much the volume grows; `volume` measures the part a choice of
/// numbers makes, which must come to `wanted`. No number moves by more than
/// `way`; those with no effect stay.
pub(crate) fn fill(
    x: &[f32],
    gain: &[f32],
    cost: &[f32],
    volume: impl Fn(&[f32]) -> f64,
    wanted: f64,
    way: f32,
) -> Vec<f32> {
    let moved = |price: f64| -> Vec<f32> {
        x.iter()
            .zip(gain.iter().zip(cost))
            .map(|(&x, (&g, &c))| {
                if c <= 0.0 && g <= 0.0 {
                    return x;
                }
                let worth = f64::from(g.max(0.0)) / (f64::from(c.max(1e-30)) * price);
                let wanted = (f64::from(x.max(SEED)) * worth.sqrt()) as f32;
                wanted.clamp((x - way).max(0.0), (x + way).min(1.0))
            })
            .collect()
    };
    // The price lies between these, whatever the units.
    let worth = |(g, c): (&f32, &f32)| f64::from(*g) / f64::from(*c);
    let ratios = gain
        .iter()
        .zip(cost)
        .filter(|(g, c)| **g > 0.0 && **c > 0.0)
        .map(worth);
    // Steep edges spread the ratios over tens of powers.
    let (cheapest, dearest) = ratios.fold((f64::INFINITY, 0.0), |(low, high), r| {
        (r.min(low), r.max(high))
    });
    if dearest == 0.0 {
        return x.to_vec();
    }
    // Close in on the price by its powers of ten; the volume falls with it.
    let (mut low, mut high) = (cheapest.log10() - 9.0, dearest.log10() + 9.0);
    let mut new = moved(10f64.powf(0.5 * (low + high)));
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        new = moved(10f64.powf(middle));
        let own = volume(&new);
        if (own - wanted).abs() < 1e-5 * wanted || high - low < 1e-6 {
            break;
        }
        if own > wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    new
}
