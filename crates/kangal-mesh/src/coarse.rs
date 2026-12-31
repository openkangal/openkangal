// SPDX-License-Identifier: AGPL-3.0-or-later
//! A net of four-sided faces round what a coarse grid of distances holds
//! (docs/design/cage.md, "Round a scan"): the dual mesher of [`crate::contour`]
//! with its faces left whole. One point for each patch of the surface in a
//! cell, one face for each grid edge the surface crosses.

use crate::contour::{cell_edges, cell_faces, crossing, edge_index, inside, patches, NONE};
use glam::DVec3;
use std::collections::HashMap;

/// Distances at the places of a grid, below 0 inside; x runs first.
#[derive(Clone, Debug)]
pub struct Coarse {
    pub lo: DVec3,
    pub cell: f64,
    /// Places along each axis.
    pub count: [usize; 3],
    pub values: Vec<f64>,
}

/// Points, and faces of four that run against the clock seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub points: Vec<DVec3>,
    pub faces: Vec<[u32; 4]>,
}

impl Coarse {
    fn number(&self, at: [usize; 3]) -> usize {
        at[0] + self.count[0] * (at[1] + self.count[1] * at[2])
    }

    pub fn place(&self, at: [usize; 3]) -> DVec3 {
        self.lo + DVec3::from_array(at.map(|i| i as f64)) * self.cell
    }

    /// The net; `None` when the grid is no grid or the surface leaves it, for
    /// then it would be open.
    pub fn net(&self) -> Option<Net> {
        let [nx, ny, nz] = self.count;
        let sound = [nx, ny, nz].iter().all(|n| *n >= 2)
            && self.values.len() == nx * ny * nz
            && self.cell > 0.0;
        if !sound {
            return None;
        }
        let rim = |at: [usize; 3]| (0..3).any(|a| at[a] == 0 || at[a] + 1 == self.count[a]);
        let edges = cell_edges();
        let index = edge_index(&edges);
        let faces = cell_faces(&index);
        let mut out = Net::default();
        // The point of a cell that a grid edge belongs to: by the cell and the
        // edge as the cell counts it.
        let mut of: HashMap<(usize, u8), u32> = HashMap::new();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    if rim([x, y, z]) && inside(self.values[self.number([x, y, z])]) {
                        return None;
                    }
                    if x + 1 == nx || y + 1 == ny || z + 1 == nz {
                        continue;
                    }
                    let corner = |c: usize| [x + (c & 1), y + ((c >> 1) & 1), z + ((c >> 2) & 1)];
                    let f: [f64; 8] = std::array::from_fn(|c| self.values[self.number(corner(c))]);
                    let (label, n) = patches(&f, &faces);
                    if n == 0 {
                        continue;
                    }
                    let first = out.points.len() as u32;
                    let mut sums = vec![(DVec3::ZERO, 0.0); n];
                    for (e, &(c, a)) in edges.iter().enumerate() {
                        if label[e] == NONE {
                            continue;
                        }
                        let mut p = self.place(corner(c));
                        p[a] += self.cell * crossing(f[c], f[c | (1 << a)]);
                        let sum = &mut sums[label[e] as usize];
                        *sum = (sum.0 + p, sum.1 + 1.0);
                        of.insert((self.number([x, y, z]), e as u8), first + label[e] as u32);
                    }
                    out.points.extend(sums.iter().map(|(p, k)| *p / *k));
                }
            }
        }
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let here = [x, y, z];
                    for a in 0..3 {
                        if here[a] + 1 == self.count[a] {
                            continue;
                        }
                        let mut there = here;
                        there[a] += 1;
                        let is_in = inside(self.values[self.number(here)]);
                        if is_in == inside(self.values[self.number(there)]) {
                            continue;
                        }
                        // The cells round the edge, against the clock seen from
                        // its far end; the edge as each of them counts it.
                        let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                        let mut face = [0; 4];
                        let round = [[1, 1], [0, 1], [0, 0], [1, 0]];
                        for (slot, [back_b, back_c]) in face.iter_mut().zip(round) {
                            let mut cell = here;
                            // The rim is outside: no edge that crosses is on it.
                            cell[b] = cell[b].checked_sub(back_b)?;
                            cell[c] = cell[c].checked_sub(back_c)?;
                            let corner = (back_b << b) | (back_c << c);
                            *slot = *of.get(&(self.number(cell), index[corner][a]))?;
                        }
                        if !is_in {
                            face.reverse();
                        }
                        out.faces.push(face);
                    }
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(lo: DVec3, cell: f64, count: [usize; 3], f: impl Fn(DVec3) -> f64) -> Coarse {
        let mut out = Coarse {
            lo,
            cell,
            count,
            values: Vec::new(),
        };
        for z in 0..count[2] {
            for y in 0..count[1] {
                for x in 0..count[0] {
                    let v = f(out.place([x, y, z]));
                    out.values.push(v);
                }
            }
        }
        out
    }

    /// How many points have 3, 4, 5, 6 edges, and the sum of (4 - edges).
    fn told(net: &Net) -> ([usize; 4], i64) {
        let mut edges = vec![0usize; net.points.len()];
        net.faces
            .iter()
            .flatten()
            .for_each(|p| edges[*p as usize] += 1);
        let with = |n: usize| edges.iter().filter(|e| **e == n).count();
        let sum = edges.iter().map(|e| 4 - *e as i64).sum();
        ([with(3), with(4), with(5), with(6)], sum)
    }

    /// The faces look outwards: their volume is above 0.
    fn volume(net: &Net) -> f64 {
        let p = |k: u32| net.points[k as usize];
        let one = |f: &[u32; 4]| {
            let t = |a, b, c| p(a).dot(p(b).cross(p(c))) / 6.0;
            t(f[0], f[1], f[2]) + t(f[0], f[2], f[3])
        };
        net.faces.iter().map(one).sum()
    }

    #[test]
    fn a_net_round_a_ball() {
        let ball = |p: DVec3| p.length() - 20.0;
        for (cell, faces) in [(8.0, 126), (40.0 / 7.0, 234), (4.0, 486)] {
            let lo = DVec3::splat(-20.0 - 0.37 * cell);
            let n = ((20.0 - lo.x) / cell).ceil() as usize + 1;
            let net = grid(lo, cell, [n; 3], ball).net().unwrap();
            assert_eq!(net.faces.len(), faces);
            let (edges, sum) = told(&net);
            assert_eq!(sum, 8);
            if faces == 126 {
                assert_eq!(edges, [43, 60, 15, 10]);
            }
            assert!(volume(&net) > 0.8 * 33510.0);
        }
    }

    #[test]
    fn a_block_along_the_grid_has_eight_odd_points() {
        let half = DVec3::new(30.0, 20.0, 10.0);
        let block = |p: DVec3| {
            let q = p.abs() - half;
            q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
        };
        let net = grid(-half - 3.7, 10.0, [8, 6, 4], block).net().unwrap();
        assert_eq!(net.faces.len(), 88);
        assert_eq!(told(&net), ([8, 82, 0, 0], 8));
        // A shape that goes on beyond the grid would leave it open.
        assert_eq!(grid(DVec3::splat(-5.0), 5.0, [3; 3], block).net(), None);
    }
}
