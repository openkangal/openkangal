// SPDX-License-Identifier: AGPL-3.0-or-later
//! The root of a seam that is not welded through: the stress of its throat
//! from the force each mm of it carries (docs/design/weld-fatigue.md,
//! "Roots").
//!
//! After EN 1993-1-9, chapter 5: across the seam the size of the normal stress
//! and of the shear square to it counts together, the shear along it by
//! itself (also D. Radaj, C. M. Sonsino and W. Fricke, Fatigue Assessment of
//! Welded Joints by Local Approaches, 2006, on nominal stress in the throat).
//! What is welded through lengthens the shortest way out of the root, but not
//! by its whole depth (J. Maljaars and others, International Journal of
//! Fatigue 175, 107742, 2023).

use super::Toe;
use crate::error::{positive, FatigueError};
use glam::DVec3;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

/// The throat that carries at one seam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    /// The height of the triangle of the seam, mm.
    pub throat: f64,
    /// Seams beside the plate, 1 or 2, that share what is welded through.
    pub sides: usize,
    /// The part of the plate that is welded through, and its thickness, mm.
    pub through: Option<(f64, f64)>,
}

/// What a mm of the seam carries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Carried {
    /// N/mm.
    pub force: DVec3,
    /// About the line of the seam, N·mm/mm.
    pub bending: f64,
}

/// Forces across smaller than this part of the largest one have no
/// direction.
const NOTHING: f64 = 1e-12;

impl Root {
    /// The height that carries, mm: the shortest way from the tip of the root
    /// to the face of a seam with two equal legs. To its slope while the depth
    /// is no more than a leg, else to its corner on the plate.
    pub fn carries(&self) -> Result<f64, FatigueError> {
        let own = positive(self.throat, "the throat of the seam")?;
        if !(1..=2).contains(&self.sides) {
            return Err(FatigueError::BadInput("a seam on one side or on two"));
        }
        let Some((share, plate)) = self.through else {
            return Ok(own);
        };
        if !(0.0..1.0).contains(&share) {
            return Err(FatigueError::BadInput(
                "less than the whole plate welded through: else there is no root",
            ));
        }
        let plate = positive(plate, "the thickness of the plate at the seam")?;
        let depth = share * plate / self.sides as f64;
        let leg = SQRT_2 * own;
        Ok(match depth <= leg {
            true => own + depth * FRAC_1_SQRT_2,
            false => leg.hypot(depth),
        })
    }

    /// The place `node` of a seam that runs `along`, `at` mm from its start,
    /// and the stress of its throat under each load case: for one case or
    /// two. The range between two cases is that of the vector of the force
    /// across the seam.
    pub fn stresses(
        &self,
        (node, at): (u32, f64),
        along: DVec3,
        cases: &[Carried],
    ) -> Result<(Toe, Vec<[f64; 6]>), FatigueError> {
        let throat = self.carries()?;
        let along = along
            .try_normalize()
            .ok_or(FatigueError::BadInput("the way a seam runs"))?;
        let ([only] | [_, only]) = cases else {
            return Err(FatigueError::BadInput("one load case or two"));
        };
        let first = match cases.len() {
            1 => Carried::default(),
            _ => cases[0],
        };
        let sound = |c: &Carried| c.force.is_finite() && c.bending.is_finite();
        if !cases.iter().all(sound) {
            return Err(FatigueError::BadInput("the forces of a seam"));
        }
        let change = (only.force - first.force).reject_from_normalized(along);
        let size = only.force.length() + first.force.length();
        let across = match change.length() > NOTHING * size {
            true => change.normalize(),
            false => along.any_orthonormal_vector(),
        };
        // Which side of the throat bending pulls is not known: it adds.
        let sign = match only.bending < first.bending {
            true => -1.0,
            false => 1.0,
        };
        let of = |c: &Carried| {
            let mut out = [0.0; 6];
            let normal = c.force.dot(across) / throat + sign * 6.0 * c.bending / (throat * throat);
            let shear = c.force.dot(along) / throat;
            // In the axes of the part: across by across, across by along.
            let (a, b) = (across, along);
            for (value, (i, j)) in
                out.iter_mut()
                    .zip([(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)])
            {
                *value = normal * a[i] * a[j] + shear * (a[i] * b[j] + a[j] * b[i]);
            }
            out
        };
        let place = Toe {
            node,
            at,
            across,
            along,
        };
        Ok((place, cases.iter().map(of).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loading::Loading;
    use crate::weld::{Along, Weld};

    const ROOT: Root = Root {
        throat: 5.0,
        sides: 2,
        through: None,
    };

    fn along(loading: Loading) -> Along {
        Along {
            weld: Weld::new(36.0),
            shear: Some(80.0),
            loading,
            raised: 1.0,
            wanted: 2e6,
        }
    }

    fn pulled(force: DVec3) -> Carried {
        Carried {
            force,
            bending: 0.0,
        }
    }

    /// A cross joint under a pull of 400 N on each mm of its plate, with a
    /// seam of 5 mm on both sides: 400 / (2 · 5) = 40 MPa.
    #[test]
    fn a_cross_joint_has_its_force_over_two_throats() {
        let half = pulled(DVec3::new(0.0, 0.0, 200.0));
        let (toe, stress) = ROOT.stresses((0, 0.0), DVec3::X, &[half]).unwrap();
        let judged = along(Loading::ZeroToMax).judge(&toe, &stress).unwrap();
        assert!((judged.range - 40.0).abs() < 1e-9);
        let by_hand = (40.0f64 / 36.0).powi(3);
        assert!((judged.used() / by_hand - 1.0).abs() < 1e-6);
        assert!(judged.by_shear < 1e-12);
    }

    /// 6 of 12 mm welded through: 3 mm on each side, seen from the slope of
    /// the seam 3 / sqrt 2. A leg of 7 mm over a deeper and deeper root.
    #[test]
    fn what_is_welded_through_carries_too() {
        let part = Root {
            through: Some((0.5, 12.0)),
            ..ROOT
        };
        let near = |r: Root, want: f64| {
            let got = r.carries().unwrap();
            assert!((got - want).abs() < 1e-5, "{got} for {want}");
        };
        near(part, 7.12132);
        near(Root { sides: 1, ..part }, 9.24264);
        for (depth, want) in [(2.0, 6.36396), (5.0, 8.48528), (8.0, 10.63015)] {
            let deep = Root {
                throat: 7.0 * FRAC_1_SQRT_2,
                sides: 1,
                through: Some((depth / 20.0, 20.0)),
            };
            near(deep, want);
        }
        let whole = Root {
            through: Some((1.0, 12.0)),
            ..ROOT
        };
        assert!(whole.carries().is_err());
    }

    /// Shear along the seam by its own curve, slope 5.
    #[test]
    fn a_force_along_it_is_shear() {
        let own = pulled(DVec3::new(500.0, 0.0, 0.0));
        let (toe, stress) = ROOT.stresses((0, 0.0), DVec3::X, &[own]).unwrap();
        let judged = along(Loading::ZeroToMax).judge(&toe, &stress).unwrap();
        assert!(judged.range.abs() < 1e-9);
        let by_hand = (100.0f64 / 80.0).powi(5);
        assert!((judged.by_shear / by_hand - 1.0).abs() < 1e-6);
    }

    /// The force turns from up to sideways: the range is that of the vector.
    /// Bending changes with it and adds.
    #[test]
    fn between_two_cases_the_vector_counts() {
        let first = pulled(DVec3::new(0.0, 0.0, 200.0));
        let mut then = pulled(DVec3::new(0.0, 150.0, 0.0));
        let range = |cases: &[Carried]| {
            let (toe, stress) = ROOT.stresses((0, 0.0), DVec3::X, cases).unwrap();
            let own = along(Loading::between_two());
            own.judge(&toe, &stress).unwrap().range
        };
        assert!((range(&[first, then]) - 50.0).abs() < 1e-9);
        then.bending = -25.0;
        assert!((range(&[first, then]) - 56.0).abs() < 1e-9);
    }
}
