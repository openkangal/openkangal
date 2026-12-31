// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flows that have to jump. Where a joint stores nothing, what a source puts in runs off
//! through its pipes at once, also when the source starts from one moment to the next. The
//! columns in the pipes are then set going by a knock: a pressure without end for no time.
//! It is not followed in steps; the flows after it are found from it directly.

use super::lu;
use super::system::{Element, Now, Stage, System};
use crate::model::Store;

/// Inertia of a part that has none, as a share of the largest: it gives way first.
const LIGHT: f64 = 1e-9;
/// Ties a circuit without any store to something, as a share of the rest.
const TIED: f64 = 1e-12;
/// kg/s: less does not count.
const NOTHING: f64 = 1e-12;

/// Changes the flows of `x` so that the joints balance at `time`. Each column takes its
/// part of the knock by its inertia; tanks and open ends take what comes.
pub(super) fn jump(s: &System, x: &mut [f64], time: f64) {
    let joints: Vec<usize> = (0..s.at.nodes)
        .filter(|n| s.net.nodes[*n].store == Store::None && !s.stores(*n))
        .collect();
    let mut row = vec![None; s.at.nodes];
    for (i, n) in joints.iter().enumerate() {
        row[*n] = Some(i);
    }
    // What each joint gets too much.
    let mut knock = vec![0.0; joints.len()];
    let now = Now {
        time,
        stage: Stage::Still,
    };
    let mut terms = Vec::new();
    for e in &s.elements {
        if !matches!(e, Element::Link(_) | Element::Source(_)) {
            continue;
        }
        s.terms(*e, x, &now, &mut terms);
        for (at, v) in &terms {
            if let Some(i) = row.get(*at).copied().flatten() {
                knock[i] += v;
            }
        }
    }
    let most = knock.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let inertia: Vec<f64> = s.net.links.iter().map(|l| l.part.inertia()).collect();
    let heaviest = inertia.iter().copied().fold(0.0, kangal_field::larger);
    // Without inertia a flow finds its place by itself.
    if !(most.is_finite() && most > NOTHING && heaviest > 0.0) {
        return;
    }
    let eases = |l: usize| 1.0 / (inertia[l] / heaviest).max(LIGHT);
    let n = joints.len();
    let mut matrix = vec![0.0; n * n];
    for (l, link) in s.net.links.iter().enumerate() {
        let ends = [row[link.from], row[link.to]];
        for i in ends.into_iter().flatten() {
            matrix[i * n + i] += eases(l) * (1.0 + TIED);
        }
        if let [Some(a), Some(b)] = ends {
            matrix[a * n + b] -= eases(l);
            matrix[b * n + a] -= eases(l);
        }
    }
    if lu::solve(&mut matrix, &mut knock).is_none() {
        return;
    }
    let at = |node: usize| row[node].map_or(0.0, |i| knock[i]);
    for (l, link) in s.net.links.iter().enumerate() {
        let more = eases(l) * (at(link.from) - at(link.to));
        if more.is_finite() {
            x[s.at.flows + l] += more;
        }
    }
}
