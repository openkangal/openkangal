// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings of bricks round the holes of a sweep. The start is meshed with wider holes, and the
//! room between is filled with circles of squares. All points of a ray stand at one angle.
//!
//! Design: `docs/design/mesh-rings.md`.

use super::section::Section;
use super::way::{Link, Way};
use crate::rings::{arm, hole, on_edge, Rings};
use crate::{Bias, EdgeDivisions, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::curve::Curve;
use kangal_geom::surface::Surface;
use std::collections::BTreeSet;

/// Places looked at along an edge near a hole.
const LOOKS: usize = 32;

/// A hole with rings: its loop on the start, its axis and the radii.
pub(super) struct Ringed {
    pub at: usize,
    centre: DVec3,
    radii: Vec<f64>,
}

/// The holes that get rings, and what to say of the others.
pub(super) fn holes(solid: &Solid, opts: &MeshOptions, way: &Way) -> (Vec<Ringed>, Vec<String>) {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    for (at, links) in way.loops.iter().enumerate() {
        let of = |r: &&Rings| links.iter().all(|l| r.faces.contains(&l.face));
        let Some(rings) = opts.rings.iter().rev().find(of) else {
            continue;
        };
        match ringed(solid, opts, way, at, rings) {
            Some(found) => out.push(found),
            None => notes.push(format!(
                "no rings round the hole at {}: there is no room, or its ends are not square to it",
                opts.face_name(links[0].face)
            )),
        }
    }
    (out, notes)
}

fn ringed(
    solid: &Solid,
    opts: &MeshOptions,
    way: &Way,
    at: usize,
    rings: &Rings,
) -> Option<Ringed> {
    let links = &way.loops[at];
    let axis = hole(solid, links[0].face)?;
    let round = |l: &Link| {
        let ends = [l.low.edge, l.high.edge].map(|e| &solid.edges[e]);
        ends.iter()
            .all(|e| on_edge(e, axis, rings.around).is_some())
    };
    if !links.iter().all(round) || !matches!(solid.faces[way.from].surface, Surface::Plane(_)) {
        return None;
    }
    let Curve::Circle(circle) = &solid.edges[links[0].low.edge].curve else {
        return None;
    };
    let centre = circle.center;
    let mut room = f64::INFINITY;
    for (other, own) in way.loops.iter().enumerate().filter(|(o, _)| *o != at) {
        let edges = own.iter().map(|l| &solid.edges[l.low.edge]);
        let places = edges.flat_map(|e| {
            (0..=LOOKS).map(|i| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / LOOKS as f64))
        });
        let near = places
            .map(|p| p.distance(centre))
            .fold(f64::INFINITY, f64::min);
        let has_rings = opts.rings.iter().any(|r| r.faces.contains(&own[0].face));
        // Two holes with rings share the room between them.
        let free = match has_rings && other != 0 {
            true => axis.radius + 0.5 * (near - axis.radius) - 0.25 * opts.size,
            false => near - 0.5 * opts.size,
        };
        room = room.min(free);
    }
    let mut radii = rings.radii(axis.radius);
    radii.retain(|r| *r <= room);
    (radii.len() > 1).then_some(Ringed { at, centre, radii })
}

/// `solid` with the holes as wide as their last rings, and `opts` with the elements round
/// them.
pub(super) fn widened(
    solid: &Solid,
    opts: &MeshOptions,
    way: &Way,
    holes: &[Ringed],
) -> (Solid, MeshOptions) {
    let (mut solid, mut opts) = (solid.clone(), opts.clone());
    for h in holes {
        let links = &way.loops[h.at];
        let Some(axis) = hole(&solid, links[0].face).copied() else {
            continue;
        };
        let around = opts.rings.iter().rev();
        let around = around.clone().find(|r| r.faces.contains(&links[0].face));
        let around = around.map_or(Rings::AROUND_LIMITS[0], |r| r.around);
        let [from, to] = [h.radii[0], h.radii[h.radii.len() - 1]];
        let out = |p: DVec3| arm(p, axis.frame.origin, axis.frame.z) * (to / from - 1.0);
        let sides = links
            .iter()
            .flat_map(|l| [l.low, l.high, l.ups[0], l.ups[1]]);
        let edges: BTreeSet<usize> = sides.map(|c| c.edge).collect();
        for l in links {
            let edge = l.low.edge;
            if let Some(count) = on_edge(&solid.edges[edge], &axis, around) {
                opts.divisions.retain(|d| d.edge != edge);
                opts.divisions.push(EdgeDivisions {
                    edge,
                    count,
                    bias: Bias::Even,
                });
            }
        }
        let mut ends = BTreeSet::new();
        for e in edges {
            let edge = &mut solid.edges[e];
            ends.extend([edge.start, edge.end]);
            match &mut edge.curve {
                Curve::Circle(c) => c.radius = to,
                Curve::Line(l) => l.origin += out(l.origin),
                _ => {}
            }
        }
        for v in ends {
            let moved = out(solid.vertices[v]);
            solid.vertices[v] += moved;
        }
        for l in links {
            if let Surface::Cylinder(c) = &mut solid.faces[l.face].surface {
                c.radius = to;
            }
        }
    }
    (solid, opts)
}

/// Fills the rings: the outlines of the holes come to their true places.
pub(super) fn fill(section: &mut Section, holes: &[Ringed]) {
    for h in holes {
        let Section {
            points,
            cells,
            rims,
            ..
        } = section;
        let rims = &mut rims[h.at];
        let last = h.radii[h.radii.len() - 1];
        // The outermost circle, each point once, in the order of the loop.
        let mut outer: Vec<u32> = Vec::new();
        for rim in rims.iter() {
            outer.extend(&rim.nodes[..rim.nodes.len() - 1]);
        }
        let n = outer.len();
        let mut circle = outer.clone();
        for r in h.radii.iter().rev().skip(1) {
            let first = points.len() as u32;
            for v in &outer {
                let from = points[*v as usize] - h.centre;
                points.push(h.centre + from * (r / last));
            }
            for i in 0..n {
                let next = (i + 1) % n;
                // The loop has the material on its left.
                cells.push(vec![
                    first + i as u32,
                    first + next as u32,
                    circle[next],
                    circle[i],
                ]);
            }
            circle = (first..first + n as u32).collect();
        }
        let mut at = 0;
        for rim in rims.iter_mut() {
            for (k, v) in rim.nodes.iter_mut().enumerate() {
                *v = circle[(at + k) % n];
            }
            at += rim.nodes.len() - 1;
        }
    }
}
