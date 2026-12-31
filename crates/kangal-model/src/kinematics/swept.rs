// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space a component takes while a mechanism moves (docs/design/
//! kinematics.md "Swept Volume"): the union of its solids at every position,
//! as a triangle mesh. The union is not made of the solids themselves, whose
//! hundreds of cuts nearly along each other no boolean survives, but of
//! their distance functions, which join by the least one; the surface is
//! found on a grid of cells.

use super::range::{go_on, moved, Position};
use crate::asm_flexible::AsBuilt;
use crate::implicit;
use crate::product::{part_of, ComponentId, Product};
use crate::progress;
use glam::DVec3;
use kangal_implicit::{BrepDistance, DistanceKind, DistanceLeaf, Graph, Tape};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;
use kangal_mesh::Quality;
use std::sync::Arc;

/// Surface cells the mesh may have before its cells are made larger.
const MOST_CELLS: usize = 1_500_000;
/// How often they are made twice as large.
const COARSER: usize = 4;

/// The swept space.
#[derive(Clone, Debug)]
pub struct SweptSpace {
    pub mesh: Mesh,
    /// As a binary STL file.
    pub stl: Vec<u8>,
    /// mm3.
    pub volume: f64,
    pub bounds: (DVec3, DVec3),
    /// The cell used: at least the one asked for.
    pub cell: f64,
    /// The furthest any corner of the component's box goes from one position
    /// to the next: the space between two positions is not filled.
    pub stride: f64,
}

type Bounds = (DVec3, DVec3);

/// The least distance of `p` to the solids at any position.
#[derive(Debug)]
struct Union {
    solids: Vec<(BrepDistance, Bounds)>,
    /// From the product at each position back to where the solids are.
    back: Vec<Transform>,
    bounds: Bounds,
}

/// How far `p` is outside the box, 0 inside.
fn outside((lo, hi): &Bounds, p: DVec3) -> f64 {
    (*lo - p).max(p - *hi).max(DVec3::ZERO).length()
}

impl Union {
    /// The nearest solid: which, seen from where, and its distance.
    fn nearest(&self, p: DVec3) -> (usize, usize, f64) {
        let mut best = (0, 0, f64::INFINITY);
        for (k, back) in self.back.iter().enumerate() {
            let q = back.point(p);
            for (s, (solid, bounds)) in self.solids.iter().enumerate() {
                // Not nearer than its box.
                if outside(bounds, q) >= best.2 {
                    continue;
                }
                let d = solid.eval(q);
                if d < best.2 {
                    best = (k, s, d);
                }
            }
        }
        best
    }
}

impl DistanceLeaf for Union {
    fn name(&self) -> &str {
        "swept"
    }

    /// Exact outside; inside, the way to the nearest surface is at least
    /// the deepest one says.
    fn kind(&self) -> DistanceKind {
        DistanceKind::Bound
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.nearest(p).2
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let (k, s, d) = self.nearest(p);
        let back = &self.back[k];
        let g = self.solids[s].0.gradient(back.point(p));
        (d, back.inverse().vector(g))
    }

    fn bounds(&self) -> Option<Bounds> {
        Some(self.bounds)
    }
}

fn corners((lo, hi): Bounds) -> [DVec3; 8] {
    std::array::from_fn(|i| {
        let pick = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
        DVec3::new(
            pick(1, lo.x, hi.x),
            pick(2, lo.y, hi.y),
            pick(4, lo.z, hi.z),
        )
    })
}

fn around(points: impl Iterator<Item = DVec3>) -> Option<Bounds> {
    points.fold(None, |b, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((lo.min(p), hi.max(p)))
    })
}

/// The space component `c` takes at `positions`, in cells of `cell` mm.
/// Refused with a text key: nothing solid, an imported mesh, cancelled.
pub fn sweep(
    p: &Product,
    built: &AsBuilt,
    c: ComponentId,
    positions: &[Position],
    cell: f64,
) -> Result<SweptSpace, &'static str> {
    let parts = built.parts(p, c);
    let shapes = (built.shapes.iter()).filter(|s| parts.contains(&part_of(s.feature)));
    let mut solids = Vec::new();
    let mut boxed: Vec<DVec3> = Vec::new();
    for s in shapes {
        if s.is_mesh() {
            return Err("err_kin_swept_mesh");
        }
        if s.solid.kind() != Some(BodyKind::Solid) {
            continue;
        }
        let d = BrepDistance::new("swept", &s.solid).map_err(|_| "err_kin_swept_solid")?;
        let bounds = d.bounds().ok_or("err_kin_swept_solid")?;
        // The box of a distance has room to spare, that of the triangles none.
        boxed.extend(corners(s.mesh.bounds().unwrap_or(bounds)));
        solids.push((d, bounds));
    }
    let to: Vec<Transform> = (positions.iter())
        .map(|at| moved(built, &at.machine, c))
        .collect();
    let roomy: Vec<DVec3> = solids.iter().flat_map(|(_, b)| corners(*b)).collect();
    let bounds = around(to.iter().flat_map(|t| roomy.iter().map(|v| t.point(*v))));
    let bounds = bounds.ok_or("err_kin_swept_solid")?;
    let stride = (to.windows(2))
        .flat_map(|w| {
            boxed
                .iter()
                .map(|v| w[0].point(*v).distance(w[1].point(*v)))
        })
        .fold(0.0, f64::max);

    let operation = progress::current();
    if !go_on(operation.as_deref(), 0, 1) {
        return Err("err_kin_cancelled");
    }
    let mut graph = Graph::new();
    let root = graph.leaf(Arc::new(Union {
        solids,
        back: to.iter().map(Transform::inverse).collect(),
        bounds,
    }));
    let tape = Tape::new(&graph, root).map_err(|_| "err_kin_swept_mesh_failed")?;
    let made = implicit::mesh_within(&tape, bounds, cell, Quality::Export, MOST_CELLS, COARSER);
    let (made, _) = made.map_err(|_| "err_kin_swept_mesh_failed")?;
    if made.mesh.triangles.is_empty() {
        return Err("err_kin_swept_mesh_failed");
    }
    Ok(SweptSpace {
        volume: made.mesh.volume(),
        bounds: made.mesh.bounds().unwrap_or(bounds),
        stl: made.mesh.to_stl("swept volume"),
        mesh: implicit::display(&made.mesh),
        cell: made.cell,
        stride,
    })
}
