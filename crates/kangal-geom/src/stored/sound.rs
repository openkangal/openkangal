// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a body read from a file holds together, asked in one pass over
//! its topology (docs/design/kept-geometry.md, "Checks on reading").
//!
//! The file may come from anybody, and a right checksum says only that
//! nobody changed it by accident. The whole checker ([`crate::check_body`])
//! takes as long as opening the part; this asks what the operations rely on
//! without looking: closed loops, every edge used as a body of its kind uses
//! it, every face in one shell, edges that stay on their curves. What it
//! refuses the checker refuses too, so a body the program made passes. A
//! body of another shape than its features make also passes: that is seen by
//! computing again.
//!
//! A few additions per edge and face, and nothing evaluated but lines,
//! circles and ellipses at the two ends of an edge.

use super::bytes::Damaged;
use crate::brep::{BodyKind, Edge, Solid};
use crate::curve::Curve;
use crate::geom::Mesh;
use glam::DVec3;

/// Wider than the tolerances of the checker, of this version or an earlier
/// one: a body that passed it is never refused for rounding.
const ROUGH: f64 = 1e-6;
/// How far a point of a mesh may lie off the face it is of, mm.
const OFF: f64 = 1e-3;
/// So many faces of a mesh are held against their surfaces.
const LOOKED_AT: usize = 256;

/// Whether `s` holds together as the kind of body it says it is. An empty
/// one does: it stands beside a texture, whose shape is its mesh.
pub fn body(s: &Solid) -> Result<(), Damaged> {
    if s.edges.iter().any(|e| !stays_on_curve(s, e)) {
        return Err(Damaged("an edge that leaves its curve or its ends"));
    }
    match s.kind() {
        None | Some(BodyKind::Wire | BodyKind::Point) => Ok(()),
        Some(BodyKind::Sheet) => faces(s, false),
        Some(BodyKind::Solid) => faces(s, true),
    }
}

fn stays_on_curve(s: &Solid, e: &Edge) -> bool {
    let on = match (e.curve.period(), e.curve.domain()) {
        (Some(period), _) => e.t1 - e.t0 <= period + ROUGH * period.max(1.0),
        (None, Some([lo, hi])) => {
            let more = ROUGH * (hi - lo).max(1.0);
            e.t0 >= lo - more && e.t1 <= hi + more
        }
        (None, None) => true,
    };
    // Other curves take longer to evaluate.
    let is_quick = matches!(
        e.curve,
        Curve::Line(_) | Curve::Circle(_) | Curve::Ellipse(_)
    );
    let ends = |t: f64, v: usize| {
        let at = s.vertices[v];
        let near = 2.0 * e.reach() + ROUGH * (1.0 + at.abs().max_element());
        e.eval(t).distance(at) <= near
    };
    on && (!is_quick || (ends(e.t0, e.start) && ends(e.t1, e.end)))
}

/// The rules of faces, of a solid (`closed`) or a sheet.
fn faces(s: &Solid, closed: bool) -> Result<(), Damaged> {
    // How often each edge is used forwards and backwards.
    let mut uses = vec![[0_u32; 2]; s.edges.len()];
    for f in &s.faces {
        if f.loops.is_empty() {
            return Err(Damaged("a face without a boundary"));
        }
        for l in &f.loops {
            let Some(last) = l.last() else {
                return Err(Damaged("an empty boundary"));
            };
            let mut at = s.coedge_end(*last);
            for ce in l {
                if s.coedge_start(*ce) != at {
                    return Err(Damaged("a boundary that is not closed"));
                }
                at = s.coedge_end(*ce);
                uses[ce.edge][usize::from(ce.reversed)] += 1;
            }
        }
    }
    let is_used = |u: &[u32; 2]| *u == [1, 1] || (!closed && u[0] + u[1] == 1);
    if !uses.iter().all(is_used) {
        return Err(Damaged("an edge that does not join two faces"));
    }
    let shells = s.shells.iter().map(|x| x.faces.as_slice());
    if !each_once(s.faces.len(), shells) {
        return Err(Damaged("a face that is not in one shell"));
    }
    let lumps = s.lumps.iter().map(|x| x.shells.as_slice());
    if closed && !each_once(s.shells.len(), lumps) {
        return Err(Damaged("a shell that is not in one lump"));
    }
    Ok(())
}

/// Whether each of `count` things is in one of `groups`, none of them empty.
fn each_once<'a>(count: usize, mut groups: impl Iterator<Item = &'a [usize]>) -> bool {
    let mut seen = vec![false; count];
    let own = |group: &[usize]| {
        !group.is_empty()
            && group
                .iter()
                .all(|&i| !std::mem::replace(&mut seen[i], true))
    };
    count > 0 && groups.all(own) && seen.iter().all(|s| *s)
}

/// Whether `m` is a picture of `s`: every face has triangles and every edge
/// that is seen its line, and those looked at lie where the body does. `m`
/// was read for the counts of `s` ([`super::mesh::read`]).
pub fn is_mesh_of(m: &Mesh, s: &Solid) -> bool {
    let near = OFF + 2.0 * s.accuracy();
    // One triangle of each face, from the middle of the list where it can be.
    let mut of_face: Vec<Option<DVec3>> = vec![None; s.faces.len()];
    let half = m.tris.len() / 2;
    for t in m.tris[half..].iter().chain(&m.tris[..half]) {
        of_face[t.face as usize].get_or_insert(t.p[0]);
    }
    let mut lines = vec![false; s.edges.len()];
    for (ends, e) in m.edges.iter().zip(&m.edge_of) {
        let edge = &s.edges[*e as usize];
        // The first piece of an edge begins at one of its ends.
        if !std::mem::replace(&mut lines[*e as usize], true) {
            let at = [edge.start, edge.end].map(|v| s.vertices[v].distance(ends[0]));
            if at[0].min(at[1]) > near {
                return false;
            }
        }
    }
    let drawn = |(e, line): (&Edge, &bool)| e.seam || *line;
    if !s.edges.iter().zip(&lines).all(drawn) {
        return false;
    }
    let step = s.faces.len().div_ceil(LOOKED_AT).max(1);
    let all = of_face.iter().zip(&s.faces).enumerate();
    let mut fits = all.map(|(k, (p, f))| match p {
        None => false,
        Some(p) => k % step != 0 || f.surface.distance(*p) <= near,
    });
    fits.all(|x| x)
}

#[cfg(test)]
#[path = "sound_tests.rs"]
mod tests;
