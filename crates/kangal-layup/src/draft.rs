// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat pattern before it may be cut (docs/design/composites.md, "Draping").
//!
//! Behind a place where the threads lock the cloth of both sides meets: the
//! outline is still found there, but it jumps in the flat pattern over cloth
//! that lies nowhere on the part. Such a pattern can be drawn as a warning. It
//! cannot be cut: [`Draft::to_cut`] is the only way to a [`Pattern`].

use crate::area::Area;
use crate::error::LayupError;
use crate::flat::Pattern;
use crate::net::Net;
use glam::{DVec2, DVec3};

/// Contours as sides of points.
pub type Outline = Vec<Vec<Vec<DVec2>>>;

/// How far, in meshes or lengths of the piece, a piece of the outline may lie
/// beside itself when it is taken back from the flat pattern onto the part. On
/// a sphere it is 0.02 up to 125 degrees round and 1.3 just behind the lock.
const BESIDE: f64 = 0.5;

/// What the net says of a ply, and where it says nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pattern: Pattern,
    places: Vec<DVec3>,
}

impl Draft {
    /// To be shown on the screen only.
    pub fn preview(&self) -> &Outline {
        &self.pattern.loops
    }

    /// Where the ply cannot be laid; none: it can be cut.
    pub fn places(&self) -> &[DVec3] {
        &self.places
    }

    /// The pattern, refused with its places when there are any.
    pub fn to_cut(self) -> Result<Pattern, LayupError> {
        if self.places.is_empty() {
            Ok(self.pattern)
        } else {
            Err(LayupError::Locked {
                places: self.places,
            })
        }
    }
}

/// `new`, unless a place within a mesh of it is there already.
fn note(places: &mut Vec<DVec3>, new: DVec3, mesh: f64) {
    if places.iter().all(|p| p.distance(new) > mesh) {
        places.push(new);
    }
}

impl Net {
    /// The flat pattern of an area the net was laid for, with the places where
    /// it cannot be laid. An error when a part of the outline is not found at
    /// all, so that there is nothing to draw.
    pub fn pattern(&self, area: &Area) -> Result<Draft, LayupError> {
        let mesh = self.mesh();
        let mut places = Vec::new();
        for lock in &self.locked {
            if area.reaches(lock, mesh) {
                note(&mut places, lock.point, mesh);
            }
        }
        let loops = match self.outline(area) {
            Ok(loops) => loops,
            Err(e) if places.is_empty() => return Err(e),
            Err(_) => return Err(LayupError::Locked { places }),
        };
        for (l, flat) in area.loops.iter().zip(&loops) {
            for (side, flat) in l.sides.iter().zip(flat) {
                for (p, f) in side.points.windows(2).zip(flat.windows(2)) {
                    if let Some(at) = self.leaves([p[0], p[1]], [f[0], f[1]]) {
                        note(&mut places, at, mesh);
                    }
                }
            }
        }
        let pattern = Pattern { loops };
        for piece in self.pieces(&pattern) {
            if self.lifted(piece.centre).is_none() {
                note(&mut places, self.nearest(piece.centre), mesh);
            }
        }
        Ok(Draft { pattern, places })
    }

    /// The place on the part where a piece of the outline, straight in the flat
    /// pattern, first leaves the piece it comes from.
    fn leaves(&self, [p, q]: [DVec3; 2], [a, b]: [DVec2; 2]) -> Option<DVec3> {
        let along = q - p;
        let far = BESIDE * self.mesh().max(along.length());
        let steps = (a.distance(b) / (0.5 * self.mesh())).ceil().max(1.0) as usize;
        let found = (1..steps).find(|k| {
            let flat = a.lerp(b, *k as f64 / steps as f64);
            self.lifted(flat).is_none_or(|on| {
                let share = (on - p).dot(along) / along.length_squared();
                let beside = on.distance(p + along * share.clamp(0.0, 1.0));
                // Not a number for a piece without a length: it leaves too.
                !(beside <= far)
            })
        });
        found.map(|k| p.lerp(q, k as f64 / steps as f64))
    }

    /// The crossing nearest to a place of the flat pattern.
    fn nearest(&self, flat: DVec2) -> DVec3 {
        let at = flat / self.mesh();
        let off = |n: &[i32; 2]| DVec2::new(f64::from(n[0]), f64::from(n[1])).distance(at);
        let all = self.crossings().map(|(n, spot)| (off(n), n, spot.point));
        let near = all.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
        near.map_or(self.seed(), |n| n.2)
    }
}
