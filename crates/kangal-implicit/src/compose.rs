// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copying expressions between graphs, and the box an expression's inside
//! lies in (docs/design/implicit-core.md §11).
//!
//! A part feature that reads another implicit feature takes that feature's
//! expression into its own graph ([`Graph::import`]): the copy is one
//! expression, so the interval search prunes through it as through any
//! other node. The mesher needs a box to sample: [`Graph::bounds`] gives a
//! conservative one, or `None` when the inside reaches to infinity (a TPMS
//! or a half space left unbounded).

use crate::dag::{Graph, NodeId, Op};
use crate::error::BuildError;
use crate::leaf::DistanceLeaf;
use glam::DVec3;
use std::sync::Arc;

/// What [`Graph::import`] puts in place of a leaf: another graph's node.
pub type LeafSwap<'a> = &'a dyn Fn(&Arc<dyn DistanceLeaf>) -> Option<(&'a Graph, NodeId)>;

/// `op` with every child mapped by `f`.
fn map_children(op: &Op, f: &dyn Fn(NodeId) -> NodeId) -> Op {
    let mut op = op.clone();
    match &mut op {
        Op::Union(a, b) | Op::Intersection(a, b) | Op::Difference(a, b) => {
            *a = f(*a);
            *b = f(*b);
        }
        Op::SmoothUnion { a, b, .. } | Op::SmoothDifference { a, b, .. } => {
            *a = f(*a);
            *b = f(*b);
        }
        Op::Offset { a, .. }
        | Op::Shell { a, .. }
        | Op::Translate { a, .. }
        | Op::Rotate { a, .. }
        | Op::Scale { a, .. }
        | Op::Remap { a, .. }
        | Op::Clamp { a, .. } => *a = f(*a),
        Op::Add(a, b) | Op::Mul(a, b) => {
            *a = f(*a);
            *b = f(*b);
        }
        Op::Mix { a, b, t } => {
            *a = f(*a);
            *b = f(*b);
            *t = f(*t);
        }
        Op::Distance(a) => *a = f(*a),
        Op::ShellField { a, thickness } => {
            *a = f(*a);
            *thickness = f(*thickness);
        }
        Op::TpmsGraded { thickness, .. } => *thickness = f(*thickness),
        Op::Lattice { radius, .. } => *radius = f(*radius),
        _ => {}
    }
    op
}

impl Graph {
    /// Copies `root` of `src` and what it uses into this graph; returns the
    /// copy's id. Each leaf of `src` for which `swap` gives a node of
    /// another graph is replaced by a copy of that node (whose own leaves
    /// are kept). Nodes equal to ones already here are shared.
    pub fn import(
        &mut self,
        src: &Graph,
        root: NodeId,
        swap: LeafSwap<'_>,
    ) -> Result<NodeId, BuildError> {
        src.node(root).ok_or(BuildError::UnknownNode(root))?;
        let nodes = src.nodes();
        let mut used = vec![false; root.index() + 1];
        used[root.index()] = true;
        for i in (0..=root.index()).rev() {
            if used[i] {
                for c in nodes[i].op.children() {
                    used[c.index()] = true;
                }
            }
        }
        let mut map: Vec<Option<NodeId>> = vec![None; root.index() + 1];
        for i in 0..=root.index() {
            if !used[i] {
                continue;
            }
            let node = &nodes[i];
            let id = match node.op {
                Op::Leaf(l) => {
                    let leaf = &src.leaves()[l as usize];
                    match swap(leaf) {
                        Some((g, n)) => self.import(g, n, &|_| None)?,
                        None => self.leaf(leaf.clone()),
                    }
                }
                ref op => {
                    let m = &map;
                    // Children come before their parents, so each is mapped.
                    let op = map_children(op, &|c| m[c.index()].unwrap_or(c));
                    self.add(op, node.kind, None)
                }
            };
            map[i] = Some(id);
        }
        map[root.index()].ok_or(BuildError::UnknownNode(root))
    }

    /// The thinnest feature size `root` knows of, in model units: a TPMS
    /// wall or a shell's thickness, a primitive's smallest width (twice a
    /// radius, a box's least side), scaled as the nodes above scale it.
    /// `None` when it knows of none (a B-rep leaf alone, half spaces). A
    /// mesh coarser than half of it may lose that feature.
    pub fn thinnest(&self, root: NodeId) -> Option<f64> {
        self.node(root)?;
        let mut best = f64::INFINITY;
        // The least scale the nodes above give each node, visited parents
        // first: shared nodes are read once, however many ways lead there.
        let mut scales = vec![f64::INFINITY; root.index() + 1];
        scales[root.index()] = 1.0;
        for i in (0..=root.index()).rev() {
            let (node, scale) = (&self.nodes()[i], scales[i]);
            if scale == f64::INFINITY {
                continue;
            }
            let size = match node.op {
                Op::Sphere { radius } => 2.0 * radius,
                Op::Box { half } => 2.0 * half.min_element(),
                Op::RoundedBox { half, .. } => 2.0 * half.min_element(),
                Op::Cylinder {
                    radius,
                    half_height,
                } => 2.0 * radius.min(half_height),
                Op::Cone {
                    r_bottom,
                    r_top,
                    half_height,
                } => 2.0 * r_bottom.max(r_top).min(half_height),
                Op::Torus { minor, .. } => 2.0 * minor,
                Op::Shell { thickness, .. } => thickness,
                Op::Tpms { thickness, .. } => thickness,
                Op::ShellField { thickness, .. } | Op::TpmsGraded { thickness, .. } => {
                    self.least_value(thickness).unwrap_or(f64::INFINITY)
                }
                Op::Lattice { radius, .. } => {
                    2.0 * self.least_value(radius).unwrap_or(f64::INFINITY)
                }
                _ => f64::INFINITY,
            };
            if size.is_finite() && size > 0.0 {
                best = best.min(size * scale);
            }
            let scale = match node.op {
                Op::Scale { factor, .. } => scale * factor.min_element(),
                _ => scale,
            };
            for c in node.op.children() {
                let below = &mut scales[c.index()];
                *below = below.min(scale);
            }
        }
        best.is_finite().then_some(best)
    }

    /// The least value a field node driving a number can take, when it is
    /// known without sampling: a constant, a clamp's low end, a mix of
    /// known values, or the lesser target of a remap (a ramp is laid out
    /// over the part: its targets are the values the designer meant, even
    /// though a remap alone runs on past them). Values of 0 or less say
    /// nothing (`None`).
    pub fn least_value(&self, id: NodeId) -> Option<f64> {
        let mut least = f64::INFINITY;
        let mut stack = vec![id];
        // Mixes share their inputs: each node is read once.
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            let v = match self.node(id)?.op {
                Op::Constant(v) => v,
                Op::Clamp { lo, .. } => lo,
                Op::Remap { to, .. } => to[0].min(to[1]),
                Op::Mix { a, b, .. } => {
                    stack.extend([a, b]);
                    continue;
                }
                _ => return None,
            };
            if !(v.is_finite() && v > 0.0) {
                return None;
            }
            least = least.min(v);
        }
        Some(least)
    }

    /// A box holding the inside (`f < 0`) of `root`, or `None` when the
    /// inside may reach infinity. Conservative: the true inside may be
    /// smaller.
    pub fn bounds(&self, root: NodeId) -> Option<(DVec3, DVec3)> {
        self.node(root)?;
        let nodes = self.nodes();
        let mut b: Vec<Option<(DVec3, DVec3)>> = Vec::with_capacity(root.index() + 1);
        let sym = |h: DVec3| Some((-h, h));
        for node in &nodes[..=root.index()] {
            let get = |n: NodeId| b[n.index()];
            let v = match node.op {
                Op::Sphere { radius } => sym(DVec3::splat(radius)),
                Op::Box { half } | Op::RoundedBox { half, .. } => sym(half),
                Op::Cylinder {
                    radius,
                    half_height,
                } => sym(DVec3::new(radius, radius, half_height)),
                Op::Cone {
                    r_bottom,
                    r_top,
                    half_height,
                } => {
                    let r = r_bottom.max(r_top);
                    sym(DVec3::new(r, r, half_height))
                }
                Op::Torus { major, minor } => sym(DVec3::new(major + minor, major + minor, minor)),
                Op::HalfSpace { .. } | Op::Tpms { .. } | Op::TpmsSide { .. } => None,
                Op::Union(x, y) => match (get(x), get(y)) {
                    (Some(p), Some(q)) => Some((p.0.min(q.0), p.1.max(q.1))),
                    _ => None,
                },
                Op::SmoothUnion { a, b: c, radius } => match (get(a), get(c)) {
                    (Some(p), Some(q)) => {
                        let r = DVec3::splat(radius);
                        Some((p.0.min(q.0) - r, p.1.max(q.1) + r))
                    }
                    _ => None,
                },
                Op::Intersection(x, y) => match (get(x), get(y)) {
                    (Some(p), Some(q)) => {
                        let (lo, hi) = (p.0.max(q.0), p.1.min(q.1));
                        // An empty intersection: an empty box at the corner.
                        Some((lo, hi.max(lo)))
                    }
                    (Some(p), None) | (None, Some(p)) => Some(p),
                    (None, None) => None,
                },
                Op::Difference(a, _)
                | Op::SmoothDifference { a, .. }
                | Op::Shell { a, .. }
                | Op::ShellField { a, .. } => get(a),
                // Fields and periodic structures reach to infinity.
                Op::Axis { .. }
                | Op::Constant(_)
                | Op::Add(..)
                | Op::Mul(..)
                | Op::Mix { .. }
                | Op::Distance(_)
                | Op::TpmsGraded { .. }
                | Op::Lattice { .. } => None,
                Op::Offset { a, distance } => {
                    // A field's offset is no length: no bound from it.
                    let k = self.kind(a)?;
                    match get(a) {
                        Some(p) if k.is_distance() => {
                            let d = DVec3::splat(distance.max(0.0));
                            Some((p.0 - d, p.1 + d))
                        }
                        _ => None,
                    }
                }
                Op::Translate { a, by } => get(a).map(|p| (p.0 + by, p.1 + by)),
                Op::Rotate { a, rotation } => get(a).map(|(lo, hi)| {
                    let mut out = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
                    for c in 0..8 {
                        let p = DVec3::new(
                            if c & 1 == 0 { lo.x } else { hi.x },
                            if c & 2 == 0 { lo.y } else { hi.y },
                            if c & 4 == 0 { lo.z } else { hi.z },
                        );
                        let q = rotation * p;
                        out = (out.0.min(q), out.1.max(q));
                    }
                    out
                }),
                Op::Scale { a, factor } => get(a).map(|p| (p.0 * factor, p.1 * factor)),
                // The sign is kept only when the clamp holds zero inside.
                Op::Clamp { a, lo, hi } if lo < 0.0 && hi > 0.0 => get(a),
                Op::Clamp { .. } | Op::Remap { .. } => None,
                Op::Leaf(l) => self.leaves()[l as usize].bounds(),
            };
            b.push(v.filter(|(lo, hi)| lo.is_finite() && hi.is_finite()));
        }
        b[root.index()]
    }
}
