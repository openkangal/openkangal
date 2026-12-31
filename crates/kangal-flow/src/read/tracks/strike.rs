// SPDX-License-Identifier: AGPL-3.0-or-later
//! What becomes of a grain at a wall.

use glam::DVec3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Strike {
    /// It stays where it hits.
    #[default]
    Sticks,
    /// It keeps these parts of its speed square to the wall and along it.
    Bounces { square: f64, along: f64 },
    /// Hard grains on metal, by how steeply they hit: G. Grant, W. Tabakoff,
    /// Erosion prediction in turbomachinery resulting from environmental solid
    /// particles, Journal of Aircraft 12 (1975); quartz on an aluminium alloy.
    /// The numbers are as later papers repeat them, not from the paper itself:
    /// other grains and metals keep other parts.
    HardOnMetal,
    /// A drop joins the film on the wall; where it hits harder than the Weber number
    /// `splashes`, by its speed square to the wall, the part `thrown` of it comes back. Both
    /// are for the person to say: no open source confirms them.
    Wets { splashes: f64, thrown: f64 },
}

impl Strike {
    /// The velocity after hitting a wall whose outward normal is `out`; none
    /// when it stays.
    pub(crate) fn after(self, velocity: DVec3, out: DVec3) -> Option<DVec3> {
        let into = velocity.dot(out);
        let slides = velocity - out * into;
        let (square, along) = match self {
            Strike::Sticks | Strike::Wets { .. } => return None,
            Strike::Bounces { square, along } => (square, along),
            Strike::HardOnMetal => kept(into.atan2(slides.length())),
        };
        Some(slides * along - out * (into * square))
    }
}

/// Parts of the speed kept square to the wall and along it, by the angle
/// between the way of the grain and the wall.
fn kept(angle: f64) -> (f64, f64) {
    let of = |c: [f64; 4]| c[0] + angle * (c[1] + angle * (c[2] + angle * c[3]));
    (
        of([0.993, -1.76, 1.56, -0.49]),
        of([0.988, -1.66, 2.11, -0.67]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_keeps_or_throws_back() {
        let v = DVec3::new(3.0, 0.0, -2.0);
        assert_eq!(Strike::Sticks.after(v, DVec3::NEG_Z), None);
        let bounces = Strike::Bounces {
            square: 0.5,
            along: 0.9,
        };
        let after = bounces.after(v, DVec3::NEG_Z).unwrap();
        assert!((after - DVec3::new(2.7, 0.0, 1.0)).length() < 1e-12);
        // Grazing it loses next to nothing, head on most of its speed.
        let (square, along) = kept(0.0);
        assert!(square > 0.98 && along > 0.98);
        let (square, _) = kept(std::f64::consts::FRAC_PI_2);
        assert!((0.1..0.25).contains(&square), "{square}");
    }
}
