// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places on faces where light is counted: every triangle is divided evenly,
//! and light that falls between three places is shared among them, as linear
//! elements share a load. Even light gives even values, up to the rim.

use glam::DVec3;
use std::collections::HashMap;

/// The places of one or more faces.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub nodes: Vec<DVec3>,
    /// The small triangles, turned like the large ones.
    pub triangles: Vec<[u32; 3]>,
    /// The part of the surface that belongs to each node, mm².
    pub areas: Vec<f64>,
    /// Of each large triangle its places, row by row, and how often its
    /// sides are divided.
    parts: Vec<(Vec<u32>, usize)>,
    /// The end of the places and of the small triangles of each face.
    ends: Vec<[usize; 2]>,
}

/// The place (i, j) in the rows of a triangle divided `k` times: i steps to
/// the second corner, j to the third.
fn place(k: usize, i: usize, j: usize) -> usize {
    // Row j has k + 1 - j places.
    j * (2 * k + 3 - j) / 2 + i
}

/// Two corners closer than this are one place, mm.
const SAME: f64 = 1e-6;

impl Grid {
    /// Adds a face; its triangles get sides of about `size`, but not more
    /// than `most` divisions.
    pub(super) fn add(&mut self, face: &[[DVec3; 3]], size: f64, most: usize) {
        // The places of a face are its own: the light on two faces that meet
        // in an edge has nothing to do with each other.
        let mut known: HashMap<[i64; 3], u32> = HashMap::new();
        for corners in face {
            let [a, b, c] = *corners;
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let k = ((long / size).ceil() as usize).clamp(1, most.max(1));
            let mut own = Vec::with_capacity((k + 1) * (k + 2) / 2);
            for j in 0..=k {
                for i in 0..=k - j {
                    let (u, v) = (i as f64 / k as f64, j as f64 / k as f64);
                    let at = a + (b - a) * u + (c - a) * v;
                    let cell = (at / SAME).round().as_i64vec3().to_array();
                    let nodes = &mut self.nodes;
                    own.push(*known.entry(cell).or_insert_with(|| {
                        nodes.push(at);
                        nodes.len() as u32 - 1
                    }));
                }
            }
            self.areas.resize(self.nodes.len(), 0.0);
            let area = 0.5 * (b - a).cross(c - a).length() / (k * k) as f64;
            let mut small = |t: [usize; 3]| {
                let t = t.map(|p| own[p]);
                for n in t {
                    self.areas[n as usize] += area / 3.0;
                }
                self.triangles.push(t);
            };
            for j in 0..k {
                for i in 0..k - j {
                    small([place(k, i, j), place(k, i + 1, j), place(k, i, j + 1)]);
                    if i + j + 1 < k {
                        small([
                            place(k, i + 1, j),
                            place(k, i + 1, j + 1),
                            place(k, i, j + 1),
                        ]);
                    }
                }
            }
            self.parts.push((own, k));
        }
        self.ends.push([self.nodes.len(), self.triangles.len()]);
    }

    /// One past the last place of face `face`.
    pub(super) fn end_of(&self, face: usize) -> usize {
        self.ends[face][0]
    }

    /// One past the last small triangle of face `face`.
    pub fn triangles_until(&self, face: usize) -> usize {
        self.ends[face][1]
    }

    /// The three nodes about the place `shares` of large triangle `t`, and
    /// what each gets of light there.
    pub(super) fn sharing(&self, t: usize, shares: [f64; 2]) -> [(usize, f64); 3] {
        let (own, k) = &self.parts[t];
        let k = *k;
        let [u, v] = shares.map(|s| s.clamp(0.0, 1.0));
        // Back over the slanted side when rounding went past it.
        let over = (u + v).max(1.0);
        let (x, y) = (u / over * k as f64, v / over * k as f64);
        let j = (y as usize).min(k - 1);
        let i = (x as usize).min(k - 1 - j);
        let (fx, fy) = (x - i as f64, y - j as f64);
        let node = |i: usize, j: usize| own[place(k, i, j)] as usize;
        if fx + fy <= 1.0 || i + j + 1 >= k {
            let (fx, fy) = (fx.min(1.0), fy.min(1.0 - fx.min(1.0)));
            [
                (node(i, j), 1.0 - fx - fy),
                (node(i + 1, j), fx),
                (node(i, j + 1), fy),
            ]
        } else {
            [
                (node(i + 1, j + 1), fx + fy - 1.0),
                (node(i, j + 1), 1.0 - fx),
                (node(i + 1, j), 1.0 - fy),
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> [[DVec3; 3]; 2] {
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        [
            [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0)],
            [p(0.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)],
        ]
    }

    #[test]
    fn a_square_is_divided_without_gaps() {
        let mut g = Grid::default();
        g.add(&square(), 1.5, 50);
        // Sides of 4·√2 in four parts: 5 by 5 places, shared at the diagonal.
        assert_eq!(g.nodes.len(), 25);
        assert_eq!(g.triangles.len(), 32);
        assert!((g.areas.iter().sum::<f64>() - 16.0).abs() < 1e-12);
        for t in &g.triangles {
            let [a, b, c] = t.map(|n| g.nodes[n as usize]);
            assert!(((b - a).cross(c - a).z - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn light_is_shared_by_the_places_around_it() {
        let mut g = Grid::default();
        let all = square();
        g.add(&all, 1.5, 50);
        let mut chance = crate::random::Random::new(9);
        for _ in 0..500 {
            let (mut u, mut v) = (chance.part(), chance.part());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let t = usize::from(chance.part() < 0.5);
            let [a, b, c] = all[t];
            let at = a + (b - a) * u + (c - a) * v;
            let shares = g.sharing(t, [u, v]);
            let sum: f64 = shares.iter().map(|s| s.1).sum();
            let middle: DVec3 = shares.iter().map(|(n, w)| g.nodes[*n] * *w).sum();
            assert!((sum - 1.0).abs() < 1e-12);
            assert!(shares.iter().all(|s| s.1 >= -1e-12));
            assert!(middle.distance(at) < 1e-9);
        }
    }
}
