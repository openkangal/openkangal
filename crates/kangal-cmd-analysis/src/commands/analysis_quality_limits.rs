// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows for limits of one's own in Mesh Quality
//! (docs/design/mesh-quality.md, "Measures and default limits"): from which
//! value of the measure looked at an element is doubtful, and from which it
//! is bad. OK keeps them in the document, for all its meshes.

use crate::command::{Field, FieldValue};
use kangal_analysis::{Measure, QualityLimits};

const WARN: &str = "f_ana_limit_doubtful";
const BAD: &str = "f_ana_limit_bad";
const USUAL: &str = "f_ana_limits_usual";

/// The limits of the measure looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LimitRows {
    shown: bool,
    doubtful: Option<f64>,
    bad: Option<f64>,
    own: bool,
    /// The measure is told only.
    told: bool,
}

impl LimitRows {
    /// Takes over those of `measure`; without one there are no rows.
    pub(crate) fn read(&mut self, measure: Option<Measure>, limits: &QualityLimits) {
        let own = *limits != QualityLimits::default();
        *self = measure.map_or(LimitRows::default(), |m| {
            let l = limits.get(m);
            LimitRows {
                shown: true,
                doubtful: l.warning,
                bad: l.error,
                own,
                told: !l.judges,
            }
        });
    }

    pub(crate) fn push_fields(&self, out: &mut Vec<Field>) {
        if !self.shown {
            return;
        }
        let rows = [(WARN, self.doubtful), (BAD, self.bad)];
        out.extend(rows.into_iter().filter_map(|(key, v)| {
            let value = FieldValue::Number(v?);
            Some(Field { key, value })
        }));
        if self.told {
            out.push(Field {
                key: "f_ana_note",
                value: FieldValue::Info("ana_note_only_told"),
            });
        }
        out.push(Field {
            key: USUAL,
            value: FieldValue::Button { enabled: self.own },
        });
    }

    /// Row `key` changed. A limit that the other one contradicts takes that
    /// one along. False when the row is none of these.
    pub(crate) fn set(
        &self,
        measure: Option<Measure>,
        key: &str,
        value: FieldValue,
        limits: &mut QualityLimits,
    ) -> bool {
        let (Some(m), FieldValue::Number(v)) = (measure, value) else {
            return false;
        };
        let new = match key {
            WARN => (Some(v), self.bad),
            BAD => (self.doubtful, Some(v)),
            _ => return false,
        };
        if limits.set(m, new.0, new.1).is_err() {
            // Still refused when it is no number: the old ones stay.
            let both = (new.0.and(Some(v)), new.1.and(Some(v)));
            let _ = limits.set(m, both.0, both.1);
        }
        true
    }

    pub(crate) fn press(&self, key: &str, limits: &mut QualityLimits) -> bool {
        if key != USUAL {
            return false;
        }
        *limits = QualityLimits::default();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_past_the_other_takes_it_along() {
        let mut limits = QualityLimits::default();
        let angle = Some(Measure::MinDihedral);
        let mut rows = LimitRows::default();
        rows.read(angle, &limits);
        assert!(rows.set(angle, WARN, FieldValue::Number(20.0), &mut limits));
        assert_eq!(limits.get(Measure::MinDihedral).warning, Some(20.0));
        assert_eq!(limits.get(Measure::MinDihedral).error, Some(2.0));
        rows.read(angle, &limits);
        // Bad from 30° on, doubtful from 20° on: doubtful starts at 30° too.
        rows.set(angle, BAD, FieldValue::Number(30.0), &mut limits);
        let l = limits.get(Measure::MinDihedral);
        assert_eq!((l.warning, l.error), (Some(30.0), Some(30.0)));
        rows.read(angle, &limits);
        rows.set(angle, BAD, FieldValue::Number(f64::NAN), &mut limits);
        assert_eq!(limits.get(Measure::MinDihedral).error, Some(30.0));
        assert!(rows.press(USUAL, &mut limits));
        assert_eq!(limits, QualityLimits::default());
        // One that is only told says so, until it has a limit of one's own.
        let shown = |rows: &LimitRows| {
            let mut out = Vec::new();
            rows.push_fields(&mut out);
            out.iter().any(|f| f.key == "f_ana_note")
        };
        let jump = Some(Measure::SizeJump);
        rows.read(jump, &limits);
        assert!(shown(&rows));
        rows.set(jump, WARN, FieldValue::Number(5.0), &mut limits);
        rows.read(jump, &limits);
        assert!(!shown(&rows));
    }
}
