// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tetrahedron with walls between corners that are both in the fluid (`sheets.rs`).
//!
//! The fluid of the corners that touch is one body; it reaches along each edge to the wall
//! there. What it has on a side of the tetrahedron follows from that side alone, so the
//! neighbour behind it sees the same. The wall closes what is left open.

use super::polyhedron::{close_up, faces, Body, Corner, Skin};
use super::trace::Crossing;
use glam::DVec3;

/// The wall on an edge, seen from one end.
#[derive(Clone, Copy)]
struct Cut {
    at: DVec3,
    /// Of a wall that was followed.
    face: Option<u32>,
}

/// The bodies of fluid in a tetrahedron with these corners; `skins`: behind the side
/// opposite each. `walls`: between which two of its corners, counted from the first.
pub(super) fn part(
    c: [Corner; 4],
    skins: [Skin; 4],
    walls: &[([usize; 2], Crossing)],
) -> Vec<Body> {
    let wet = c.map(|c| c.value >= 0.0);
    let wall = |i: usize, j: usize| walls.iter().find(|w| w.0 == [i, j] || w.0 == [j, i]);
    // Where the fluid of corner `i` ends on the way to `j`.
    let cut = |i: usize, j: usize| match wall(i, j) {
        Some((ends, x)) => {
            let k = usize::from(ends[0] != i);
            let (a, b) = (c[ends[0]].at, c[ends[1]].at);
            Cut {
                at: a + (b - a) * x.at[k],
                face: Some(x.faces[k]),
            }
        }
        None => {
            let (n, p) = (c[j], c[i]);
            Cut {
                at: n.at + (p.at - n.at) * (n.value / (n.value - p.value)),
                face: None,
            }
        }
    };
    let joined = |i: usize, j: usize| wet[i] && wet[j] && wall(i, j).is_none();
    let mut own = [0, 1, 2, 3];
    join(&mut own, &[0, 1, 2, 3], &joined);

    let mut out: Vec<Vec<(Skin, Vec<Corner>)>> = vec![Vec::new(); 4];
    for (f, skin) in faces(&c).into_iter().zip(skins) {
        let mut here = [0, 1, 2, 3];
        join(&mut here, &f, &joined);
        for group in 0..4 {
            let is_in = |i: usize| wet[i] && here[i] == group;
            let mut polygon = Vec::new();
            let mut push = |at| polygon.push(Corner { at, value: 0.0 });
            for (n, i) in f.into_iter().enumerate() {
                let j = f[(n + 1) % 3];
                if is_in(i) {
                    push(c[i].at);
                }
                // An edge with a wall that is open here all the same has the points of the
                // other sides at it.
                let apart = !(is_in(i) && is_in(j)) || wall(i, j).is_some();
                if is_in(i) && apart {
                    push(cut(i, j).at);
                }
                if is_in(j) && apart {
                    push(cut(j, i).at);
                }
            }
            if let Some(first) = f.into_iter().find(|i| is_in(*i)) {
                out[own[first]].push((skin, polygon));
            }
        }
    }
    let mut points: Vec<Cut> = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            if i != j && wet[i] && !joined(i, j) {
                points.push(cut(i, j));
            }
        }
    }
    (out.into_iter())
        .filter(|f| !f.is_empty())
        .map(|mut faces| {
            for loop_ in close_up(&faces) {
                faces.push(closing(loop_, &points));
            }
            Body { faces }
        })
        .collect()
}

/// Gives corners that are joined the number of the lowest.
fn join(number: &mut [usize; 4], among: &[usize], joined: &dyn Fn(usize, usize) -> bool) {
    for (n, i) in among.iter().enumerate() {
        for j in &among[n + 1..] {
            if joined(*i, *j) {
                let (a, b) = (number[*i], number[*j]);
                number
                    .iter_mut()
                    .filter(|x| **x == a.max(b))
                    .for_each(|x| *x = a.min(b));
            }
        }
    }
}

/// The wall as a face. It need not be flat: it is taken as triangles from the point on the
/// first edge, so that both sides of a sheet are split alike.
fn closing(mut polygon: Vec<Corner>, points: &[Cut]) -> (Skin, Vec<Corner>) {
    let of = |p: &Corner| points.iter().position(|c| c.at == p.at);
    let first = (0..polygon.len()).min_by_key(|i| of(&polygon[*i]).unwrap_or(usize::MAX));
    polygon.rotate_left(first.unwrap_or(0));
    let face = (polygon.iter()).filter_map(of).find_map(|i| points[i].face);
    (face.map_or(Skin::Wall, Skin::Sheet), polygon)
}
