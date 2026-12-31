// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where triangles are too large for how thin their wall is and how hard it is
//! pulled (docs/design/shells-and-beams.md, "Bent far").

use super::{Far, FarState, Walls};
use crate::model::{Model, ShellError};
use crate::parts::Parts;

/// The pull times the square of the side over the bending stiffness, beyond which
/// triangles may tilt against each other although the wall is taut. The least found
/// is 2700, at a strain of 5 %, for even, crossed and long triangles pulled along one
/// side and pressed across it; narrow ones around one point stand at 560 and were not
/// taken further.
const TILTS: f64 = 2000.0;

impl FarState {
    /// The share of the area of all walls that lies in triangles of elastic walls
    /// pulled so hard that their shape and stresses may be wrong. Triangles between
    /// quadrilaterals have straight sides and do not count, nor do walls that yield:
    /// their pull has an end, and their limit is not known.
    pub fn pulled_too_hard(&self, model: &Model, far: &Far) -> Result<f64, ShellError> {
        let parts = Parts::new(model)?;
        let (mut all, mut hard) = (0.0, 0.0);
        for (n, (own, shell)) in self.rest.shells.iter().zip(&model.shells).enumerate() {
            let area: f64 = own.weights.iter().sum();
            all += area;
            let corners = shell.corners();
            let walls = far.walls.get(shell.layers).unwrap_or(&Walls::Elastic);
            if corners.len() != 3 || *walls != Walls::Elastic {
                continue;
            }
            let place = |k: usize| model.points[corners[k % 3] as usize];
            let sides = (0..3)
                .filter(|k| parts.leads[n][*k] != 0.0)
                .map(|k| place(k).distance_squared(place(k + 1)));
            let side = kangal_field::largest(sides);
            let c = &parts.stiffness[shell.layers];
            let bends = c.at(3, 3).min(c.at(4, 4));
            // Heat that is let go pulls nothing.
            let free = model.layers[shell.layers].free_forces();
            let pull = |strains: &[f64; 8]| {
                let own = c.forces(strains);
                let [a, b, s] = [0, 1, 2].map(|i| own[i] - self.rest.free * free[i]);
                0.5 * (a + b) + (0.5 * (a - b)).hypot(s)
            };
            let most = own.stations.iter().map(|s| pull(&s.strains));
            // A pull that is no number is not taken for a small one.
            if !(kangal_field::largest(most) * side <= TILTS * bends) {
                hard += area;
            }
        }
        Ok(if all > 0.0 { hard / all } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use crate::far::Far;
    use crate::grid::{grid, Cells};
    use crate::*;
    use glam::DVec3;

    /// A strip 0.1 thick pulled by 4 %: `E t e · side² / D` is `12 e (side / t)²`
    /// without a Poisson's ratio, so 960 for sides of 4.47 (cells of 4 by 2) and
    /// 3840 for twice that.
    #[test]
    fn large_triangles_of_a_pulled_foil_are_told() {
        for (cells, kind, share) in [
            (2, Cells::Triangles, 1.0),
            (4, Cells::Triangles, 0.0),
            (2, Cells::Quads, 0.0),
        ] {
            let mut m = Model {
                layers: vec![Layers::even(0.1, Ply::even(210_000.0, 0.0, 0.0))],
                ..Model::default()
            };
            let at = |s: f64, t: f64| DVec3::new(16.0 * s, 8.0 * t, 0.0);
            grid(&mut m, [cells, cells], kind, 0, |_| DVec3::X, at).unwrap();
            m.hold_where(|_| true, &[Y, Z, TURN_X, TURN_Y, TURN_Z]);
            for p in 0..m.points.len() {
                m.holds.push(Hold {
                    place: Place::Point(p as u32),
                    unknown: X,
                    value: 0.04 * m.points[p].x,
                });
            }
            let far = Far::default();
            let out = m.bend_far(&[], &far, &mut |_| true, &|| false).unwrap();
            let found = out.last().pulled_too_hard(&m, &far).unwrap();
            assert!((found - share).abs() < 1e-12, "{cells}: {found}");
        }
    }
}
