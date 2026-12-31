// SPDX-License-Identifier: AGPL-3.0-or-later
//! Of the runs of curve a projection gives, the one nearest what was
//! projected (docs/design/surface-options.md §10).

use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;

/// The pieces of `made` that belong to the run nearest `from`; pieces whose
/// ends meet are one run.
pub(crate) fn nearest_run(made: Vec<Piece>, from: &Piece) -> Vec<Piece> {
    let ends = |(c, [a, b]): &Piece| [c.eval(*a), c.eval(*b)];
    // The run of each piece: the lowest number of the pieces it hangs on.
    let mut run: Vec<usize> = (0..made.len()).collect();
    for i in 0..made.len() {
        for j in 0..i {
            let meet = ends(&made[i]).iter().any(|p| {
                ends(&made[j])
                    .iter()
                    .any(|q| p.distance(*q) <= 10.0 * tol::LINEAR)
            });
            if meet && run[i] != run[j] {
                let (keep, gone) = (run[i].min(run[j]), run[i].max(run[j]));
                run.iter_mut()
                    .filter(|r| **r == gone)
                    .for_each(|r| *r = keep);
            }
        }
    }
    let away = |(c, [a, b]): &Piece| {
        (0..=24)
            .map(|k| {
                let p = c.eval(a + (b - a) * f64::from(k) / 24.0);
                let (s, [t0, t1]) = from;
                s.eval(s.project_in(p, *t0, *t1)).distance(p)
            })
            .fold(f64::INFINITY, f64::min)
    };
    let best = (0..made.len())
        .min_by(|&i, &j| away(&made[i]).total_cmp(&away(&made[j])))
        .map(|i| run[i]);
    made.into_iter()
        .zip(run)
        .filter(|(_, r)| Some(*r) == best)
        .map(|(p, _)| p)
        .collect()
}
