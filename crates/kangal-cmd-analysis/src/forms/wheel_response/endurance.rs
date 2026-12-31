// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the material endures without end: the reversed stress of its S-N
//! curve and its tensile strength, and how much of them a swinging stress on
//! a standing one uses (Goodman's line).

use crate::analysis::{Line, Settings, SAFEST};
use crate::engines::Job;
use kangal_analysis::fatigue::{hand::goodman_safety, SnCurve};
use kangal_analysis::AnalysisError;

/// Reversed stress and tensile strength, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Goodman {
    pub limit: f64,
    pub tensile: f64,
}

pub(super) struct Endures {
    /// None: not enough is known.
    pub line: Option<Goodman>,
    /// Where the values come from, or what is missing.
    pub note: String,
}

/// The fully reversed amplitude as harmful as `amplitude` in tests with the
/// lowest over highest stress `ratio`.
fn reversed(amplitude: f64, ratio: Option<f64>, tensile: f64) -> Option<f64> {
    let mean = amplitude * ratio.map_or(0.0, |r| (1.0 + r) / (1.0 - r));
    let left = 1.0 - mean.max(0.0) / tensile;
    (left > 0.0).then(|| amplitude / left)
}

impl Endures {
    pub(super) fn of(job: &Job, s: &Settings) -> Result<Endures, AnalysisError> {
        let bodies = job.bodies()?;
        let own = bodies.first().and_then(|b| b.material.as_ref());
        let data = own.map(|m| m.full_data());
        let kelvin = job.kelvin();
        let given = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
        let known = || data.as_ref()?.tensile_strength_at(kelvin).ok();
        let Some(tensile) = given("tensile").or_else(known) else {
            return Ok(Endures::unknown("its tensile strength is not known"));
        };
        if let Some(limit) = given("endures") {
            let line = Some(Goodman { limit, tensile });
            return Ok(Endures {
                line,
                note: format!("Endured without end, as given: {limit:.0} MPa reversed."),
            });
        }
        let curve = data.as_ref().and_then(|d| SnCurve::of(d, kelvin).ok());
        let Some(curve) = curve else {
            return Ok(Endures::unknown("its material has no S-N curve"));
        };
        let last = curve.points.last().copied();
        let limit = last.and_then(|[_, a]| reversed(a, curve.stress_ratio, tensile));
        let (Some([cycles, _]), Some(limit)) = (last, limit) else {
            return Ok(Endures::unknown("its S-N curve does not fit its strength"));
        };
        let end = match curve.limit {
            true => "its endurance limit",
            false => "the curve ends there and says nothing of longer lives",
        };
        Ok(Endures {
            line: Some(Goodman { limit, tensile }),
            note: format!(
                "Endured, from the S-N curve of the material: {limit:.0} MPa reversed at \
                 {cycles:.1e} cycles ({end})."
            ),
        })
    }

    fn unknown(why: &str) -> Endures {
        Endures {
            line: None,
            note: format!(
                "Whether it lasts is not judged: {why}. Type the stress it endures and its \
                 tensile strength."
            ),
        }
    }
}

impl Goodman {
    /// The safety of a stress that swings by `amplitude` about `mean`.
    pub(super) fn safety(self, amplitude: f64, mean: f64) -> f64 {
        let n = goodman_safety(amplitude, mean, self.limit, self.tensile);
        if n.is_finite() {
            n.clamp(0.0, SAFEST)
        } else {
            SAFEST
        }
    }

    /// The line itself.
    pub(super) fn drawn(self) -> Line {
        let points = vec![[0.0, self.limit], [self.tensile, 0.0]];
        ("Endured".to_owned(), points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_of_pulsating_tests_is_turned_into_reversed_stress() {
        assert_eq!(reversed(200.0, Some(-1.0), 800.0), Some(200.0));
        // From zero to 300: 150 about 150.
        let got = reversed(150.0, Some(0.0), 600.0).unwrap();
        assert!((got - 200.0).abs() < 1e-12);
        let line = Goodman {
            limit: got,
            tensile: 600.0,
        };
        // Both lie on the line.
        assert!((line.safety(150.0, 150.0) - 1.0).abs() < 1e-12);
        // A mean that presses does not count.
        assert!((line.safety(100.0, -400.0) - 2.0).abs() < 1e-12);
        assert_eq!(line.safety(0.0, 0.0), SAFEST);
    }
}
