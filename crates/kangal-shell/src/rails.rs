// SPDX-License-Identifier: AGPL-3.0-or-later
//! Displacements and turns held along directions of their own.
//!
//! Every `d · u = v` of one place is a row over its three unknowns. The rows are
//! solved for as many unknowns as they are independent; those follow from the
//! rest: `u_p = c - A u_f`. The forces of the support go the other way, `r_p` on
//! `p` and `Aᵀ r_p` on `f`, so that they stay along the directions held.

/// Below this part of a unit row nothing new is held.
const NOTHING: f64 = 1e-6;

/// An unknown of three that follows from the others.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Followed {
    pub unknown: usize,
    pub value: f64,
    /// The others and their shares.
    pub of: Vec<(usize, f64)>,
}

/// `rows`: a unit direction and the value along it. `None` when they contradict
/// each other.
pub(crate) fn solved(rows: &[([f64; 3], f64)]) -> Option<Vec<Followed>> {
    let mut done: Vec<(usize, [f64; 4])> = Vec::new();
    let less = |row: &mut [f64; 4], by: f64, other: &[f64; 4]| {
        row.iter_mut().zip(other).for_each(|(r, o)| *r -= by * o);
    };
    for ([x, y, z], value) in rows {
        let mut row = [*x, *y, *z, *value];
        for (k, own) in &done {
            let by = row[*k];
            less(&mut row, by, own);
        }
        let mut k = 0;
        for other in 1..3 {
            if row[other].abs() > row[k].abs() {
                k = other;
            }
        }
        if row[k].abs() < NOTHING {
            if row[3].abs() > NOTHING * (1.0 + value.abs()) {
                return None;
            }
            continue;
        }
        let first = row[k];
        row.iter_mut().for_each(|v| *v /= first);
        for (_, own) in &mut done {
            let by = own[k];
            less(own, by, &row);
        }
        done.push((k, row));
    }
    let free: Vec<usize> = (0..3)
        .filter(|n| done.iter().all(|(k, _)| k != n))
        .collect();
    let followed = done.iter().map(|(k, row)| Followed {
        unknown: *k,
        value: row[3],
        of: free.iter().map(|n| (*n, -row[*n])).collect(),
    });
    Some(followed.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_met_and_contradictions_found() {
        let a = [0.6, 0.0, 0.8];
        let b = [0.0, 1.0, 0.0];
        let all = solved(&[(a, 0.5), (b, -1.0), (a, 0.5)]).unwrap();
        assert_eq!(all.len(), 2);
        // Any value of the free one meets both.
        let mut u = [0.7; 3];
        for f in &all {
            u[f.unknown] = f.value + f.of.iter().map(|(n, s)| s * u[*n]).sum::<f64>();
        }
        assert!((0.6 * u[0] + 0.8 * u[2] - 0.5).abs() < 1e-12 && (u[1] + 1.0).abs() < 1e-12);
        assert!(solved(&[(a, 0.5), (a, 0.6)]).is_none());
        let whole = solved(&[(a, 0.0), (b, 0.0), ([0.8, 0.0, -0.6], 0.0)]).unwrap();
        assert!(whole.len() == 3 && whole.iter().all(|f| f.of.is_empty()));
    }
}
