// SPDX-License-Identifier: AGPL-3.0-or-later
//! The push of a surface that gives way and takes energy: a spring whose
//! force grows with the speed of approach, `F = k x (1 + a v)` (Hunt and
//! Crossley, "Coefficient of restitution interpreted as damping in
//! vibroimpact", 1975). The equation of a mass that meets it separates, so
//! `a` follows exactly from how much of the speed is left afterwards.

/// Less than this part of the speed is not told apart from none.
const DEADEST: f64 = 0.02;

/// `a` times the speed of the meeting, for the part `bounce` of the speed
/// that is left: the root of `y - ln(1 + y) = -y e - ln(1 - y e)`.
pub(crate) fn loss(bounce: f64) -> f64 {
    let e = bounce.max(DEADEST);
    if e >= 1.0 {
        return 0.0;
    }
    let left = |y: f64| y * (1.0 + e) + ((1.0 - y * e) / (1.0 + y)).ln();
    // Positive below the root; the start for small losses is 3 (1 - e) / 2.
    let (mut lo, mut hi) = (0.5 * (1.0 - e), 1.0 / e);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if left(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// What a surface does that is pressed in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pressed {
    pub force: f64,
    /// Energy it gives back.
    pub stored: f64,
    /// Energy it takes for good, per time.
    pub lost: f64,
}

/// Of stiffness `k`, pressed in by `depth` and further by `speed`; it was met
/// at `met`, or is just being met (0). Speeds below `slow` lose no more than
/// one of that size would. One faster than the meeting loses no more than the
/// meeting did: it is another, such as that of a tile an edge slides over.
pub(crate) fn press(k: f64, depth: f64, speed: f64, loss: f64, met: f64, slow: f64) -> Pressed {
    if depth <= 0.0 {
        return Pressed::default();
    }
    let at = if met > 0.0 { met } else { speed };
    let still = k * depth;
    let part = (speed / at.max(slow)).min(1.0);
    let force = (still * (1.0 + loss * part)).max(0.0);
    Pressed {
        force,
        stored: 0.5 * still * depth,
        lost: (force - still) * speed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mass_keeps_the_part_of_its_speed_that_is_asked_for() {
        for bounce in [0.1, 0.5, 0.8, 1.0] {
            let loss = loss(bounce);
            // Unit mass and stiffness, met at speed 1, in small steps.
            let (mut x, mut v, h) = (0.0, 1.0, 1e-4);
            let push = |x: f64, v: f64| -press(1.0, x, v, loss, 1.0, 1e-9).force;
            for _ in 0..200_000 {
                let (k1, l1) = (v, push(x, v));
                let (k2, l2) = (v + 0.5 * h * l1, push(x + 0.5 * h * k1, v + 0.5 * h * l1));
                x += h * k2;
                v += h * l2;
                if x <= 0.0 && v < 0.0 {
                    break;
                }
            }
            assert!((-v - bounce).abs() < 2e-3, "{bounce}: {v}");
        }
    }

    #[test]
    fn it_never_pulls_and_never_gives_energy() {
        for speed in [-5.0, -1.0, 0.0, 0.5, 3.0] {
            let p = press(2.0, 0.1, speed, loss(0.3), 1.0, 1e-3);
            assert!(p.force >= 0.0 && p.lost >= 0.0, "{speed}: {p:?}");
        }
        assert_eq!(press(2.0, -0.1, 1.0, 1.0, 1.0, 1e-3), Pressed::default());
    }

    #[test]
    fn a_speed_beyond_that_of_the_meeting_is_no_blow() {
        let push = |speed| press(2.0, 0.1, speed, 1.5, 1.0, 1e-3).force;
        assert_eq!(push(300.0), push(1.0));
    }
}
