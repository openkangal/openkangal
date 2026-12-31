// SPDX-License-Identifier: AGPL-3.0-or-later
//! The waves that run through a cell that repeats, and the frequencies that do
//! not pass (docs/design/even-cell.md, "Waves that do not pass").

use super::warmth::{Both, One};
use super::{refuse, why};
use crate::analysis::Line;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_generate::{path_of, waves, Bands, Look, Waving, WavingError};
use kangal_implicit::Tape;
use kangal_linsolve::SolveError;
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::Matrix6;

/// Cubes along the shortest side: all of them at once make a system for each
/// place on the way.
const CUBES: usize = 10;
/// More cubes than this would take hours.
const MOST: f64 = 8000.0;
/// Places on each leg of the way.
const STEPS: usize = 6;
/// t/mm³ in a kg/m³.
const DENSE: f64 = 1e-12;

pub(super) struct Cell<'a> {
    pub tape: &'a Tape,
    /// Where it begins, and its sides.
    pub sides: (DVec3, DVec3),
    /// mm for a length of 1.
    pub scale: f64,
    pub is_pattern: bool,
}

pub(super) struct Waves {
    pub bands: Bands,
    pub is_pattern: bool,
}

fn stuff(own: &One) -> (Matrix6, f64) {
    (isotropic(own.young, own.poisson), DENSE * own.density)
}

impl Cell<'_> {
    pub(super) fn waves(
        &self,
        both: &Both,
        curves: usize,
        told: &dyn Fn(f64),
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Waves, AnalysisError> {
        if both.filler.is_some_and(|f| !(f.density > 0.0)) {
            return Err(refuse(
                "waves need the density of what fills the gaps: type it, or leave the waves out",
            ));
        }
        let sides = self.sides.1;
        let short = sides.min_element();
        let cubes = (sides / short).element_product() * (CUBES as f64).powi(3);
        if cubes > MOST {
            return Err(refuse(
                "the sides of this cell are too unlike to look at its waves: its longest side \
                 may be about eight times the others",
            ));
        }
        let of = Waving {
            solid: stuff(&both.solid),
            filler: both.filler.as_ref().map(stuff),
        };
        let look = Look {
            voxels: CUBES,
            scale: self.scale,
            path: path_of(self.is_pattern),
            steps: STEPS,
            count: curves,
        };
        let bands = waves(self.tape, self.sides, &of, &look, told, stopped);
        let bands = bands.map_err(|e| match e {
            WavingError::Cell(e) => why(e),
            WavingError::Solve(SolveError::Stopped) => AnalysisError::Stopped,
            WavingError::Solve(e) => refuse(format!("the waves of the cell: {e}")),
        })?;
        Ok(Waves {
            bands,
            is_pattern: self.is_pattern,
        })
    }
}

impl Waves {
    pub(super) fn lines(&self) -> Vec<Line> {
        let b = &self.bands;
        let count = b.frequencies.iter().map(Vec::len).min().unwrap_or(0);
        let line = |n: usize| -> Line {
            let points = b.at.iter().zip(&b.frequencies).map(|(x, f)| [*x, f[n]]);
            (format!("Curve {}", n + 1), points.collect())
        };
        (0..count).map(line).collect()
    }

    /// The names of the corners of the way.
    pub(super) fn way(&self) -> &'static str {
        match self.is_pattern {
            true => "none, X, XY, XYZ, none",
            false => "none, X, XY, Y, none, Z, XZ, XYZ, YZ, Z",
        }
    }
}
