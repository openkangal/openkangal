// SPDX-License-Identifier: AGPL-3.0-or-later
//! An axis system by numbers: its origin by three distances and its axes by
//! three turns (docs/design/features.md §18, type Euler angles).

use glam::{DMat3, DVec3};

/// Below this sine the second turn leaves Z where it was, and the first and
/// the third turn about the same line.
const LEVEL: f64 = 1e-12;

/// The axes turned by `angles` (radians) from the part's: about Z, then
/// about the X so made, then about the Z so made.
pub fn turned_axes(angles: [f64; 3]) -> [DVec3; 3] {
    let [a, b, c] = angles;
    let turn = DMat3::from_rotation_z(a) * DMat3::from_rotation_x(b) * DMat3::from_rotation_z(c);
    [turn.x_axis, turn.y_axis, turn.z_axis]
}

/// The turns that make the right-handed unit axes `axes`; the third is 0
/// where the first alone can say it.
pub fn turns_of(axes: [DVec3; 3]) -> [f64; 3] {
    let [x, y, z] = axes;
    let lean = z.x.hypot(z.y);
    let second = lean.atan2(z.z);
    if lean <= LEVEL {
        return [x.y.atan2(x.x), second, 0.0];
    }
    [z.x.atan2(-z.y), second, x.z.atan2(y.z)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turns_give_the_axes_back() {
        let steps = [-3.0, -1.6, -0.4, 0.0, 0.9, 2.2, std::f64::consts::PI];
        for a in steps {
            for b in steps {
                for c in steps {
                    let axes = turned_axes([a, b, c]);
                    assert!((axes[0].cross(axes[1]) - axes[2]).length() < 1e-14);
                    let again = turned_axes(turns_of(axes));
                    for (one, other) in axes.iter().zip(again) {
                        assert!((*one - other).length() < 1e-14, "{a} {b} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_quarter_turn_of_each_is_as_drawn() {
        let quarter = std::f64::consts::FRAC_PI_2;
        // Z first: X goes to y. Then about that X: Z goes to x.
        let [x, _, z] = turned_axes([quarter, quarter, 0.0]);
        assert!((x - DVec3::Y).length() < 1e-15);
        assert!((z - DVec3::X).length() < 1e-15);
    }
}
