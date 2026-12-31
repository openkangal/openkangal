// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that stand off the face they belong to, told where bodies can meet
//! (docs/design/impact.md, "Contact"). The mesher pulls a middle node of a coarse
//! round edge back to its chord, so that no element folds; in a hole it then
//! stands in the air. A blow measures from the nodes, so a narrow gap begins too
//! small there, or as an overlap that nobody drew.

use crate::supports::nodes;
use glam::DVec3;
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::solid_distance::SolidDistance;
use kangal_geom::surface::Surface;
use std::collections::BTreeMap;

/// mm: less is the rounding of what is drawn.
const SEEN: f64 = 1e-3;
/// A gap that begins too small by more than this part of it is told.
const SHARE: f64 = 0.05;
/// Looked at in so many places on the way from the face to the node, so that one
/// that has come out behind a thin body is seen too.
const PLACES: u32 = 4;

/// A body of a blow.
pub(crate) struct Own<'a> {
    pub name: &'a str,
    pub solid: &'a Solid,
    /// `None`: a wall or a bar, whose nodes the mesher does not pull.
    pub mesh: Option<&'a Mesh>,
}

/// What stands off one face towards one body.
struct Narrowed {
    count: usize,
    /// The largest, mm, and there the gap as drawn and the place on the face.
    by: f64,
    gap: f64,
    at: DVec3,
}

/// The nodes that stand off the drawn faces of `solid`: the face, the place on it
/// and where the node is.
fn off(solid: &Solid, mesh: &Mesh) -> Vec<(FaceId, DVec3, DVec3)> {
    // A node of a rim belongs to several faces and may lie on one of them.
    let mut most: BTreeMap<u32, (FaceId, DVec3, DVec3)> = BTreeMap::new();
    for (f, face) in solid.faces.iter().enumerate() {
        for &n in nodes(mesh, f).unwrap_or_default() {
            let p = DVec3::from(mesh.nodes[n as usize]);
            let foot = face.surface.closest(p).1;
            let least = most.get(&n).map_or(SEEN, |m| m.1.distance(m.2));
            if foot.distance(p) > least {
                most.insert(n, (f, foot, p));
            }
        }
    }
    most.into_values().collect()
}

/// By face, how the gap to the body `to` is smaller than drawn.
fn narrowed(off: &[(FaceId, DVec3, DVec3)], to: &SolidDistance) -> BTreeMap<FaceId, Narrowed> {
    let mut out: BTreeMap<FaceId, Narrowed> = BTreeMap::new();
    for &(face, foot, p) in off {
        // A body too far away for this node is not looked at more closely.
        let gap = to.signed_distance(foot);
        if gap * SHARE > foot.distance(p) {
            continue;
        }
        let way = (1..=PLACES).map(|k| foot.lerp(p, f64::from(k) / f64::from(PLACES)));
        let least = way.map(|x| to.signed_distance(x)).fold(gap, f64::min);
        // The change of the gap, not the way of the node: one that moves along the
        // other body, or away from it, brings nothing nearer.
        let by = gap - least;
        if by <= SEEN.max(SHARE * gap.abs()) {
            continue;
        }
        let own = out.entry(face).or_insert(Narrowed {
            count: 0,
            by: 0.0,
            gap,
            at: foot,
        });
        own.count += 1;
        if by > own.by {
            (own.by, own.gap, own.at) = (by, gap, foot);
        }
    }
    out
}

/// What to say of the gaps that begin smaller than they are drawn. The pairs
/// `apart` do not touch.
pub(crate) fn warnings(bodies: &[Own], apart: &[[usize; 2]]) -> Vec<String> {
    let mut out = Vec::new();
    let mut others: Vec<Option<SolidDistance>> = bodies.iter().map(|_| None).collect();
    for (a, own) in bodies.iter().enumerate() {
        let Some(mesh) = own.mesh else { continue };
        let off = off(own.solid, mesh);
        if off.is_empty() {
            continue;
        }
        for (b, other) in bodies.iter().enumerate() {
            if a == b || apart.iter().any(|p| *p == [a, b] || *p == [b, a]) {
                continue;
            }
            if others[b].is_none() {
                others[b] = SolidDistance::of_body(other.solid).ok();
            }
            let Some(to) = &others[b] else {
                out.push(format!(
                    "Warning: {} nodes of {} stand off its drawn faces, and how near that brings \
                     them to {} could not be found: a narrow gap between the two may begin too \
                     small. Take smaller elements on its round faces",
                    off.len(),
                    own.name,
                    other.name
                ));
                continue;
            };
            for (face, n) in narrowed(&off, to) {
                let surface = &own.solid.faces[face].surface;
                out.push(told([own, other], surface, &n));
            }
        }
    }
    out
}

fn told([own, other]: [&Own; 2], surface: &Surface, n: &Narrowed) -> String {
    let face = match surface {
        Surface::Cylinder(c) => format!("the round face of radius {:.3} mm", c.radius),
        _ => "the face".to_owned(),
    };
    let gap = match n.gap > SEEN {
        true => format!("the gap there is {:.3} mm as drawn", n.gap),
        false => "there the two touch or overlap as drawn".to_owned(),
    };
    // Between solids an overlap is pushed out in the first step; walls and bars
    // keep the distance they begin with.
    let does = match (n.by > n.gap, own.mesh.is_some() && other.mesh.is_some()) {
        (true, true) => {
            "So they overlap at the start more than drawn, and can be pushed apart with a force \
             and an energy that are not real"
        }
        (true, false) => "So they touch from the start, and the gap that is drawn is not there",
        (false, _) => "So they meet too early there",
    };
    let [x, y, z] = n.at.to_array();
    format!(
        "Warning: nodes of the mesh of {} on {face} near ({x:.1}, {y:.1}, {z:.1}) mm stand off \
         the drawn face, {} in all, up to {:.3} mm nearer to {}; {gap}. {does}. Take smaller \
         elements on this face",
        own.name, n.count, n.by, other.name
    )
}

#[cfg(test)]
#[path = "off_face_tests.rs"]
mod tests;
