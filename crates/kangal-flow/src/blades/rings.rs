// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same blades without any cells: rings of a disc in an even stream, each by the balance of
//! momentum and of its moment.

use super::BladedDisc;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Steps of halving; the angle is known to the last digit.
const HALVED: usize = 80;
/// The angle a disc is turned by first to see what that does, rad.
const TRIED: f64 = 0.02;

/// N on the fluid along the axis, and N m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RingLoad {
    pub thrust: f64,
    pub moment: f64,
}

/// `stream`: far before the disc the way it pushes, m/s, above 0; `turned`: all blades by so
/// much, rad.
pub fn by_rings(
    disc: &BladedDisc,
    stream: f64,
    density: f64,
    turned: f64,
    rings: usize,
) -> RingLoad {
    let mut out = RingLoad::default();
    let wide = (disc.tip() - disc.hub()) / rings as f64;
    let speed = disc.turns.abs();
    for i in 0..rings {
        let r = disc.hub() + (i as f64 + 0.5) * wide;
        let solid = disc.solid(r);
        let set = disc.blade(r)[1] + turned;
        // What the blades add to the stream at the disc and to its whirl, over what is there
        // then; and the two force numbers.
        let at = |angle: f64| {
            let (sine, cosine) = angle.sin_cos();
            let (lift, drag, _) = disc.foil.at(set - angle);
            let left = disc.left(r, sine);
            let (n, t) = (lift * cosine - drag * sine, lift * sine + drag * cosine);
            let more = solid * n / (4.0 * left * sine * sine);
            let round = solid * t / (4.0 * left * sine * cosine);
            (more, round, n, t)
        };
        let (mut low, mut high) = (1e-4, FRAC_PI_2 - 1e-4);
        for _ in 0..HALVED {
            let middle = 0.5 * (low + high);
            let (more, round, ..) = at(middle);
            if stream * (1.0 + round) > speed * r * middle.tan() * (1.0 - more) {
                low = middle;
            } else {
                high = middle;
            }
        }
        let angle = 0.5 * (low + high);
        let (_, round, n, t) = at(angle);
        let past = speed * r / ((1.0 + round) * angle.cos());
        let push = 0.5 * density * past * past * solid * TAU * r * wide;
        out.thrust += push * n;
        out.moment += push * t * r;
    }
    out
}

/// Turns all blades until the disc pushes `thrust` N; `None`: it cannot.
pub fn held_by_rings(
    disc: &BladedDisc,
    stream: f64,
    density: f64,
    thrust: f64,
    rings: usize,
) -> Option<(f64, RingLoad)> {
    let of = |turned: f64| by_rings(disc, stream, density, turned, rings);
    let (mut a, mut b) = (disc.turned, disc.turned + TRIED);
    let mut left = of(a).thrust - thrust;
    for _ in 0..40 {
        let own = of(b);
        let now = own.thrust - thrust;
        if now.abs() <= 1e-9 * thrust {
            return Some((b, own));
        }
        if now == left || !now.is_finite() {
            return None;
        }
        let next = b - now * (b - a) / (now - left);
        (a, b, left) = (b, next.clamp(b - 0.2, b + 0.2), now);
    }
    None
}
