// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a round may go. The rules for the next numbers are true near the
//! present ones only; a stress hardly tells that a part thins out until it
//! falls apart, and a printed part that loses its footing is gone at once. A
//! round that makes things much worse is taken back, and the next ones are
//! shorter.

/// What is judged, the smaller the better.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Measure {
    /// How far the limits are passed, as a part of them.
    Over(f64),
    /// A compliance.
    Compliance(f64),
}

impl Measure {
    fn value(self) -> f64 {
        match self {
            Measure::Over(v) | Measure::Compliance(v) => v,
        }
    }

    /// From where on a round is taken back, and from where on it is no
    /// reason for longer steps.
    fn bounds(self) -> (f64, f64) {
        match self {
            Measure::Over(v) => (v.max(0.0) + 0.25, v.max(0.02)),
            Measure::Compliance(v) => (1.5 * v, 1.02 * v),
        }
    }
}

const LEAST: f32 = 1.0 / 32.0;
const SLOW: f32 = 0.3;

pub(crate) struct Trust {
    /// The part of the longest step that is allowed.
    part: f32,
    /// The numbers of the last round that was kept, and how good it was.
    kept: Option<(Vec<f32>, Measure)>,
}

impl Trust {
    pub fn new(part: f32) -> Trust {
        Trust { part, kept: None }
    }

    pub fn part(&self) -> f32 {
        self.part
    }

    /// The edges or the penalty changed: what was measured before says
    /// nothing now.
    pub fn forget(&mut self) {
        self.kept = None;
    }

    /// Judges the numbers `x`. Those to go back to, when they are much worse
    /// than the ones before.
    pub fn judge(&mut self, x: &[f32], measure: Measure) -> Option<Vec<f32>> {
        if let Some((kept, before)) = &self.kept {
            let (worst, worse) = before.bounds();
            let value = measure.value();
            if value > worst && self.part > LEAST {
                self.part = (0.4 * self.part).max(LEAST);
                return Some(kept.clone());
            }
            self.part = if value > worse {
                // Slower, but not to a halt.
                (0.8 * self.part).max(self.part.min(SLOW))
            } else {
                (1.2 * self.part).min(1.0)
            };
        }
        self.kept = Some((x.to_vec(), measure));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_that_breaks_a_limit_is_taken_back() {
        let mut trust = Trust::new(0.5);
        assert_eq!(trust.judge(&[0.5], Measure::Over(-0.1)), None);
        assert_eq!(trust.judge(&[0.3], Measure::Over(2.0)), Some(vec![0.5]));
        assert!(trust.part() < 0.25);
        // Back again: kept, and slowly bolder.
        assert_eq!(trust.judge(&[0.5], Measure::Over(-0.1)), None);
        assert_eq!(trust.judge(&[0.45], Measure::Over(0.01)), None);
        // A little outside is no reason to go back.
        assert_eq!(trust.judge(&[0.4], Measure::Over(0.2)), None);
        // After new edges everything may be far outside.
        trust.forget();
        assert_eq!(trust.judge(&[0.4], Measure::Over(5.0)), None);
    }

    #[test]
    fn a_part_that_falls_apart_is_taken_back() {
        let mut trust = Trust::new(1.0);
        assert_eq!(trust.judge(&[0.5], Measure::Compliance(100.0)), None);
        assert_eq!(trust.judge(&[0.6], Measure::Compliance(130.0)), None);
        let apart = trust.judge(&[0.1], Measure::Compliance(1e6));
        assert_eq!(apart, Some(vec![0.6]));
    }
}
