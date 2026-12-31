// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boundary representation of a body (docs/design/kernel.md §2): a solid,
//! or an open body (sheet, wire, point; docs/design/open-bodies.md).
//!
//! ```text
//! Solid ── lumps ──► Lump ── shells[0] = outer, shells[1..] = voids ──► Shell
//!   │                                                                    │ faces
//!   │                                                                    ▼
//!   ├── faces ──► Face { surface, reversed, loops: [outer, holes...] }
//!   │                                   │ each loop: Vec<CoEdge>
//!   │                                   ▼
//!   ├── edges ──► Edge { curve, t0..t1, start, end, seam } ◄── CoEdge { edge, reversed }
//!   │                    │
//!   └── vertices ◄───────┘ (points)
//! ```
//!
//! Conventions (checked by [`crate::check::check_solid`]):
//! - An edge runs along its curve from `t0` (vertex `start`) to `t1` (vertex
//!   `end`), `t0 < t1`. A closed edge (full circle) has `start == end`.
//! - A face's outward normal (out of the material) is the surface normal, or
//!   its opposite when `reversed`.
//! - Loops: seen from outside (the outward normal towards the viewer), the
//!   material of the face is on the left of every co-edge. So the outer loop
//!   (the first) runs counter-clockwise and holes clockwise, and each edge of
//!   a closed shell is used exactly twice, once in each direction.
//! - A face on a periodic surface that wraps around has a **seam** edge used
//!   twice by that face; a face that reaches a pole (sphere pole, cone apex)
//!   has a vertex there. Every loop is then a closed polygon in the unwrapped
//!   parameter plane ([`crate::uv`]).
//!
//! **Body kinds.** One struct holds every kind of body; the kind is derived
//! from what it holds ([`Solid::kind`], [`BodyKind`]): lumps make a solid,
//! shells without lumps a sheet (open or closed shells, no volume), edges
//! without faces a wire, vertices alone a point body. A sheet keeps the
//! conventions above except that an edge on its boundary (a **free edge**,
//! [`Solid::free_edges`]) is used once; sheets are checked by
//! [`crate::check::check_sheet`], wires and points by
//! [`crate::check::check_wire`] and [`crate::check::check_point`].

use crate::geom::Plane;
use crate::tol;
use glam::{DVec2, DVec3};

pub use crate::curve::Curve;
pub use crate::surface::Surface;

pub type VertexId = usize;
pub type EdgeId = usize;
pub type FaceId = usize;
pub type ShellId = usize;
pub type LumpId = usize;

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub curve: Curve,
    /// Parameter range on `curve`, `t0 < t1`; the edge runs from `t0` to `t1`.
    pub t0: f64,
    pub t1: f64,
    pub start: VertexId,
    pub end: VertexId,
    /// A seam closes a periodic surface on itself: both its uses belong to the
    /// same face. It is not a visible edge.
    pub seam: bool,
    /// How far the edge may lie off its faces and its vertices (mm), when the
    /// faces do not meet exactly: an import whose file promises no more
    /// (docs/design/kernel.md §4). 0 for every edge the kernel makes; a piece
    /// or a copy of an edge keeps it.
    pub gap: f64,
}

impl Edge {
    pub fn eval(&self, t: f64) -> DVec3 {
        self.curve.eval(t)
    }

    /// Within which distance the edge lies on its faces and its vertices.
    pub fn reach(&self) -> f64 {
        self.gap.max(tol::LINEAR)
    }

    /// Whether `p`, a point of the edge, says nothing beside the vertex at `v`
    /// where the edge ends: an edge with a gap ends beside its vertex, and what
    /// it does there is lost in the gap. A polygon through such a point would
    /// turn back on itself or step over the next edge.
    pub(crate) fn lost_at(&self, v: DVec3, p: DVec3) -> bool {
        self.gap > 0.0 && p.distance(v) <= 2.0 * self.gap
    }

    /// Closed edges start and end at the same vertex (a full circle).
    pub fn is_closed(&self) -> bool {
        self.start == self.end
    }
}

/// An edge as used by one face loop, possibly against its own direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoEdge {
    pub edge: EdgeId,
    pub reversed: bool,
}

impl CoEdge {
    pub fn fwd(edge: EdgeId) -> CoEdge {
        CoEdge {
            edge,
            reversed: false,
        }
    }

    pub fn rev(edge: EdgeId) -> CoEdge {
        CoEdge {
            edge,
            reversed: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub surface: Surface,
    /// The outward normal is the opposite of the surface normal.
    pub reversed: bool,
    /// Boundary loops; the first one is the outer boundary.
    pub loops: Vec<Vec<CoEdge>>,
}

impl Face {
    /// Turns the face over: its outward normal (the side it faces) becomes
    /// the other side. The surface stays; `reversed` toggles and every loop
    /// runs the other way (first co-edge kept first), so the material is
    /// still on the left of every co-edge.
    pub fn invert(&mut self) {
        self.reversed = !self.reversed;
        for l in &mut self.loops {
            *l = reversed_loop(l);
        }
    }

    /// The face's plane, oriented so its normal points out of the material
    /// (for a reversed face, the surface plane with `x` and `y` swapped).
    pub fn plane(&self) -> Option<Plane> {
        match self.surface {
            Surface::Plane(p) if self.reversed => Some(Plane {
                origin: p.origin,
                x: p.y,
                y: p.x,
            }),
            Surface::Plane(p) => Some(p),
            _ => None,
        }
    }

    /// Unit normal pointing out of the material at parameters `uv`.
    pub fn normal(&self, uv: DVec2) -> DVec3 {
        let n = self.surface.normal(uv);
        if self.reversed {
            -n
        } else {
            n
        }
    }
}

/// A connected set of faces. In a solid it is closed and bounds a region; in
/// a sheet it may be open (its boundary is made of free edges) or closed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shell {
    pub faces: Vec<FaceId>,
}

/// One connected piece of material: an outer shell and void shells inside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lump {
    /// `shells[0]` is the outer boundary (normals out of the material, positive
    /// volume); the others bound voids (negative volume).
    pub shells: Vec<ShellId>,
}

/// What a body is, derived from what it holds ([`Solid::kind`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyKind {
    /// Lumps of material bounded by closed shells.
    Solid,
    /// Shells of faces without lumps: no material, no volume. A shell may be
    /// open (free edges on its boundary) or closed (a sphere's skin).
    Sheet,
    /// Edges without faces, connected or not.
    Wire,
    /// Vertices alone.
    Point,
}

impl BodyKind {
    pub fn name(self) -> &'static str {
        match self {
            BodyKind::Solid => "solid",
            BodyKind::Sheet => "sheet",
            BodyKind::Wire => "wire",
            BodyKind::Point => "point",
        }
    }
}

/// A body of any kind ([`BodyKind`]); the struct is named after the kind
/// every operation before the surfaces produced.
pub type Body = Solid;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Solid {
    pub vertices: Vec<DVec3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    pub shells: Vec<Shell>,
    pub lumps: Vec<Lump>,
}

/// The loop run the other way round, keeping the first edge first.
pub fn reversed_loop(l: &[CoEdge]) -> Vec<CoEdge> {
    let flip = |ce: &CoEdge| CoEdge {
        edge: ce.edge,
        reversed: !ce.reversed,
    };
    let Some((first, rest)) = l.split_first() else {
        return Vec::new();
    };
    std::iter::once(flip(first))
        .chain(rest.iter().rev().map(flip))
        .collect()
}

impl Solid {
    /// The kind of body, from what it holds: lumps make a solid, faces or
    /// shells without lumps a sheet, edges without faces a wire, vertices
    /// alone a point body. `None` for an empty body. The kind says what the
    /// body claims to be; the checkers ([`crate::check::check_body`]) say
    /// whether it is a valid one.
    pub fn kind(&self) -> Option<BodyKind> {
        if !self.lumps.is_empty() {
            Some(BodyKind::Solid)
        } else if !self.shells.is_empty() || !self.faces.is_empty() {
            Some(BodyKind::Sheet)
        } else if !self.edges.is_empty() {
            Some(BodyKind::Wire)
        } else if !self.vertices.is_empty() {
            Some(BodyKind::Point)
        } else {
            None
        }
    }

    /// Number of face uses of every edge (a seam counts twice).
    pub fn edge_use_counts(&self) -> Vec<usize> {
        let mut n = vec![0; self.edges.len()];
        for ce in self.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            if let Some(c) = n.get_mut(ce.edge) {
                *c += 1;
            }
        }
        n
    }

    /// The free edges: edges used by exactly one face, the boundary of a
    /// sheet. Empty for a solid and for a closed sheet; a wire body's edges
    /// are not free edges (no face uses them).
    pub fn free_edges(&self) -> Vec<EdgeId> {
        self.edge_use_counts()
            .iter()
            .enumerate()
            .filter(|(_, &n)| n == 1)
            .map(|(e, _)| e)
            .collect()
    }

    /// The boundary of the solid as a closed sheet: the same vertices,
    /// edges, faces and shells, without lumps (no material inside).
    pub fn into_sheet(mut self) -> Solid {
        self.lumps.clear();
        self
    }

    /// Turns every face over ([`Face::invert`]): the Invert Orientation of a
    /// sheet. Indices stay. A sheet that passes `check_sheet` still does; a
    /// solid inverted this way is inside out and fails `check_solid`.
    pub fn invert_faces(&mut self) {
        self.faces.iter_mut().for_each(Face::invert);
    }

    /// Runs a wire the other way (the Invert Orientation of a curve): every
    /// edge reversed ([`Curve::reversed_over`], its vertices swapped) and
    /// the edges in the opposite order, so the wire's first edge is the
    /// old last one. Returns the old index of each new edge.
    pub fn invert_wire(&mut self) -> Vec<EdgeId> {
        let n = self.edges.len();
        let old = std::mem::take(&mut self.edges);
        self.edges = old
            .into_iter()
            .rev()
            .map(|e| {
                let (curve, [t0, t1]) = e.curve.reversed_over([e.t0, e.t1]);
                Edge {
                    curve,
                    t0,
                    t1,
                    start: e.end,
                    end: e.start,
                    seam: e.seam,
                    gap: e.gap,
                }
            })
            .collect();
        (0..n).rev().collect()
    }

    /// The accuracy the body holds together to: its widest gap, at least the
    /// modelling tolerance.
    pub fn accuracy(&self) -> f64 {
        (self.edges.iter())
            .map(Edge::reach)
            .fold(tol::LINEAR, f64::max)
    }

    pub fn add_vertex(&mut self, p: DVec3) -> VertexId {
        self.vertices.push(p);
        self.vertices.len() - 1
    }

    /// Adds the edge running along `curve` over `[t0, t1]` from `start` to `end`.
    pub fn add_edge(
        &mut self,
        curve: Curve,
        [t0, t1]: [f64; 2],
        start: VertexId,
        end: VertexId,
        seam: bool,
    ) -> EdgeId {
        self.edges.push(Edge {
            curve,
            t0,
            t1,
            start,
            end,
            seam,
            gap: 0.0,
        });
        self.edges.len() - 1
    }

    pub fn add_face(
        &mut self,
        surface: Surface,
        reversed: bool,
        loops: Vec<Vec<CoEdge>>,
    ) -> FaceId {
        self.faces.push(Face {
            surface,
            reversed,
            loops,
        });
        self.faces.len() - 1
    }

    /// Adds a lump bounded by one new shell made of `faces`.
    pub fn add_lump(&mut self, faces: Vec<FaceId>) -> LumpId {
        self.shells.push(Shell { faces });
        self.lumps.push(Lump {
            shells: vec![self.shells.len() - 1],
        });
        self.lumps.len() - 1
    }

    /// Adds a void shell made of `faces` to `lump`.
    pub fn add_void(&mut self, lump: LumpId, faces: Vec<FaceId>) -> ShellId {
        self.shells.push(Shell { faces });
        let id = self.shells.len() - 1;
        self.lumps[lump].shells.push(id);
        id
    }

    /// Start vertex of a co-edge, in loop direction.
    pub fn coedge_start(&self, ce: CoEdge) -> VertexId {
        let e = &self.edges[ce.edge];
        if ce.reversed {
            e.end
        } else {
            e.start
        }
    }

    /// End vertex of a co-edge, in loop direction.
    pub fn coedge_end(&self, ce: CoEdge) -> VertexId {
        let e = &self.edges[ce.edge];
        if ce.reversed {
            e.start
        } else {
            e.end
        }
    }

    /// Euler–Poincaré characteristic `V - E + F - (L - F)` of the whole solid.
    /// It equals `2 * (shells - genus)`: 2 for a block, 0 for a block with one
    /// through hole.
    pub fn euler(&self) -> i64 {
        let loops: usize = self.faces.iter().map(|f| f.loops.len()).sum();
        let (v, e, f) = (
            self.vertices.len() as i64,
            self.edges.len() as i64,
            self.faces.len() as i64,
        );
        v - e + f - (loops as i64 - f)
    }

    /// Euler–Poincaré characteristic of one shell, `2 - 2 * genus`.
    pub fn shell_euler(&self, shell: ShellId) -> i64 {
        let mut edges: Vec<EdgeId> = Vec::new();
        let mut loops = 0;
        let faces = &self.shells[shell].faces;
        for &f in faces {
            loops += self.faces[f].loops.len();
            edges.extend(self.faces[f].loops.iter().flatten().map(|ce| ce.edge));
        }
        edges.sort_unstable();
        edges.dedup();
        let mut vertices: Vec<VertexId> = edges
            .iter()
            .flat_map(|&e| [self.edges[e].start, self.edges[e].end])
            .collect();
        vertices.sort_unstable();
        vertices.dedup();
        let f = faces.len() as i64;
        vertices.len() as i64 - edges.len() as i64 + f - (loops as i64 - f)
    }

    /// Faces whose boundary uses edge `e` (a seam edge lists its face twice).
    pub fn edge_faces(&self, e: EdgeId) -> Vec<FaceId> {
        let mut faces = Vec::new();
        for (f, face) in self.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                if ce.edge == e {
                    faces.push(f);
                }
            }
        }
        faces
    }

    /// Faces that touch vertex `v`, each listed once.
    pub fn vertex_faces(&self, v: VertexId) -> Vec<FaceId> {
        let mut faces = Vec::new();
        for (f, face) in self.faces.iter().enumerate() {
            let touches = face.loops.iter().flatten().any(|ce| {
                let edge = &self.edges[ce.edge];
                edge.start == v || edge.end == v
            });
            if touches {
                faces.push(f);
            }
        }
        faces
    }

    /// Every edge of a closed solid is used exactly twice, once in each direction.
    pub fn is_closed(&self) -> bool {
        let mut uses = vec![[0u32; 2]; self.edges.len()];
        for ce in self.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            uses[ce.edge][ce.reversed as usize] += 1;
        }
        uses.iter().all(|u| *u == [1, 1])
    }

    /// The solids side by side as one solid: their vertices, edges, faces,
    /// shells and lumps in order, the indices of part `k` shifted by the
    /// sizes of the parts before it (face `i` of part `k` is face
    /// `i + parts[..k].faces.len()`). Meant for parts that neither touch nor
    /// overlap (several tools applied by one boolean); that is not checked
    /// here, the caller makes sure of it.
    pub fn side_by_side(parts: &[&Solid]) -> Solid {
        let mut out = Solid::default();
        for part in parts {
            let (v0, e0, f0, s0) = (
                out.vertices.len(),
                out.edges.len(),
                out.faces.len(),
                out.shells.len(),
            );
            out.vertices.extend_from_slice(&part.vertices);
            out.edges.extend(part.edges.iter().map(|e| Edge {
                start: e.start + v0,
                end: e.end + v0,
                ..e.clone()
            }));
            out.faces.extend(part.faces.iter().map(|f| {
                Face {
                    surface: f.surface.clone(),
                    reversed: f.reversed,
                    loops: f
                        .loops
                        .iter()
                        .map(|lp| {
                            lp.iter()
                                .map(|ce| CoEdge {
                                    edge: ce.edge + e0,
                                    reversed: ce.reversed,
                                })
                                .collect()
                        })
                        .collect(),
                }
            }));
            out.shells.extend(part.shells.iter().map(|s| Shell {
                faces: s.faces.iter().map(|f| f + f0).collect(),
            }));
            out.lumps.extend(part.lumps.iter().map(|l| Lump {
                shells: l.shells.iter().map(|s| s + s0).collect(),
            }));
        }
        out
    }
}
