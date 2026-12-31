// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh that is refined: the rules of Catmull and Clark (1978) with sharp
//! edges, borders and corners (docs/design/cage.md §1).

use crate::cage::{key, sides, Cage, ENDLESS};
use glam::DVec3;
use std::collections::HashMap;

/// A face of the mesh.
#[derive(Clone, Debug)]
pub(crate) struct Quad {
    /// Four corners after the first refinement.
    pub at: Vec<usize>,
    /// The face of the cage it is of.
    pub owner: u32,
}

/// The numbers points have in all meshes: a point keeps its number, one put on
/// an edge or a face has one of its own whichever mesh made it.
#[derive(Default)]
pub(crate) struct Names {
    edges: HashMap<[usize; 2], usize>,
    faces: HashMap<Vec<usize>, usize>,
    count: usize,
}

impl Names {
    /// The point on the edge between two points, when one was put there.
    pub fn middle(&self, a: usize, b: usize) -> Option<usize> {
        self.edges.get(&key(a, b)).copied()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Mesh {
    pub points: Vec<DVec3>,
    /// The number of each point in [`Names`].
    pub ids: Vec<usize>,
    pub faces: Vec<Quad>,
    /// How sharp the edges are that are not smooth.
    pub sharp: HashMap<[usize; 2], f64>,
    /// Points that keep their place where a sharp line or a border goes
    /// through them.
    pub fixed: Vec<bool>,
}

/// The face that runs along each edge each way.
pub(crate) type Ways = HashMap<(usize, usize), usize>;

/// What a point is for a face beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Corner {
    /// Smooth all round, with so many edges.
    Smooth(usize),
    /// On one sharp edge, which ends there.
    Dart(usize),
    /// On a sharp line that goes on; so many faces to this side of it.
    Line(usize),
    /// Where sharp lines meet; so many faces between two of them.
    Point(usize),
}

impl Corner {
    /// Is the skin beside it a part of a B-spline?
    pub fn is_even(self) -> bool {
        matches!(self, Corner::Smooth(4) | Corner::Line(2) | Corner::Point(1))
    }
}

/// What is round a point of a mesh of four-sided faces.
pub(crate) struct Around {
    /// The points at the other ends of its edges.
    pub beside: Vec<usize>,
    /// The points across its faces.
    pub across: Vec<usize>,
    /// The other ends of its sharp edges, a border counted.
    pub sharp: Vec<usize>,
    pub is_corner: bool,
}

impl Mesh {
    pub fn of(cage: &Cage, names: &mut Names) -> Mesh {
        names.count = cage.points.len();
        let mut fixed = vec![false; cage.points.len()];
        for c in &cage.corners {
            if let Some(f) = fixed.get_mut(*c as usize) {
                *f = true;
            }
        }
        let sharp = cage.creases.iter().filter(|c| c.sharp > 0.0);
        Mesh {
            points: cage.points.clone(),
            ids: (0..cage.points.len()).collect(),
            faces: (cage.faces.iter().enumerate())
                .map(|(k, f)| Quad {
                    at: f.iter().map(|p| *p as usize).collect(),
                    owner: k as u32,
                })
                .collect(),
            sharp: sharp
                .map(|c| (key(c.edge[0] as usize, c.edge[1] as usize), c.sharp))
                .collect(),
            fixed,
        }
    }

    pub fn ways(&self) -> Ways {
        (self.faces.iter().enumerate())
            .flat_map(|(k, f)| sides(&f.at).map(move |s| (s, k)))
            .collect()
    }

    /// How sharp the edge is; a border is so without end.
    pub fn sharpness(&self, ways: &Ways, a: usize, b: usize) -> f64 {
        if ways.contains_key(&(a, b)) && ways.contains_key(&(b, a)) {
            self.sharp.get(&key(a, b)).copied().unwrap_or(0.0)
        } else {
            f64::INFINITY
        }
    }

    /// One refinement. The points keep their numbers, those of the faces and
    /// the edges follow; corner `c` of face `k` becomes the face `4 k + c` in a
    /// mesh of four-sided faces, that corner its first point.
    pub fn refined(&self, names: &mut Names) -> Mesh {
        let ways = self.ways();
        let n = self.points.len();
        let middle: Vec<DVec3> = (self.faces.iter())
            .map(|f| f.at.iter().map(|p| self.points[*p]).sum::<DVec3>() / f.at.len() as f64)
            .collect();
        let mut out = Mesh {
            points: vec![DVec3::ZERO; n],
            ids: self.ids.clone(),
            faces: Vec::new(),
            sharp: HashMap::new(),
            fixed: self.fixed.clone(),
        };
        // The faces.
        for (f, m) in self.faces.iter().zip(&middle) {
            let mut name: Vec<usize> = f.at.iter().map(|p| self.ids[*p]).collect();
            name.sort_unstable();
            let id = *names.faces.entry(name).or_insert_with(|| {
                names.count += 1;
                names.count - 1
            });
            out.points.push(*m);
            out.ids.push(id);
        }
        // The edges.
        let mut on_edge: HashMap<[usize; 2], usize> = HashMap::new();
        // Round each point: the sums for its rule.
        let mut spokes = vec![(DVec3::ZERO, 0_usize); n];
        let mut fans = vec![(DVec3::ZERO, 0_usize); n];
        let mut lines: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for (k, f) in self.faces.iter().enumerate() {
            for (a, b) in sides(&f.at) {
                fans[a].0 += middle[k];
                fans[a].1 += 1;
                if on_edge.contains_key(&key(a, b)) {
                    continue;
                }
                let (p, q) = (self.points[a], self.points[b]);
                let half = 0.5 * (p + q);
                let s = self.sharpness(&ways, a, b);
                let hard = s.min(1.0);
                let soft = match ways.get(&(b, a)) {
                    Some(other) => 0.25 * (p + q + middle[k] + middle[*other]),
                    None => half,
                };
                let at = out.points.len();
                on_edge.insert(key(a, b), at);
                out.points.push(half * hard + soft * (1.0 - hard));
                let name = key(self.ids[a], self.ids[b]);
                let id = *names.edges.entry(name).or_insert_with(|| {
                    names.count += 1;
                    names.count - 1
                });
                out.ids.push(id);
                for (one, other) in [(a, b), (b, a)] {
                    spokes[one].0 += half;
                    spokes[one].1 += 1;
                    if s > 0.0 {
                        lines[one].push((other, s));
                    }
                }
                // A border says so by itself.
                let left = if s >= ENDLESS { s } else { s - 1.0 };
                if left > 0.0 && left.is_finite() {
                    out.sharp.insert(key(a, at), left);
                    out.sharp.insert(key(b, at), left);
                }
            }
        }
        // The points.
        for (k, p) in self.points.iter().enumerate() {
            if fans[k].1 == 0 {
                out.points[k] = *p;
                continue;
            }
            let line = &lines[k];
            let count = spokes[k].1 as f64;
            let smooth =
                (*p * (count - 3.0) + fans[k].0 / fans[k].1 as f64 + spokes[k].0 * (2.0 / count))
                    / count;
            out.points[k] = if line.len() < 2 {
                smooth
            } else {
                let hard = if self.is_corner(k, line.len(), fans[k].1) {
                    *p
                } else {
                    *p * 0.75 + (self.points[line[0].0] + self.points[line[1].0]) / 8.0
                };
                let s = line.iter().map(|l| l.1.min(ENDLESS)).sum::<f64>() / line.len() as f64;
                hard * s.min(1.0) + smooth * (1.0 - s.min(1.0))
            };
        }
        out.fixed.resize(out.points.len(), false);
        for (k, f) in self.faces.iter().enumerate() {
            let m = f.at.len();
            for c in 0..m {
                let (before, p, after) = (f.at[(c + m - 1) % m], f.at[c], f.at[(c + 1) % m]);
                out.faces.push(Quad {
                    at: vec![p, on_edge[&key(p, after)], n + k, on_edge[&key(before, p)]],
                    owner: f.owner,
                });
            }
        }
        out
    }

    /// Does the point keep its place, with so many sharp edges and faces?
    fn is_corner(&self, point: usize, lines: usize, faces: usize) -> bool {
        lines >= 3 || (lines == 2 && (self.fixed[point] || faces == 1))
    }

    /// Does every sharp line have a corner at each of its points?
    pub fn is_all_corners(&self) -> bool {
        let ways = self.ways();
        let mut lines = vec![0; self.points.len()];
        let mut faces = vec![0; self.points.len()];
        for &(a, b) in ways.keys() {
            faces[a] += 1;
            if self.sharpness(&ways, a, b) > 0.0 && (a < b || !ways.contains_key(&(b, a))) {
                lines[a] += 1;
                lines[b] += 1;
            }
        }
        (0..lines.len()).all(|k| lines[k] < 2 || self.is_corner(k, lines[k], faces[k]))
    }

    /// What is round every point; the faces have four corners.
    pub fn around(&self, ways: &Ways) -> Vec<Around> {
        let mut out: Vec<Around> = (0..self.points.len())
            .map(|_| Around {
                beside: Vec::new(),
                across: Vec::new(),
                sharp: Vec::new(),
                is_corner: false,
            })
            .collect();
        for f in &self.faces {
            for c in 0..4 {
                let [p, after, over, before] = [0, 1, 2, 3].map(|k| f.at[(c + k) % 4]);
                let own = &mut out[p];
                own.across.push(over);
                own.beside.push(after);
                // The last edge of an open fan is no other face's first.
                let open = !ways.contains_key(&(p, before));
                if open {
                    own.beside.push(before);
                }
                for q in std::iter::once(after).chain(open.then_some(before)) {
                    if self.sharpness(ways, p, q) > 0.0 {
                        out[p].sharp.push(q);
                    }
                }
            }
        }
        for (k, a) in out.iter_mut().enumerate() {
            a.is_corner = self.is_corner(k, a.sharp.len(), a.across.len());
        }
        out
    }

    /// The place of the skin at a point.
    pub fn limit(&self, around: &[Around], k: usize) -> DVec3 {
        let (p, a) = (self.points[k], &around[k]);
        if a.is_corner || a.beside.is_empty() {
            return p;
        }
        let sum = |all: &[usize]| all.iter().map(|q| self.points[*q]).sum::<DVec3>();
        if let [q, r] = a.sharp.as_slice() {
            return (p * 4.0 + self.points[*q] + self.points[*r]) / 6.0;
        }
        let n = a.beside.len() as f64;
        (p * (n * n) + sum(&a.beside) * 4.0 + sum(&a.across)) / (n * (n + 5.0))
    }

    /// What corner `c` of face `k` is.
    pub fn corner(&self, ways: &Ways, around: &[Around], k: usize, c: usize) -> Corner {
        let p = self.faces[k].at[c];
        let a = &around[p];
        match a.sharp.len() {
            0 => return Corner::Smooth(a.beside.len()),
            1 => return Corner::Dart(a.beside.len()),
            _ => {}
        }
        // The faces up to the next sharp edge on both sides.
        let mut count = 1;
        for back in [false, true] {
            let mut face = k;
            for _ in 0..a.across.len() {
                let f = &self.faces[face].at;
                let at = f.iter().position(|q| *q == p).unwrap_or(0);
                let edge = f[(at + if back { 1 } else { 3 }) % 4];
                if a.sharp.contains(&edge) {
                    break;
                }
                let next = if back {
                    ways.get(&(edge, p))
                } else {
                    ways.get(&(p, edge))
                };
                let Some(next) = next else { break };
                face = *next;
                count += 1;
            }
        }
        if a.is_corner {
            Corner::Point(count)
        } else {
            Corner::Line(count)
        }
    }
}
