// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does a crack start at a place that has none (docs/design/cracks.md,
//! "Start"; D. Taylor, P. Cornetti and N. Pugno, Engineering Fracture
//! Mechanics 72, 2005)? The stress has to reach the strength of a smooth
//! piece over a length of the material, not at the skin alone, and there has
//! to be energy for the crack that this gives.

use crate::case::Case;
use crate::crack::{Crack, Shape, Wall};
use crate::diagram::Limit;
use crate::error::CrackError;
use crate::place::Place;
use crate::stress::Stress;
use std::f64::consts::PI;

/// Places on the way whose mean is taken.
const PLACES: usize = 200;
/// The way may be this part of the wall at most.
const PART: f64 = 1.0 / 3.0;

/// The length at which a sharp crack and a smooth piece hold alike, mm:
/// `toughness` in MPa·√mm, `strength` of a smooth piece in MPa.
pub fn length(toughness: f64, strength: f64) -> f64 {
    (toughness / strength).powi(2) / PI
}

/// How far the load is from starting a crack at a place without one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// The length of the material, mm.
    pub length: f64,
    /// The mean stress over twice that length and the stress at half of it,
    /// MPa.
    pub over_line: f64,
    pub at_point: f64,
    /// Times the load at which the mean reaches the strength.
    pub by_stress: f64,
    /// Times the load at which a crack twice the length deep goes on.
    pub by_energy: f64,
}

impl Start {
    /// Times the load at which a crack starts and goes on: both are needed.
    pub fn load(&self) -> f64 {
        self.by_stress.max(self.by_energy)
    }
}

/// The mean of `stress` from the skin to `depth`.
fn mean(stress: &Stress, wall: &Wall, depth: f64) -> f64 {
    let at = |i: usize| stress.at(depth * i as f64 / PLACES as f64, wall.thickness);
    let ends = 0.5 * (at(0) + at(PLACES));
    ((1..PLACES).map(at).sum::<f64>() + ends) / PLACES as f64
}

/// What starts a crack at `place`, where `strength` MPa is what a smooth piece
/// holds; half an ellipse, as deep as half of its length.
pub fn starts(place: &Place, limit: Limit, strength: f64) -> Result<Start, CrackError> {
    if !(strength > 0.0 && strength.is_finite()) {
        return Err(CrackError::Input("the strength of a smooth piece"));
    }
    limit.check()?;
    let length = length(limit.toughness, strength);
    let wall = Wall {
        thickness: place.thickness,
        width: place.width,
        hole: 0.0,
    };
    let depth = 2.0 * length;
    if depth > PART * wall.thickness {
        return Err(CrackError::Mesh(format!(
            "whether a crack starts is asked over {depth:.3} mm, twice the length of the \
             material, which is more than a third of the wall: the rule does not hold there"
        )));
    }
    let over_line = mean(&place.stress, &wall, depth);
    let at_point = place.stress.at(0.5 * length, wall.thickness);
    let case = Case {
        crack: Crack {
            shape: Shape::Surface,
            depth,
            length: depth,
            both_sides: false,
        },
        wall,
        stress: place.stress.clone(),
        limit,
    };
    let largest = case.answer()?.most;
    let times = |holds: f64, has: f64| match has > 0.0 {
        true => holds / has,
        false => f64::INFINITY,
    };
    Ok(Start {
        length,
        over_line,
        at_point,
        by_stress: times(strength, over_line),
        by_energy: times(limit.toughness, largest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Spot;
    use glam::DVec3;

    /// Beside a round hole of the radius `a` in a wide plate pulled by 1 MPa.
    fn beside_hole(a: f64) -> Stress {
        let at = |i: i32| {
            let x = 0.01 * f64::from(i);
            let q = a / (a + x);
            [x, 0.5 * (2.0 + q.powi(2) + 3.0 * q.powi(4))]
        };
        Stress::Course((0..=4000).map(at).collect())
    }

    fn place(stress: Stress) -> Place {
        Place {
            spot: Spot {
                point: DVec3::ZERO,
                inwards: DVec3::NEG_Z,
            },
            opens: DVec3::X,
            along: DVec3::Y,
            thickness: 40.0,
            width: 400.0,
            stress,
        }
    }

    /// Toughness 1000 MPa·√mm and a strength of 300 MPa: 3.536777 mm. The
    /// hole of 5 mm starts at 195.3899 MPa over the line and at 174.4618 by
    /// the point; by its peak it would be 100.
    #[test]
    fn a_hole_starts_a_crack_later_than_its_peak_says() {
        assert!((length(1000.0, 300.0) - 3.536777).abs() < 1e-6);
        let limit = Limit {
            toughness: 1000.0,
            strength: None,
        };
        let s = starts(&place(beside_hole(5.0)), limit, 300.0).unwrap();
        assert!(
            (s.by_stress / 195.3899 - 1.0).abs() < 1e-3,
            "{}",
            s.by_stress
        );
        let point = 300.0 / s.at_point;
        assert!((point / 174.4618 - 1.0).abs() < 1e-3, "{point}");
        assert!(s.load() >= s.by_stress && s.by_energy.is_finite());
        // In a thin wall the rule does not hold.
        let mut thin = place(beside_hole(5.0));
        thin.thickness = 20.0;
        assert!(starts(&thin, limit, 300.0).is_err());
        assert!(starts(&place(Stress::even(1.0)), limit, 0.0).is_err());
    }

    /// An even pull has no start before the strength; pressed, there is none.
    #[test]
    fn an_even_pull_starts_at_the_strength_or_later() {
        let limit = Limit {
            toughness: 1000.0,
            strength: None,
        };
        let s = starts(&place(Stress::even(100.0)), limit, 300.0).unwrap();
        assert!((s.by_stress - 3.0).abs() < 1e-12);
        let s = starts(&place(Stress::even(-100.0)), limit, 300.0).unwrap();
        assert_eq!(s.load(), f64::INFINITY);
    }
}
