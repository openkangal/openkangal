// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a blade of straight lines can be cut with the side of a round cutter: the flank turns
//! from hub to tip, and a cylinder laid along it cuts in at both ends.

use super::camber::Camber;

/// Between the edges, where it is asked.
const PLACES: usize = 24;

/// How deep a cutter of this radius cuts in where the flank turns by `turn` along its line.
pub fn cuts_in(radius: f64, turn: f64) -> f64 {
    radius * (1.0 - (0.5 * turn).cos())
}

/// The largest turn of the flank along one of its lines, rad, and the way along the blade it
/// is at.
pub fn largest_turn(camber: &Camber) -> [f64; 2] {
    let square = |m: f64, s: f64| {
        let j = camber.at(m, s);
        j.dm.cross(j.ds)
    };
    let mut out = [0.0, 0.0];
    for k in 0..=PLACES {
        let m = k as f64 / PLACES as f64;
        let turn = square(m, 0.0).angle_between(square(m, 1.0));
        if turn > out[0] {
            out = [turn, m];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cylinder_cuts_in_by_its_turn() {
        for (degrees, want) in [(10.0f64, 0.011_416), (20.0, 0.045_577)] {
            assert!((cuts_in(3.0, degrees.to_radians()) - want).abs() < 1e-6);
        }
    }
}
