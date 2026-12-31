// SPDX-License-Identifier: AGPL-3.0-or-later
//! Twist of a beam whose section warps: `E Iw φ'''' - G J φ'' = m` between its
//! ends (Vlasov). It is the equation of a bent beam under tension, with the
//! stiffness of the warping in the place of that in bending, so the known
//! functions of such beams give its matrix exactly at any length.
//!
//! `u = L √(G J / (E Iw))` says how much of the length the warping takes: small
//! for short beams, where it decides, large for long ones, where only the ends
//! know of it.

/// Below it the functions are taken from their first terms.
const SMALL: f64 = 0.1;

/// The moments at the near and the far end over `E Iw / L` for a rate of twist
/// of 1 at the near one.
pub(crate) fn hindrance(u: f64) -> [f64; 2] {
    if u < SMALL {
        let v = u * u;
        return [
            4.0 + v * (2.0 / 15.0 - v * 11.0 / 6300.0),
            2.0 - v * (1.0 / 30.0 - v * 13.0 / 12_600.0),
        ];
    }
    let (t, c) = (u.tanh(), 1.0 / u.cosh());
    let by = u / (2.0 * c - 2.0 + u * t);
    [by * (u - t), by * (t - u * c)]
}

/// The bimoments that hold the ends flat under an even torque `m`, over `m L²`.
pub(crate) fn held_flat(u: f64) -> f64 {
    if u < SMALL {
        return 1.0 / 12.0 - u * u / 720.0;
    }
    (0.5 * u / (0.5 * u).tanh() - 1.0) / (u * u)
}

/// `sinh(u t) / sinh(u)` and `u cosh(u t) / sinh(u)`.
fn course(u: f64, t: f64) -> [f64; 2] {
    let fall = (-u * (1.0 - t)).exp() / -(-2.0 * u).exp_m1();
    let back = (-2.0 * u * t).exp_m1();
    [fall * -back, u * fall * (2.0 + back)]
}

/// The bimoment `E Iw φ''` at a part `t` of the length, and its derivative by
/// `t`, from those at both ends; `even`: the even torque times the length twice,
/// `m L²`.
pub(crate) fn bimoment(u: f64, ends: [f64; 2], even: f64, t: f64) -> [f64; 2] {
    if u == 0.0 {
        return [0.0; 2];
    }
    let ([a, da], [b, db]) = (course(u, 1.0 - t), course(u, t));
    let own = if u < 1e-3 {
        [-0.5 * t * (1.0 - t), t - 0.5]
    } else {
        [(a + b - 1.0) / (u * u), (db - da) / (u * u)]
    };
    [
        ends[0] * a + ends[1] * b + even * own[0],
        ends[1] * db - ends[0] * da + even * own[1],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_terms_fit_the_whole_functions() {
        let (low, high) = (SMALL * (1.0 - 1e-9), SMALL);
        for k in 0..2 {
            assert!((hindrance(low)[k] / hindrance(high)[k] - 1.0).abs() < 1e-8);
        }
        assert!((held_flat(low) / held_flat(high) - 1.0).abs() < 1e-7);
        // Long beams: only the ends know of it.
        let [near, far] = hindrance(1e4);
        assert!((near / 1e4 - 1.0).abs() < 1e-3 && (far - 1.0).abs() < 1e-3);
    }

    /// `B'' - u² B = even` and the values at the ends.
    #[test]
    fn the_bimoment_meets_its_equation() {
        for u in [1e-4, 0.3, 4.0, 900.0] {
            let of = |t: f64| bimoment(u, [3.0, -1.0], 2.0, t);
            assert!((of(0.0)[0] - 3.0).abs() < 1e-9 && (of(1.0)[0] + 1.0).abs() < 1e-9);
            let (t, h) = (0.4, 1e-3 / (1.0 + u));
            let bent = (of(t + h)[1] - of(t - h)[1]) / (2.0 * h);
            let want = u * u * of(t)[0] + 2.0;
            assert!((bent - want).abs() < 1e-3, "{bent} for {want} at {u}");
        }
    }
}
