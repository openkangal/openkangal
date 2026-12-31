// SPDX-License-Identifier: AGPL-3.0-or-later
//! A first flat place for every point of a shape, no triangle upside down:
//! the outer edge on a circle, every other point in the middle of its
//! neighbours (Tutte 1963).

use crate::FormingError;
use glam::DVec3;
use std::collections::BTreeMap;

/// The edges of a sheet, the sheet on their left.
pub(crate) struct Loops {
    pub all: Vec<Vec<u32>>,
}

impl Loops {
    pub fn of(points: usize, triangles: &[[u32; 3]]) -> Result<Loops, FormingError> {
        let mut used = vec![false; points];
        let mut sides: BTreeMap<[u32; 2], u32> = BTreeMap::new();
        for t in triangles {
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                if a as usize >= points {
                    return Err(FormingError::input("the shape has no usable mesh"));
                }
                used[a as usize] = true;
                if sides.insert([a, b], 0).is_some() {
                    return Err(FormingError::input(
                        "the faces do not lie on one side of the sheet: pick those of one side",
                    ));
                }
            }
        }
        if used.contains(&false) {
            return Err(FormingError::input("a point of the shape has no triangle"));
        }
        let free = sides
            .keys()
            .filter(|s| !sides.contains_key(&[s[1], s[0]]))
            .copied();
        let mut next: BTreeMap<u32, u32> = BTreeMap::new();
        for [a, b] in free {
            if next.insert(a, b).is_some() {
                return Err(FormingError::input(
                    "the faces touch each other in single points only",
                ));
            }
        }
        let mut all = Vec::new();
        while let Some((&first, _)) = next.iter().next() {
            let mut own = Vec::new();
            let mut at = first;
            while let Some(to) = next.remove(&at) {
                own.push(at);
                at = to;
            }
            all.push(own);
        }
        // Points less sides plus triangles, and the holes: 1 for one piece
        // without handles.
        let edges = sides
            .keys()
            .filter(|s| s[0] < s[1] || !sides.contains_key(&[s[1], s[0]]))
            .count();
        let euler = points as i64 - edges as i64 + triangles.len() as i64;
        if all.is_empty() || euler != 2 - all.len() as i64 {
            return Err(FormingError::input(
                "the faces are no single sheet with an edge: pick faces that hang together, of \
                 one side of the part",
            ));
        }
        Ok(Loops { all })
    }

    /// The longest first: the outer edge.
    pub fn sorted(mut self, shape: &[DVec3]) -> Loops {
        self.all
            .sort_by(|a, b| length(b, shape).total_cmp(&length(a, shape)));
        self
    }

    /// Those of the sheet turned over.
    pub fn turned(mut self) -> Loops {
        self.all.iter_mut().for_each(|l| l.reverse());
        self
    }
}

fn length(l: &[u32], shape: &[DVec3]) -> f64 {
    let at = |n: &u32| shape[*n as usize];
    let next = l.iter().skip(1).chain(l.first());
    l.iter()
        .zip(next)
        .map(|(a, b)| (at(b) - at(a)).length())
        .sum()
}

/// The places as `x0, y0, x1, ...`, of the whole `area`; the first loop is
/// the outer edge.
pub(crate) fn start(
    shape: &[DVec3],
    triangles: &[[u32; 3]],
    loops: &Loops,
    area: f64,
) -> Result<Vec<f64>, FormingError> {
    let at = |n: u32| shape[n as usize];
    let Some((outer, holes)) = loops.all.split_first() else {
        return Err(FormingError::input("the shape has no edge"));
    };
    // A hole gets a point in its middle, joined with its whole edge.
    let count = shape.len() + holes.len();
    let mut beside: Vec<Vec<u32>> = vec![Vec::new(); count];
    for t in triangles {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            beside[a as usize].push(b);
            beside[b as usize].push(a);
        }
    }
    for (k, hole) in holes.iter().enumerate() {
        let middle = (shape.len() + k) as u32;
        for n in hole.iter() {
            beside[*n as usize].push(middle);
            beside[middle as usize].push(*n);
        }
    }
    for l in &mut beside {
        l.sort_unstable();
        l.dedup();
    }
    let radius = (area / std::f64::consts::PI).sqrt();
    let mut x = vec![[0.0f64; 2]; count];
    let mut held = vec![false; count];
    let whole = length(outer, shape);
    let mut gone = 0.0;
    let next = outer.iter().skip(1).chain(outer.first());
    for (a, b) in outer.iter().zip(next) {
        let angle = std::f64::consts::TAU * gone / whole;
        x[*a as usize] = [radius * angle.cos(), radius * angle.sin()];
        held[*a as usize] = true;
        gone += (at(*b) - at(*a)).length();
    }
    // Conjugate gradients on `neighbours * x - their sum = 0`.
    let apply = |p: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let row = |n: usize| {
            if held[n] {
                return [0.0; 2];
            }
            let mut own = p[n].map(|v| v * beside[n].len() as f64);
            for m in &beside[n] {
                own[0] -= p[*m as usize][0];
                own[1] -= p[*m as usize][1];
            }
            own
        };
        (0..p.len()).map(row).collect()
    };
    let dot = |a: &[[f64; 2]], b: &[[f64; 2]]| -> f64 {
        a.iter()
            .zip(b)
            .map(|(a, b)| a[0] * b[0] + a[1] * b[1])
            .sum()
    };
    let mut left: Vec<[f64; 2]> = apply(&x).iter().map(|v| v.map(|v| -v)).collect();
    let mut way = left.clone();
    let mut size = dot(&left, &left);
    let small = 1e-24 * size;
    for _ in 0..20 * count {
        if size <= small {
            break;
        }
        let there = apply(&way);
        let part = size / dot(&way, &there);
        for n in 0..count {
            for k in 0..2 {
                x[n][k] += part * way[n][k];
                left[n][k] -= part * there[n][k];
            }
        }
        let now = dot(&left, &left);
        for (w, l) in way.iter_mut().zip(&left) {
            *w = [l[0] + now / size * w[0], l[1] + now / size * w[1]];
        }
        size = now;
    }
    Ok(x[..shape.len()].iter().flatten().copied().collect())
}
