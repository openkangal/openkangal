// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles joined in pairs to cells with four corners: the best pairs first,
//! then the triangles left over find each other through the pairs between them.

use crate::quality::cell_shape;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use std::collections::{BTreeMap, VecDeque};

/// The worth of the poorest cell that a pair may make.
pub(crate) const LEAST: f64 = 0.35;
/// Halves turned more than this against each other stay triangles, degrees.
const WARP: f64 = 20.0;

/// The corners of the cell two triangles make over their common side, in the
/// order of the first one.
pub(crate) fn joined(a: [u32; 3], b: [u32; 3]) -> Option<[u32; 4]> {
    let k = (0..3).find(|k| !b.contains(&a[*k]))?;
    let far = b.into_iter().find(|p| !a.contains(p))?;
    let (next, last) = (a[(k + 1) % 3], a[(k + 2) % 3]);
    (b.contains(&next) && b.contains(&last)).then_some([a[k], next, far, last])
}

/// What a cell of these corners is worth, 0 when it is too warped.
pub(crate) fn worth(points: &[DVec3], corners: &[u32]) -> f64 {
    let mut x = [DVec3::ZERO; 4];
    for (x, p) in x.iter_mut().zip(corners) {
        *x = points[*p as usize];
    }
    let shape = cell_shape(&x[..corners.len()]);
    if shape.warp > WARP {
        return 0.0;
    }
    shape.worth(corners.len())
}

/// For each triangle the one it is joined with. Only triangles of one face
/// are; those that have a partner in `with` keep it.
pub(crate) fn pairs(
    points: &[DVec3],
    triangles: &[[u32; 3]],
    faces: &[FaceId],
    mut with: Vec<Option<usize>>,
) -> Vec<Option<usize>> {
    let mut at: BTreeMap<[u32; 2], Vec<usize>> = BTreeMap::new();
    for (n, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            at.entry([a.min(b), a.max(b)]).or_default().push(n);
        }
    }
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); triangles.len()];
    let mut all = Vec::new();
    for own in at.values() {
        let [a, b] = own[..] else { continue };
        if faces[a] != faces[b] || with[a].is_some() || with[b].is_some() {
            continue;
        }
        let Some(cell) = joined(triangles[a], triangles[b]) else {
            continue;
        };
        let worth = worth(points, &cell);
        if worth >= LEAST {
            near[a].push(b);
            near[b].push(a);
            all.push((worth, a, b));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, a, b) in all {
        if with[a].is_none() && with[b].is_none() {
            (with[a], with[b]) = (Some(b), Some(a));
        }
    }
    for n in 0..triangles.len() {
        if with[n].is_none() {
            exchange(n, &near, &mut with);
        }
    }
    with
}

/// Looks from the single triangle `from` for another one, going by turns to a
/// neighbour and to the partner of that; the pairs on the way are exchanged.
fn exchange(from: usize, near: &[Vec<usize>], with: &mut [Option<usize>]) {
    // Triangles looked at before the search gives up: singles far apart stay.
    const REACH: usize = 400;
    let mut before: BTreeMap<usize, usize> = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::from([from]);
    let mut open = VecDeque::from([from]);
    while let Some(at) = open.pop_front() {
        for &next in &near[at] {
            if !seen.insert(next) {
                continue;
            }
            before.insert(next, at);
            let Some(partner) = with[next] else {
                // Back along the way.
                let mut last = next;
                loop {
                    let at = before[&last];
                    let freed = with[at];
                    (with[at], with[last]) = (Some(last), Some(at));
                    match freed {
                        Some(freed) => last = freed,
                        None => return,
                    }
                }
            };
            if seen.insert(partner) {
                open.push_back(partner);
            }
        }
        if seen.len() > REACH {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles over a grid of squares, all diagonals alike.
    fn squares(n: u32) -> (Vec<DVec3>, Vec<[u32; 3]>) {
        let id = |i: u32, j: u32| i + (n + 1) * j;
        let points = (0..=n)
            .flat_map(|j| (0..=n).map(move |i| DVec3::new(i as f64, j as f64, 0.0)))
            .collect();
        let mut t = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let [a, b, c, d] = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
                t.extend([[a, b, c], [a, c, d]]);
            }
        }
        (points, t)
    }

    #[test]
    fn squares_come_back() {
        let (points, triangles) = squares(4);
        let with = pairs(&points, &triangles, &[0; 32], vec![None; 32]);
        for (n, w) in with.iter().enumerate() {
            assert_eq!(*w, Some(n ^ 1));
            let cell = joined(triangles[n], triangles[n ^ 1]).unwrap();
            assert!((worth(&points, &cell) - 1.0).abs() < 1e-12);
        }
    }

    /// Four in a row where the best pair is that in the middle.
    #[test]
    fn single_ones_find_each_other() {
        let near = vec![vec![1], vec![0, 2], vec![1, 3], vec![2]];
        let mut with = vec![None, Some(2), Some(1), None];
        exchange(0, &near, &mut with);
        assert_eq!(with, [Some(1), Some(0), Some(3), Some(2)]);
    }

    #[test]
    fn faces_stay_apart() {
        let (points, triangles) = squares(1);
        assert_eq!(
            pairs(&points, &triangles, &[0, 1], vec![None; 2]),
            [None, None]
        );
    }
}
