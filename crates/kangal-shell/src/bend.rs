// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress in bars that are bent and thick (Winkler): the fibres on the inside of
//! the bend are shorter, so the same turn stretches them more
//! (docs/design/shells-and-beams.md, "Bent bars").
//!
//! With `r` from the middle of the bend, `R` that of the centroids and `A` the area:
//! the neutral line lies at `n = A / ∫ dA/r`, and a moment `M` in the plane of the
//! bend gives `M (n - r) / (A (R - n) r)`.

use crate::model::ShellError;
use crate::profile::Section;

/// How the line of centroids is bent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// In the section's `y` and `z` towards the middle of the bend; of length 1.
    toward: [f64; 2],
    /// Of the line of centroids, and of the neutral line.
    radius: f64,
    neutral: f64,
}

/// `∫ ln x` over the way from `a` to `b`, by its length.
fn mean_of_log(a: f64, b: f64) -> f64 {
    if (b - a).abs() < 1e-6 * a {
        return (0.5 * (a + b)).ln();
    }
    (b * b.ln() - a * a.ln()) / (b - a) - 1.0
}

impl Section {
    /// How far the section reaches along a direction of length 1 and against it.
    pub fn reach(&self, toward: [f64; 2]) -> [f64; 2] {
        let far = self.outline.iter().flatten();
        let far = far.map(|p| p[0] * toward[0] + p[1] * toward[1]);
        far.fold([0.0; 2], |[with, against], v| {
            [f64::max(with, v), f64::max(against, -v)]
        })
    }

    /// The section in a bar that is bent towards `toward` with `radius`. Only the
    /// stress along the bar changes.
    pub fn bent(mut self, toward: [f64; 2], radius: f64) -> Result<Section, ShellError> {
        let size = toward[0].hypot(toward[1]);
        let toward = toward.map(|v| v / size);
        if !(size > 0.0 && radius.is_finite() && radius > self.reach(toward)[0]) {
            return Err(ShellError::Section);
        }
        // The area and `∫ dA/r` by the outline; what lies in it is taken off.
        let (mut area, mut over) = (0.0, 0.0);
        for (n, line) in self.outline.iter().enumerate() {
            let at = |k: usize| {
                let p = line[k % line.len()];
                let along = p[0] * toward[0] + p[1] * toward[1];
                (along, p[1] * toward[0] - p[0] * toward[1])
            };
            let (mut own, mut own_over) = (0.0, 0.0);
            for k in 0..line.len() {
                let ((a, c), (b, d)) = (at(k), at(k + 1));
                own += 0.5 * (a + b) * (d - c);
                own_over -= mean_of_log(1.0 - a / radius, 1.0 - b / radius) * (d - c);
            }
            let sign = own.signum() * if n == 0 { 1.0 } else { -1.0 };
            area += sign * own;
            over += sign * own_over;
        }
        let neutral = area / over;
        if !(neutral > 0.0 && neutral < radius) {
            return Err(ShellError::Section);
        }
        self.bend = Some(Bend {
            toward,
            radius,
            neutral,
        });
        Ok(self)
    }
}

impl Bend {
    /// What the bend adds at a point of the section to the stress of the `moments`
    /// about its principal axes.
    pub(crate) fn added(&self, section: &Section, moments: [f64; 2], point: [f64; 2]) -> f64 {
        let (s, c) = section.angle.sin_cos();
        let [t, u] = self.toward;
        let on = [c * t + s * u, c * u - s * t];
        let own = [c * point[0] + s * point[1], c * point[1] - s * point[0]];
        let moment = moments[0] * on[0] + moments[1] * on[1];
        let straight: f64 = (0..2).map(|k| on[k] * own[k] / section.second[k]).sum();
        let r = self.radius - (point[0] * t + point[1] * u);
        let deep = section.area * (self.radius - self.neutral);
        moment * ((self.neutral - r) / (deep * r) - straight)
    }
}

#[cfg(test)]
mod tests {
    use crate::Profile;

    /// A rectangle: `n = h / ln(outer / inner)`; the stress on both sides over that of
    /// a straight bar.
    #[test]
    fn the_inside_of_a_bend_is_strained_more() {
        let section = Profile::Bar {
            height: 10.0,
            width: 4.0,
        };
        let section = section.section().unwrap();
        for (ratio, inside, outside) in [
            (20.0, 1.0169, 0.9836),
            (5.0, 1.0711, 0.9370),
            (2.0, 1.1996, 0.8531),
            (1.5, 1.2875, 0.8104),
        ] {
            let bent = section.clone().bent([0.0, 1.0], 10.0 * ratio).unwrap();
            let bend = bent.bend.unwrap();
            let straight = 5.0 / bent.second[1];
            for (z, want) in [(5.0, inside), (-5.0, outside)] {
                let all = bend.added(&bent, [0.0, 1.0], [0.0, z]) + z / bent.second[1];
                let got = (all / straight).abs();
                assert!((got - want).abs() < 1e-3, "{got} for {want}");
            }
            // Square to the bend nothing changes.
            assert_eq!(bend.added(&bent, [1.0, 0.0], [2.0, 5.0]), 0.0);
        }
        // The middle of the bend would lie in the section.
        assert!(section.bent([0.0, 1.0], 4.0).is_err());
    }
}
