// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh body: indexed triangles over shared vertices, and what can be
//! said about its topology (docs/design/implicit-core.md §11).

use glam::DVec3;

/// Triangles over shared vertices, counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshBody {
    pub positions: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

/// The topology of a mesh: how far it is from a closed 2-manifold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Topology {
    pub vertices: usize,
    pub triangles: usize,
    /// Edges used by one triangle only (holes).
    pub boundary_edges: usize,
    /// Edges used as often one way as the other, but by more than two
    /// triangles (sheets meeting along an edge).
    pub non_manifold_edges: usize,
    /// Edges used more often in one direction than in the other (an
    /// inconsistent orientation or a hole).
    pub misoriented_edges: usize,
    /// Vertices whose triangles form more than one fan (pieces touching at
    /// a point).
    pub non_manifold_vertices: usize,
    /// Triangles repeating a vertex or with an index out of range.
    pub degenerate: usize,
}

/// What keeps it from being closed, in words.
impl std::fmt::Display for Topology {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let faults: Vec<String> = [
            (self.boundary_edges, "open edges"),
            (
                self.non_manifold_edges,
                "edges with more than two triangles",
            ),
            (
                self.misoriented_edges,
                "edges with triangles turned against each other",
            ),
            (self.non_manifold_vertices, "points where pieces only touch"),
            (self.degenerate, "triangles without an area"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
        match faults.is_empty() {
            true => write!(f, "closed, {} triangles", self.triangles),
            false => f.write_str(&faults.join(", ")),
        }
    }
}

impl Topology {
    /// Closed and consistently oriented: every edge is used as often one
    /// way as the other, and no triangle is degenerate. Such a mesh bounds
    /// a volume (it is what an STL printer needs).
    pub fn is_watertight(&self) -> bool {
        self.triangles > 0
            && self.boundary_edges == 0
            && self.misoriented_edges == 0
            && self.degenerate == 0
    }

    /// Watertight, and every edge has exactly two triangles and every
    /// vertex one fan: a closed 2-manifold (what 3MF and the mesh booleans
    /// ask for).
    pub fn is_manifold(&self) -> bool {
        self.is_watertight() && self.non_manifold_edges == 0 && self.non_manifold_vertices == 0
    }
}

/// Union-find over the corners of the triangles.
pub(crate) struct Sets(Vec<u32>);

impl Sets {
    pub(crate) fn new(n: usize) -> Sets {
        Sets((0..n as u32).collect())
    }

    pub(crate) fn find(&mut self, mut x: u32) -> u32 {
        while self.0[x as usize] != x {
            let p = self.0[x as usize];
            self.0[x as usize] = self.0[p as usize];
            x = p;
        }
        x
    }

    pub(crate) fn union(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b) as usize] = a.min(b);
        }
    }
}

/// The triangles round every edge of a mesh ([`MeshBody::edge_uses`]).
pub(crate) struct EdgeUses {
    tris: Vec<u32>,
    /// Per edge, by key: the key and where its forward uses start, its
    /// backward uses start and both end in `tris`.
    groups: Vec<((u32, u32), u32, u32, u32)>,
}

impl EdgeUses {
    /// Every edge, by key: the triangles along the key and against it.
    pub(crate) fn iter(&self) -> impl Iterator<Item = ((u32, u32), &[u32], &[u32])> + '_ {
        self.groups.iter().map(|&(key, a, b, c)| {
            (
                key,
                &self.tris[a as usize..b as usize],
                &self.tris[b as usize..c as usize],
            )
        })
    }
}

/// The key of an undirected edge.
pub(crate) fn edge_key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

impl MeshBody {
    /// The corners of triangle `t`, when its indices are in range.
    pub fn corners(&self, t: &[u32; 3]) -> Option<[DVec3; 3]> {
        Some([
            *self.positions.get(t[0] as usize)?,
            *self.positions.get(t[1] as usize)?,
            *self.positions.get(t[2] as usize)?,
        ])
    }

    /// Enclosed volume (divergence theorem); positive for an outward
    /// watertight mesh, meaningless for an open one.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|t| self.corners(t))
            .map(|[a, b, c]| a.dot(b.cross(c)))
            .sum::<f64>()
            / 6.0
    }

    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|t| self.corners(t))
            .map(|[a, b, c]| (b - a).cross(c - a).length() * 0.5)
            .sum()
    }

    /// The box around the vertices the triangles use.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut out: Option<(DVec3, DVec3)> = None;
        for t in &self.triangles {
            for p in self.corners(t).into_iter().flatten() {
                out = Some(match out {
                    None => (p, p),
                    Some((lo, hi)) => (lo.min(p), hi.max(p)),
                });
            }
        }
        out
    }

    /// Edge uses: for each undirected edge, the triangles using it along
    /// the key's direction and against it (sorted by key: the edges are put
    /// by their lower vertex first, and only the few of one vertex are
    /// sorted).
    pub(crate) fn edge_uses(&self) -> EdgeUses {
        let (first, mut entries) = self.by_vertex(|t, k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // `false` (along the key) sorts first.
            (a.min(b), (a.max(b), a > b))
        });
        let mut uses = EdgeUses {
            tris: Vec::new(),
            groups: Vec::with_capacity(entries.len() / 2),
        };
        for (v, w) in first.windows(2).enumerate() {
            let (lo, hi) = (w[0] as usize, w[1] as usize);
            entries[lo..hi].sort_unstable();
            let mut i = lo;
            while i < hi {
                let far = entries[i].0 .0;
                let mut j = i;
                while j < hi && entries[j].0 == (far, false) {
                    j += 1;
                }
                let mut k = j;
                while k < hi && entries[k].0 .0 == far {
                    k += 1;
                }
                uses.groups
                    .push(((v as u32, far), i as u32, j as u32, k as u32));
                i = k;
            }
        }
        uses.tris = entries.iter().map(|e| e.1 / 3).collect();
        uses
    }

    /// The corners of the triangles (not the degenerate ones) put by
    /// vertex: `of` gives the vertex a corner goes to and what is kept with
    /// it. Returns where every vertex's entries start (one more at the
    /// end) and the entries, those of a vertex in the order of the corners.
    fn by_vertex<T: Copy + Default>(
        &self,
        of: impl Fn(&[u32; 3], usize) -> (u32, T),
    ) -> (Vec<u32>, Vec<(T, u32)>) {
        let kept = || {
            self.triangles
                .iter()
                .enumerate()
                .filter(|(_, t)| !self.is_degenerate(t))
                .flat_map(|(ti, t)| (0..3).map(move |k| (ti as u32 * 3 + k as u32, t, k)))
        };
        let mut first = vec![0u32; self.positions.len() + 1];
        for (_, t, k) in kept() {
            first[of(t, k).0 as usize + 1] += 1;
        }
        for v in 1..first.len() {
            first[v] += first[v - 1];
        }
        let mut next = first.clone();
        let mut out = vec![(T::default(), 0); first.last().map_or(0, |&n| n as usize)];
        for (corner, t, k) in kept() {
            let (v, x) = of(t, k);
            let at = &mut next[v as usize];
            out[*at as usize] = (x, corner);
            *at += 1;
        }
        (first, out)
    }

    pub(crate) fn is_degenerate(&self, t: &[u32; 3]) -> bool {
        let n = self.positions.len() as u32;
        t[0] == t[1] || t[1] == t[2] || t[2] == t[0] || t.iter().any(|&i| i >= n)
    }

    /// The corner of triangle `t` at vertex `v` (an index into the corner
    /// list, 3 per triangle).
    pub(crate) fn corner_of(&self, t: u32, v: u32) -> u32 {
        let tri = self.triangles[t as usize];
        let k = tri.iter().position(|&x| x == v).unwrap_or(0);
        t * 3 + k as u32
    }

    /// Joins the corners of two triangles that share the edge `(a, b)`
    /// into the same fans at `a` and at `b`.
    pub(crate) fn join(&self, sets: &mut Sets, t1: u32, t2: u32, (a, b): (u32, u32)) {
        sets.union(self.corner_of(t1, a), self.corner_of(t2, a));
        sets.union(self.corner_of(t1, b), self.corner_of(t2, b));
    }

    /// The topology of the mesh (see [`Topology`]).
    pub fn topology(&self) -> Topology {
        let mut top = Topology {
            vertices: self.positions.len(),
            triangles: self.triangles.len(),
            ..Topology::default()
        };
        top.degenerate = self
            .triangles
            .iter()
            .filter(|t| self.is_degenerate(t))
            .count();
        let uses = self.edge_uses();
        let mut sets = Sets::new(self.triangles.len() * 3);
        for (edge, fwd, bwd) in uses.iter() {
            let n = fwd.len() + bwd.len();
            if n == 1 {
                top.boundary_edges += 1;
            } else if fwd.len() != bwd.len() {
                top.misoriented_edges += 1;
            } else if n > 2 {
                top.non_manifold_edges += 1;
            } else {
                self.join(&mut sets, fwd[0], bwd[0], edge);
            }
        }
        let fans = self.fans(&mut sets);
        top.non_manifold_vertices = fans
            .windows(2)
            .filter(|w| w[0].0 == w[1].0)
            .map(|w| w[0].0)
            .fold((0, None), |(n, last), v| {
                if last == Some(v) {
                    (n, last)
                } else {
                    (n + 1, Some(v))
                }
            })
            .0;
        top
    }

    /// The fans of the vertices used: `(vertex, root of its corner set)`,
    /// once each, sorted (a vertex's first fan comes first).
    pub(crate) fn fans(&self, sets: &mut Sets) -> Vec<(u32, u32)> {
        let (first, corners) = self.by_vertex(|t, k| (t[k], ()));
        let mut fans: Vec<(u32, u32)> = Vec::with_capacity(self.positions.len());
        for (v, w) in first.windows(2).enumerate() {
            let from = fans.len();
            for &(_, corner) in &corners[w[0] as usize..w[1] as usize] {
                let fan = (v as u32, sets.find(corner));
                // A few at a vertex, and most often one.
                if !fans[from..].contains(&fan) {
                    fans.push(fan);
                }
            }
            fans[from..].sort_unstable();
        }
        fans
    }

    /// Binary STL (little-endian `f32`, facet normals from the triangles).
    pub fn to_stl(&self, title: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(84 + 50 * self.triangles.len());
        let mut header = [0u8; 80];
        let n = title.len().min(80);
        header[..n].copy_from_slice(&title.as_bytes()[..n]);
        out.extend_from_slice(&header);
        let tris: Vec<[DVec3; 3]> = self
            .triangles
            .iter()
            .filter_map(|t| self.corners(t))
            .collect();
        out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
        let put = |out: &mut Vec<u8>, v: DVec3| {
            for x in [v.x, v.y, v.z] {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        };
        for [a, b, c] in tris {
            put(&mut out, (b - a).cross(c - a).normalize_or_zero());
            put(&mut out, a);
            put(&mut out, b);
            put(&mut out, c);
            out.extend_from_slice(&[0, 0]);
        }
        out
    }
}

/// Two triangles folded back onto each other across their shared edge
/// ([`MeshBody::folds`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// The shared edge (vertex indices, lower first).
    pub edge: (u32, u32),
    pub triangles: [u32; 2],
    /// The cosine between the two triangles' normals (near -1: folded flat).
    pub cos: f64,
}

/// The cosine between two neighbours' normals below which they are folded
/// back onto each other (about 170°): no surface the mesher meets turns
/// that sharply across one edge, the knife edges of a texture included
/// (a wall meeting a skin at a grazing angle is a few degrees short of it
/// at most at a cell of twice the tolerance).
pub const FOLD_COS: f64 = -0.985;

/// The triangles round every vertex, in one array (vertex `v`'s are
/// `list[start[v]..start[v + 1]]`), triangle order kept.
pub(crate) struct Fans {
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Fans {
    pub(crate) fn new(mesh: &MeshBody) -> Fans {
        let n = mesh.positions.len();
        let mut start = vec![0u32; n + 1];
        for t in &mesh.triangles {
            for &v in t {
                if (v as usize) < n {
                    start[v as usize + 1] += 1;
                }
            }
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut list = vec![0u32; start[n] as usize];
        for (i, t) in mesh.triangles.iter().enumerate() {
            for &v in t {
                if (v as usize) < n {
                    list[fill[v as usize] as usize] = i as u32;
                    fill[v as usize] += 1;
                }
            }
        }
        Fans { start, list }
    }

    /// The triangles using vertex `v`.
    pub(crate) fn of(&self, v: u32) -> &[u32] {
        match (self.start.get(v as usize), self.start.get(v as usize + 1)) {
            (Some(&a), Some(&b)) => &self.list[a as usize..b as usize],
            _ => &[],
        }
    }
}

/// Whether triangle `x` runs along the edge `a → b`.
pub(crate) fn runs(x: [u32; 3], a: u32, b: u32) -> bool {
    (0..3).any(|k| x[k] == a && x[(k + 1) % 3] == b)
}

impl MeshBody {
    /// Every edge used by exactly two triangles (one each way) whose normals
    /// have a cosine under `min_cos`: the triangles fold back onto each
    /// other there (a fin or a crack of no volume). Degenerate and
    /// zero-area triangles are left out. Sorted by edge.
    pub fn folds(&self, min_cos: f64) -> Vec<Fold> {
        const CHUNK: usize = 1 << 15;
        let fans = Fans::new(self);
        let normal = |t: u32| {
            let tri = self.triangles[t as usize];
            if self.is_degenerate(&tri) {
                return None;
            }
            self.corners(&tri)
                .map(|[a, b, c]| (b - a).cross(c - a))
                .and_then(|n| n.try_normalize())
        };
        let n = self.triangles.len();
        let mut out: Vec<Fold> = kangal_implicit::par::map(
            n.div_ceil(CHUNK),
            || (),
            |_, k| {
                let mut found = Vec::new();
                for t in (k * CHUNK..((k + 1) * CHUNK).min(n)).map(|t| t as u32) {
                    let tri = self.triangles[t as usize];
                    let Some(nt) = normal(t) else { continue };
                    for e in 0..3 {
                        let (a, b) = (tri[e], tri[(e + 1) % 3]);
                        // Every edge once: from the triangle along its key.
                        if a > b {
                            continue;
                        }
                        let mut others = fans
                            .of(a)
                            .iter()
                            .copied()
                            .filter(|&o| o != t && self.triangles[o as usize].contains(&b));
                        let (Some(o), None) = (others.next(), others.next()) else {
                            continue;
                        };
                        if !runs(self.triangles[o as usize], b, a) {
                            continue;
                        }
                        let Some(no) = normal(o) else { continue };
                        let cos = nt.dot(no);
                        if cos < min_cos {
                            found.push(Fold {
                                edge: (a, b),
                                triangles: [t, o],
                                cos,
                            });
                        }
                    }
                }
                found
            },
        )
        .concat();
        out.sort_by_key(|f| f.edge);
        out
    }
}

impl From<kangal_implicit::Mesh> for MeshBody {
    fn from(m: kangal_implicit::Mesh) -> MeshBody {
        MeshBody {
            positions: m.positions,
            triangles: m.triangles,
        }
    }
}
