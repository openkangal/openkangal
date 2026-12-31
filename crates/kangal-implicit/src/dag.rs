// SPDX-License-Identifier: AGPL-3.0-or-later
//! The expression DAG (docs/design/implicit-core.md §3).
//!
//! Nodes live in an arena ([`Graph`]) and are immutable once made. Building
//! a node equal to an existing one returns the existing id (hash-consing),
//! so equal subtrees are shared and evaluated once. Children are always
//! made before their parents: a node's id is larger than its children's.
//!
//! Every node carries a [`DistanceKind`], propagated by the builders. Offset
//! and shell of a node that is only a field record a [`Warning`].

use crate::det;
use crate::error::BuildError;
use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use glam::{DQuat, DVec3};
use std::collections::HashMap;
use std::sync::Arc;

/// A node of a [`Graph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub(crate) u32);

impl NodeId {
    /// The position in the arena.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// The triply periodic minimal surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TpmsKind {
    /// `sin x cos y + sin y cos z + sin z cos x`.
    Gyroid,
    /// `cos x + cos y + cos z`.
    SchwarzP,
    /// `sin x sin y sin z + sin x cos y cos z + cos x sin y cos z + cos x cos y sin z`.
    Diamond,
    /// `2 (cos x cos y + cos y cos z + cos z cos x) − (cos 2x + cos 2y + cos 2z)`
    /// (Schoen I-WP: a body-centred network and the rest).
    Iwp,
    /// `3 (cos x + cos y + cos z) + 4 cos x cos y cos z`.
    Neovius,
    /// `4 cos x cos y cos z − (cos 2x cos 2y + cos 2y cos 2z + cos 2z cos 2x)`
    /// (Schoen F-RD).
    Frd,
}

impl TpmsKind {
    /// The largest wall, in cells, that comes out as thick as asked
    /// everywhere (docs/design/implicit-core.md, "Walls of wave patterns").
    /// Beyond it places far from the surface are measured too far, so a wall
    /// is thinner there.
    pub fn even_up_to(self) -> f64 {
        match self {
            TpmsKind::Gyroid | TpmsKind::Diamond => 0.25,
            TpmsKind::SchwarzP => 0.2,
            TpmsKind::Iwp => 0.15,
            TpmsKind::Neovius | TpmsKind::Frd => 0.05,
        }
    }

    pub(crate) fn op_name(self) -> &'static str {
        match self {
            TpmsKind::Gyroid => "gyroid@1",
            TpmsKind::SchwarzP => "schwarz_p@1",
            TpmsKind::Diamond => "diamond@1",
            TpmsKind::Iwp => "iwp@1",
            TpmsKind::Neovius => "neovius@1",
            TpmsKind::Frd => "frd@1",
        }
    }
}

/// Unit cells of beam lattices (docs/design/implicit-core.md §12). Every
/// cell has the full cubic mirror symmetry, so a point is folded into one
/// eighth of a cell (`[0, cell/2]³`) and only the struts there are
/// evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LatticeKind {
    /// Struts along the cube edges (simple cubic).
    Cubic,
    /// Struts from the cube corners to its centre (body-centred cubic).
    Bcc,
    /// Struts along the face diagonals (face-centred cubic).
    Fcc,
    /// The face diagonals and the octahedron between the face centres:
    /// every node joined to its 12 nearest neighbours (octet truss).
    Octet,
    /// The edges of the truncated octahedra that fill space (Kelvin cell).
    Kelvin,
}

impl LatticeKind {
    pub const ALL: [LatticeKind; 5] = [
        LatticeKind::Cubic,
        LatticeKind::Bcc,
        LatticeKind::Fcc,
        LatticeKind::Octet,
        LatticeKind::Kelvin,
    ];

    /// The name in JSON.
    pub fn name(self) -> &'static str {
        match self {
            LatticeKind::Cubic => "cubic",
            LatticeKind::Bcc => "bcc",
            LatticeKind::Fcc => "fcc",
            LatticeKind::Octet => "octet",
            LatticeKind::Kelvin => "kelvin",
        }
    }

    pub fn from_name(name: &str) -> Option<LatticeKind> {
        LatticeKind::ALL.into_iter().find(|k| k.name() == name)
    }
}

impl TpmsKind {
    pub const ALL: [TpmsKind; 6] = [
        TpmsKind::Gyroid,
        TpmsKind::SchwarzP,
        TpmsKind::Diamond,
        TpmsKind::Iwp,
        TpmsKind::Neovius,
        TpmsKind::Frd,
    ];

    /// The name in JSON (`tpms_graded@1`).
    pub fn name(self) -> &'static str {
        match self {
            TpmsKind::Gyroid => "gyroid",
            TpmsKind::SchwarzP => "schwarz_p",
            TpmsKind::Diamond => "diamond",
            TpmsKind::Iwp => "iwp",
            TpmsKind::Neovius => "neovius",
            TpmsKind::Frd => "frd",
        }
    }

    pub fn from_name(name: &str) -> Option<TpmsKind> {
        TpmsKind::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// How the cell of a [`Op::TpmsGraded`] changes: from `cells[0]` at
/// `origin` to `cells[1]` at `length` along the unit `dir`, constant
/// beyond. Equal cells: no grading (the direction is not used).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellGrading {
    pub cells: [f64; 2],
    pub origin: DVec3,
    pub dir: DVec3,
    pub length: f64,
}

impl CellGrading {
    /// The same cell everywhere.
    pub fn constant(cell: f64) -> CellGrading {
        CellGrading {
            cells: [cell, cell],
            origin: DVec3::ZERO,
            dir: DVec3::Z,
            length: 1.0,
        }
    }

    pub fn is_constant(&self) -> bool {
        self.cells[0] == self.cells[1]
    }
}

/// An operation with its parameters. Primitives are centred on the origin;
/// cylinder, cone and torus have their axis along z.
#[derive(Clone, Debug)]
pub enum Op {
    Sphere {
        radius: f64,
    },
    /// Axis-aligned box with half extents `half`.
    Box {
        half: DVec3,
    },
    /// A box with half extents `half` whose edges are rounded by `radius`.
    RoundedBox {
        half: DVec3,
        radius: f64,
    },
    /// Capped cylinder from `z = -half_height` to `half_height`.
    Cylinder {
        radius: f64,
        half_height: f64,
    },
    /// Capped cone: radius `r_bottom` at `z = -half_height`, `r_top` at
    /// `half_height`.
    Cone {
        r_bottom: f64,
        r_top: f64,
        half_height: f64,
    },
    Torus {
        major: f64,
        minor: f64,
    },
    /// The half space `normal · p ≤ offset` (`normal` is a unit vector).
    HalfSpace {
        normal: DVec3,
        offset: f64,
    },
    Union(NodeId, NodeId),
    Intersection(NodeId, NodeId),
    /// `a` minus `b`.
    Difference(NodeId, NodeId),
    SmoothUnion {
        a: NodeId,
        b: NodeId,
        radius: f64,
    },
    SmoothDifference {
        a: NodeId,
        b: NodeId,
        radius: f64,
    },
    /// Grows the solid by `distance` (shrinks when negative).
    Offset {
        a: NodeId,
        distance: f64,
    },
    /// The skin of thickness `thickness` inside the solid's boundary.
    Shell {
        a: NodeId,
        thickness: f64,
    },
    Translate {
        a: NodeId,
        by: DVec3,
    },
    /// Rotation by the unit quaternion `rotation`.
    Rotate {
        a: NodeId,
        rotation: DQuat,
    },
    /// Scale by positive factors along x, y and z.
    Scale {
        a: NodeId,
        factor: DVec3,
    },
    /// A TPMS sheet: the distance to the surface where the function of
    /// `2π p / cell` is zero, less half the thickness.
    Tpms {
        kind: TpmsKind,
        cell: f64,
        thickness: f64,
    },
    /// How far a place is from the surface of a TPMS, less than zero on one
    /// side of it.
    TpmsSide {
        kind: TpmsKind,
        cell: f64,
    },
    /// The linear map taking `from` to `to`.
    Remap {
        a: NodeId,
        from: [f64; 2],
        to: [f64; 2],
    },
    Clamp {
        a: NodeId,
        lo: f64,
        hi: f64,
    },
    /// Index into the graph's leaves.
    Leaf(u32),
    /// The signed distance along the unit `dir` from `origin`: a
    /// coordinate field (`(p - origin) · dir`).
    Axis {
        origin: DVec3,
        dir: DVec3,
    },
    /// A constant value.
    Constant(f64),
    /// `a + b`.
    Add(NodeId, NodeId),
    /// `a · b`.
    Mul(NodeId, NodeId),
    /// `a + (b − a) · clamp(t, 0, 1)`.
    Mix {
        a: NodeId,
        b: NodeId,
        t: NodeId,
    },
    /// The unsigned distance to the surface of `a`: `|a|`.
    Distance(NodeId),
    /// A shell whose thickness is a field: `|a + t/2| − t/2`.
    ShellField {
        a: NodeId,
        thickness: NodeId,
    },
    /// A TPMS sheet whose wall thickness is a field and whose cell may be
    /// graded along a direction (the phase is integrated, so the sheet
    /// stays continuous).
    TpmsGraded {
        kind: TpmsKind,
        grading: CellGrading,
        thickness: NodeId,
    },
    /// A beam lattice: struts of `radius` (a field) on the unit cell
    /// `kind` repeated with period `cell`, its nodes blended over `blend`
    /// (none when 0).
    Lattice {
        kind: LatticeKind,
        cell: f64,
        radius: NodeId,
        blend: f64,
    },
}

impl Op {
    /// The child nodes.
    pub fn children(&self) -> Vec<NodeId> {
        match *self {
            Op::Union(a, b) | Op::Intersection(a, b) | Op::Difference(a, b) => vec![a, b],
            Op::SmoothUnion { a, b, .. } | Op::SmoothDifference { a, b, .. } => vec![a, b],
            Op::Offset { a, .. }
            | Op::Shell { a, .. }
            | Op::Translate { a, .. }
            | Op::Rotate { a, .. }
            | Op::Scale { a, .. }
            | Op::Remap { a, .. }
            | Op::Clamp { a, .. } => vec![a],
            Op::Add(a, b) | Op::Mul(a, b) => vec![a, b],
            Op::Mix { a, b, t } => vec![a, b, t],
            Op::Distance(a) => vec![a],
            Op::ShellField { a, thickness } => vec![a, thickness],
            Op::TpmsGraded { thickness, .. } => vec![thickness],
            Op::Lattice { radius, .. } => vec![radius],
            _ => Vec::new(),
        }
    }

    /// Whether the op reads the point's coordinates itself (primitives,
    /// fields and leaves), not only its children's values.
    pub(crate) fn reads_point(&self) -> bool {
        match self {
            Op::TpmsGraded { .. } | Op::Lattice { .. } | Op::Axis { .. } => true,
            op => op.children().is_empty() && !matches!(op, Op::Constant(_)),
        }
    }

    /// Hash-consing key: a tag, the parameters' bits and the children.
    fn key(&self) -> Vec<u64> {
        let b = f64::to_bits;
        let v3 = |v: DVec3| [b(v.x), b(v.y), b(v.z)];
        let n = |id: NodeId| id.0 as u64;
        match *self {
            Op::Sphere { radius } => vec![0, b(radius)],
            Op::Box { half } => [vec![1], v3(half).to_vec()].concat(),
            Op::RoundedBox { half, radius } => {
                [vec![2], v3(half).to_vec(), vec![b(radius)]].concat()
            }
            Op::Cylinder {
                radius,
                half_height,
            } => vec![3, b(radius), b(half_height)],
            Op::Cone {
                r_bottom,
                r_top,
                half_height,
            } => vec![4, b(r_bottom), b(r_top), b(half_height)],
            Op::Torus { major, minor } => vec![5, b(major), b(minor)],
            Op::HalfSpace { normal, offset } => {
                [vec![6], v3(normal).to_vec(), vec![b(offset)]].concat()
            }
            Op::Union(x, y) => vec![7, n(x), n(y)],
            Op::Intersection(x, y) => vec![8, n(x), n(y)],
            Op::Difference(x, y) => vec![9, n(x), n(y)],
            Op::SmoothUnion { a, b: c, radius } => vec![10, n(a), n(c), b(radius)],
            Op::SmoothDifference { a, b: c, radius } => vec![11, n(a), n(c), b(radius)],
            Op::Offset { a, distance } => vec![12, n(a), b(distance)],
            Op::Shell { a, thickness } => vec![13, n(a), b(thickness)],
            Op::Translate { a, by } => [vec![14, n(a)], v3(by).to_vec()].concat(),
            Op::Rotate { a, rotation: q } => vec![15, n(a), b(q.x), b(q.y), b(q.z), b(q.w)],
            Op::Scale { a, factor } => [vec![16, n(a)], v3(factor).to_vec()].concat(),
            Op::Tpms {
                kind,
                cell,
                thickness,
            } => vec![17, kind as u64, b(cell), b(thickness)],
            Op::Remap { a, from, to } => vec![18, n(a), b(from[0]), b(from[1]), b(to[0]), b(to[1])],
            Op::Clamp { a, lo, hi } => vec![19, n(a), b(lo), b(hi)],
            Op::Leaf(i) => vec![20, i as u64],
            Op::Axis { origin, dir } => [vec![21], v3(origin).to_vec(), v3(dir).to_vec()].concat(),
            Op::Constant(v) => vec![22, b(v)],
            Op::Add(x, y) => vec![23, n(x), n(y)],
            Op::Mul(x, y) => vec![24, n(x), n(y)],
            Op::Mix { a, b: c, t } => vec![25, n(a), n(c), n(t)],
            Op::Distance(a) => vec![26, n(a)],
            Op::ShellField { a, thickness } => vec![27, n(a), n(thickness)],
            Op::TpmsGraded {
                kind,
                grading: g,
                thickness,
            } => [
                vec![28, kind as u64, n(thickness), b(g.cells[0]), b(g.cells[1])],
                v3(g.origin).to_vec(),
                v3(g.dir).to_vec(),
                vec![b(g.length)],
            ]
            .concat(),
            Op::Lattice {
                kind,
                cell,
                radius,
                blend,
            } => vec![29, kind as u64, b(cell), n(radius), b(blend)],
            Op::TpmsSide { kind, cell } => vec![30, kind as u64, b(cell)],
        }
    }
}

/// A node: its operation and what its value promises.
#[derive(Clone, Debug)]
pub struct Node {
    pub op: Op,
    pub kind: DistanceKind,
}

/// Something worth telling the user about a node (it still builds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub node: NodeId,
    pub message: &'static str,
}

/// An arena of hash-consed, immutable expression nodes.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    nodes: Vec<Node>,
    index: HashMap<Vec<u64>, NodeId>,
    leaves: Vec<Arc<dyn DistanceLeaf>>,
    warnings: Vec<Warning>,
}

/// What there is to say about a wall of `share` cells.
fn uneven(kind: TpmsKind, share: f64) -> Option<&'static str> {
    (share > kind.even_up_to()).then_some(
        "the wall is thick for the cell of this pattern: it comes out thinner than asked in places",
    )
}

fn finite(x: f64, what: &'static str) -> Result<f64, BuildError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(BuildError::BadValue(what))
    }
}

fn positive(x: f64, what: &'static str) -> Result<f64, BuildError> {
    if x.is_finite() && x > 0.0 {
        Ok(x)
    } else {
        Err(BuildError::BadValue(what))
    }
}

/// `v` as a unit vector; one that is already unit to rounding keeps its
/// bits, so a saved direction reads back bit for bit.
fn unit(v: DVec3, what: &'static str) -> Result<DVec3, BuildError> {
    let v = finite3(v, what)?;
    if (v.length_squared() - 1.0).abs() <= 8.0 * f64::EPSILON {
        return Ok(v);
    }
    v.try_normalize().ok_or(BuildError::BadValue(what))
}

fn finite3(v: DVec3, what: &'static str) -> Result<DVec3, BuildError> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(BuildError::BadValue(what))
    }
}

impl Graph {
    pub fn new() -> Graph {
        Graph::default()
    }

    /// Number of nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The node `id`.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index())
    }

    /// What the value of `id` promises.
    pub fn kind(&self, id: NodeId) -> Option<DistanceKind> {
        self.node(id).map(|n| n.kind)
    }

    /// The leaves, by index.
    pub fn leaves(&self) -> &[Arc<dyn DistanceLeaf>] {
        &self.leaves
    }

    /// Warnings recorded while building, oldest first.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    fn check(&self, id: NodeId) -> Result<DistanceKind, BuildError> {
        self.kind(id).ok_or(BuildError::UnknownNode(id))
    }

    /// Adds `op` (or finds the equal node) with `kind`; `warn` is recorded
    /// when the node is new.
    pub(crate) fn add(&mut self, op: Op, kind: DistanceKind, warn: Option<&'static str>) -> NodeId {
        let key = op.key();
        if let Some(&id) = self.index.get(&key) {
            return id;
        }
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { op, kind });
        self.index.insert(key, id);
        if let Some(message) = warn {
            self.warnings.push(Warning { node: id, message });
        }
        id
    }

    // Primitives.

    pub fn sphere(&mut self, radius: f64) -> Result<NodeId, BuildError> {
        let radius = positive(radius, "sphere radius")?;
        Ok(self.add(Op::Sphere { radius }, DistanceKind::Exact, None))
    }

    /// Axis-aligned box with half extents `half`, centred on the origin.
    pub fn cuboid(&mut self, half: DVec3) -> Result<NodeId, BuildError> {
        if !(half.is_finite() && half.min_element() > 0.0) {
            return Err(BuildError::BadValue("box half extents"));
        }
        Ok(self.add(Op::Box { half }, DistanceKind::Exact, None))
    }

    /// The axis-aligned box between `lo` and `hi`.
    pub fn cuboid_between(&mut self, lo: DVec3, hi: DVec3) -> Result<NodeId, BuildError> {
        let b = self.cuboid((hi - lo) * 0.5)?;
        self.translate(b, (lo + hi) * 0.5)
    }

    /// A box with half extents `half` whose edges and corners are rounded
    /// by `radius` (at most the smallest half extent).
    pub fn rounded_box(&mut self, half: DVec3, radius: f64) -> Result<NodeId, BuildError> {
        if !(half.is_finite() && half.min_element() > 0.0) {
            return Err(BuildError::BadValue("box half extents"));
        }
        let radius = positive(radius, "rounding radius")?;
        if radius > half.min_element() {
            return Err(BuildError::BadValue("rounding radius larger than the box"));
        }
        Ok(self.add(Op::RoundedBox { half, radius }, DistanceKind::Exact, None))
    }

    /// Capped cylinder of `height` along z, centred on the origin.
    pub fn cylinder(&mut self, radius: f64, height: f64) -> Result<NodeId, BuildError> {
        let radius = positive(radius, "cylinder radius")?;
        let half_height = positive(height, "cylinder height")? * 0.5;
        Ok(self.add(
            Op::Cylinder {
                radius,
                half_height,
            },
            DistanceKind::Exact,
            None,
        ))
    }

    /// Capped cone of `height` along z: radius `r_bottom` at the bottom,
    /// `r_top` at the top (one of them may be 0).
    pub fn cone(&mut self, r_bottom: f64, r_top: f64, height: f64) -> Result<NodeId, BuildError> {
        let ok = |r: f64| r.is_finite() && r >= 0.0;
        if !(ok(r_bottom) && ok(r_top)) || r_bottom.max(r_top) <= 0.0 {
            return Err(BuildError::BadValue("cone radii"));
        }
        let half_height = positive(height, "cone height")? * 0.5;
        Ok(self.add(
            Op::Cone {
                r_bottom,
                r_top,
                half_height,
            },
            DistanceKind::Exact,
            None,
        ))
    }

    /// Torus around z: `major` is the radius of the centre circle.
    pub fn torus(&mut self, major: f64, minor: f64) -> Result<NodeId, BuildError> {
        let major = positive(major, "torus major radius")?;
        let minor = positive(minor, "torus minor radius")?;
        if minor > major {
            return Err(BuildError::BadValue(
                "torus minor radius larger than the major",
            ));
        }
        Ok(self.add(Op::Torus { major, minor }, DistanceKind::Exact, None))
    }

    /// The half space `normal · p ≤ offset` (`normal` is normalised).
    pub fn half_space(&mut self, normal: DVec3, offset: f64) -> Result<NodeId, BuildError> {
        let normal = finite3(normal, "half-space normal")?
            .try_normalize()
            .ok_or(BuildError::BadValue("half-space normal"))?;
        let offset = finite(offset, "half-space offset")?;
        Ok(self.add(Op::HalfSpace { normal, offset }, DistanceKind::Exact, None))
    }

    // Booleans.

    pub fn union(&mut self, a: NodeId, b: NodeId) -> Result<NodeId, BuildError> {
        let k = self.check(a)?.min_max(self.check(b)?);
        Ok(self.add(Op::Union(a, b), k, None))
    }

    /// Union of many nodes as a balanced tree (shallow tapes, good pruning).
    pub fn union_all(&mut self, nodes: &[NodeId]) -> Result<NodeId, BuildError> {
        match nodes {
            [] => Err(BuildError::BadValue("union of nothing")),
            [n] => self.check(*n).map(|_| *n),
            _ => {
                let (l, r) = nodes.split_at(nodes.len() / 2);
                let (l, r) = (self.union_all(l)?, self.union_all(r)?);
                self.union(l, r)
            }
        }
    }

    pub fn intersection(&mut self, a: NodeId, b: NodeId) -> Result<NodeId, BuildError> {
        let k = self.check(a)?.min_max(self.check(b)?);
        Ok(self.add(Op::Intersection(a, b), k, None))
    }

    /// `a` minus `b`.
    pub fn difference(&mut self, a: NodeId, b: NodeId) -> Result<NodeId, BuildError> {
        let k = self.check(a)?.min_max(self.check(b)?);
        Ok(self.add(Op::Difference(a, b), k, None))
    }

    /// Union blended over `radius` (a field: the blend is not a distance).
    pub fn smooth_union(
        &mut self,
        a: NodeId,
        b: NodeId,
        radius: f64,
    ) -> Result<NodeId, BuildError> {
        self.check(a)?;
        self.check(b)?;
        let radius = positive(radius, "blend radius")?;
        Ok(self.add(Op::SmoothUnion { a, b, radius }, DistanceKind::Field, None))
    }

    /// `a` minus `b` blended over `radius` (a field).
    pub fn smooth_difference(
        &mut self,
        a: NodeId,
        b: NodeId,
        radius: f64,
    ) -> Result<NodeId, BuildError> {
        self.check(a)?;
        self.check(b)?;
        let radius = positive(radius, "blend radius")?;
        Ok(self.add(
            Op::SmoothDifference { a, b, radius },
            DistanceKind::Field,
            None,
        ))
    }

    // Offsets.

    /// Grows `a` by `distance` (shrinks when negative).
    pub fn offset(&mut self, a: NodeId, distance: f64) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let distance = finite(distance, "offset distance")?;
        let warn = (!k.is_distance()).then_some(
            "offset of a field: the input is not a distance, the offset is not a length",
        );
        Ok(self.add(Op::Offset { a, distance }, k.lipschitz(), warn))
    }

    /// The skin of `thickness` inside `a`'s boundary.
    pub fn shell(&mut self, a: NodeId, thickness: f64) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let thickness = positive(thickness, "shell thickness")?;
        let warn = (!k.is_distance()).then_some(
            "shell of a field: the input is not a distance, the thickness is not a length",
        );
        Ok(self.add(Op::Shell { a, thickness }, k.lipschitz(), warn))
    }

    // Transforms.

    pub fn translate(&mut self, a: NodeId, by: DVec3) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let by = finite3(by, "translation")?;
        if by == DVec3::ZERO {
            return Ok(a);
        }
        Ok(self.add(Op::Translate { a, by }, k, None))
    }

    /// Rotation by `angle` (radians) around `axis` through the origin.
    pub fn rotate(&mut self, a: NodeId, axis: DVec3, angle: f64) -> Result<NodeId, BuildError> {
        let axis = finite3(axis, "rotation axis")?
            .try_normalize()
            .ok_or(BuildError::BadValue("rotation axis"))?;
        let angle = finite(angle, "rotation angle")?;
        let (s, c) = (det::sin(angle * 0.5), det::cos(angle * 0.5));
        let q = DQuat::from_xyzw(axis.x * s, axis.y * s, axis.z * s, c);
        self.rotate_quat(a, q)
    }

    /// Rotation by the quaternion `q` (normalised unless it already is to
    /// rounding, so a saved rotation reads back bit for bit).
    pub fn rotate_quat(&mut self, a: NodeId, q: DQuat) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let v = glam::DVec4::new(q.x, q.y, q.z, q.w);
        if !v.is_finite() || v.length_squared() < 1e-24 {
            return Err(BuildError::BadValue("rotation"));
        }
        let q = if (v.length_squared() - 1.0).abs() <= 8.0 * f64::EPSILON {
            q
        } else {
            let v = v.normalize();
            DQuat::from_xyzw(v.x, v.y, v.z, v.w)
        };
        if q == DQuat::IDENTITY {
            return Ok(a);
        }
        Ok(self.add(Op::Rotate { a, rotation: q }, k, None))
    }

    /// Scale by positive `factor`s. A non-uniform scale divides by the
    /// largest stretch so the value stays a bound.
    pub fn scale(&mut self, a: NodeId, factor: DVec3) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        if !(factor.is_finite() && factor.min_element() > 0.0) {
            return Err(BuildError::BadValue("scale factors"));
        }
        if factor == DVec3::ONE {
            return Ok(a);
        }
        let uniform = factor.x == factor.y && factor.y == factor.z;
        let kind = if uniform { k } else { k.lipschitz() };
        Ok(self.add(Op::Scale { a, factor }, kind, None))
    }

    // Fields.

    /// A TPMS sheet with period `cell` and wall `thickness` (both lengths).
    /// Walls up to [`TpmsKind::even_up_to`] are that thick everywhere; past it
    /// a warning says so. The value is a field.
    pub fn tpms(
        &mut self,
        kind: TpmsKind,
        cell: f64,
        thickness: f64,
    ) -> Result<NodeId, BuildError> {
        let cell = positive(cell, "TPMS cell size")?;
        let thickness = positive(thickness, "TPMS wall thickness")?;
        if thickness >= cell {
            return Err(BuildError::BadValue("TPMS wall thicker than the cell"));
        }
        Ok(self.add(
            Op::Tpms {
                kind,
                cell,
                thickness,
            },
            DistanceKind::Field,
            uneven(kind, thickness / cell),
        ))
    }

    /// The length to the surface of a TPMS with period `cell`, less than zero
    /// on the side where its function is: what parts space into two rooms. A
    /// field.
    pub fn tpms_side(&mut self, kind: TpmsKind, cell: f64) -> Result<NodeId, BuildError> {
        let cell = positive(cell, "TPMS cell size")?;
        Ok(self.add(Op::TpmsSide { kind, cell }, DistanceKind::Field, None))
    }

    pub fn gyroid(&mut self, cell: f64, thickness: f64) -> Result<NodeId, BuildError> {
        self.tpms(TpmsKind::Gyroid, cell, thickness)
    }

    /// The linear map of values taking `from` to `to`. It keeps a bound when
    /// it does not stretch (|slope| ≤ 1).
    pub fn remap(&mut self, a: NodeId, from: [f64; 2], to: [f64; 2]) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        for x in from.iter().chain(&to) {
            finite(*x, "remap range")?;
        }
        if from[0] == from[1] {
            return Err(BuildError::BadValue("remap from an empty range"));
        }
        let slope = (to[1] - to[0]) / (from[1] - from[0]);
        if !slope.is_finite() {
            return Err(BuildError::BadValue("remap range"));
        }
        let kind = if k.is_distance() && slope.abs() <= 1.0 {
            DistanceKind::Bound
        } else {
            DistanceKind::Field
        };
        Ok(self.add(Op::Remap { a, from, to }, kind, None))
    }

    pub fn clamp(&mut self, a: NodeId, lo: f64, hi: f64) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let (lo, hi) = (finite(lo, "clamp low")?, finite(hi, "clamp high")?);
        if lo >= hi {
            return Err(BuildError::BadValue("clamp range"));
        }
        Ok(self.add(Op::Clamp { a, lo, hi }, k.lipschitz(), None))
    }

    /// A leaf. The same `Arc` added twice gives the same node.
    pub fn leaf(&mut self, leaf: Arc<dyn DistanceLeaf>) -> NodeId {
        let kind = leaf.kind();
        let ptr = Arc::as_ptr(&leaf) as *const () as usize;
        let i = match self
            .leaves
            .iter()
            .position(|l| Arc::as_ptr(l) as *const () as usize == ptr)
        {
            Some(i) => i,
            None => {
                self.leaves.push(leaf);
                self.leaves.len() - 1
            }
        };
        self.add(Op::Leaf(i as u32), kind, None)
    }

    // Field nodes (docs/design/implicit-core.md §12): values that drive
    // the numbers of other nodes (a wall thickness, a strut radius).

    /// The coordinate field `(p − origin) · dir` (`dir` is normalised):
    /// the signed distance from the plane through `origin` normal to it.
    pub fn axis(&mut self, origin: DVec3, dir: DVec3) -> Result<NodeId, BuildError> {
        let origin = finite3(origin, "axis origin")?;
        let dir = unit(dir, "axis direction")?;
        Ok(self.add(Op::Axis { origin, dir }, DistanceKind::Exact, None))
    }

    /// The constant `value`.
    pub fn constant(&mut self, value: f64) -> Result<NodeId, BuildError> {
        let value = finite(value, "constant")?;
        Ok(self.add(Op::Constant(value), DistanceKind::Field, None))
    }

    /// `a + b` (a field).
    pub fn add_nodes(&mut self, a: NodeId, b: NodeId) -> Result<NodeId, BuildError> {
        self.check(a)?;
        self.check(b)?;
        Ok(self.add(Op::Add(a, b), DistanceKind::Field, None))
    }

    /// `a · b` (a field).
    pub fn mul_nodes(&mut self, a: NodeId, b: NodeId) -> Result<NodeId, BuildError> {
        self.check(a)?;
        self.check(b)?;
        Ok(self.add(Op::Mul(a, b), DistanceKind::Field, None))
    }

    /// `a` where `t ≤ 0`, `b` where `t ≥ 1`, linear between (a field).
    pub fn mix(&mut self, a: NodeId, b: NodeId, t: NodeId) -> Result<NodeId, BuildError> {
        self.check(a)?;
        self.check(b)?;
        self.check(t)?;
        Ok(self.add(Op::Mix { a, b, t }, DistanceKind::Field, None))
    }

    /// The unsigned distance to the surface of `a` (`|a|`): with a B-rep or
    /// selected-face leaf, the distance from those faces, for fields that
    /// grow near them.
    pub fn distance_to(&mut self, a: NodeId) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        let warn = (!k.is_distance()).then_some(
            "distance to a field: the input is not a distance, the value is not a length",
        );
        Ok(self.add(Op::Distance(a), k.lipschitz(), warn))
    }

    /// `to[0]` where `a ≤ from[0]`, `to[1]` where `a ≥ from[1]`, linear
    /// between: a remap clamped to its target range (equal targets give a
    /// constant).
    pub fn ramp(&mut self, a: NodeId, from: [f64; 2], to: [f64; 2]) -> Result<NodeId, BuildError> {
        if to[0] == to[1] {
            self.check(a)?;
            return self.constant(to[0]);
        }
        let r = self.remap(a, from, to)?;
        self.clamp(r, to[0].min(to[1]), to[0].max(to[1]))
    }

    /// The skin inside `a`'s boundary whose thickness is the field
    /// `thickness` (a field: the thickness changes from point to point).
    pub fn shell_field(&mut self, a: NodeId, thickness: NodeId) -> Result<NodeId, BuildError> {
        let k = self.check(a)?;
        self.check(thickness)?;
        let warn = (!k.is_distance()).then_some(
            "shell of a field: the input is not a distance, the thickness is not a length",
        );
        Ok(self.add(Op::ShellField { a, thickness }, DistanceKind::Field, warn))
    }

    /// A TPMS sheet whose wall is the field `thickness` and whose cell is
    /// graded by `grading`.
    pub fn tpms_graded(
        &mut self,
        kind: TpmsKind,
        grading: CellGrading,
        thickness: NodeId,
    ) -> Result<NodeId, BuildError> {
        self.check(thickness)?;
        let cells = [
            positive(grading.cells[0], "TPMS cell size")?,
            positive(grading.cells[1], "TPMS cell size")?,
        ];
        let grading = if cells[0] == cells[1] {
            CellGrading::constant(cells[0])
        } else {
            CellGrading {
                cells,
                origin: finite3(grading.origin, "grading origin")?,
                dir: unit(grading.dir, "grading direction")?,
                length: positive(grading.length, "grading length")?,
            }
        };
        let mut warn = None;
        if let Some(Op::Constant(t)) = self.node(thickness).map(|n| &n.op) {
            let share = *t / cells[0].min(cells[1]);
            if share >= 1.0 {
                return Err(BuildError::BadValue("TPMS wall thicker than the cell"));
            }
            warn = uneven(kind, share);
        }
        Ok(self.add(
            Op::TpmsGraded {
                kind,
                grading,
                thickness,
            },
            DistanceKind::Field,
            warn,
        ))
    }

    /// A beam lattice of unit cell `kind` and period `cell`, struts of the
    /// field `radius`, nodes blended over `blend` (none when 0). A bound
    /// when the radius is a constant, else a field.
    pub fn lattice(
        &mut self,
        kind: LatticeKind,
        cell: f64,
        radius: NodeId,
        blend: f64,
    ) -> Result<NodeId, BuildError> {
        self.check(radius)?;
        let cell = positive(cell, "lattice cell size")?;
        let blend = finite(blend, "node blend")?;
        if blend < 0.0 {
            return Err(BuildError::BadValue("node blend"));
        }
        let constant = match self.node(radius).map(|n| &n.op) {
            Some(Op::Constant(r)) => {
                if *r <= 0.0 {
                    return Err(BuildError::BadValue("strut radius"));
                }
                if *r >= 0.25 * cell {
                    return Err(BuildError::BadValue("strut radius too large for the cell"));
                }
                true
            }
            _ => false,
        };
        let k = if constant {
            DistanceKind::Bound
        } else {
            DistanceKind::Field
        };
        Ok(self.add(
            Op::Lattice {
                kind,
                cell,
                radius,
                blend,
            },
            k,
            None,
        ))
    }

    /// Re-adds a node read from a file (the builders check it again).
    pub(crate) fn nodes(&self) -> &[Node] {
        &self.nodes
    }
}
