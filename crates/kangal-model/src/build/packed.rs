// SPDX-License-Identifier: AGPL-3.0-or-later
//! A display mesh in a quarter of the room: every point once, triangles and
//! lines by the numbers of their points, and no normals, which follow from the
//! corners. What comes back is the mesh to the last bit; one of which that
//! cannot be said is not packed.

use glam::DVec3;
use kangal_kernel::geom::{Mesh, Tri};

/// A mesh of fewer triangles is left as it is: there is little to save.
const LEAST: usize = 20_000;

/// No entry of the table.
const FREE: u32 = u32::MAX;

pub(super) struct Packed {
    /// The corners of the triangles, then the ends of lines that are none.
    points: Vec<DVec3>,
    /// How many of them are corners.
    corners: usize,
    tris: Vec<[u32; 3]>,
    /// The face of every run of triangles, and where the run ends.
    runs: Vec<(u32, u32)>,
    lines: Vec<[u32; 2]>,
    line_of: Vec<u32>,
}

/// The number of every point met so far, by its bits.
struct Numbers {
    points: Vec<DVec3>,
    /// Numbers of points, each at the first free place from where its bits
    /// lead. Always at least half empty.
    table: Vec<u32>,
}

fn bits(p: DVec3) -> [u64; 3] {
    p.to_array().map(f64::to_bits)
}

impl Numbers {
    fn new() -> Numbers {
        Numbers {
            points: Vec::new(),
            table: vec![FREE; 1 << 12],
        }
    }

    /// Where the table has `p`, or would have it.
    fn place(&self, p: DVec3) -> usize {
        let mixed = bits(p).into_iter().fold(0u64, |h, b| {
            let h = (h ^ b).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            h ^ (h >> 32)
        });
        let last = self.table.len() - 1;
        let mut at = mixed as usize & last;
        while self.table[at] != FREE && bits(self.points[self.table[at] as usize]) != bits(p) {
            at = (at + 1) & last;
        }
        at
    }

    fn of(&mut self, p: DVec3) -> u32 {
        let at = self.place(p);
        if self.table[at] != FREE {
            return self.table[at];
        }
        let number = self.points.len() as u32;
        self.points.push(p);
        self.table[at] = number;
        if 2 * self.points.len() > self.table.len() {
            self.table = vec![FREE; 2 * self.table.len()];
            for k in 0..self.points.len() {
                let at = self.place(self.points[k]);
                self.table[at] = k as u32;
            }
        }
        number
    }
}

fn normal([a, b, c]: [DVec3; 3]) -> DVec3 {
    (b - a).cross(c - a).normalize_or_zero()
}

impl Packed {
    /// `None`: the mesh is small, or would not come back as it is.
    pub(super) fn new(mesh: &Mesh) -> Option<Packed> {
        let tris = &mesh.tris;
        let ends = 3 * tris.len() + 2 * mesh.edges.len();
        let fits = tris.len() >= LEAST && ends < FREE as usize;
        if !fits || !mesh.exact.is_empty() || mesh.edge_of.len() != mesh.edges.len() {
            return None;
        }
        if tris.iter().any(|t| normal(t.p) != t.normal) {
            return None;
        }
        let mut numbers = Numbers::new();
        let mut runs: Vec<(u32, u32)> = Vec::new();
        let mut own = Vec::with_capacity(tris.len());
        for (k, t) in tris.iter().enumerate() {
            own.push(t.p.map(|p| numbers.of(p)));
            let end = k as u32 + 1;
            match runs.last_mut() {
                Some((face, to)) if *face == t.face => *to = end,
                _ => runs.push((t.face, end)),
            }
        }
        let corners = numbers.points.len();
        let lines = mesh.edges.iter().map(|e| e.map(|p| numbers.of(p)));
        let lines = lines.collect();
        numbers.points.shrink_to_fit();
        runs.shrink_to_fit();
        Some(Packed {
            points: numbers.points,
            corners,
            tris: own,
            runs,
            lines,
            line_of: mesh.edge_of.clone(),
        })
    }

    pub(super) fn count(&self) -> usize {
        self.tris.len()
    }

    /// Every corner of a triangle, once.
    pub(super) fn points(&self) -> &[DVec3] {
        &self.points[..self.corners]
    }

    pub(super) fn corners(&self, i: usize) -> [DVec3; 3] {
        self.tris[i].map(|k| self.points[k as usize])
    }

    pub(super) fn tri(&self, i: usize) -> Tri {
        let p = self.corners(i);
        let run = self.runs.partition_point(|r| r.1 as usize <= i);
        Tri {
            p,
            normal: normal(p),
            face: self.runs[run].0,
        }
    }

    pub(super) fn edge_count(&self) -> usize {
        self.lines.len()
    }

    pub(super) fn edge(&self, i: usize) -> ([DVec3; 2], u32) {
        let ends = self.lines[i].map(|k| self.points[k as usize]);
        (ends, self.line_of[i])
    }

    /// The mesh it was made of.
    pub(super) fn mesh(&self) -> Mesh {
        let mut tris = Vec::with_capacity(self.count());
        for &(face, end) in &self.runs {
            tris.extend((tris.len()..end as usize).map(|i| {
                let p = self.corners(i);
                Tri {
                    p,
                    normal: normal(p),
                    face,
                }
            }));
        }
        Mesh {
            tris,
            edges: (0..self.lines.len()).map(|i| self.edge(i).0).collect(),
            edge_of: self.line_of.clone(),
            exact: Vec::new(),
        }
    }
}
