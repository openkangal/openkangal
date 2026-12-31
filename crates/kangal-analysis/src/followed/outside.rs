// SPDX-License-Identifier: AGPL-3.0-or-later
//! The new places of the nodes on the outside: each stays on its vertex, edge or face.

use super::{fault, refuse};
use crate::same_shape::SameShape;
use crate::supports::set;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_field::follow::{ends_of_middles, middle, support_of, Radial};
use kangal_field::vec3::{norm, sub, V3};
use kangal_geom::brep::{Edge, Face, Solid};
use kangal_volmesh::NodeOn;
use std::collections::BTreeMap;

/// Pieces an edge is measured in.
const PIECES: usize = 256;
/// A middle node this near to its edge or face, over the length of its own edge, is on
/// it; others were pulled off it to keep an element good.
const ON: f64 = 1e-6;

/// An edge with the length up to each of many places of it, as a part of the whole.
struct Course<'a> {
    edge: &'a Edge,
    at: Vec<f64>,
}

impl Course<'_> {
    fn of(edge: &Edge) -> Course<'_> {
        let place = |i: usize| edge.eval(Course::t(edge, i as f64));
        let mut at = vec![0.0];
        let mut far = 0.0;
        let mut last = place(0);
        for i in 1..=PIECES {
            let next = place(i);
            far += next.distance(last);
            last = next;
            at.push(far);
        }
        if far > 0.0 {
            at.iter_mut().for_each(|x| *x /= far);
        }
        Course { edge, at }
    }

    fn t(edge: &Edge, piece: f64) -> f64 {
        edge.t0 + (edge.t1 - edge.t0) * piece / PIECES as f64
    }

    /// The place of the edge nearest to `p`, and its share of the length.
    fn share(&self, p: DVec3) -> (f64, DVec3) {
        let e = self.edge;
        let t = e.curve.project_in(p, e.t0, e.t1);
        let piece = (t - e.t0) / (e.t1 - e.t0) * PIECES as f64;
        let i = (piece.max(0.0) as usize).min(PIECES - 1);
        let part = (piece - i as f64).clamp(0.0, 1.0);
        let share = self.at[i] + part * (self.at[i + 1] - self.at[i]);
        (share, e.eval(t))
    }

    fn place(&self, share: f64) -> DVec3 {
        let i = self.at.partition_point(|x| *x <= share);
        let i = i.clamp(1, PIECES) - 1;
        let wide = self.at[i + 1] - self.at[i];
        let part = match wide > 0.0 {
            true => ((share - self.at[i]) / wide).clamp(0.0, 1.0),
            false => 0.0,
        };
        self.edge.eval(Course::t(self.edge, i as f64 + part))
    }
}

/// The new places of all nodes on the outside of `meshed`, the mesh of the first of
/// `solids`; `None` for those inside.
pub(super) fn places(
    meshed: &Meshed,
    solids: [&Solid; 2],
    same: &SameShape,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Option<V3>>, AnalysisError> {
    let mesh = &meshed.mesh;
    let Some(on) = meshed.on().filter(|on| on.len() == mesh.nodes.len()) else {
        return Err(refuse(
            "it is not known where the nodes of the first mesh lie",
        ));
    };
    let place = |n: usize| DVec3::from(mesh.nodes[n]);
    let ends = ends_of_middles(mesh);
    let mut out: Vec<Option<V3>> = vec![None; on.len()];
    // Each middle node after its ends.
    let mut courses: BTreeMap<usize, [Course; 2]> = BTreeMap::new();
    let mut middles: Vec<usize> = Vec::new();
    let mut by_face: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (n, on) in on.iter().enumerate() {
        match *on {
            NodeOn::Interior => {}
            NodeOn::Vertex(v) => {
                let off = place(n) - solids[0].vertices[v];
                let to = solids[1].vertices[same.vertices[v]];
                out[n] = Some((to + off).to_array());
            }
            _ if ends[n].is_some() => middles.push(n),
            NodeOn::Edge(e) => {
                let (f, turned) = same.edges[e];
                let own = courses
                    .entry(e)
                    .or_insert_with(|| [&solids[0].edges[e], &solids[1].edges[f]].map(Course::of));
                let (share, foot) = own[0].share(place(n));
                let share = if turned { 1.0 - share } else { share };
                let to = own[1].place(share) + (place(n) - foot);
                out[n] = Some(to.to_array());
            }
            NodeOn::Face(f) => by_face.entry(f).or_default().push(n),
        }
    }
    for (f, nodes) in by_face {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let faces = [&solids[0].faces[f], &solids[1].faces[same.faces[f]]];
        let of_face = mesh.node_sets.get(&set(f)).into_iter().flatten();
        let rim: Vec<usize> = of_face
            .map(|n| *n as usize)
            .filter(|n| ends[*n].is_none() && out[*n].is_some())
            .collect();
        on_face(meshed, faces, &rim, &nodes, &mut out, stopped)?;
    }
    for n in middles {
        let Some([a, b]) = ends[n].map(|e| e.map(|n| n as usize)) else {
            continue;
        };
        let (Some(to_a), Some(to_b)) = (out[a], out[b]) else {
            return Err(refuse("an edge of an element leaves the outside"));
        };
        let was = [mesh.nodes[n], mesh.nodes[a], mesh.nodes[b]];
        let to = DVec3::from(middle(was, [to_a, to_b]));
        let near = ON * place(a).distance(place(b));
        let to = match on[n] {
            NodeOn::Edge(e) => {
                let (old, new) = (&solids[0].edges[e], &solids[1].edges[same.edges[e].0]);
                let foot = |e: &Edge, p: DVec3| e.eval(e.curve.project_in(p, e.t0, e.t1));
                match foot(old, place(n)).distance(place(n)) <= near {
                    true => foot(new, to),
                    false => to,
                }
            }
            NodeOn::Face(f) => {
                let [old, new] = [&solids[0].faces[f], &solids[1].faces[same.faces[f]]];
                match old.surface.distance(place(n)) <= near {
                    true => new.surface.closest(to).1,
                    false => to,
                }
            }
            _ => to,
        };
        out[n] = Some(to.to_array());
    }
    let good = |p: &V3| p.iter().all(|x| x.is_finite());
    match out.iter().flatten().all(good) {
        true => Ok(out),
        false => Err(refuse("a node has no place on the changed part")),
    }
}

/// The corners `nodes` on the first of `faces`, whose edges have the corners `rim`: they
/// go smoothly with these, and then onto the second face.
fn on_face(
    meshed: &Meshed,
    [old, new]: [&Face; 2],
    rim: &[usize],
    nodes: &[usize],
    out: &mut [Option<V3>],
    stopped: &dyn Fn() -> bool,
) -> Result<(), AnalysisError> {
    let mesh = &meshed.mesh;
    if rim.is_empty() {
        // A whole ball or ring: the same place on it.
        if std::mem::discriminant(&old.surface) != std::mem::discriminant(&new.surface) {
            return Err(refuse("a closed face has become one of another kind"));
        }
        for n in nodes {
            let p = DVec3::from(mesh.nodes[*n]);
            let (uv, foot) = old.surface.closest(p);
            out[*n] = Some((new.surface.eval(uv) + (p - foot)).to_array());
        }
        return Ok(());
    }
    let at: Vec<V3> = rim.iter().map(|n| mesh.nodes[*n]).collect();
    let goes = |n: &usize| Some(sub(out[*n]?, mesh.nodes[*n]));
    let moves: Vec<V3> = rim.iter().filter_map(goes).collect();
    // Of a rim with very many nodes; they go onto the face in any case.
    let near = 1e-3 * kangal_field::largest(moves.iter().map(|d| norm(*d)));
    let radial = Radial::through(&at, &moves, support_of(&at), near, stopped).map_err(fault)?;
    for n in nodes {
        let p = DVec3::from(mesh.nodes[*n]);
        let off = p - old.surface.closest(p).1;
        let to = p + DVec3::from(radial.at(mesh.nodes[*n])) - off;
        out[*n] = Some((new.surface.closest(to).1 + off).to_array());
    }
    Ok(())
}
