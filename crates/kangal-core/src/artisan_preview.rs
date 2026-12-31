// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the blocks of an open graph show in the 3D view
//! (docs/design/artisan-core.md §16): their points and curves, and of the
//! selected ones the edges of their surfaces and bodies too, and triangles
//! of their fields and meshes. A block
//! switched off (*Show in 3D*) shows nothing.

use crate::artisan::{self, OUTPUT, REFERENCE, TEXTURE};
use crate::artisan_fields::edges_shown;
use crate::artisan_geometry::shape_of;
use crate::command::Overlay;
use crate::doc::FeatureId;
use crate::session::Session;
use kangal_artisan::{GeometryKind, NodeId, Value};
use kangal_kernel::follow::everywhere;
use std::collections::BTreeSet;

const SHOWN: [u8; 3] = [80, 150, 200];
const SELECTED: [u8; 3] = [255, 150, 40];
/// The most segments and points drawn for a graph.
const MOST: usize = 24_000;
/// The most edges of triangles drawn for one field or mesh.
const MOST_TRIANGLE_EDGES: usize = 3_000;
/// No curve is followed closer than this part of its size: one of them
/// must not take the segments of all.
const CLOSEST: f64 = 2e-5;

fn push_shape(out: &mut Overlay, v: &Value, colour: [u8; 3], sag: f64) {
    let Some(shape) = shape_of(v) else {
        let edges = edges_shown(v, MOST_TRIANGLE_EDGES);
        out.coloured.extend(edges.into_iter().map(|e| (e, colour)));
        return;
    };
    for e in shape.solid.edges.iter().filter(|e| !e.seam) {
        let along = [0.0, 0.25, 0.5, 0.75, 1.0].map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k));
        let size = along.map(|p| p.distance(along[0])).into_iter();
        let sag = sag.max(CLOSEST * size.fold(0.0, f64::max));
        let points = e.curve.followed([e.t0, e.t1], sag, &everywhere);
        let pieces = points.windows(2).map(|w| ([w[0], w[1]], colour));
        out.coloured.extend(pieces);
    }
}

impl Session {
    /// The points and curves the blocks of the graph `id` hold, those of
    /// `selected` in the colour of the selection. These are blocks inside the
    /// clusters `path`, each within the one before. No curve is drawn more than
    /// `sag` (mm) off.
    pub fn artisan_preview(
        &self,
        id: FeatureId,
        path: &[NodeId],
        selected: &BTreeSet<NodeId>,
        sag: f64,
    ) -> Overlay {
        let mut out = Overlay::default();
        let Ok(a) = self.artisan(id) else {
            return out;
        };
        let graph = artisan::prepared(&self.cx.doc, a);
        let ev = artisan::run_graph(&graph, false);
        let hidden = &a.graph.layout.hidden;
        let within = match path {
            [] => None,
            _ => crate::artisan_cluster::places(&a.graph.graph, path),
        };
        let selected: BTreeSet<NodeId> = match within {
            Some(ids) => selected
                .iter()
                .filter_map(|n| ids.get(n).copied())
                .collect(),
            None => selected.clone(),
        };
        for n in graph.nodes.iter().filter(|n| !hidden.contains(&n.id)) {
            // The part itself shows what these hold.
            if [OUTPUT, REFERENCE, TEXTURE].contains(&n.ty.as_str()) {
                continue;
            }
            let chosen = selected.contains(&n.id);
            let colour = if chosen { SELECTED } else { SHOWN };
            let trees = ev.nodes.get(&n.id).map(|r| r.data.outputs.values());
            for v in trees.into_iter().flatten().flat_map(|t| t.values()) {
                if out.points.len() + out.coloured.len() > MOST {
                    return out;
                }
                match v {
                    Value::Point(p) if p.is_finite() => out.points.push(*p),
                    Value::Geometry(g) if chosen || g.kind() == GeometryKind::Curve => {
                        push_shape(&mut out, v, colour, sag);
                    }
                    _ => {}
                }
            }
        }
        out
    }
}
