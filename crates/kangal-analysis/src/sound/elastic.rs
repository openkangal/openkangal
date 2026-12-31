// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a held structure as those of a part that swings with a
//! fluid.

use kangal_fe::loaded::Swinging;
use kangal_linsolve::SolveError;
use kangal_sound::together::Elastic;

pub struct Swung<'a>(pub Swinging<'a>);

impl Elastic for Swung<'_> {
    fn size(&self) -> usize {
        self.0.size()
    }

    fn stiffness(&self, x: &[f64], y: &mut [f64]) {
        self.0.stiffness(x, y);
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.0.mass(x, y);
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.0.solve_all(b)
    }

    fn expand(&self, x: &[f64]) -> Vec<f64> {
        self.0.expand(x)
    }

    fn gather(&self, forces: &[f64]) -> Vec<f64> {
        self.0.gather(forces)
    }
}
