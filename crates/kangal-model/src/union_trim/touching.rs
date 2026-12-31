// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces that touch only along an edge or at a point.
//!
//! The union makes them solids beside each other, each with its own copy of
//! the edge and of its vertices (docs/design/booleans.md §8). That holds
//! together as a file but not as a part.

use kangal_kernel::brep::Solid;

/// Two vertices nearer than this are one place, mm. The copies are exact.
const SAME: f64 = 1e-9;

/// How many pairs of vertices of `solid` are at one place.
pub(super) fn count(solid: &Solid) -> usize {
    let mut all = solid.vertices.clone();
    all.sort_by(|a, b| a.x.total_cmp(&b.x));
    let beside = |i: usize| {
        let next = all[i + 1..].iter();
        next.take_while(|p| p.x - all[i].x <= SAME)
            .filter(|p| p.distance(all[i]) <= SAME)
            .count()
    };
    (0..all.len()).map(beside).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn vertices_at_one_place_are_counted_by_pairs() {
        let (a, b) = (DVec3::new(5.0, 5.0, 0.0), DVec3::new(5.0, 5.0, 10.0));
        let solid = |vertices| Solid {
            vertices,
            ..Solid::default()
        };
        assert_eq!(count(&solid(vec![a, b])), 0);
        assert_eq!(count(&solid(vec![a, b, b, a])), 2);
        assert_eq!(count(&solid(Vec::new())), 0);
    }
}
