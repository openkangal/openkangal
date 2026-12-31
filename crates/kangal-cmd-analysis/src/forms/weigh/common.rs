// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way that improves several results at once: the shortest vector among
//! the means of their changes. J.-A. Désidéri, "Multiple-gradient descent
//! algorithm (MGDA) for multiobjective optimization", C. R. Math. 350 (2012).

/// Rounds of the search for the shortest mean; each is a closed formula.
const ROUNDS: usize = 5000;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The shortest of all means of `changes` with weights that are not negative.
/// Going against it no result grows; none is left when it is 0. M. Frank,
/// P. Wolfe, "An algorithm for quadratic programming" (1956).
pub(super) fn shortest(changes: &[Vec<f64>]) -> Vec<f64> {
    let Some(first) = changes.first() else {
        return Vec::new();
    };
    let mut own = first.clone();
    for _ in 0..ROUNDS {
        let along = changes.iter().map(|c| dot(c, &own));
        let least = along
            .enumerate()
            .reduce(|a, b| if b.1 < a.1 { b } else { a });
        let Some((n, least)) = least else { break };
        let whole = dot(&own, &own);
        if whole - least <= 1e-12 * whole {
            break;
        }
        // The best place on the line to that corner.
        let way: Vec<f64> = changes[n].iter().zip(&own).map(|(c, o)| c - o).collect();
        let part = ((whole - least) / dot(&way, &way)).clamp(0.0, 1.0);
        own.iter_mut().zip(&way).for_each(|(o, w)| *o += part * w);
    }
    own
}

/// How much of `changes` is left in `common`: 1 when all want the same, 0 when
/// one can only gain by what another loses.
pub(super) fn agreement(changes: &[Vec<f64>], common: &[f64]) -> f64 {
    let least = changes.iter().map(|c| dot(c, c).sqrt());
    let least = least.fold(f64::INFINITY, f64::min);
    match least > 0.0 && least.is_finite() {
        true => dot(common, common).sqrt() / least,
        false => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_helps_every_one_or_is_0() {
        let two = [vec![2.0, 0.0, 1.0], vec![0.0, 1.0, 1.0]];
        let common = shortest(&two);
        assert!(two.iter().all(|c| dot(c, &common) > 0.0));
        // On the line between them: the foot of 0.
        let part = 1.0 / 5.0;
        let foot = [2.0 * part, 1.0 - part, 1.0];
        assert!(common.iter().zip(foot).all(|(a, b)| (a - b).abs() < 1e-6));
        let against = [vec![1.0, 2.0], vec![-2.0, -4.0]];
        assert!(agreement(&against, &shortest(&against)) < 1e-3);
        let same = [vec![1.0, 2.0], vec![2.0, 4.0]];
        assert!((agreement(&same, &shortest(&same)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn three_that_go_around_leave_nothing() {
        let third = std::f64::consts::TAU / 3.0;
        let at = |n: f64| vec![(n * third).cos(), (n * third).sin()];
        let around = [at(0.0), at(1.0), at(2.0)];
        assert!(agreement(&around, &shortest(&around)) < 0.02);
    }
}
