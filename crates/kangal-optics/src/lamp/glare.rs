// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much bright places disturb an eye.
//!
//! The unified glare rating of the CIE (publication 117, 1995) with the
//! places of S. Guth, and the glare of daylight of J. Wienold and J.
//! Christoffersen (2006).

use glam::DVec3;

/// A bright place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bright {
    /// cd/m².
    pub luminance: f64,
    /// sr.
    pub angle: f64,
    /// How much less it disturbs than one straight ahead.
    pub place: f64,
}

/// The number of a place `side` to the side, `up` and `ahead` of the eye.
pub fn place([side, up, ahead]: [f64; 3]) -> f64 {
    let ahead = ahead.max(1e-9);
    let (turn, off) = match up < 0.0 {
        true => (90.0, side.hypot(1.15 * up).atan2(ahead)),
        false => (
            side.abs().atan2(up).to_degrees(),
            side.hypot(up).atan2(ahead),
        ),
    };
    let off = off.to_degrees();
    let one = 35.2 - 0.31889 * turn - 1.22 * (-2.0 * turn / 9.0).exp();
    let two = 21.0 + 0.26667 * turn - 0.002963 * turn * turn;
    (one * 1e-3 * off + two * 1e-5 * off * off).exp().min(16.0)
}

/// The place of a direction for an eye that looks `along`, `up` square to it.
pub(super) fn place_of(towards: DVec3, along: DVec3, up: DVec3) -> f64 {
    place([
        towards.dot(along.cross(up)),
        towards.dot(up),
        towards.dot(along),
    ])
}

fn sum(all: &[Bright]) -> f64 {
    let one = |b: &Bright| b.luminance * b.luminance * b.angle / (b.place * b.place);
    all.iter().map(one).sum()
}

/// `background`: how bright the rest is, cd/m². `None`: nothing glares, or
/// all else is dark.
pub fn unified(background: f64, all: &[Bright]) -> Option<f64> {
    let sum = sum(all);
    (background > 0.0 && sum > 0.0).then(|| 8.0 * (0.25 / background * sum).log10())
}

/// `lux`: at the eye.
pub fn daylight(lux: f64, all: &[Bright]) -> f64 {
    let sum = if lux > 0.0 {
        sum(all) / lux.powf(1.87)
    } else {
        0.0
    };
    5.87e-5 * lux + 0.0918 * (1.0 + sum).log10() + 0.16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `turn` from upwards, `off` from ahead, degrees.
    fn at(turn: f64, off: f64) -> f64 {
        let ((st, ct), (so, co)) = (turn.to_radians().sin_cos(), off.to_radians().sin_cos());
        place([so * st, so * ct, co])
    }

    #[test]
    fn numbers_worked_by_hand() {
        assert!((at(0.0, 30.0) - 3.34812).abs() < 1e-5);
        assert!((at(45.0, 40.0) - 3.54663).abs() < 1e-5);
        assert!((at(0.0, 0.0) - 1.0).abs() < 1e-12);
        let one = |luminance, angle, place| Bright {
            luminance,
            angle,
            place,
        };
        let (p, q) = (at(0.0, 30.0), at(45.0, 40.0));
        let both = [one(3000.0, 0.02, p), one(5000.0, 0.01, q)];
        assert!((unified(40.0, &both).unwrap() - 18.8109).abs() < 1e-3);
        let window = [one(8000.0, 0.05, p)];
        assert!((daylight(3000.0, &window) - 0.339529).abs() < 1e-5);
        assert_eq!(unified(40.0, &[]), None);
    }
}
