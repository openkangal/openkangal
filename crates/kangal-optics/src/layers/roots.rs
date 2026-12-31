// SPDX-License-Identifier: AGPL-3.0-or-later
//! All places where a function of one number is zero.

/// Halvings of a step: down to the rounding of numbers.
const HALVINGS: usize = 60;
/// So near to a zero, in parts of a step, its sign beside it is taken.
const BESIDE: f64 = 1e-6;

fn halved(f: &impl Fn(f64) -> f64, [mut a, mut b]: [f64; 2], mut fa: f64) -> f64 {
    for _ in 0..HALVINGS {
        let m = 0.5 * (a + b);
        let fm = f(m);
        if fa * fm <= 0.0 {
            b = m;
        } else {
            (a, fa) = (m, fm);
        }
    }
    0.5 * (a + b)
}

/// The zeros of `f` between `from` and `to`, by rising place, looked for in
/// so many steps. Where `f` comes near zero and turns back within a step it
/// is looked at closely: two zeros may lie side by side there. So may a zero
/// that falls on the end of a step and one beside it.
pub(super) fn zeros(f: &impl Fn(f64) -> f64, [from, to]: [f64; 2], steps: usize) -> Vec<f64> {
    let at = |i: usize| from + (to - from) * i as f64 / steps as f64;
    let values: Vec<f64> = (0..=steps).map(|i| f(at(i))).collect();
    let mut out = Vec::new();
    for i in (0..=steps).filter(|i| values[*i] == 0.0) {
        out.push(at(i));
        // The steps on both sides see no change of sign: theirs is told from
        // close to the zero.
        let close = |to: usize| at(i) + BESIDE * (at(to) - at(i));
        let sides = [i.checked_sub(1), (i < steps).then_some(i + 1)];
        for to in sides.into_iter().flatten() {
            let (a, fa) = (close(to), f(close(to)));
            if fa * values[to] < 0.0 {
                out.push(halved(f, [a, at(to)], fa));
            }
        }
    }
    for i in 0..steps {
        let (a, b) = (values[i], values[i + 1]);
        if a * b < 0.0 {
            out.push(halved(f, [at(i), at(i + 1)], a));
        }
        // A smallest size at `i` with one sign on both sides.
        let Some(before) = i.checked_sub(1).map(|k| values[k]) else {
            continue;
        };
        let dips = before * a > 0.0 && a * b > 0.0 && a.abs() <= before.abs() && a.abs() <= b.abs();
        if !dips {
            continue;
        }
        let (mut low, mut high) = (at(i - 1), at(i + 1));
        for _ in 0..HALVINGS {
            let third = (high - low) / 3.0;
            let (p, q) = (low + third, high - third);
            let (fp, fq) = (f(p), f(q));
            if let Some(m) = [(p, fp), (q, fq)].into_iter().find(|x| x.1 * a < 0.0) {
                out.push(halved(f, [at(i - 1), m.0], before));
                out.push(halved(f, [m.0, at(i + 1)], m.1));
                break;
            }
            if fp.abs() < fq.abs() {
                high = q;
            } else {
                low = p;
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_zeros_within_one_step_are_both_found() {
        let f = |x: f64| (x - 0.502) * (x - 0.503) * (x - 0.9);
        let found = zeros(&f, [0.0, 1.0], 20);
        assert_eq!(found.len(), 3, "{found:?}");
        for (a, b) in found.iter().zip([0.502, 0.503, 0.9]) {
            assert!((a - b).abs() < 1e-12);
        }
        // On the ends of steps, alone and with another one beside it.
        let f = |x: f64| x * (x - 0.25) * (x - 0.26) * (x - 0.5) * (x - 1.0);
        let found = zeros(&f, [0.0, 1.0], 8);
        assert_eq!(found.len(), 5, "{found:?}");
        for (a, b) in found.iter().zip([0.0, 0.25, 0.26, 0.5, 1.0]) {
            assert!((a - b).abs() < 1e-12);
        }
        assert!(zeros(&|x| x * x + 1e-6, [-1.0, 1.0], 20).is_empty());
    }
}
