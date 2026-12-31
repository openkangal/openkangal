// SPDX-License-Identifier: AGPL-3.0-or-later
//! Beam lattices as beams (docs/design/implicit-core.md §12).
//!
//! The expression of a lattice ([`Op::Lattice`]) folds a point into one
//! eighth of a unit cell. A file format that knows beams (3MF Beam Lattice)
//! wants the struts themselves: [`struts_in`] lists every strut of the
//! periodic lattice that meets a box, and [`beams`] clips them to a body
//! and gives each end its radius, with the vertices shared between beams.
//! [`keep`] drops the struts that hang loose or too flat, or closes their ends
//! by a net; [`Struts`] is what is left as a leaf.

mod ends;
mod struts;

pub use ends::{keep, Ends, Kept, Rule, Slope};
pub use struts::Struts;

use crate::dag::{Graph, LatticeKind, NodeId, Op};
use crate::error::MeshError;
use crate::eval::PointEval;
use crate::tape::{octant, Tape};
use glam::{DQuat, DVec3};
use std::collections::HashMap;

/// How a beam ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// A half ball of the end's radius: a node of the lattice, where
    /// beams meet.
    Sphere,
    /// Cut flat: an end where the beam was clipped to the body.
    Butt,
}

/// One beam: two vertices, the radius at each end and how each end is
/// capped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub v: [u32; 2],
    pub r: [f64; 2],
    pub cap: [Cap; 2],
}

/// Beams sharing their vertices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeamLattice {
    pub vertices: Vec<DVec3>,
    pub beams: Vec<Beam>,
}

impl BeamLattice {
    /// The length of beam `i`.
    pub fn length(&self, i: usize) -> f64 {
        let b = &self.beams[i];
        self.vertices[b.v[0] as usize].distance(self.vertices[b.v[1] as usize])
    }
}

/// A lattice node of an expression: the kind, the cell, the radius field
/// and the node it is clipped by (the other side of the intersection that
/// holds it), if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticeNode {
    pub node: NodeId,
    pub kind: LatticeKind,
    pub cell: f64,
    pub radius: NodeId,
    pub clip: Option<NodeId>,
    /// Where the lattice stands: turned, then moved.
    pub place: Place,
}

/// A rotation about the origin, then a move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub turn: DQuat,
    pub shift: DVec3,
}

impl Default for Place {
    fn default() -> Self {
        Place {
            turn: DQuat::IDENTITY,
            shift: DVec3::ZERO,
        }
    }
}

impl Place {
    pub(crate) fn put(&self, p: DVec3) -> DVec3 {
        self.turn * p + self.shift
    }

    pub(crate) fn back(&self, p: DVec3) -> DVec3 {
        self.turn.inverse() * (p - self.shift)
    }

    /// A box in the lattice's own axes that holds the box `lo`, `hi`.
    pub(crate) fn box_back(&self, lo: DVec3, hi: DVec3) -> (DVec3, DVec3) {
        if self.turn == DQuat::IDENTITY {
            return (lo - self.shift, hi - self.shift);
        }
        let corners = (0..8).map(|i| {
            let pick = |k: usize| if i >> k & 1 == 0 { lo[k] } else { hi[k] };
            self.back(DVec3::new(pick(0), pick(1), pick(2)))
        });
        corners.fold((DVec3::MAX, DVec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
    }
}

/// The first lattice node `root` uses, with what clips it.
pub fn find_lattice(graph: &Graph, root: NodeId) -> Option<LatticeNode> {
    let mut stack = vec![root];
    let mut seen = std::collections::HashSet::new();
    let mut lattice = None;
    let mut parents: Vec<(NodeId, NodeId)> = Vec::new();
    let mut moves: Vec<(NodeId, NodeId, Place)> = Vec::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let node = graph.node(id)?;
        if let Op::Intersection(a, b) = node.op {
            parents.push((a, b));
        }
        match node.op {
            Op::Rotate { a, rotation } => moves.push((
                a,
                id,
                Place {
                    turn: rotation,
                    shift: DVec3::ZERO,
                },
            )),
            Op::Translate { a, by } => moves.push((
                a,
                id,
                Place {
                    turn: DQuat::IDENTITY,
                    shift: by,
                },
            )),
            _ => {}
        }
        if let Op::Lattice {
            kind, cell, radius, ..
        } = node.op
        {
            if lattice.is_none_or(|l: LatticeNode| id < l.node) {
                lattice = Some(LatticeNode {
                    node: id,
                    kind,
                    cell,
                    radius,
                    clip: None,
                    place: Place::default(),
                });
            }
        }
        stack.extend(node.op.children());
    }
    let mut l = lattice?;
    // The turned and moved lattice is what is clipped.
    let mut top = l.node;
    while let Some(&(_, up, m)) = moves.iter().find(|(a, ..)| *a == top) {
        l.place = Place {
            turn: m.turn * l.place.turn,
            shift: m.put(l.place.shift),
        };
        top = up;
    }
    l.clip = parents.iter().find_map(|&(a, b)| {
        if a == top {
            Some(b)
        } else if b == top {
            Some(a)
        } else {
            None
        }
    });
    Some(l)
}

/// A key for a point, rounded to a nanometre-ish grid of the cell.
fn point_key(p: DVec3, unit: f64) -> [i64; 3] {
    let s = 1e6 / unit;
    [p.x, p.y, p.z].map(|v| (v * s).round() as i64)
}

/// The struts of the tile `[-cell/2, cell/2]³` round the node at the
/// origin: the struts of one eighth reflected by the cell's mirror planes.
pub fn tile_struts(kind: LatticeKind, cell: f64) -> Vec<(DVec3, DVec3)> {
    let h = 0.5 * cell;
    let (struts, _) = octant(kind);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for signs in 0..8 {
        let m = DVec3::new(
            if signs & 1 == 0 { 1.0 } else { -1.0 },
            if signs & 2 == 0 { 1.0 } else { -1.0 },
            if signs & 4 == 0 { 1.0 } else { -1.0 },
        );
        for s in struts {
            let a = DVec3::from_array(s[0]) * h * m;
            let b = DVec3::from_array(s[1]) * h * m;
            let (ka, kb) = (point_key(a, cell), point_key(b, cell));
            if seen.insert(if ka < kb { (ka, kb) } else { (kb, ka) }) {
                out.push((a, b));
            }
        }
    }
    out
}

/// The most cells [`struts_in`] looks at: a lattice of a million cells is a
/// file of hundreds of megabytes already.
pub const MAX_CELLS: usize = 1 << 26;

/// The most struts it lists.
pub const MAX_STRUTS: usize = 1 << 25;

/// Every strut of the lattice (nodes on `cell · Z³`) that meets the box
/// `[lo, hi]`, each once. An error for a cell or a box that is no size, and
/// for more than [`MAX_CELLS`] cells or [`MAX_STRUTS`] struts.
pub fn struts_in(
    kind: LatticeKind,
    cell: f64,
    lo: DVec3,
    hi: DVec3,
) -> Result<Vec<(DVec3, DVec3)>, MeshError> {
    if !(cell.is_finite() && cell > 0.0) {
        return Err(MeshError::BadValue("cell size"));
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return Err(MeshError::BadValue("box"));
    }
    let first = (lo / cell).round();
    let last = (hi / cell).round();
    let count = (last - first + DVec3::ONE).max(DVec3::ZERO);
    // Also when the quotient overflowed.
    let cells = count.x * count.y * count.z;
    if !(count.is_finite() && cells <= MAX_CELLS as f64) {
        return Err(MeshError::TooManyCells { limit: MAX_CELLS });
    }
    let tile = tile_struts(kind, cell);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let range = |k: usize| (first[k] as i64)..=(last[k] as i64);
    for i in range(0) {
        for j in range(1) {
            for k in range(2) {
                let c = DVec3::new(i as f64, j as f64, k as f64) * cell;
                for &(a, b) in &tile {
                    let (a, b) = (a + c, b + c);
                    if a.min(b).cmpgt(hi).any() || a.max(b).cmplt(lo).any() {
                        continue;
                    }
                    let (ka, kb) = (point_key(a, cell), point_key(b, cell));
                    if seen.insert(if ka < kb { (ka, kb) } else { (kb, ka) }) {
                        out.push((a, b));
                    }
                }
                if out.len() > MAX_STRUTS {
                    return Err(MeshError::TooManyCells { limit: MAX_STRUTS });
                }
            }
        }
    }
    Ok(out)
}

/// Builds a [`BeamLattice`] with shared vertices.
struct Writer<'a> {
    out: BeamLattice,
    index: HashMap<[i64; 3], u32>,
    unit: f64,
    radius: &'a Tape,
    eval: PointEval,
    min_length: f64,
    place: Place,
}

impl Writer<'_> {
    fn vertex(&mut self, p: DVec3) -> u32 {
        let key = point_key(p, self.unit);
        if let Some(&i) = self.index.get(&key) {
            return i;
        }
        let i = self.out.vertices.len() as u32;
        self.out.vertices.push(p);
        self.index.insert(key, i);
        i
    }

    fn beam(&mut self, a: DVec3, b: DVec3, cap: [Cap; 2]) {
        if a.distance(b) < self.min_length {
            return;
        }
        let r = [a, b].map(|p| {
            let r = self.eval.eval(self.radius, self.place.back(p));
            if r.is_finite() {
                r.max(1e-4)
            } else {
                1e-4
            }
        });
        let v = [self.vertex(a), self.vertex(b)];
        if v[0] != v[1] {
            self.out.beams.push(Beam { v, r, cap });
        }
    }
}

/// The beams of a lattice inside a body: every strut of `kind` and `cell`
/// meeting `[lo, hi]`, clipped to where `clip < -inset` (sampled at an
/// eighth of the cell along each strut, the crossings found by bisection),
/// the radius at each end from the field `radius`. A node of the lattice
/// keeps a spherical cap, a clipped end is cut flat. Beams shorter than
/// `min_length` are left out. `radius` is read in the lattice's own axes,
/// `clip` and the box in the body's. Refused as [`struts_in`] refuses.
#[allow(clippy::too_many_arguments)]
pub fn beams(
    kind: LatticeKind,
    cell: f64,
    lo: DVec3,
    hi: DVec3,
    clip: Option<&Tape>,
    inset: f64,
    radius: &Tape,
    min_length: f64,
    place: Place,
) -> Result<BeamLattice, MeshError> {
    let mut w = Writer {
        out: BeamLattice::default(),
        index: HashMap::new(),
        unit: cell,
        radius,
        eval: PointEval::new(),
        min_length: min_length.max(1e-9),
        place,
    };
    let mut ce = PointEval::new();
    let mut inside = |p: DVec3| match clip {
        Some(t) => {
            let v = ce.eval(t, p);
            v < -inset
        }
        None => p.cmpge(lo).all() && p.cmple(hi).all(),
    };
    let (low, high) = place.box_back(lo, hi);
    for (a, b) in struts_in(kind, cell, low, high)? {
        let (a, b) = (place.put(a), place.put(b));
        let len = a.distance(b);
        let n = ((len / (0.125 * cell)).ceil() as usize).max(2);
        let at = |t: f64| a + (b - a) * t;
        let ins: Vec<bool> = (0..=n).map(|i| inside(at(i as f64 / n as f64))).collect();
        // The crossing between parameters `t0` (one side) and `t1`.
        let mut cross = |mut t_in: f64, mut t_out: f64| {
            for _ in 0..40 {
                let m = 0.5 * (t_in + t_out);
                if inside(at(m)) {
                    t_in = m;
                } else {
                    t_out = m;
                }
            }
            t_in
        };
        let mut i = 0;
        while i <= n {
            if !ins[i] {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && ins[i + 1] {
                i += 1;
            }
            let end = i;
            let (t0, c0) = if start == 0 {
                (0.0, Cap::Sphere)
            } else {
                (
                    cross(start as f64 / n as f64, (start - 1) as f64 / n as f64),
                    Cap::Butt,
                )
            };
            let (t1, c1) = if end == n {
                (1.0, Cap::Sphere)
            } else {
                (
                    cross(end as f64 / n as f64, (end + 1) as f64 / n as f64),
                    Cap::Butt,
                )
            };
            w.beam(at(t0), at(t1), [c0, c1]);
            i += 1;
        }
    }
    Ok(w.out)
}
