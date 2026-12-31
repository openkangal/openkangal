// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that want to change their shape by themselves: the forces of a
//! strain given in each voxel, and those a deformed part of a body has on
//! its nodes (docs/design/additive.md, "Layer by layer").

use super::cubes::Cubes;
use super::grid::Lattice;
use super::model::Force;
use super::solve::{Displacements, Solver};
use super::stiffness::strain_forces;
use glam::DVec3;

impl Solver {
    /// The forces with which voxels of material `m`, full by `share`, take
    /// the strains `strain` (`xx, yy, zz, yz, zx, xy`, shear as angles) when
    /// nothing hinders them. Lists shorter than the grid end early.
    pub fn strain_load(&self, m: usize, share: &[f32], strain: &[[f32; 6]]) -> Force {
        let frame = self.frame();
        let lattice = Lattice { cubes: frame.dims };
        let [nx, ny, _] = lattice.nodes();
        let unit = strain_forces(&self.materials()[m]);
        let area = frame.cell * frame.cell;
        let mut all = vec![DVec3::ZERO; lattice.node_count()];
        for (e, (share, strain)) in share.iter().zip(strain).enumerate() {
            if *share == 0.0 || strain.iter().all(|s| *s == 0.0) {
                continue;
            }
            let at = frame.cube(e);
            let scale = area * f64::from(*share);
            for a in 0..8 {
                let [x, y, z] = Lattice::corner(at, a);
                let mut f = [0.0; 3];
                for (c, f) in f.iter_mut().enumerate() {
                    let own = strain.iter().zip(&unit);
                    *f = own.map(|(s, row)| f64::from(*s) * row[3 * a + c]).sum();
                }
                all[x + nx * (y + ny * z)] += scale * DVec3::from_array(f);
            }
        }
        let some = all
            .into_iter()
            .enumerate()
            .filter(|(_, f)| *f != DVec3::ZERO);
        Force { on: some.collect() }
    }

    /// The forces voxels of material `m`, full by `share`, need on every
    /// node to be deformed like `u`.
    pub fn holding_forces(&self, m: usize, share: &[f32], u: &Displacements) -> Vec<DVec3> {
        let lattice = Lattice {
            cubes: self.frame().dims,
        };
        let cubes = Cubes::<f64>::single(lattice, self.stiffness_of(m), share);
        let mut y = vec![0.0; u.values.len()];
        cubes.apply(&u.values, &mut y);
        (0..lattice.node_count())
            .map(|n| DVec3::from_array([0, 1, 2].map(|c| y[lattice.place_of(n, c)])))
            .collect()
    }
}
