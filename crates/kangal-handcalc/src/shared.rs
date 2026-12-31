// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wanted width of a gap shared back over its sizes (docs/design/tolerance-chain.md,
//! "Shared back"): the tolerances that together keep to it for the least effort.
//!
//! The effort of a size is `B / t^k`, `t` half its tolerance. With `p = 1` for the worst
//! case and `p = 2` for the likely spread the least sum of efforts under
//! `sum (|S| t)^p = G^p` has `t = (k B / (l p |S|^p))^(1/(k + p))` with one `l` for all
//! (Lagrange); `l` is found by halving. No list of prices is held: without numbers of
//! one's own a size counts by the third root of its nominal, as the grades of ISO 286
//! grow, and the word is "even effort", not "cost".

/// Which sum has to keep to the wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sum {
    /// All sizes at their bad limit at once.
    #[default]
    Worst,
    /// Three standard deviations of sizes made about their middle.
    Likely,
}

/// A size that shares.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sharer {
    /// How much the gap grows with it.
    pub effect: f64,
    /// `B` of its effort.
    pub weight: f64,
    /// `k` of its effort.
    pub power: f64,
    /// The least half tolerance its way of making gives.
    pub least: f64,
}

/// The weight of a size of nominal `v` (mm) when no other is known.
pub fn even_weight(v: f64) -> f64 {
    v.abs().max(1.0).cbrt()
}

/// Half the tolerance of each size, so that the gap keeps within `half` to either
/// side; `None`: the least that can be made is already more, or the numbers are none.
/// A size without effect gets no answer of its own (infinity).
pub fn share(sizes: &[Sharer], half: f64, sum: Sum) -> Option<Vec<f64>> {
    let sound = |s: &Sharer| {
        let all = [s.effect, s.weight, s.power, s.least];
        all.iter().all(|v| v.is_finite()) && s.weight > 0.0 && s.power > 0.0 && s.least >= 0.0
    };
    if !(half.is_finite() && half > 0.0) || !sizes.iter().all(sound) {
        return None;
    }
    let p = match sum {
        Sum::Worst => 1.0,
        Sum::Likely => 2.0,
    };
    let effect = |s: &Sharer| s.effect.abs();
    let mut out: Vec<Option<f64>> = sizes
        .iter()
        .map(|s| (effect(s) == 0.0).then_some(f64::INFINITY))
        .collect();
    // What is left for the sizes not yet at their least.
    let mut left = half.powf(p);
    loop {
        let open: Vec<usize> = (0..sizes.len()).filter(|i| out[*i].is_none()).collect();
        if open.is_empty() {
            break;
        }
        if left <= 0.0 {
            return None;
        }
        let at = |i: usize, l: f64| {
            let s = &sizes[i];
            (s.power * s.weight / (l * p * effect(s).powf(p))).powf(1.0 / (s.power + p))
        };
        let taken = |l: f64| -> f64 {
            let one = |i: &usize| (effect(&sizes[*i]) * at(*i, l)).powf(p);
            open.iter().map(one).sum()
        };
        // The sum falls as l grows.
        let (mut low, mut high) = (0.0f64, 0.0f64);
        while taken(low.exp()) < left && low > -600.0 {
            low -= 20.0;
        }
        while taken(high.exp()) > left && high < 600.0 {
            high += 20.0;
        }
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if taken(middle.exp()) > left {
                low = middle;
            } else {
                high = middle;
            }
        }
        let l = high.exp();
        let small: Vec<usize> = open
            .iter()
            .copied()
            .filter(|i| at(*i, l) < sizes[*i].least)
            .collect();
        if small.is_empty() {
            open.iter().for_each(|i| out[*i] = Some(at(*i, l)));
            break;
        }
        for i in small {
            out[i] = Some(sizes[i].least);
            left -= (effect(&sizes[i]) * sizes[i].least).powf(p);
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four() -> Vec<Sharer> {
        [(1.0, 1.0), (1.0, 2.0), (1.0, 0.5), (2.0, 1.0)]
            .map(|(effect, weight)| Sharer {
                effect,
                weight,
                power: 1.0,
                least: 0.0,
            })
            .into()
    }

    #[track_caller]
    fn same(got: &[f64], want: [f64; 4], cost: f64) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 6e-6, "{got:?}");
        }
        let spent: f64 = four().iter().zip(got).map(|(s, t)| s.weight / t).sum();
        assert!((spent - cost).abs() < 6e-4, "{spent}");
    }

    #[test]
    fn the_cheapest_shares_of_a_gap() {
        let likely = share(&four(), 0.3, Sum::Likely).unwrap();
        same(&likely, [0.13686, 0.17244, 0.10863, 0.08622], 35.106);
        let worst = share(&four(), 0.3, Sum::Worst).unwrap();
        same(&worst, [0.06614, 0.09354, 0.04677, 0.04677], 68.570);
    }

    #[test]
    fn what_cannot_be_made_finer_leaves_less_for_the_others() {
        let mut sizes = four();
        sizes[2].least = 0.1;
        let t = share(&sizes, 0.3, Sum::Worst).unwrap();
        assert_eq!(t[2], 0.1);
        let sum: f64 = sizes.iter().zip(&t).map(|(s, t)| s.effect * t).sum();
        assert!((sum - 0.3).abs() < 1e-9, "{sum}");
        assert!(t[0] < 0.06614);
        sizes[2].least = 0.31;
        assert_eq!(share(&sizes, 0.3, Sum::Worst), None);
        assert_eq!(share(&four(), 0.0, Sum::Worst), None);
        sizes[2] = Sharer {
            effect: 0.0,
            ..four()[2]
        };
        assert_eq!(share(&sizes, 0.3, Sum::Worst).unwrap()[2], f64::INFINITY);
    }
}
