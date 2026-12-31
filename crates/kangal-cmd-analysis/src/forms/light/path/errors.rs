// SPDX-License-Identifier: AGPL-3.0-or-later
//! What errors of making and mounting cost a lens: each alone, and all by
//! chance in many lenses.

use super::super::given::refused;
use super::found::Found;
use super::{Asked, Seen};
use crate::analysis::{FormCell, Settings};
use kangal_analysis::AnalysisError;
use kangal_optics::lens::tolerance::{expected, within, Effect, Errors, Judged, Limit, Off};

/// Rings of rays for each lens: enough for the size of a spot.
const RINGS: usize = 4;
/// The same trials each time.
const SEED: u64 = 1;
/// mm in a nm.
const NM: f64 = 1e-6;
/// The part of the lenses the number speaks of.
pub(super) const MOST_OF_THEM: f64 = 0.9;

pub(super) struct Made {
    /// The mean square radius of the spots without errors, mm.
    pub(super) sound: f64,
    pub(super) effects: Vec<Effect>,
    pub(super) expected: f64,
    /// Of the lenses by chance, from the best on.
    pub(super) trials: Vec<f64>,
    pub(super) limits: Option<Limited>,
}

/// How far each value may be off, when the largest spot is given.
pub(super) struct Limited {
    pub(super) allowed: f64,
    pub(super) each: Vec<Limit>,
    /// Nine of ten lenses made within these limits have spots within this
    /// radius.
    pub(super) of_most: f64,
}

impl Made {
    pub(super) fn of_most(&self) -> Option<f64> {
        within(&self.trials, MOST_OF_THEM)
    }
}

impl Limited {
    /// Surface, what may be off, and by how much with its unit.
    pub(super) fn rows(&self, names: &dyn Fn(usize) -> String, nm: f64) -> Vec<Vec<FormCell>> {
        let row = |l: &Limit| {
            let most = match l.what {
                Off::Radius => format!("{} %", short(100.0 * l.most)),
                Off::Distance | Off::Shift => format!("{} mm", short(l.most)),
                Off::Tilt => format!("{}\u{b0}", short(l.most.to_degrees())),
                Off::Index => short(l.most),
                Off::Shape => format!("{} wavelengths", short(l.most / (nm * NM))),
            };
            let most = match (l.is_free, l.most > 0.0) {
                (true, _) => format!("{most} and more"),
                (_, true) => most,
                // Not even a hundredth of the usual error.
                _ => "nearly nothing".to_owned(),
            };
            let texts = [names(l.surface), l.what.name().to_owned(), most];
            texts.map(FormCell::Text).into()
        };
        self.each.iter().map(row).collect()
    }
}

/// Two digits that count.
fn short(v: f64) -> String {
    if v <= 0.0 {
        return "0".into();
    }
    let digits = 1 - v.log10().floor() as i32;
    format!("{v:.*}", digits.clamp(0, 12) as usize)
}

pub(super) fn looked_at(
    s: &Settings,
    asked: &Asked,
    found: &Found,
    seen: &Seen,
    stopped: &dyn Fn() -> bool,
) -> Result<Made, AnalysisError> {
    let errors = Errors {
        // Percent.
        radius: 0.01 * s.get("off_radius"),
        distance: s.get("off_distance"),
        shift: s.get("off_shift"),
        tilt: s.get("off_tilt"),
        index: s.get("off_index"),
        shape: s.get("off_shape") * asked.nm[0] * NM,
    };
    // Angles whose light a rim stops say nothing about errors.
    let seen_well = asked.angles.iter().zip(&seen.bundles);
    let mut angles: Vec<f64> = seen_well
        .filter(|(_, b)| 2 * b.ends.len() > b.sent)
        .map(|(a, _)| *a)
        .collect();
    if angles.is_empty() {
        angles.push(0.0);
    }
    let judged = Judged {
        beam: asked.beam,
        nm: &asked.nm,
        weights: &asked.weights,
        angles: &angles,
        rings: RINGS,
        // Focused by its user unless the plane is given.
        plane: (s.chosen("plane") == "given").then_some(seen.plane),
    };
    let system = &found.system;
    let sound = judged.radius(system).map_err(refused)?;
    let effects = judged.effects(system, &errors).map_err(refused)?;
    let count = s.count("trials");
    let trials = judged.trials(system, &errors, count, SEED, stopped);
    let allowed = s.get("allowed");
    let limits = if allowed > 0.0 {
        let each = judged.limits(system, &errors, allowed, stopped);
        let each = each.map_err(refused)?;
        let most = |surface: usize, what| {
            let own = each.iter().find(|l| (l.surface, l.what) == (surface, what));
            own.map_or(0.0, |l| l.most)
        };
        let made = judged.trials_by(system, &most, count, SEED, stopped);
        let of_most = within(&made.map_err(refused)?, MOST_OF_THEM);
        Some(Limited {
            allowed,
            of_most: of_most.unwrap_or(f64::NAN),
            each,
        })
    } else {
        None
    };
    Ok(Made {
        sound,
        expected: expected(sound, &effects),
        effects,
        trials: trials.map_err(refused)?,
        limits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_told_with_two_digits_and_their_unit() {
        let limit = |what, most, is_free| Limit {
            surface: 1,
            what,
            most,
            is_free,
        };
        let all = Limited {
            allowed: 0.02,
            each: vec![
                limit(Off::Distance, 0.012_34, false),
                limit(Off::Radius, 0.01, true),
                limit(Off::Shift, 0.0, false),
            ],
            of_most: 0.018,
        };
        let rows = all.rows(&|i| format!("Face.{i}"), 550.0);
        let told = |k: usize| match &rows[k][2] {
            FormCell::Text(t) => t.clone(),
            _ => panic!("a text"),
        };
        assert_eq!(told(0), "0.012 mm");
        assert_eq!(told(1), "1.0 % and more");
        assert_eq!(told(2), "nearly nothing");
    }
}
