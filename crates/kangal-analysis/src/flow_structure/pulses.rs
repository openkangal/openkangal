// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a push comes again and again as the blades of a turning wheel pass
//! (docs/design/flow-structure.md, "A wheel followed over its turn").

use std::f64::consts::TAU;

/// Strength, and phase, rad, of a part that swings as `strength cos(k z w t + phase)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beat {
    pub strength: f64,
    pub phase: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulses {
    /// Over the last whole turn.
    pub mean: f64,
    /// By how much the mean of the turn before differs, over the mean; `None`: there is none.
    pub drifts: Option<f64>,
    /// Once, twice and three times as often as blades pass.
    pub beats: [Beat; 3],
    /// Steps for each blade that passes.
    pub steps: f64,
}

/// `of`: a value at the end of each of steps that are alike, `step` s long; `turns`: whole ones
/// a second; `blades`: of the wheel. `None`: it has not turned once.
pub fn pulses(of: &[f64], step: f64, turns: f64, blades: u32) -> Option<Pulses> {
    let a_turn = 1.0 / (turns.abs() * step);
    let whole = a_turn.round() as usize;
    if !a_turn.is_finite() || whole < 2 || of.len() < whole || blades == 0 {
        return None;
    }
    let mean = |all: &[f64]| all.iter().sum::<f64>() / all.len() as f64;
    let from = of.len() - whole;
    let last = &of[from..];
    let own = mean(last);
    let drifts = from.checked_sub(whole).map(|k| {
        let size = own.abs().max(f64::MIN_POSITIVE);
        (mean(&of[k..from]) - own).abs() / size
    });
    let beat = |k: usize| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in last.iter().enumerate() {
            let at = step * (from + i + 1) as f64;
            let (sin, cos) = (TAU * turns.abs() * (k as f64) * f64::from(blades) * at).sin_cos();
            re += v * cos;
            im -= v * sin;
        }
        let part = 2.0 / whole as f64;
        Beat {
            strength: part * re.hypot(im),
            phase: im.atan2(re),
        }
    };
    Some(Pulses {
        mean: own,
        drifts,
        beats: [beat(1), beat(2), beat(3)],
        steps: a_turn / f64::from(blades),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_beats_of_five_blades_are_found() {
        let (turns, blades, step) = (10.0, 5, 1.0 / (10.0 * 5.0 * 60.0));
        let all: Vec<f64> = (1..=900)
            .map(|n| {
                let at = TAU * turns * f64::from(blades) * step * f64::from(n);
                3.0 + 2.0 * (at - 0.4).cos() + 0.5 * (2.0 * at + 1.0).cos()
            })
            .collect();
        let p = pulses(&all, step, turns, blades).unwrap();
        assert!((p.mean - 3.0).abs() < 1e-9 && p.drifts.unwrap() < 1e-9);
        assert!((p.beats[0].strength - 2.0).abs() < 1e-9 && (p.beats[0].phase + 0.4).abs() < 1e-9);
        assert!((p.beats[1].strength - 0.5).abs() < 1e-9 && (p.beats[1].phase - 1.0).abs() < 1e-9);
        assert!(p.beats[2].strength < 1e-9 && (p.steps - 60.0).abs() < 1e-9);
        assert!(pulses(&all[..200], step, turns, blades).is_none());
    }
}
