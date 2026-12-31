// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of the field through one region of the mesh, from a node at its edge
//! until the line leaves it again (docs/design/electro.md, "When a gas gap
//! starts").

use crate::ElectroMesh;
use kangal_field::vec3::{add, cross, dot, norm, sub, V3};
use std::collections::HashMap;

/// No element of the region lies there.
const NONE: u32 = u32::MAX;
/// The steps in the mean edge of an element.
const STEPS: f64 = 5.0;
/// A line ends where its field is below this part of the first one: what
/// starts there is far weaker than what starts at its beginning.
const WEAK: f64 = 0.02;
const MOST_STEPS: usize = 20_000;
/// A point so little outside an element still counts as inside.
const EDGE: f64 = -1e-9;

/// A region of a mesh with the field in it.
pub struct FieldLines<'a> {
    mesh: &'a ElectroMesh,
    /// V/mm, at the corners of each element.
    field: &'a [[V3; 4]],
    /// Of each element of the region the one across from each corner.
    beside: HashMap<u32, [u32; 4]>,
}

/// A line, from its first point on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traced {
    /// `[mm along it, V/mm]`.
    pub samples: Vec<[f64; 2]>,
    /// mm along it where each of its elements begins.
    pub enters: Vec<f64>,
    /// Where it ends, mm.
    pub to: V3,
}

struct Place {
    tet: u32,
    at: V3,
}

impl<'a> FieldLines<'a> {
    pub fn of(mesh: &'a ElectroMesh, field: &'a [[V3; 4]], region: u32) -> FieldLines<'a> {
        let own = || (0..mesh.tets.len()).filter(|t| mesh.region[*t] == region);
        let mut beside: HashMap<u32, [u32; 4]> = own().map(|t| (t as u32, [NONE; 4])).collect();
        let mut open: HashMap<[u32; 3], (u32, usize)> = HashMap::new();
        for t in own() {
            let v = mesh.tets[t];
            for k in 0..4 {
                let mut face = [v[(k + 1) % 4], v[(k + 2) % 4], v[(k + 3) % 4]];
                face.sort_unstable();
                let Some((other, corner)) = open.remove(&face) else {
                    open.insert(face, (t as u32, k));
                    continue;
                };
                for (one, k, two) in [(t as u32, k, other), (other, corner, t as u32)] {
                    if let Some(all) = beside.get_mut(&one) {
                        all[k] = two;
                    }
                }
            }
        }
        FieldLines {
            mesh,
            field,
            beside,
        }
    }

    /// How much of each corner is in point `p` of element `t`.
    fn shares(&self, t: u32, p: V3) -> [f64; 4] {
        let c = self.mesh.corners(t as usize);
        let volume = |a: V3, b: V3, c: V3, d: V3| dot(sub(b, a), cross(sub(c, a), sub(d, a)));
        let whole = volume(c[0], c[1], c[2], c[3]);
        [
            volume(p, c[1], c[2], c[3]) / whole,
            volume(c[0], p, c[2], c[3]) / whole,
            volume(c[0], c[1], p, c[3]) / whole,
            volume(c[0], c[1], c[2], p) / whole,
        ]
    }

    /// The element of the region `p` is in, looked for from `t` on, and the
    /// field there.
    fn at(&self, mut t: u32, p: V3) -> Option<(u32, V3)> {
        for _ in 0..200 {
            let share = self.shares(t, p);
            let far = (0..4).min_by(|a, b| share[*a].total_cmp(&share[*b]))?;
            if share[far] >= EDGE {
                let mut e = [0.0; 3];
                for (s, corner) in share.iter().zip(&self.field[t as usize]) {
                    add(&mut e, *s, *corner);
                }
                return Some((t, e));
            }
            t = *self.beside.get(&t)?.get(far)?;
            if t == NONE {
                return None;
            }
        }
        None
    }

    /// `way` times the direction of the field at `p`.
    fn along(&self, t: u32, p: V3, way: f64) -> Option<(u32, V3)> {
        let (t, e) = self.at(t, p)?;
        let size = norm(e);
        (size > 0.0).then(|| (t, e.map(|v| way * v / size)))
    }

    /// A step of fourth order (Runge, Kutta).
    fn step(&self, from: &Place, way: f64, long: f64) -> Option<Place> {
        let moved = |by: f64, d: V3| {
            let mut p = from.at;
            add(&mut p, by, d);
            p
        };
        let (t, a) = self.along(from.tet, from.at, way)?;
        let (t, b) = self.along(t, moved(0.5 * long, a), way)?;
        let (t, c) = self.along(t, moved(0.5 * long, b), way)?;
        let (t, d) = self.along(t, moved(long, c), way)?;
        let mean = [0, 1, 2].map(|k| (a[k] + 2.0 * (b[k] + c[k]) + d[k]) / 6.0);
        let at = moved(long, mean);
        let (tet, _) = self.at(t, at)?;
        Some(Place { tet, at })
    }

    /// The first point of a line from `node` into one of its elements
    /// `around` it, and which way it goes: with the field or against it.
    fn begin(&self, node: u32, around: &[u32]) -> Option<(Place, f64)> {
        let mut best: Option<(f64, u32, f64)> = None;
        let from = self.mesh.nodes[node as usize];
        for t in around {
            let corner = self.mesh.tets[*t as usize]
                .iter()
                .position(|v| *v == node)?;
            let e = self.field[*t as usize][corner];
            let size = norm(e);
            if !(size > 0.0) {
                continue;
            }
            let long = 0.05 * self.mesh.size(*t as usize);
            for way in [1.0, -1.0] {
                let mut p = from;
                add(&mut p, way * long / size, e);
                let least = self.shares(*t, p).into_iter().fold(f64::MAX, f64::min);
                if best.is_none_or(|b| least > b.0) {
                    best = Some((least, *t, way));
                }
            }
        }
        // The elements around a node leave no gap, but the field jumps a
        // little from one to the next.
        let (_, tet, way) = best.filter(|b| b.0 > -0.02)?;
        let mut at = from;
        add(&mut at, 1e-6, sub(self.mesh.centre(tet as usize), from));
        Some((Place { tet, at }, way))
    }

    /// The line from `node` at the edge of the region; `around`: its elements
    /// of the region.
    pub fn from(&self, node: u32, around: &[u32]) -> Option<Traced> {
        let (mut place, way) = self.begin(node, around)?;
        let (_, first) = self.at(place.tet, place.at)?;
        let first = norm(first);
        let mut out = Traced {
            samples: vec![[0.0, first]],
            enters: vec![0.0],
            to: place.at,
        };
        let mut gone = 0.0;
        for _ in 0..MOST_STEPS {
            let usual = self.mesh.size(place.tet as usize) / STEPS;
            let mut long = usual;
            let next = loop {
                match self.step(&place, way, long) {
                    Some(next) => break Some(next),
                    None if long > 2e-3 * usual => long *= 0.5,
                    None => break None,
                }
            };
            let Some(next) = next else { break };
            gone += long;
            let (_, e) = self.at(next.tet, next.at)?;
            if next.tet != place.tet {
                out.enters.push(gone);
            }
            out.samples.push([gone, norm(e)]);
            out.to = next.at;
            place = next;
            if norm(e) < WEAK * first {
                break;
            }
        }
        (out.samples.len() > 1).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of cubes along Z, each of six elements.
    fn column(high: usize) -> ElectroMesh {
        let mut mesh = ElectroMesh::default();
        for z in 0..=high {
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                mesh.nodes.push([x, y, z as f64]);
            }
        }
        // Around the diagonal from corner 0 to corner 6.
        let ring = [1u32, 2, 3, 7, 4, 5];
        for z in 0..high as u32 {
            for i in 0..6 {
                let tet = [0, ring[i], ring[(i + 1) % 6], 6].map(|v| 4 * z + v);
                mesh.tets.push(tet);
                if mesh.volume(mesh.tets.len() - 1) < 0.0 {
                    mesh.tets.last_mut().unwrap().swap(1, 2);
                }
                mesh.region.push(0);
            }
        }
        mesh
    }

    fn around(mesh: &ElectroMesh, node: u32) -> Vec<u32> {
        (0..mesh.tets.len() as u32)
            .filter(|t| mesh.tets[*t as usize].contains(&node))
            .collect()
    }

    #[test]
    fn a_line_goes_through_the_whole_gap() {
        let mesh = column(6);
        assert!((0..mesh.tets.len()).all(|t| mesh.volume(t) > 0.0));
        // Leaning a little, so that it stays inside; it grows upwards.
        let field: Vec<[V3; 4]> = (mesh.tets.iter())
            .map(|t| {
                t.map(|v| {
                    let e = 1.0 + mesh.nodes[v as usize][2];
                    [0.05 * e, 0.02 * e, e]
                })
            })
            .collect();
        let lines = FieldLines::of(&mesh, &field, 0);
        let line = lines.from(0, &around(&mesh, 0)).unwrap();
        let last = line.samples.last().unwrap();
        let lean = 1.0f64.hypot(0.05f64.hypot(0.02));
        assert!((last[0] - 6.0 * lean).abs() < 0.02, "{last:?}");
        assert!((last[1] - 7.0 * lean).abs() < 0.02);
        assert!((line.to[0] - 0.3).abs() < 1e-2 && (line.to[2] - 6.0).abs() < 0.02);
        assert!(line.enters.len() >= 6);
        // From the other end it runs against the field.
        let from = 4 * 6 + 2;
        let back = lines.from(from, &around(&mesh, from)).unwrap();
        assert!(back.to[2] < 0.02);
        assert!(back.samples[0][1] > back.samples.last().unwrap()[1]);
    }
}
