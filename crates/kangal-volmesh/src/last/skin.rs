// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the last way takes of a part: the triangles it is shown with, asked
//! only what is inside of them and how far they are, and its sharp edges.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use super::lattice::Level;
use crate::HashMap;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid, VertexId};
use kangal_voxel::triangle_tree::{area_normal, nearest, Nearest, Tree, Triangle};

/// Faces that meet at more than this angle, in degrees, have a sharp edge.
const SHARP: f64 = 30.0;

/// A sharp edge of the part.
pub(super) struct Crease {
    pub edge: EdgeId,
    pub faces: [FaceId; 2],
    pub ends: [VertexId; 2],
    /// Points along it, close enough to stand for it.
    pub line: Vec<DVec3>,
}

pub(super) struct Skin {
    /// The triangles as given, without those of no area.
    pub triangles: Vec<Triangle>,
    /// The face of each.
    pub faces: Vec<u32>,
    pub tree: Tree,
    pub low: DVec3,
    pub high: DVec3,
    pub volume: f64,
    pub creases: Vec<Crease>,
    /// The corners the sharp edges end at.
    pub corners: Vec<(VertexId, DVec3)>,
}

impl Level for Skin {
    fn sign(&self, p: DVec3, tiny: f64) -> i8 {
        if self.tree.nearest(p, tiny).is_some() {
            return 0;
        }
        let out = p.cmplt(self.low).any() || p.cmpgt(self.high).any();
        if !out && self.tree.winding(p) > 0.5 {
            1
        } else {
            -1
        }
    }
}

impl Skin {
    /// Of triangles with their faces; those without an area are left out.
    /// `None` when nothing is left or a corner
    /// is nowhere.
    pub fn new(triangles: Vec<Triangle>, faces: Vec<u32>) -> Option<Skin> {
        let whole = |t: &Triangle| area_normal(t).length_squared() > 0.0;
        let (triangles, faces): (Vec<Triangle>, Vec<u32>) = (triangles.into_iter().zip(faces))
            .filter(|(t, _)| whole(t))
            .unzip();
        let first = triangles.first()?[0];
        if triangles.iter().flatten().any(|p| !p.is_finite()) {
            return None;
        }
        let (mut low, mut high) = (first, first);
        for p in triangles.iter().flatten() {
            low = low.min(*p);
            high = high.max(*p);
        }
        let middle = (low + high) / 2.0;
        let part = |t: &Triangle| (t[0] - middle).dot(area_normal(t)) / 3.0;
        let volume = triangles.iter().map(part).sum();
        Some(Skin {
            tree: Tree::new(triangles.clone()),
            triangles,
            faces,
            low,
            high,
            volume,
            creases: Vec::new(),
            corners: Vec::new(),
        })
    }

    /// Adds the sharp edges of `solid`, and those of `asked` whether sharp or not,
    /// followed in steps of `step`.
    pub fn with_edges(mut self, solid: &Solid, asked: &[EdgeId], step: f64) -> Skin {
        let mut sides: Vec<Vec<FaceId>> = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for c in face.loops.iter().flatten() {
                sides[c.edge].push(f);
            }
        }
        let own = self.by_face();
        for (edge, e) in solid.edges.iter().enumerate() {
            let [a, b] = sides[edge][..] else { continue };
            if e.seam || a == b {
                continue;
            }
            let at = |i: usize, n: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / n as f64);
            let long: f64 = (0..32).map(|i| at(i, 32).distance(at(i + 1, 32))).sum();
            if !long.is_finite() {
                continue;
            }
            let n = ((long / step).ceil() as usize).clamp(8, 4096);
            let line: Vec<DVec3> = (0..=n).map(|i| at(i, n)).collect();
            let sharp = |i: usize| self.is_sharp(line[i], [a, b], &own);
            if !asked.contains(&edge) && ![n / 4, n / 2, 3 * n / 4].into_iter().any(sharp) {
                continue;
            }
            self.creases.push(Crease {
                edge,
                faces: [a, b],
                ends: [e.start, e.end],
                line,
            });
        }
        let mut ends: Vec<VertexId> = self.creases.iter().flat_map(|c| c.ends).collect();
        ends.sort_unstable();
        ends.dedup();
        self.corners = ends.into_iter().map(|v| (v, solid.vertices[v])).collect();
        self
    }

    /// The triangles of each face.
    fn by_face(&self) -> HashMap<u32, Vec<u32>> {
        let mut out: HashMap<u32, Vec<u32>> = HashMap::default();
        for (t, f) in self.faces.iter().enumerate() {
            out.entry(*f).or_default().push(t as u32);
        }
        out
    }

    /// Do the triangles of the two faces nearest to `at` turn from each other
    /// by a sharp edge?
    fn is_sharp(&self, at: DVec3, faces: [FaceId; 2], of: &HashMap<u32, Vec<u32>>) -> bool {
        let normal = |f: FaceId| {
            let own = of.get(&(f as u32))?.iter();
            let own = own.map(|t| &self.triangles[*t as usize]);
            let away = |t: &Triangle| nearest(t, at).distance_squared(at);
            let near = own.min_by(|a, b| away(a).total_cmp(&away(b)))?;
            area_normal(near).try_normalize()
        };
        match faces.map(normal) {
            [Some(a), Some(b)] => a.dot(b) < SHARP.to_radians().cos(),
            _ => false,
        }
    }

    /// The nearest place on the triangles.
    pub fn nearest(&self, p: DVec3) -> Nearest {
        let found = self.tree.nearest(p, f64::INFINITY);
        found.expect("a skin has triangles")
    }

    /// The face a piece of a mesh with these corners stands for: the nearest one that
    /// looks the same way, else the nearest.
    pub fn face_of(&self, t: &Triangle) -> u32 {
        let normal = area_normal(t).normalize_or_zero();
        let middle = (t[0] + t[1] + t[2]) / 3.0;
        let here = self.nearest(middle);
        let fits = |n: &Nearest| n.normal.dot(normal);
        if fits(&here) > std::f64::consts::FRAC_1_SQRT_2 {
            return self.faces[here.triangle];
        }
        let others = t.iter().map(|p| self.nearest((*p + middle) / 2.0));
        let best = others.fold(here, |a, b| if fits(&b) > fits(&a) { b } else { a });
        self.faces[best.triangle]
    }
}
