// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part of a wheel that repeats around the axis: its two sides become faces
//! between cells.

use super::{Face, Mesh, Sector};
use crate::{FlowError, Place};
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;

/// The sides match when their pieces lie this near to each other, in their size.
const NEAR: f64 = 1e-3;

impl Mesh {
    /// Joins two sides whose pieces lie on each other once `first` is turned by
    /// `angle` (rad) about the axis through `about`. Friction, pressure and flow
    /// then pass from one to the other as if the whole wheel were there.
    pub fn join_sector(
        &mut self,
        (first, last): (Place, Place),
        about: DVec3,
        axis: DVec3,
        angle: f64,
    ) -> Result<(), FlowError> {
        let turn = DMat3::from_axis_angle(axis.normalize(), angle);
        let turned = |p: DVec3| turn * (p - about) + about;
        let pieces = |place| {
            let mut all: Vec<_> = self.bounds.iter().filter(|b| b.place == place).collect();
            all.sort_by_key(|b| b.cell);
            all
        };
        let (low, high) = (pieces(first), pieces(last));
        let fault = FlowError::BadInput("two sides of a sector that do not lie on each other");
        if low.len() != high.len() || self.sector.is_some() {
            return Err(fault);
        }
        let size = low
            .iter()
            .map(|b| b.area.length())
            .fold(0.0, f64::max)
            .sqrt();
        let near = Boxes::new(size, low.iter().map(|b| turned(self.bound_centre(b))));
        let mut faces = Vec::new();
        for h in &high {
            let at = self.bound_centre(h);
            let allowed = NEAR * h.area.length().sqrt();
            let Some(l) = near.nearest(at, allowed).map(|i| low[i]) else {
                return Err(fault);
            };
            faces.push(Face {
                from: h.cell,
                to: l.cell,
                area: h.area,
                start: h.offset,
                end: turn * l.offset,
            });
        }
        self.sector = Some(Sector {
            first: self.faces.len(),
            turn,
            about,
        });
        self.faces.extend(faces);
        self.bounds.retain(|b| b.place != first && b.place != last);
        Ok(())
    }
}

/// Points by the box they lie in.
struct Boxes {
    size: f64,
    points: Vec<DVec3>,
    inside: BTreeMap<[i64; 3], Vec<usize>>,
}

impl Boxes {
    fn new(size: f64, points: impl Iterator<Item = DVec3>) -> Boxes {
        let mut out = Boxes {
            size,
            points: points.collect(),
            inside: BTreeMap::new(),
        };
        for (i, p) in out.points.iter().enumerate() {
            let at = (*p / size).floor().as_i64vec3().to_array();
            out.inside.entry(at).or_default().push(i);
        }
        out
    }

    fn nearest(&self, p: DVec3, allowed: f64) -> Option<usize> {
        let low = ((p - allowed) / self.size).floor().as_i64vec3();
        let high = ((p + allowed) / self.size).floor().as_i64vec3();
        let (mut best, mut found) = (allowed, None);
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    for &i in self.inside.get(&[x, y, z]).into_iter().flatten() {
                        let d = self.points[i].distance(p);
                        if d <= best {
                            (best, found) = (d, Some(i));
                        }
                    }
                }
            }
        }
        found
    }
}
