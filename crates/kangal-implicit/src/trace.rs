// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which part of an expression makes its surface at a point
//! (docs/design/implicit-core.md §14, Convert to Solid).
//!
//! At a point on the zero set of a node, a `min` (union) is zero through
//! its smaller side, a `max` (intersection, difference) through its larger
//! one; an offset moves the level, a shell picks its outer or inner wall,
//! a rigid transform moves the point. Walking down that way ends at the
//! node whose own surface is there:
//!
//! - a **leaf** (a B-rep body, the distance from some of its faces) at a
//!   level: the surface is the leaf's level set, which for a B-rep is one
//!   of its faces offset by the level;
//! - a **half space** or a **sphere**: an exact plane or sphere;
//! - an addition whose second side is exactly zero there (a surface
//!   texture outside its faces): its first side;
//! - anything else (a TPMS sheet, a beam lattice, a blend where it blends,
//!   a field-driven wall, a non-uniform scale): **free**, a surface with no
//!   closed form, which a conversion facets.
//!
//! The walk evaluates the children it compares, each on a tape of its own
//! compiled once per node ([`Tracer`]).

use crate::dag::{Graph, NodeId, Op};
use crate::eval::PointEval;
use crate::tape::Tape;
use glam::{DMat3, DVec3};
use std::collections::HashMap;

/// A rigid map from world points to a node's own points:
/// `local = rot · p + shift`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    pub rot: DMat3,
    pub shift: DVec3,
}

impl Rigid {
    pub const IDENTITY: Rigid = Rigid {
        rot: DMat3::IDENTITY,
        shift: DVec3::ZERO,
    };

    /// The node's point for world point `p`.
    pub fn local(&self, p: DVec3) -> DVec3 {
        self.rot * p + self.shift
    }

    /// The world point of node point `q`.
    pub fn world(&self, q: DVec3) -> DVec3 {
        self.rot.transpose() * (q - self.shift)
    }

    /// The world direction of node direction `d`.
    pub fn world_dir(&self, d: DVec3) -> DVec3 {
        self.rot.transpose() * d
    }

    /// Whether it moves nothing.
    pub fn is_identity(&self) -> bool {
        *self == Rigid::IDENTITY
    }
}

/// What makes the surface at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    /// Leaf `leaf` (an index into [`Graph::leaves`]): the surface is where
    /// the leaf's value is `level`, at the node point `to_local.local(p)`.
    Leaf {
        leaf: u32,
        level: f64,
        to_local: Rigid,
    },
    /// The plane `normal · p = offset` (world, `normal` unit).
    Plane { normal: DVec3, offset: f64 },
    /// The sphere about `center` (world).
    Sphere { center: DVec3, radius: f64 },
    /// A surface with no closed form here.
    Free,
}

/// The walk of one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traced {
    pub source: Source,
    /// The least gap between the winning and the losing side of the
    /// `min` / `max` nodes passed (`f64::INFINITY` when none): small near
    /// a crease, where the other side's surface meets this one.
    pub margin: f64,
}

/// Walks an expression down to the source of its surface, point by point;
/// it keeps one tape per node it compared.
pub struct Tracer<'g> {
    graph: &'g Graph,
    tapes: HashMap<NodeId, Option<Tape>>,
    eval: PointEval,
}

impl<'g> Tracer<'g> {
    pub fn new(graph: &'g Graph) -> Tracer<'g> {
        Tracer {
            graph,
            tapes: HashMap::new(),
            eval: PointEval::new(),
        }
    }

    /// The value of node `id` at its own point `q` (`NaN` when the node
    /// cannot be compiled).
    fn value(&mut self, id: NodeId, q: DVec3) -> f64 {
        let graph = self.graph;
        let tape = self
            .tapes
            .entry(id)
            .or_insert_with(|| Tape::new(graph, id).ok());
        match tape {
            Some(t) => self.eval.eval(t, q),
            None => f64::NAN,
        }
    }

    /// The source of the surface of `root` at world point `p` (a point on
    /// or near its zero set).
    pub fn trace(&mut self, root: NodeId, p: DVec3) -> Traced {
        let mut id = root;
        let mut level = 0.0;
        let mut frame = Rigid::IDENTITY;
        let mut margin = f64::INFINITY;
        let free = |margin| Traced {
            source: Source::Free,
            margin,
        };
        // Every step goes to a child, so the walk ends within the graph's
        // size.
        for _ in 0..=self.graph.len() {
            let graph = self.graph;
            let Some(node) = graph.node(id) else {
                return free(margin);
            };
            let q = frame.local(p);
            match node.op {
                Op::Union(a, b) | Op::Intersection(a, b) => {
                    let (va, vb) = (self.value(a, q), self.value(b, q));
                    if !(va.is_finite() || vb.is_finite()) {
                        return free(margin);
                    }
                    let take_a = if matches!(node.op, Op::Union(..)) {
                        va <= vb
                    } else {
                        va >= vb
                    };
                    margin = margin.min((va - vb).abs());
                    id = if take_a { a } else { b };
                }
                Op::Difference(a, b) => {
                    let (va, vb) = (self.value(a, q), -self.value(b, q));
                    margin = margin.min((va - vb).abs());
                    if va >= vb {
                        id = a;
                    } else {
                        id = b;
                        level = -level;
                    }
                }
                Op::SmoothUnion { a, b, radius } | Op::SmoothDifference { a, b, radius } => {
                    let union = matches!(node.op, Op::SmoothUnion { .. });
                    let va = self.value(a, q);
                    let vb = self.value(b, q);
                    // smax(a, -b) = -smin(-a, b): compare the sides of the
                    // underlying min.
                    let (l, r) = if union { (va, vb) } else { (-va, vb) };
                    let gap = (l - r).abs();
                    if !(gap >= radius) {
                        return free(margin);
                    }
                    margin = margin.min(gap - radius);
                    if l <= r {
                        id = a;
                    } else {
                        id = b;
                        if !union {
                            level = -level;
                        }
                    }
                }
                Op::Offset { a, distance } => {
                    level += distance;
                    id = a;
                }
                // A displacement (a surface texture) that is exactly zero
                // here leaves the surface of its first side: `a + 0`.
                Op::Add(a, b) => {
                    if self.value(b, q) != 0.0 {
                        return free(margin);
                    }
                    id = a;
                }
                Op::Shell { a, thickness } => {
                    // |a + t/2| - t/2 = c: a = c (outer) or a = -t - c.
                    let va = self.value(a, q);
                    if va + 0.5 * thickness < 0.0 {
                        level = -thickness - level;
                    }
                    id = a;
                }
                Op::Distance(a) => {
                    // |a| = c: a = c or a = -c.
                    if self.value(a, q) < 0.0 {
                        level = -level;
                    }
                    id = a;
                }
                Op::ShellField { a, thickness } => {
                    let Some(&Op::Constant(t)) = graph.node(thickness).map(|n| &n.op) else {
                        return free(margin);
                    };
                    let va = self.value(a, q);
                    if va + 0.5 * t < 0.0 {
                        level = -t - level;
                    }
                    id = a;
                }
                Op::Translate { a, by } => {
                    frame.shift -= by;
                    id = a;
                }
                Op::Rotate { a, rotation } => {
                    let r = DMat3::from_quat(rotation.conjugate());
                    frame = Rigid {
                        rot: r * frame.rot,
                        shift: r * frame.shift,
                    };
                    id = a;
                }
                Op::Scale { a, factor } => {
                    if factor != DVec3::ONE {
                        return free(margin);
                    }
                    id = a;
                }
                Op::Leaf(leaf) => {
                    return Traced {
                        source: Source::Leaf {
                            leaf,
                            level,
                            to_local: frame,
                        },
                        margin,
                    }
                }
                Op::HalfSpace { normal, offset } => {
                    // normal · q - offset = c in the node's frame.
                    let n = frame.world_dir(normal);
                    let o = frame.world(normal * (offset + level));
                    return Traced {
                        source: Source::Plane {
                            normal: n,
                            offset: n.dot(o),
                        },
                        margin,
                    };
                }
                Op::Sphere { radius } if radius + level > 0.0 => {
                    return Traced {
                        source: Source::Sphere {
                            center: frame.world(DVec3::ZERO),
                            radius: radius + level,
                        },
                        margin,
                    };
                }
                _ => return free(margin),
            }
        }
        free(margin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrepDistance, Graph};
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::make_box;
    use std::sync::Arc;

    /// A 1.5 mm skin of a box filled with a gyroid: points on the outer
    /// skin trace to the box at level 0, on the inner skin at level -1.5,
    /// on the sheet to nothing.
    #[test]
    fn a_skinned_fill_traces_to_its_box_and_its_sheet() {
        let solid = make_box(&Frame::WORLD, 40.0, 30.0, 20.0).unwrap();
        let mut g = Graph::new();
        let body = g.leaf(Arc::new(BrepDistance::new("in0", &solid).unwrap()));
        let sheet = g.gyroid(10.0, 1.0).unwrap();
        let inner = g.intersection(sheet, body).unwrap();
        let skin = g.shell(body, 1.5).unwrap();
        let root = g.union(inner, skin).unwrap();
        let mut t = Tracer::new(&g);
        let top = t.trace(root, DVec3::new(20.0, 15.0, 20.0));
        assert!(
            matches!(top.source, Source::Leaf { leaf: 0, level, .. } if level == 0.0),
            "{top:?}"
        );
        let inside = t.trace(root, DVec3::new(20.0, 15.0, 18.5));
        assert!(
            matches!(inside.source, Source::Leaf { leaf: 0, level, .. } if level == -1.5),
            "{inside:?}"
        );
        // A point of the sheet well inside the skin.
        let mut eval = PointEval::new();
        let tape = Tape::new(&g, sheet).unwrap();
        let on_sheet = (0..200)
            .map(|i| DVec3::new(10.0 + 0.1 * f64::from(i), 12.0, 9.0))
            .min_by(|a, b| {
                eval.eval(&tape, *a)
                    .abs()
                    .total_cmp(&eval.eval(&tape, *b).abs())
            })
            .unwrap();
        assert_eq!(t.trace(root, on_sheet).source, Source::Free);
    }

    /// A difference flips the level; an offset adds to it; a translation
    /// moves the point; a half space is an exact plane.
    #[test]
    fn differences_offsets_and_moves_are_followed() {
        let solid = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
        let mut g = Graph::new();
        let body = g.leaf(Arc::new(BrepDistance::new("tool0", &solid).unwrap()));
        let grown = g.offset(body, 2.0).unwrap();
        let moved = g.translate(grown, DVec3::new(100.0, 0.0, 0.0)).unwrap();
        let block = g.cuboid(DVec3::splat(200.0)).unwrap();
        let cut = g.difference(block, moved).unwrap();
        let mut t = Tracer::new(&g);
        // The grown box's side x = 112 in the world.
        let s = t.trace(cut, DVec3::new(112.0, 5.0, 5.0));
        match s.source {
            Source::Leaf {
                level, to_local, ..
            } => {
                assert_eq!(level, 2.0);
                assert_eq!(to_local.local(DVec3::new(112.0, 5.0, 5.0)).x, 12.0);
            }
            other => panic!("{other:?}"),
        }
        let mut h = Graph::new();
        let half = h.half_space(DVec3::Z, 3.0).unwrap();
        let up = h.translate(half, DVec3::new(0.0, 0.0, 1.0)).unwrap();
        let s = Tracer::new(&h).trace(up, DVec3::new(0.0, 0.0, 4.0));
        assert_eq!(
            s.source,
            Source::Plane {
                normal: DVec3::Z,
                offset: 4.0
            }
        );
    }
}
