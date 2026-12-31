// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a hose is twisted between its couplings: a direction is carried
//! along its middle line without turning about it, and held against the one
//! the other coupling asks for. (The frame of Bergou and others, Discrete
//! Elastic Rods, 2008.)

use glam::DVec3;

/// `up` carried along the directions `ways`, from the first to the last.
/// `None`: the line turns back on itself, or a direction has no length.
pub fn carried(ways: &[DVec3], up: DVec3) -> Option<DVec3> {
    let mut ways = ways.iter().map(|w| w.normalize_or_zero());
    let mut a = ways.next().filter(|a| *a != DVec3::ZERO)?;
    // Square to the line.
    let mut u = (up - up.dot(a) * a).normalize_or_zero();
    if u == DVec3::ZERO {
        return None;
    }
    for b in ways {
        let c = a.dot(b);
        if b == DVec3::ZERO || c < -1.0 + 1e-9 {
            return None;
        }
        let v = a.cross(b);
        u = c * u + v.cross(u) + v * (v.dot(u) / (1.0 + c));
        a = b;
    }
    Some(u)
}

/// The turn about the line from `up` at its first end, carried along, to
/// `last` at the other; within half a turn either way.
pub fn twist(ways: &[DVec3], up: DVec3, last: DVec3) -> Option<f64> {
    let u = carried(ways, up)?;
    let along = ways.last()?.normalize_or_zero();
    let to = last - last.dot(along) * along;
    (to.length() > 1e-9 * last.length()).then(|| along.dot(u.cross(to)).atan2(u.dot(to)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn quarter(a: DVec3, b: DVec3) -> impl Iterator<Item = DVec3> {
        (0..30).map(move |k| {
            let (sin, cos) = (f64::from(k) / 29.0 * FRAC_PI_2).sin_cos();
            cos * a + sin * b
        })
    }

    /// An eighth of a ball turns it by a quarter.
    #[test]
    fn three_quarter_circles_turn_the_frame_by_ninety_degrees() {
        let [x, y, z] = [DVec3::X, DVec3::Y, DVec3::Z];
        let ways: Vec<DVec3> = quarter(x, y)
            .chain(quarter(y, z))
            .chain(quarter(z, x))
            .collect();
        let u = carried(&ways, y).unwrap();
        assert!((u.dot(z).atan2(u.dot(y)) - FRAC_PI_2).abs() < 1e-9);
        // So a coupling that is not turned twists it back by as much.
        assert!((twist(&ways, y, y).unwrap() + FRAC_PI_2).abs() < 1e-9);
    }

    #[test]
    fn in_one_plane_nothing_is_twisted() {
        let ways: Vec<DVec3> = quarter(-DVec3::Z, DVec3::X)
            .chain(quarter(DVec3::X, DVec3::Z))
            .collect();
        assert!(twist(&ways, DVec3::Y, DVec3::Y).unwrap().abs() < 1e-12);
        assert_eq!(twist(&ways, DVec3::Z, DVec3::Y), None);
        assert_eq!(carried(&[DVec3::X, -DVec3::X], DVec3::Y), None);
    }
}
