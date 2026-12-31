// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface side of a connection: the faces of a side set with their
//! shape functions, cut into flat facets that can be found by place.
//! Design: `docs/design/mesh-connections.md`.

use super::vec3::{add_scaled, cross, dot, norm, sub, V3};
use crate::face_shape::{face_corners, face_functions, face_node_place, FACE_NODES};
use kangal_field::Mesh;
use std::collections::{BTreeMap, BTreeSet};

/// A mid node this far (share of the edge) off the middle bends the face.
const STRAIGHT: f64 = 1e-9;

/// Facets whose normals agree to this lie in one plane.
const FLAT: f64 = 1e-12;

/// One element face; corners, then the middle nodes of its sides.
#[derive(Clone, Debug)]
pub(crate) struct PatchFace {
    nodes: [usize; FACE_NODES],
    count: usize,
    pub area: f64,
    /// The places of the nodes of a face whose coordinates are not even over
    /// its facets: flat with bent edges, or with four sides that are not
    /// parallel.
    uneven: Option<[V3; FACE_NODES]>,
}

impl PatchFace {
    /// Node numbers over all bodies.
    pub fn nodes(&self) -> &[usize] {
        &self.nodes[..self.count]
    }

    /// How many triangles it stands for in the size of the elements.
    pub fn halves(&self) -> usize {
        face_corners(self.count) - 2
    }

    /// Edge length of the element there.
    pub fn size(&self) -> f64 {
        (2.0 * self.area / self.halves() as f64).sqrt()
    }

    /// Has it four sides that are not parallel? The facets then say nothing
    /// right about the place on it.
    fn is_skew(&self) -> bool {
        face_corners(self.count) == 4 && self.uneven.is_some()
    }

    /// The coordinates at which the face has the point `b` of `facet`, one of
    /// its own, and whether they were found; else they are those of the facet.
    /// Curved faces keep these too: the points of a facet lie off the face.
    fn true_place(&self, facet: &Facet, b: V3) -> ([f64; 2], bool) {
        let start = facet.local_at(b);
        let found = match &self.uneven {
            Some(x) => place_on(x, self.count, facet.at(b), start),
            None => Some(start),
        };
        (found.unwrap_or(start), found.is_some())
    }
}

/// A flat triangle of a face. `local` are the face coordinates of its
/// corners, linear in between.
#[derive(Clone, Debug)]
pub(crate) struct Facet {
    pub face: usize,
    pub corners: [V3; 3],
    pub local: [[f64; 2]; 3],
    pub normal: V3,
    pub area: f64,
}

impl Facet {
    /// Face coordinates at the barycentric point `b`.
    pub fn local_at(&self, b: V3) -> [f64; 2] {
        [0, 1].map(|k| (0..3).map(|i| b[i] * self.local[i][k]).sum())
    }

    pub fn at(&self, b: V3) -> V3 {
        [0, 1, 2].map(|k| (0..3).map(|i| b[i] * self.corners[i][k]).sum())
    }
}

/// The faces of one side of a connection.
#[derive(Clone, Debug)]
pub(crate) struct Patch {
    pub faces: Vec<PatchFace>,
    pub facets: Vec<Facet>,
    pub area: f64,
    /// See [`Patch::with_true_places`].
    true_places: bool,
    /// Pairs of a face of this and one of the other patch that can meet; `None`:
    /// all of them.
    pub only: Option<BTreeSet<(usize, usize)>>,
}

impl Patch {
    /// The side set `set` of `mesh`, whose first node has the number
    /// `offset`. `None` when the set is missing, empty or has no area.
    pub fn new(mesh: &Mesh, set: &str, offset: usize) -> Option<Patch> {
        let mut patch = Patch {
            faces: Vec::new(),
            facets: Vec::new(),
            area: 0.0,
            true_places: false,
            only: None,
        };
        for &(element, face) in mesh.side_sets.get(set)? {
            let nodes = mesh.face_nodes(element as usize, face as usize)?;
            patch.add(mesh, &nodes, offset);
        }
        (patch.area > 0.0 && patch.area.is_finite()).then_some(patch)
    }

    /// Several side sets as one face. `None` when one is missing.
    pub fn of_sets(mesh: &Mesh, sets: &[String], offset: usize) -> Option<Patch> {
        let own = sets.iter().map(|s| Patch::new(mesh, s, offset));
        let mut own = own.collect::<Option<Vec<_>>>()?.into_iter();
        let mut all = own.next()?;
        for more in own {
            let first = all.faces.len();
            all.faces.extend(more.faces);
            all.facets.extend(more.facets.into_iter().map(|f| Facet {
                face: first + f.face,
                ..f
            }));
            all.area += more.area;
        }
        Some(all)
    }

    /// The triangles between the corners of its faces, two for one with four sides,
    /// each with the number of its face, which rises.
    pub fn triangles(&self) -> Vec<([usize; 3], usize)> {
        let of = |(k, f): (usize, &PatchFace)| {
            let (nodes, last) = (f.nodes, f.halves());
            (1..=last).map(move |i| ([nodes[0], nodes[i], nodes[i + 1]], k))
        };
        self.faces.iter().enumerate().flat_map(of).collect()
    }

    /// The `faces` of it, by rising number, as a patch of their own.
    pub fn part(&self, faces: &[usize]) -> Patch {
        let own: Vec<PatchFace> = faces.iter().map(|&f| self.faces[f].clone()).collect();
        let facets = self.facets.iter().filter_map(|f| {
            let face = faces.binary_search(&f.face).ok()?;
            Some(Facet { face, ..f.clone() })
        });
        Patch {
            facets: facets.collect(),
            area: own.iter().map(|f| f.area).sum(),
            faces: own,
            true_places: self.true_places,
            only: None,
        }
    }

    /// Points are taken at their true place on faces with bent edges, not at
    /// that of the facet, which is linear between its corners. A motion linear
    /// in the place then passes also where gaps are not closed, as between the
    /// cuts of a wheel. Joints do without: their gaps are closed, so it passes
    /// anyhow, and the facets leave out the slivers at a round rim. The places
    /// of the facet spread the element over them all, the true ones do not, and
    /// an even pressure would come out half as uneven again at the rim.
    pub fn with_true_places(self) -> Patch {
        Patch {
            true_places: true,
            ..self
        }
    }

    /// The coordinates of the point `b` of `facet` on its face, and whether
    /// the wanted ones were found.
    pub fn local_at(&self, facet: &Facet, b: V3) -> ([f64; 2], bool) {
        let face = &self.faces[facet.face];
        match self.true_places || face.is_skew() {
            true => face.true_place(facet, b),
            false => (facet.local_at(b), true),
        }
    }

    fn add(&mut self, mesh: &Mesh, own: &[u32], offset: usize) {
        let count = own.len();
        let corners = face_corners(count);
        let mut x = [[0.0; 3]; FACE_NODES];
        for (x, n) in x.iter_mut().zip(own) {
            *x = mesh.nodes[*n as usize];
        }
        let straight = (corners..count).all(|m| {
            let (p, q) = (m - corners, (m - corners + 1) % corners);
            let middle = add_scaled(x[p], 0.5, sub(x[q], x[p]));
            norm(sub(x[m], middle)) <= STRAIGHT * norm(sub(x[q], x[p]))
        });
        // Opposite sides that are not parallel.
        let skew = corners == 4 && {
            let off = sub(add_scaled(x[0], 1.0, x[2]), add_scaled(x[1], 1.0, x[3]));
            norm(off) > STRAIGHT * norm(sub(x[2], x[0]))
        };
        let pieces: &[[usize; 3]] = match (corners, straight) {
            (3, true) => &[[0, 1, 2]],
            (3, false) => &[[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]],
            (_, true) => &[[0, 1, 2], [0, 2, 3]],
            (_, false) => &[
                [0, 4, 7],
                [4, 1, 5],
                [5, 2, 6],
                [6, 3, 7],
                [4, 5, 6],
                [4, 6, 7],
            ],
        };
        let mut area = 0.0;
        let first = self.facets.len();
        for piece in pieces {
            let ends = piece.map(|i| x[i]);
            let n = cross(sub(ends[1], ends[0]), sub(ends[2], ends[0]));
            let twice = norm(n);
            if twice > 0.0 {
                self.facets.push(Facet {
                    face: self.faces.len(),
                    corners: ends,
                    local: piece.map(|i| face_node_place(count, i)),
                    normal: n.map(|v| v / twice),
                    area: 0.5 * twice,
                });
                area += 0.5 * twice;
            }
        }
        let mut nodes = [0; FACE_NODES];
        for (n, own) in nodes.iter_mut().zip(own) {
            *n = offset + *own as usize;
        }
        let normal = self.facets.get(first).map(|f| f.normal);
        let flat = |f: &Facet| normal.is_some_and(|n| dot(n, f.normal) > 1.0 - FLAT);
        let bent = !straight && self.facets[first..].iter().all(flat);
        let uneven = (bent || skew || (corners == 4 && !straight)).then_some(x);
        self.faces.push(PatchFace {
            nodes,
            count,
            area,
            uneven,
        });
        self.area += area;
    }

    /// Edge length of an average facet.
    pub fn facet_size(&self) -> f64 {
        (2.0 * self.area / self.facets.len().max(1) as f64).sqrt()
    }

    /// Edge length of an average element face. A face with bent edges counts
    /// once here, though it has more facets than a straight one.
    pub fn face_size(&self) -> f64 {
        let halves: usize = self.faces.iter().map(|f| f.halves()).sum();
        (2.0 * self.area / halves.max(1) as f64).sqrt()
    }

    /// Unit normals at the nodes, averaged by area, and whether some
    /// facet leans more than 41° from the normal of one of its nodes.
    pub fn normals(&self) -> (BTreeMap<usize, V3>, bool) {
        let mut sum: BTreeMap<usize, V3> = BTreeMap::new();
        for f in &self.facets {
            for &n in self.faces[f.face].nodes() {
                let s = sum.entry(n).or_insert([0.0; 3]);
                *s = add_scaled(*s, f.area, f.normal);
            }
        }
        for v in sum.values_mut() {
            let l = norm(*v);
            if l > 0.0 {
                *v = v.map(|x| x / l);
            }
        }
        let sharp = self.facets.iter().any(|f| {
            let nodes = self.faces[f.face].nodes();
            nodes.iter().any(|n| dot(sum[n], f.normal) < 0.75)
        });
        (sum, sharp)
    }
}

/// Shape functions of a face with `count` nodes at `(ξ, η)`.
pub(crate) fn face_shape(count: usize, at: [f64; 2]) -> [f64; FACE_NODES] {
    face_functions(count, at).0
}

/// The coordinates of the face with the `count` nodes `x` at which it comes nearest to
/// `p`, searched from `start` (Gauss and Newton); `None` when the search does
/// not settle or leaves the face.
fn place_on(x: &[V3; FACE_NODES], count: usize, p: V3, start: [f64; 2]) -> Option<[f64; 2]> {
    const STEPS: usize = 20;
    /// Of the face coordinates, which run from 0 to 1.
    const SETTLED: f64 = 1e-12;
    const BESIDE: f64 = 0.5;
    let mut at = start;
    for _ in 0..STEPS {
        let along = |weights: [f64; FACE_NODES]| -> V3 {
            [0, 1, 2].map(|k| weights.iter().zip(x).map(|(w, x)| w * x[k]).sum())
        };
        let (n, dn) = face_functions(count, at);
        let left = sub(p, along(n));
        let [u, v] = [0, 1].map(|k| along(dn.map(|d| d[k])));
        let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
        let whole = uu * vv - uv * uv;
        if whole <= 1e-12 * uu * vv {
            return None;
        }
        let (a, b) = (dot(u, left), dot(v, left));
        let step = [(vv * a - uv * b) / whole, (uu * b - uv * a) / whole];
        at = [at[0] + step[0], at[1] + step[1]];
        if step[0].abs().max(step[1].abs()) < SETTLED {
            let far = match face_corners(count) {
                3 => 1.0 - at[0] - at[1],
                _ => 1.0 - at[0].max(at[1]),
            };
            return (at[0].min(at[1]).min(far) > -BESIDE).then_some(at);
        }
    }
    None
}

/// Six-point rule on a triangle, exact to degree 4 (Dunavant 1985):
/// barycentric points and weights that sum to 1.
pub(crate) fn triangle_rule() -> [(V3, f64); 6] {
    const A: f64 = 0.445_948_490_915_965;
    const B: f64 = 0.091_576_213_509_771;
    const WA: f64 = 0.223_381_589_678_011;
    const WB: f64 = 1.0 / 3.0 - WA;
    let (a, b) = (1.0 - 2.0 * A, 1.0 - 2.0 * B);
    [
        ([a, A, A], WA),
        ([A, a, A], WA),
        ([A, A, a], WA),
        ([b, B, B], WB),
        ([B, b, B], WB),
        ([B, B, b], WB),
    ]
}

/// Finds facets by place: a grid of cells as large as the largest facet.
pub(crate) struct FacetGrid {
    cell: f64,
    cells: BTreeMap<[i64; 3], Vec<usize>>,
}

impl FacetGrid {
    /// `reach` is added around every facet.
    pub fn new(patch: &Patch, reach: f64) -> FacetGrid {
        let boxes: Vec<(V3, V3)> = patch
            .facets
            .iter()
            .map(|f| bounds(&f.corners, reach))
            .collect();
        let cell = boxes
            .iter()
            .flat_map(|(lo, hi)| sub(*hi, *lo))
            .fold(0.0, f64::max)
            .max(f64::MIN_POSITIVE);
        let mut grid = FacetGrid {
            cell,
            cells: BTreeMap::new(),
        };
        for (i, b) in boxes.iter().enumerate() {
            for key in grid.keys(*b) {
                grid.cells.entry(key).or_default().push(i);
            }
        }
        grid
    }

    /// The facets that may reach into the box around `points`.
    pub fn near(&self, points: &[V3]) -> Vec<usize> {
        let mut found: Vec<usize> = self
            .keys(bounds(points, 0.0))
            .iter()
            .filter_map(|k| self.cells.get(k))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    fn keys(&self, (lo, hi): (V3, V3)) -> Vec<[i64; 3]> {
        let a = lo.map(|x| (x / self.cell).floor() as i64);
        let b = hi.map(|x| (x / self.cell).floor() as i64);
        let mut keys = Vec::new();
        for i in a[0]..=b[0] {
            for j in a[1]..=b[1] {
                for k in a[2]..=b[2] {
                    keys.push([i, j, k]);
                }
            }
        }
        keys
    }
}

fn bounds(points: &[V3], reach: f64) -> (V3, V3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] - reach);
            hi[k] = hi[k].max(p[k] + reach);
        }
    }
    (lo, hi)
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
