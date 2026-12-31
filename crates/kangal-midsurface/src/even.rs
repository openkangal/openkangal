// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points inside the faces moved so that the cells come nearer to squares.
//! Points on edges stay: neighbours and the outline depend on them.

use crate::pairs::{joined, worth, LEAST};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_volmesh::SurfaceMesh;
use std::collections::BTreeSet;

const ROUNDS: usize = 12;

/// Moves the points of the leading triangles `own` and gives back, by place in
/// `own`, which ones stay joined. Those with `done` have their places already.
pub(crate) fn even(
    solid: &Solid,
    skin: &mut SurfaceMesh,
    own: &[usize],
    done: &[bool],
    mut with: Vec<Option<usize>>,
) -> Vec<Option<usize>> {
    let count = skin.points.len();
    let mut face = vec![None; count];
    let mut inside = vec![true; count];
    for (t, f) in skin.triangles.iter().zip(&skin.faces) {
        t.iter().for_each(|p| face[*p as usize] = Some(*f));
    }
    for p in skin.edges.iter().flatten() {
        inside[*p as usize] = false;
    }
    for (n, done) in own.iter().zip(done) {
        if *done {
            for p in skin.triangles[*n] {
                inside[p as usize] = false;
            }
        }
    }
    let mut cells: Vec<Vec<u32>> = Vec::new();
    for (n, w) in with.iter().enumerate() {
        let t = skin.triangles[own[n]];
        match w {
            Some(w) if *w < n => {}
            Some(w) => cells.extend(joined(t, skin.triangles[own[*w]]).map(|c| c.to_vec())),
            None => cells.push(t.to_vec()),
        }
    }
    let mut on: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut near: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); count];
    for (n, c) in cells.iter().enumerate() {
        for (k, p) in c.iter().enumerate() {
            on[*p as usize].push(n);
            let next = c[(k + 1) % c.len()];
            near[*p as usize].insert(next);
            near[next as usize].insert(*p);
        }
    }
    // The poorest cell counts, the others a little.
    let score = |points: &[DVec3], p: usize| {
        let all = on[p].iter().map(|n| worth(points, &cells[*n]));
        let (low, sum) = all.fold((f64::INFINITY, 0.0), |(l, s), w| (l.min(w), s + w));
        low + 0.3 * sum / on[p].len() as f64
    };
    for _ in 0..ROUNDS {
        let mut moved = false;
        for p in 0..count {
            let (true, Some(f), false) = (inside[p], face[p], on[p].is_empty()) else {
                continue;
            };
            let x = skin.points[p];
            let sum: DVec3 = near[p].iter().map(|n| skin.points[*n as usize]).sum();
            let middle = sum / near[p].len() as f64;
            let before = score(&skin.points, p);
            for part in [1.0, 0.4] {
                let surface = &solid.faces[f].surface;
                skin.points[p] = surface.closest(x.lerp(middle, part)).1;
                if score(&skin.points, p) > before + 1e-6 {
                    moved = true;
                    break;
                }
                skin.points[p] = x;
            }
        }
        if !moved {
            break;
        }
    }
    for n in 0..with.len() {
        if let Some(w) = with[n] {
            let cell = joined(skin.triangles[own[n]], skin.triangles[own[w]]);
            if cell.is_none_or(|c| worth(&skin.points, &c) < LEAST) {
                (with[n], with[w]) = (None, None);
            }
        }
    }
    with
}
