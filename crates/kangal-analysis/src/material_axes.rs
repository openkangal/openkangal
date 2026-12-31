// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the material axes 1, 2 and 3 of a body point: grain, fibres, the
//! layers of a print. Straight ones are the same everywhere; round ones turn
//! with the place (docs/design/directions.md, "Axes").

use crate::{AnalysisError, Axes};
use glam::DVec3;
use kangal_fe::directions::{turned_stiffness, turned_strain};

/// The material axes of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialAxes {
    base: Axes,
    /// Each material axis by its parts along the three directions of `base`.
    turn: [DVec3; 3],
}

impl Default for MaterialAxes {
    /// Those of the part.
    fn default() -> Self {
        MaterialAxes {
            base: Axes::Part,
            turn: DVec3::AXES,
        }
    }
}

impl MaterialAxes {
    /// Axis 1 along direction `first` (0 to 2) of `base`, axes 2 and 3 along
    /// the ones after it in turn; then 1 and 2 turned about 3 by `angle`,
    /// degrees, 1 towards 2. Round the axis of a tube with `first` 1, axis 1
    /// lies in its wall: round it at 0, along it at 90.
    pub fn new(base: Axes, first: usize, angle: f64) -> Result<MaterialAxes, AnalysisError> {
        if first > 2 || !angle.is_finite() || !base.is_usable() {
            return Err(AnalysisError::BadInput("the material axes"));
        }
        let [a, b, c] = [0, 1, 2].map(|k| DVec3::AXES[(first + k) % 3]);
        // Right angles stay exact.
        let (s, c1) = match angle.rem_euclid(360.0) {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            other => other.to_radians().sin_cos(),
        };
        Ok(MaterialAxes {
            base,
            turn: [a * c1 + b * s, b * c1 - a * s, c],
        })
    }

    /// Are they the same everywhere?
    pub fn are_straight(&self) -> bool {
        !matches!(self.base, Axes::Around { .. })
    }

    /// The directions they are counted from.
    pub fn base(&self) -> Axes {
        self.base
    }

    /// Each axis by its parts along the directions of [`Self::base`].
    pub fn turn(&self) -> [DVec3; 3] {
        self.turn
    }

    /// The axes 1, 2 and 3 at `p`; on the axis of round ones any that fit.
    pub fn at(&self, p: DVec3) -> [DVec3; 3] {
        self.from_base(self.base_at(p).0)
    }

    fn from_base(&self, base: [DVec3; 3]) -> [DVec3; 3] {
        (self.turn).map(|t| base[0] * t.x + base[1] * t.y + base[2] * t.z)
    }

    /// The directions of the base at `p`, and whether they mean something
    /// there.
    fn base_at(&self, p: DVec3) -> ([DVec3; 3], bool) {
        if let Some(own) = self.base.at(p) {
            return (own, true);
        }
        let axis = match self.base {
            Axes::Around { direction, .. } => direction.normalize_or_zero(),
            _ => DVec3::Z,
        };
        let radial = axis.any_orthonormal_vector();
        ([radial, axis.cross(radial), axis], false)
    }

    /// Stress for a unit strain at `p` in the axes of the part, from that
    /// along the material axes. In the order `xx yy zz yz xz xy`.
    pub(crate) fn stiffness_at(&self, own: &[[f64; 6]; 6], p: DVec3) -> [[f64; 6]; 6] {
        turned_stiffness(own, self.at(p).map(|a| a.to_array()))
    }

    /// The strain `own` along the material axes at `p`, in the axes of the
    /// part. On the axis of round ones the mean of all ways round: what the
    /// places beside it come to together.
    pub(crate) fn strain_at(&self, own: [f64; 3], p: DVec3) -> [f64; 6] {
        let (base, sound) = self.base_at(p);
        let strain = |base| turned_strain(own, self.from_base(base).map(|a: DVec3| a.to_array()));
        if sound {
            return strain(base);
        }
        let [r, t, a] = base;
        let round = [[r, t, a], [t, -r, a], [-r, -t, a], [-t, r, a]].map(strain);
        std::array::from_fn(|i| round.iter().map(|e| e[i]).sum::<f64>() / 4.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUND: Axes = Axes::Around {
        point: DVec3::new(1.0, 0.0, 0.0),
        direction: DVec3::new(0.0, 0.0, 2.0),
    };

    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-12, "{a} {b}");
    }

    #[test]
    fn a_winding_lies_in_the_wall() {
        let p = DVec3::new(11.0, 0.0, 4.0);
        // Radial X, tangential Y, axial Z there.
        let hoop = MaterialAxes::new(ROUND, 1, 0.0).unwrap().at(p);
        near(hoop[0], DVec3::Y);
        near(hoop[1], DVec3::Z);
        near(hoop[2], DVec3::X);
        let along = MaterialAxes::new(ROUND, 1, 90.0).unwrap().at(p);
        near(along[0], DVec3::Z);
        near(along[2], DVec3::X);
        let half = MaterialAxes::new(ROUND, 1, 45.0).unwrap().at(p);
        near(half[0], (DVec3::Y + DVec3::Z).normalize());
        // They turn with the place.
        let up = MaterialAxes::new(ROUND, 1, 0.0).unwrap();
        near(up.at(DVec3::new(1.0, 5.0, 0.0))[0], -DVec3::X);
    }

    #[test]
    fn axes_are_square_and_right_handed_everywhere() {
        for first in 0..3 {
            for angle in [0.0, 30.0, 90.0, -77.0, 180.0] {
                let own = MaterialAxes::new(ROUND, first, angle).unwrap();
                for p in [DVec3::new(3.0, 4.0, 5.0), DVec3::new(1.0, 0.0, 9.0)] {
                    let [a, b, c] = own.at(p);
                    near(a.cross(b), c);
                    assert!((a.length() - 1.0).abs() < 1e-12 && a.dot(b).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn on_the_axis_a_strain_is_the_same_all_round() {
        let own = MaterialAxes::new(ROUND, 1, 0.0).unwrap();
        // 1 round, 2 along, 3 outwards.
        let e = own.strain_at([1.0, 5.0, 3.0], DVec3::new(1.0, 0.0, 7.0));
        let want = [2.0, 2.0, 5.0, 0.0, 0.0, 0.0];
        assert!(
            e.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12),
            "{e:?}"
        );
    }

    #[test]
    fn what_gives_no_axes_is_refused() {
        assert!(MaterialAxes::new(Axes::Part, 3, 0.0).is_err());
        assert!(MaterialAxes::new(Axes::Part, 0, f64::NAN).is_err());
        let none = Axes::Around {
            point: DVec3::ZERO,
            direction: DVec3::ZERO,
        };
        assert!(MaterialAxes::new(none, 0, 0.0).is_err());
    }
}
