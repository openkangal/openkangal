// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the study as the engine takes them.

use crate::analysis::{Settings, Study, EVEN};
use crate::forms::on_voxels::refuse;
use kangal_analysis::AnalysisError;
use kangal_generate::Aim;

/// Voxels in the least radius when it is not given.
const RADIUS: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asked {
    pub(super) aim: Aim,
    /// mm: inwards and outwards.
    pub(super) reach: [f64; 2],
    /// mm; 0: from the voxels.
    radius: f64,
    /// All loads act at once.
    pub(super) together: bool,
    /// mm; 0: found from the size of the body.
    pub(super) voxel: f64,
    pub(super) rounds: usize,
}

impl Asked {
    pub(super) fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == EVEN.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the faces"))?;
        Asked::read(&own.settings)
    }

    fn read(s: &Settings) -> Result<Asked, AnalysisError> {
        let reach = [s.get("inwards"), s.get("outwards")];
        if reach == [0.0; 2] {
            return Err(refuse(
                "the faces may move neither inwards nor outwards: allow one of them",
            ));
        }
        Ok(Asked {
            aim: match s.chosen("aim") {
                "stress" => Aim::Stress(s.get("stress")),
                _ => Aim::Even,
            },
            reach,
            radius: s.get("radius"),
            together: s.chosen("cases") == "together",
            voxel: s.get("voxel"),
            rounds: s.count("rounds"),
        })
    }

    pub(super) fn farthest(&self) -> f64 {
        self.reach[0].max(self.reach[1])
    }

    /// The least radius on voxels of side `cell`, mm.
    pub(super) fn radius(&self, cell: f64) -> f64 {
        self.radius.max(RADIUS * cell)
    }

    /// How far from the chosen faces those that go on smoothly from them move
    /// too, mm.
    pub(super) fn fade(&self, cell: f64) -> f64 {
        2.0 * self.farthest() + 4.0 * cell
    }

    /// Empty voxels around the body: room to grow into.
    pub(super) fn spare(&self, cell: f64) -> usize {
        (self.reach[1] / cell).ceil() as usize + 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn asked(set: &[(&str, f64)]) -> Result<Asked, AnalysisError> {
        let usual = Filled::usual(&EVEN);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings)
    }

    #[test]
    fn the_settings_become_an_aim_and_a_reach() {
        let usual = asked(&[]).unwrap();
        assert_eq!((usual.aim, usual.reach), (Aim::Even, [2.0, 2.0]));
        assert_eq!((usual.radius(0.5), usual.spare(0.5)), (1.0, 6));
        let out = asked(&[("aim", 1.0), ("stress", 80.0), ("inwards", 0.0)]).unwrap();
        assert_eq!((out.aim, out.reach), (Aim::Stress(80.0), [0.0, 2.0]));
        assert!(asked(&[("inwards", 0.0), ("outwards", 0.0)]).is_err());
    }
}
