// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mass added to small elements, so that a few of them do not make every step
//! short. As much as is allowed of the mass of each body and no more. Design:
//! `docs/design/impact.md`, "Heavier small elements".

use crate::bodies::Bodies;
use crate::ImpactError;

/// More than this part of a body is refused: the run would be about another part.
const MOST: f64 = 0.05;
/// The step is found to this part of itself.
const ROUNDS: usize = 60;

/// Makes elements of `bodies` heavier, `allowed` the part of its mass each body
/// may get; `steps` the longest step of each element, by body, infinite for one
/// that counts for none. What each body got, as a part of its mass.
pub(crate) fn add(
    bodies: &mut Bodies,
    steps: &[Vec<f64>],
    allowed: f64,
) -> Result<Vec<f64>, ImpactError> {
    if !(0.0..=MOST).contains(&allowed) {
        return Err(ImpactError::Input(
            "the mass added to small elements must be 0 to 5 % of a body",
        ));
    }
    // Walls and bars keep their mass.
    let whole = bodies.spans().count();
    let mut added = vec![0.0; whole];
    if allowed == 0.0 {
        return Ok(added);
    }
    // The step grows with the root of the mass of an element.
    let factor = |own: f64, wanted: f64| (wanted / own).powi(2).max(1.0);
    let volumes: Vec<Vec<f64>> = (bodies.solids.iter())
        .map(|s| (0..s.particles.elements()).map(|e| s.volume(e)).collect())
        .collect();
    let shares = |wanted: f64| -> Vec<f64> {
        let each = volumes.iter().zip(steps);
        each.map(|(v, own)| {
            let more = v
                .iter()
                .zip(own)
                .map(|(v, t)| v * (factor(*t, wanted) - 1.0));
            more.sum::<f64>() / v.iter().sum::<f64>()
        })
        .collect()
    };
    let all = || steps.iter().flatten().copied().filter(|t| t.is_finite());
    let least = all().fold(f64::INFINITY, f64::min);
    let most = all().fold(0.0, kangal_field::larger);
    if !(least > 0.0 && least.is_finite()) || most <= least {
        return Ok(added);
    }
    let fits = |wanted: f64| shares(wanted).iter().all(|s| *s <= allowed);
    let (mut lo, mut hi) = (least, most);
    if fits(hi) {
        lo = hi;
    }
    for _ in 0..ROUNDS {
        let middle = 0.5 * (lo + hi);
        if fits(middle) {
            lo = middle;
        } else {
            hi = middle;
        }
    }
    added = shares(lo);
    added.resize(whole, 0.0);
    for (solid, own) in bodies.solids.iter_mut().zip(steps) {
        solid.heavier = own.iter().map(|t| factor(*t, lo)).collect();
    }
    bodies.weigh();
    Ok(added)
}
