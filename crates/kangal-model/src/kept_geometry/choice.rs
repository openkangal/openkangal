// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a document's results is worth its room: everything, as long as
//! it fits. Beyond that the results that take the most room for the least
//! time go first; opening computes those again from the ones kept before
//! them.

use super::{step, KeptStep, Results};
use crate::body::Body;

/// About the bytes the topology and the names of `body` take. Its curves
/// and surfaces are shared with other states and are not counted.
fn room(body: &Body) -> usize {
    let solid = &body.solid;
    24 * solid.vertices.len() + 34 * solid.edges.len() + 16 * solid.faces.len()
}

fn room_of(kept: &KeptStep) -> usize {
    let bodies: usize = step::bodies(&kept.step).map(|b| room(b)).sum();
    let mesh = step::made(&kept.step).map(|m| &m.mesh);
    bodies + mesh.map_or(0, |m| 24 * m.positions.len() + 12 * m.triangles.len())
}

/// `results` without what goes beyond `room` bytes.
pub(super) fn worth_keeping(mut results: Results, room: usize) -> Results {
    let mut total: usize = results.steps.iter().map(room_of).sum();
    if total <= room {
        return results;
    }
    let mut order: Vec<usize> = (0..results.steps.len()).collect();
    let shown = |k: &KeptStep| results.shapes.iter().any(|(key, _)| *key == k.key);
    let worth = |k: &usize| {
        let kept = &results.steps[*k];
        // What is shown goes last.
        (shown(kept), kept.ms / (1 + room_of(kept)) as f64)
    };
    order.sort_by(|a, b| {
        let (a, b) = (worth(a), worth(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    let mut dropped = vec![false; results.steps.len()];
    for k in order {
        if total <= room {
            break;
        }
        dropped[k] = true;
        total -= room_of(&results.steps[k]);
    }
    let mut dropped = dropped.into_iter();
    results.steps.retain(|_| !dropped.next().unwrap_or(false));
    results
}
