// SPDX-License-Identifier: AGPL-3.0-or-later
//! The distance of two components while a mechanism moves
//! (docs/design/kinematics.md "Distance in Motion"): the exact distance of
//! their solids at each position.

use super::range::{go_on, moved, Position};
use crate::asm_flexible::AsBuilt;
use crate::clash::{min_distance_moved, Gap};
use crate::product::{ComponentId, Product};
use crate::progress;
use kangal_kernel::parallel;

/// The distance of `a` and `b` at each of `positions`. `None`: one of them
/// has nothing solid, or the operation was cancelled.
pub fn distances(
    p: &Product,
    built: &AsBuilt,
    [a, b]: [ComponentId; 2],
    positions: &[Position],
) -> Option<Vec<Gap>> {
    let (of_a, of_b) = (built.parts(p, a), built.parts(p, b));
    let operation = progress::current();
    let found = parallel::map(positions.len(), |k| {
        if !go_on(operation.as_deref(), k, positions.len()) {
            return None;
        }
        let machine = &positions[k].machine;
        let (ta, tb) = (moved(built, machine, a), moved(built, machine, b));
        let pairs = of_a.iter().flat_map(|x| of_b.iter().map(move |y| (*x, *y)));
        pairs
            .filter_map(|(x, y)| min_distance_moved(built.shapes, (x, &ta), (y, &tb)))
            .reduce(Gap::nearer)
    });
    found.into_iter().collect()
}
