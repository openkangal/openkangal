// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is held twice between rigid bodies (docs/design/assembly.md
//! "Held twice"), and what may be left out without anything coming free.
//!
//! Each dependency between the equations is a vector N with N J = 0. Taking
//! the equations S away keeps the rank of J exactly when the columns S of
//! all those vectors are independent, so one factorisation answers for every
//! group of equations.
//!
//! A group may write what it holds with more equations than it takes (three
//! points welded: nine for six directions). What it repeats of itself is not
//! held twice, so each group is first cut down to equations that depend on none
//! of its own.

use crate::linalg::Qrcp;
use crate::rigid::{Rigid, RigidOptions};
use std::collections::BTreeMap;

/// The groups of relations held twice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doubled {
    /// These may be left out, all of them together, each with the groups
    /// that hold the same.
    pub spare: Vec<(u32, Vec<u32>)>,
    /// Some of what these hold is held by others too, but none of them can
    /// be left out.
    pub partly: Vec<u32>,
    /// How many directions stay held twice without the spare ones.
    pub directions: usize,
}

/// The residuals, the relation of each and the equations themselves.
type Equations = (Vec<f64>, Vec<usize>, Vec<Vec<f64>>);

/// `all` without those that follow from others of the same group.
fn needed(n: usize, all: Equations, group: &impl Fn(usize) -> Option<u32>) -> Equations {
    let (r, owner, jt) = all;
    let mut by_group: BTreeMap<Option<u32>, Vec<usize>> = BTreeMap::new();
    for (i, k) in owner.iter().enumerate() {
        by_group.entry(group(*k)).or_default().push(i);
    }
    let mut stay: Vec<usize> = Vec::new();
    for own in by_group.into_values() {
        let rows: Vec<Vec<f64>> = own.iter().map(|i| jt[*i].clone()).collect();
        let q = Qrcp::with_tolerance(n, &rows, 1e-7);
        stay.extend(q.perm[..q.rank].iter().map(|k| own[*k]));
    }
    stay.sort_unstable();
    (
        stay.iter().map(|i| r[*i]).collect(),
        stay.iter().map(|i| owner[*i]).collect(),
        stay.iter().map(|i| jt[*i].clone()).collect(),
    )
}

impl Rigid {
    /// What is held twice at the poses now. `group` says which group a
    /// relation (by index) belongs to, `None` for one that must stay. Of two
    /// that hold the same the one with the larger number is spare.
    /// A group with an equation that does not hold is not looked at: it is
    /// in conflict, not doubled.
    pub fn doubled(&self, group: impl Fn(usize) -> Option<u32>, options: &RigidOptions) -> Doubled {
        let (_, n) = self.columns();
        let all = self.linearise(&self.bases(&self.poses()), options.length.max(1e-9));
        if n == 0 || all.2.is_empty() {
            return Doubled::default();
        }
        let close = options.tolerance.max(1e-7) * 10.0;
        // A group that fails in one direction is not told as doubled in another.
        let failing: Vec<Option<u32>> = (all.0.iter().zip(&all.1))
            .filter(|(r, _)| !(r.abs() <= close))
            .map(|(_, k)| group(*k))
            .collect();
        let (r, owner, jt) = needed(n, all, &group);
        let of = |i: usize| group(owner[i]);
        let holds = |i: usize| r[i].abs() <= close;
        let sound = |i: usize| holds(i) && (of(i).is_none() || !failing.contains(&of(i)));
        let null: Vec<Vec<(usize, f64)>> = Qrcp::with_tolerance(n, &jt, 1e-7)
            .null_vectors()
            .into_iter()
            .filter(|v| v.iter().all(|(i, _)| sound(*i)))
            .collect();
        let mut groups: Vec<u32> = null.iter().flatten().filter_map(|(i, _)| of(*i)).collect();
        groups.sort_unstable();
        groups.dedup();

        // The columns of `null` that belong to the equations `s`.
        let columns = |s: &[usize]| -> Vec<Vec<f64>> {
            let entry = |v: &[(usize, f64)], i| v.iter().find(|e| e.0 == i).map_or(0.0, |e| e.1);
            s.iter()
                .map(|i| null.iter().map(|v| entry(v, *i)).collect())
                .collect()
        };
        let mut out = Doubled::default();
        let mut stay: Vec<u32> = Vec::new();
        let mut gone: Vec<usize> = Vec::new();
        for g in groups.into_iter().rev() {
            let own: Vec<usize> = (0..owner.len()).filter(|i| of(*i) == Some(g)).collect();
            let mut s = gone.clone();
            s.extend(&own);
            let free = s.len() <= null.len()
                && Qrcp::with_tolerance(null.len(), &columns(&s), 1e-7).rank == s.len();
            if !free {
                stay.push(g);
                continue;
            }
            let shares = |v: &&Vec<(usize, f64)>| v.iter().any(|(i, _)| own.contains(i));
            let mut with: Vec<u32> = (null.iter().filter(shares).flatten())
                .filter_map(|(i, _)| of(*i))
                .filter(|o| *o != g)
                .collect();
            with.sort_unstable();
            with.dedup();
            out.spare.push((g, with));
            gone = s;
        }
        out.directions = null.len() - gone.len();
        out.spare.reverse();
        // What is still held twice among those that stay.
        let left: Vec<usize> = (0..owner.len()).filter(|i| !gone.contains(i)).collect();
        if out.directions > 0 {
            let rest: Vec<Vec<f64>> = left.iter().map(|i| jt[*i].clone()).collect();
            let again = Qrcp::with_tolerance(n, &rest, 1e-7).dependencies();
            stay.retain(|g| again.iter().flatten().any(|i| of(left[*i]) == Some(*g)));
            stay.reverse();
            out.partly = stay;
        }
        out
    }
}

#[cfg(test)]
#[path = "rigid_doubled_tests.rs"]
mod tests;
