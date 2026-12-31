// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body that stands in a structure several times is meshed once: the others get
//! its mesh, turned and shifted (docs/design/mesh-shared.md, "Equal bodies").

use crate::{MeshSpec, Meshed};
use glam::{DMat3, DVec2, DVec3};
use kangal_geom::brep::{Edge, Face, Solid};
use kangal_geom::transform::Transform;

/// Places of two copies agree to this part of the size.
const SAME: f64 = 1e-8;
/// Normals of two copies agree to this.
const SAME_WAY: f64 = 1e-6;
/// Points this near to a line, as a part of the size, do not fix a turn.
const IN_LINE: f64 = 1e-3;

/// The motion that brings `a` onto `b`, when they are copies whose vertices, edges
/// and faces are numbered alike, as the instances of a part are. A mirrored copy is
/// none.
pub fn rigid_copy(a: &Solid, b: &Solid) -> Option<Transform> {
    if !alike(a, b) {
        return None;
    }
    let from: Vec<DVec3> = places(a).collect();
    let to: Vec<DVec3> = places(b).collect();
    let far = |all: &[DVec3], measure: &dyn Fn(DVec3) -> f64| {
        (0..all.len()).max_by(|i, k| measure(all[*i]).total_cmp(&measure(all[*k])))
    };
    // Three points far apart: the first, the one farthest from it, and the one
    // farthest from the line through both.
    let first = *from.first()?;
    let second = far(&from, &|p| p.distance_squared(first))?;
    let size = from[second].distance(first);
    let along = (from[second] - first).try_normalize()?;
    let beside = |p: DVec3| (p - first).cross(along).length();
    let third = far(&from, &beside)?;
    if beside(from[third]) <= IN_LINE * size {
        return None;
    }
    let frame = |all: &[DVec3]| -> Option<DMat3> {
        let x = (all[second] - all[0]).try_normalize()?;
        let z = x.cross(all[third] - all[0]).try_normalize()?;
        Some(DMat3::from_cols(x, z.cross(x), z))
    };
    let rot = frame(&to)? * frame(&from)?.transpose();
    let motion = Transform::from_parts(rot, to[0] - rot * first)?;
    let near = SAME * size;
    let same = |(p, q): (&DVec3, &DVec3)| motion.point(*p).distance(*q) <= near;
    let faces = a.faces.iter().zip(&b.faces);
    let good = from.iter().zip(&to).all(same)
        && faces
            .into_iter()
            .all(|(f, g)| lies_on(a, f, g, &motion, near));
    good.then_some(motion)
}

/// Are vertices, edges and faces joined in the same way?
fn alike(a: &Solid, b: &Solid) -> bool {
    let ends = |e: &Edge| (e.start, e.end, e.seam);
    let same_edge = |(e, f): (&Edge, &Edge)| ends(e) == ends(f);
    let same_face = |(f, g): (&Face, &Face)| {
        f.loops.len() == g.loops.len()
            && f.loops.iter().zip(&g.loops).all(|(l, m)| {
                l.len() == m.len()
                    && l.iter()
                        .zip(m)
                        .all(|(c, d)| (c.edge, c.reversed) == (d.edge, d.reversed))
            })
    };
    a.vertices.len() == b.vertices.len()
        && a.edges.len() == b.edges.len()
        && a.faces.len() == b.faces.len()
        && a.shells.len() == b.shells.len()
        && a.lumps.len() == b.lumps.len()
        && a.edges.iter().zip(&b.edges).all(same_edge)
        && a.faces.iter().zip(&b.faces).all(same_face)
}

/// The vertices and three points inside of each edge.
fn places(s: &Solid) -> impl Iterator<Item = DVec3> + '_ {
    let inside = |e: &Edge| [0.25, 0.5, 0.75].map(|part| e.eval(e.t0 + part * (e.t1 - e.t0)));
    let own = s.vertices.iter().copied();
    own.chain(s.edges.iter().flat_map(inside))
}

/// Do points of the surface of `f` lie on that of `g`, with the material on the same
/// side? Their edges agree already, so it is the inside that counts.
fn lies_on(a: &Solid, f: &Face, g: &Face, motion: &Transform, near: f64) -> bool {
    let rim: Vec<DVec2> = (f.loops.iter().flatten())
        .map(|c| {
            let e = &a.edges[c.edge];
            f.surface.project(e.eval(0.5 * (e.t0 + e.t1)))
        })
        .collect();
    if rim.is_empty() {
        // A whole sphere or torus.
        return same_place(f, g, DVec2::ZERO, motion, near)
            && same_place(f, g, DVec2::splat(1.0), motion, near);
    }
    let middle = rim.iter().sum::<DVec2>() / rim.len() as f64;
    let half = |p: &DVec2| same_place(f, g, 0.5 * (*p + middle), motion, near);
    same_place(f, g, middle, motion, near) && rim.iter().all(half)
}

fn same_place(f: &Face, g: &Face, uv: DVec2, motion: &Transform, near: f64) -> bool {
    let p = motion.point(f.surface.eval(uv));
    let there = g.surface.project(p);
    g.surface.eval(there).distance(p) <= near
        && g.normal(there).distance(motion.direction(f.normal(uv))) <= SAME_WAY
}

impl MeshSpec {
    /// Does nothing in it depend on where the body stands?
    pub fn is_of_the_body_alone(&self) -> bool {
        let d = &self.detail;
        d.influences.is_empty() && d.bodies.is_empty() && d.turned.is_none()
    }
}

impl Meshed {
    /// Another body gets this mesh, brought there by `motion`; `whose`: the name of the
    /// one it was made for. `None` for a mesh whose remarks belong to places of that one.
    pub fn moved(&self, motion: &Transform, whose: &str) -> Option<Meshed> {
        if motion.is_mirror() || !self.unmet().is_empty() {
            return None;
        }
        let mut mesh = (*self.mesh).clone();
        for p in &mut mesh.nodes {
            *p = motion.point(DVec3::from(*p)).to_array();
        }
        let mut stats = self.stats().clone();
        stats.seconds = [0.0; 5];
        if !stats.notes.is_empty() {
            let told = format!("the mesh is that of {whose}: places told here are on it");
            stats.notes.push(told);
        }
        Some(Meshed::from_parts(mesh, stats, Vec::new()).lying_as(self))
    }
}
