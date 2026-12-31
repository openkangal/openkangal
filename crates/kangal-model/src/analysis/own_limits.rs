// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits of mesh quality of the document's own (docs/design/mesh-quality.md,
//! "Own limits"): only those the user changed; the others stay the usual
//! ones, also when the program gets better reasons for them.

use super::Analysis;
use kangal_analysis::{Measure, QualityLimits};
use serde::{Deserialize, Serialize};

/// From which value of a measure an element is doubtful, and from which it
/// is bad.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnLimit {
    /// [`Measure::id`]; one this program does not know is kept.
    pub measure: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubtful: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad: Option<f64>,
}

fn measure(id: &str) -> Option<Measure> {
    Measure::ALL.into_iter().find(|m| m.id() == id)
}

impl Analysis {
    /// The limits its meshes are judged by.
    pub fn quality_limits(&self) -> QualityLimits {
        let mut out = QualityLimits::default();
        for l in &self.mesh_limits {
            if let Some(m) = measure(&l.measure) {
                // A checked document has none that contradict each other.
                let _ = out.set(m, l.doubtful, l.bad);
            }
        }
        out
    }

    /// Keeps what of `limits` differs from the usual ones.
    pub fn set_quality_limits(&mut self, limits: &QualityLimits) {
        let usual = QualityLimits::default();
        let changed = Measure::ALL
            .into_iter()
            .filter(|&m| limits.get(m) != usual.get(m));
        let own = changed.map(|m| OwnLimit {
            measure: m.id().to_owned(),
            doubtful: limits.get(m).warning,
            bad: limits.get(m).error,
        });
        let own: Vec<OwnLimit> = own.collect();
        self.mesh_limits.retain(|l| measure(&l.measure).is_none());
        self.mesh_limits.extend(own);
    }

    pub(super) fn has_bad_limit(&self) -> bool {
        let bad = |l: &OwnLimit| match measure(&l.measure) {
            Some(m) => QualityLimits::default().set(m, l.doubtful, l.bad).is_err(),
            None => [l.doubtful, l.bad].iter().flatten().any(|v| !v.is_finite()),
        };
        self.mesh_limits.iter().any(bad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_limits_are_kept_and_come_back() {
        let mut a = Analysis::new();
        assert_eq!(a.quality_limits(), QualityLimits::default());
        let mut own = QualityLimits::default();
        own.set(Measure::MinDihedral, Some(15.0), Some(5.0))
            .unwrap();
        own.set(Measure::Condition, Some(3.0), None).unwrap();
        a.set_quality_limits(&own);
        let kept: Vec<&str> = a.mesh_limits.iter().map(|l| &*l.measure).collect();
        assert_eq!(kept, ["smallest_angle", "condition"]);
        assert_eq!(a.quality_limits(), own);
        // One of a later program stays, the known ones go back.
        a.mesh_limits.push(OwnLimit {
            measure: "colour".into(),
            doubtful: Some(1.0),
            bad: None,
        });
        a.set_quality_limits(&QualityLimits::default());
        assert_eq!(a.mesh_limits.len(), 1);
        assert_eq!(a.quality_limits(), QualityLimits::default());
        assert!(!a.has_bad_limit());
        a.mesh_limits.push(OwnLimit {
            measure: "smallest_angle".into(),
            doubtful: Some(5.0),
            bad: Some(10.0),
        });
        assert!(a.has_bad_limit());
    }
}
