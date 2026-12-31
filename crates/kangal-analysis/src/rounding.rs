// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a result is nothing but the rounding of its numbers. A body that
//! grows freely with its warming, or goes along with another one, has no
//! stress; its numbers say some billionths, and every comparison with these is
//! chance. Such values become 0 (docs/design/solution-quality.md, "Nothing but
//! rounding").

use crate::{Material, Reaction};
use glam::DVec3;
use kangal_field::Mesh;

/// What the equations leave over, as a part of the stress it would take to
/// hold the free strain back, and of that of a strain as large as the
/// displacement over the size.
const OF_WARMING: f64 = 1e-7;
const OF_MOTION: f64 = 1e-10;
/// A sum of forces is more exact than a stress in one place.
const SUMS: f64 = 1e-2;

/// Below these the numbers of a body say nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rounding {
    /// MPa.
    pub stress: f64,
    /// N.
    pub force: f64,
}

impl Rounding {
    /// Of the displacements `u`, three per node, of a body that wants to take
    /// strains up to `free`.
    pub fn of(material: Material, mesh: &Mesh, u: &[f64], free: f64) -> Rounding {
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in mesh.nodes.iter().copied().map(DVec3::from) {
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        let size = (hi - lo).length();
        let moved = u.chunks_exact(3).map(|u| DVec3::from_slice(u).length());
        let moved = kangal_field::largest(moved);
        let stiff = material.young / (1.0 - 2.0 * material.poisson);
        let stress = stiff * (OF_WARMING * free.abs() + OF_MOTION * moved / size);
        // Of what is no number nothing is taken away.
        if !(stress.is_finite() && size.is_finite()) {
            return Rounding::default();
        }
        Rounding {
            stress,
            force: SUMS * stress * size * size,
        }
    }

    /// Do these stresses say nothing?
    pub fn is_all(&self, stresses: &[[f64; 6]]) -> bool {
        let mut all = stresses.iter().flatten();
        all.all(|s| s.abs() <= self.stress)
    }

    /// `force`, or 0 when it says nothing.
    pub fn clean(&self, force: DVec3) -> DVec3 {
        match force.length() <= self.force {
            true => DVec3::ZERO,
            false => force,
        }
    }
}

impl Rounding {
    /// [`Self::clean`] for what each restraint carries.
    pub fn clean_each(&self, mut all: Vec<Reaction>) -> Vec<Reaction> {
        all.iter_mut().for_each(|r| r.force = self.clean(r.force));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_tet4, linspace};

    const STEEL: Material = Material {
        young: 210e3,
        poisson: 0.3,
    };

    #[test]
    fn the_rest_of_a_free_growth_is_nothing_and_a_small_load_is_not() {
        let line = |l: f64| linspace(0.0, l, 2);
        let mesh = box_tet4(&line(50.0), &line(20.0), &line(10.0));
        let grown = 1.2e-3;
        let u: Vec<f64> = mesh.nodes.iter().flatten().map(|x| grown * x).collect();
        let r = Rounding::of(STEEL, &mesh, &u, grown);
        assert!(r.is_all(&[[2e-9; 6]]));
        assert_eq!(r.clean(DVec3::splat(1e-7)), DVec3::ZERO);
        // The same block under its own weight of 0.77 N.
        let u = vec![1e-7; u.len()];
        let r = Rounding::of(STEEL, &mesh, &u, 0.0);
        assert!(!r.is_all(&[[4e-4; 6]]));
        assert_eq!(r.clean(DVec3::X), DVec3::X);
    }

    #[test]
    fn nothing_is_taken_from_what_is_no_number() {
        let line = linspace(0.0, 1.0, 1);
        let mesh = box_tet4(&line, &line, &line);
        let r = Rounding::of(STEEL, &mesh, &[f64::NAN; 24], 0.0);
        assert!(!r.is_all(&[[f64::NAN; 6]]));
        assert_eq!(r, Rounding::default());
    }
}
