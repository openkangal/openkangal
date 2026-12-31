// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the study as the engine takes them.

use crate::analysis::{Settings, Study, IMPROVE};
use crate::forms::on_voxels::refuse;
use kangal_analysis::adjoint::{Aim, Followed};
use kangal_analysis::AnalysisError;

/// Sides of an element in the radius when it is not given.
const RADIUS: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asked {
    pub(super) what: Followed,
    /// Of the result, in sentences, and its unit.
    pub(super) name: &'static str,
    pub(super) aim: Aim,
    /// mm: inwards and outwards.
    pub(super) reach: [f64; 2],
    pub(super) wall: f64,
    /// mm; 0: from the elements.
    radius: f64,
    /// mm; 0: found from the size of the body.
    pub(super) voxel: f64,
    pub(super) rounds: usize,
}

impl Asked {
    pub(super) fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == IMPROVE.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the shape"))?;
        Asked::read(&own.settings)
    }

    fn read(s: &Settings) -> Result<Asked, AnalysisError> {
        let reach = [s.get("inwards"), s.get("outwards")];
        if reach == [0.0; 2] {
            return Err(refuse(
                "the faces may move neither inwards nor outwards: allow one of them",
            ));
        }
        let (what, name) = match s.chosen("result") {
            "compliance" => (Followed::Compliance, "compliance"),
            "displacement" => (Followed::Displacement(None), "largest displacement"),
            _ => (Followed::Stress, "largest stress"),
        };
        Ok(Asked {
            what,
            name,
            aim: match s.chosen("aim") {
                "lighter" => Aim::Lighter {
                    most: Some(s.get("most")).filter(|m| *m > 0.0),
                },
                _ => Aim::Smaller {
                    volume: 0.01 * s.get("volume"),
                },
            },
            reach,
            wall: s.get("wall"),
            radius: s.get("radius"),
            voxel: s.get("voxel"),
            rounds: s.count("rounds"),
        })
    }

    pub(super) fn farthest(&self) -> f64 {
        self.reach[0].max(self.reach[1])
    }

    /// Over so much the movement is smooth, on elements of the size `element`,
    /// mm.
    pub(super) fn radius(&self, element: f64) -> f64 {
        match self.radius > 0.0 {
            true => self.radius,
            false => RADIUS * element,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn asked(set: &[(&str, f64)]) -> Result<Asked, AnalysisError> {
        let usual = Filled::usual(&IMPROVE);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings)
    }

    #[test]
    fn the_settings_become_an_aim() {
        let usual = asked(&[]).unwrap();
        assert_eq!(usual.aim, Aim::Smaller { volume: 1.0 });
        assert_eq!((usual.what, usual.radius(2.0)), (Followed::Stress, 5.0));
        let of = |most| asked(&[("aim", 1.0), ("result", 1.0), ("most", most)]).unwrap();
        assert_eq!(of(0.0).aim, Aim::Lighter { most: None });
        assert_eq!(of(80.0).aim, Aim::Lighter { most: Some(80.0) });
        assert_eq!(of(0.0).what, Followed::Compliance);
        assert!(asked(&[("inwards", 0.0), ("outwards", 0.0)]).is_err());
    }
}
