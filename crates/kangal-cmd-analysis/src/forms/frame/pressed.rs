// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars that are pressed: their stress says nothing of buckling, so the study
//! says how near the worst one is to it (docs/design/frame-case.md, "Pressed
//! bars").

use crate::engines::BodyOf;
use kangal_analysis::thin::bars::{BarResult, BarShape};
use std::f64::consts::PI;

/// Pressed less than this part of the load of Euler nothing is said.
const COUNTS: f64 = 0.05;

/// A bar turning freely at both ends buckles at `pi² E I / L²`: the part of it
/// `push` is, about its weakest axis.
fn part_of_euler(push: f64, young: f64, second: f64, length: f64) -> f64 {
    push * length * length / (PI * PI * young * second)
}

/// What to say of the bar nearest to buckling; `None`: none is near.
pub(super) fn told(bodies: &[BodyOf], shapes: &[BarShape], bars: &[BarResult]) -> Option<String> {
    let mut worst: Option<(f64, f64, &str)> = None;
    for ((body, shape), bar) in bodies.iter().zip(shapes).zip(bars) {
        let push = kangal_field::largest(bar.places.iter().map(|p| -p.tension));
        if push.is_nan() {
            let name = body.name;
            return Some(format!(
                "The forces in {name} are no numbers: whether it buckles is not judged"
            ));
        }
        let young = body.material.as_ref().map_or(0.0, |m| m.young_modulus);
        let second = shape.section.second[0].min(shape.section.second[1]);
        let part = part_of_euler(push, young, second, bar.length);
        if part.is_finite() && worst.is_none_or(|w| part > w.0) {
            worst = Some((part, push, body.name));
        }
    }
    let (part, push, name) = worst.filter(|w| w.0 >= COUNTS)?;
    Some(format!(
        "{name} is pressed with {push:.0} N, {:.0} % of what buckles it between ends that turn freely; held at one end only a quarter of that buckles it. The stresses do not judge buckling: compute this study for its buckling factors too",
        100.0 * part
    ))
}

#[cfg(test)]
mod tests {
    use super::part_of_euler;

    /// Steel, 20 by 10 mm and 500 long: 13.8 kN.
    #[test]
    fn a_flat_bar_buckles_about_its_weak_axis() {
        let second = 20.0 * 1000.0 / 12.0;
        let part = part_of_euler(1000.0, 210_000.0, second, 500.0);
        assert!((1000.0 / part - 13_817.0).abs() < 2.0, "{part}");
    }
}
