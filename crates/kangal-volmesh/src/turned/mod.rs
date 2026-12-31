// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two sides of a part that are copies of each other, turned about an axis or
//! shifted: the cuts of a sector of a wheel, the faces two bodies share. They get the same surface mesh, so what crosses
//! them is tied node to node.
//!
//! The skin of the first side is copied onto the second ([`start`]). From then on
//! whatever changes one side, a split or a flip, changes the other at once
//! ([`follow`]), also when the inside asked for it. Vertices of the sides are not
//! moved for better elements. When the sides cannot be kept alike they are
//! meshed apart, and the notes say so: the mesh is as good as any other.
//!
//! Design: `docs/design/mesh-turned-sides.md`.

mod follow;
mod start;

pub(crate) use start::is_copy;

use crate::mesher::{Mesher, On};
use crate::HashMap;
use glam::{DQuat, DVec3};
use kangal_geom::brep::FaceId;

/// Faces that a turn brings onto others.
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    /// The axis: a point on it and its direction.
    pub point: DVec3,
    pub direction: DVec3,
    /// Right-handed about it, radians.
    pub angle: f64,
    /// Added after the turn.
    pub shift: DVec3,
    /// Each face with the one it lands on.
    pub faces: Vec<[FaceId; 2]>,
}

impl Turned {
    /// Where the twin of `p` on side `side` (0: the first) is.
    fn across(&self, p: DVec3, side: usize) -> DVec3 {
        let angle = [self.angle, -self.angle][side];
        let turn = DQuat::from_axis_angle(self.direction.normalize_or(DVec3::Z), angle);
        let [before, after] = [[DVec3::ZERO, self.shift], [-self.shift, DVec3::ZERO]][side];
        self.point + turn * (p + before - self.point) + after
    }
}

/// What belongs together on the two sides, seen from each: entry 0 leads from
/// the first side to the second. What lies on the axis is its own twin.
#[derive(Clone)]
pub(crate) struct Twins {
    turned: Turned,
    faces: [HashMap<u32, u32>; 2],
    edges: [HashMap<u32, u32>; 2],
    vertices: [HashMap<u32, u32>; 2],
}

impl Twins {
    fn pair_vertices(&mut self, side: usize, v: u32, twin: u32) {
        self.vertices[side].insert(v, twin);
        self.vertices[1 - side].insert(twin, v);
    }

    /// The twins of `v` on the other side; `None` when one has none.
    fn twins_of<const N: usize>(&self, side: usize, v: [u32; N]) -> Option<[u32; N]> {
        let twins = v.map(|v| self.vertices[side].get(&v).copied());
        let known = twins.iter().all(Option::is_some);
        known.then(|| twins.map(|v| v.unwrap_or_default()))
    }
}

impl Mesher<'_> {
    /// Does what lies `on` this belong to one of the two sides?
    pub(crate) fn is_twinned(&self, on: On) -> bool {
        self.twins.as_ref().is_some_and(|t| match on {
            On::Face(f) => t.faces.iter().any(|m| m.contains_key(&f)),
            On::Edge(e) => t.edges.iter().any(|m| m.contains_key(&e)),
            _ => false,
        })
    }

    /// Is face `f` one whose skin is copied?
    pub(crate) fn is_second_side(&self, f: u32) -> bool {
        (self.twins.as_ref()).is_some_and(|t| t.faces[1].contains_key(&f))
    }

    /// From here on the sides are meshed each for itself.
    fn part_twins(&mut self, why: &str) {
        if self.twins.take().is_some() {
            self.say_parted(why);
        }
    }

    fn say_parted(&mut self, why: &str) {
        self.notes
            .push(format!("the two sides are not meshed alike: {why}"));
    }

    /// Every triangle of the one side has its twin on the other; else they
    /// are parted.
    pub(crate) fn check_twins(&mut self) {
        let Some(t) = &self.twins else { return };
        let mut count = [0usize; 2];
        let mut whole = true;
        for sub in self.subs.iter().filter(|s| s.alive) {
            count[1] += usize::from(t.faces[1].contains_key(&sub.face));
            let Some(&face) = t.faces[0].get(&sub.face) else {
                continue;
            };
            count[0] += 1;
            let twin = t.twins_of(0, sub.v).map(crate::delaunay::face_key);
            let twin = twin.and_then(|key| self.sub_key.get(&key));
            whole &= twin.is_some_and(|&s| self.subs[s as usize].face == face);
        }
        if !whole || count[0] != count[1] {
            self.part_twins("a small detail at one of them was left out or meshed differently");
        }
    }
}
