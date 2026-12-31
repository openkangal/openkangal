// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pictures of several rows of blades as one: every body once, and of a housing that
//! goes round all rows each part from the row it is around.

use super::super::outcome::OnSkin;
use super::super::skins::Skins;
use super::super::PER_MM;
use super::outline::Way;
use super::{Passage, RingPoint};
use glam::DVec3;
use kangal_field::{RoomGrid, WallPiece, WallState};

/// Points of the room in a picture, at most.
const POINTS: f64 = 300_000.0;

pub(super) struct Joining {
    way: Way,
    /// Where each row but the last ends, along the way, mm.
    ends: Vec<f64>,
    /// Every body once: the first row that has it, and its number there.
    pub bodies: Vec<(usize, usize)>,
    pub skins: Skins,
    /// Of each triangle of the skins the row and the number it has there.
    from: Vec<(usize, usize)>,
}

impl Joining {
    pub fn new(passages: &[Passage]) -> Joining {
        let mut out = Joining {
            way: passages[0].way,
            ends: passages.iter().filter_map(|p| p.case.cut[1]).collect(),
            bodies: Vec::new(),
            skins: Skins::default(),
            from: Vec::new(),
        };
        for (r, p) in passages.iter().enumerate() {
            for (b, solid) in p.case.bodies.iter().enumerate() {
                let is_same = |(row, k): &(usize, usize)| {
                    std::ptr::eq(passages[*row].case.bodies[*k], *solid)
                };
                if !out.bodies.iter().any(is_same) {
                    out.bodies.push((r, b));
                    out.take(passages, solid);
                }
            }
        }
        out
    }

    /// The row a place lies in, mm.
    fn row(&self, p: DVec3) -> usize {
        let along = self.way.flat(p * PER_MM)[0] / PER_MM;
        self.ends.iter().filter(|e| along > **e).count()
    }

    /// Adds the skin of a body from all rows that have it.
    fn take(&mut self, passages: &[Passage], solid: &kangal_geom::brep::Solid) {
        let begins = [self.skins.nodes.len(), self.skins.triangles.len()];
        let number = self.skins.of_bodies.len() as u32;
        for (r, p) in passages.iter().enumerate() {
            let own = p.case.bodies.iter().position(|b| std::ptr::eq(*b, solid));
            let Some(b) = own else { continue };
            let [_, [first, last]] = p.skins.of_bodies[b];
            for t in first..last {
                let corners = p.skins.triangles[t].map(|n| p.skins.nodes[n as usize]);
                let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
                if p.case.still[b] && self.row(middle) != r {
                    continue;
                }
                let n = self.skins.nodes.len() as u32;
                self.skins.nodes.extend(corners);
                self.skins.triangles.push([n, n + 1, n + 2]);
                self.skins.faces.push(p.skins.faces[t]);
                self.skins.body.push(number);
                self.from.push((r, t));
            }
        }
        let ends = [self.skins.nodes.len(), self.skins.triangles.len()];
        (self.skins.of_bodies).push([0, 1].map(|k| [begins[k], ends[k]]));
    }

    /// Takes the pictures out of the rows and makes one of them.
    pub fn pictures(&self, rows: &mut [RingPoint]) -> (OnSkin, RoomGrid) {
        let skins: Vec<OnSkin> = (rows.iter_mut())
            .map(|r| std::mem::take(&mut r.on_skin))
            .collect();
        let rooms: Vec<RoomGrid> = (rows.iter_mut())
            .map(|r| std::mem::take(&mut r.room))
            .collect();
        let mut out = OnSkin::default();
        for (r, t) in &self.from {
            // Of a skin every triangle has its own three points, one after the other.
            let own = 3 * t..3 * t + 3;
            let s = &skins[*r];
            out.pressure.extend_from_slice(&s.pressure[own.clone()]);
            out.shear.extend_from_slice(&s.shear[own.clone()]);
            for (to, from) in [
                (&mut out.temperature, &s.temperature),
                (&mut out.flux, &s.flux),
                (&mut out.film, &s.film),
            ] {
                if !from.is_empty() {
                    to.extend_from_slice(&from[own.clone()]);
                }
            }
        }
        (out, self.room(&rooms))
    }

    /// The walls of all rows; `None` unless each row knows its own. Their bodies have the
    /// numbers they have in [`Joining::bodies`].
    pub fn walls(&self, passages: &[Passage], rows: &mut [RingPoint]) -> Option<WallState> {
        let mut out = WallState::default();
        for (r, (p, own)) in passages.iter().zip(rows).enumerate() {
            let own = own.walls.take()?;
            for (i, piece) in own.pieces.iter().enumerate() {
                let b = piece.body as usize;
                if p.case.still[b] && self.row(DVec3::from_array(piece.centre)) != r {
                    continue;
                }
                let solid = p.case.bodies[b];
                let is_same =
                    |(row, k): &(usize, usize)| std::ptr::eq(passages[*row].case.bodies[*k], solid);
                let body = self.bodies.iter().position(is_same)? as u32;
                out.pieces.push(WallPiece { body, ..*piece });
                out.pressure.push(own.pressure[i]);
                out.shear.push(own.shear[i]);
                out.temperature.push(own.temperature[i]);
                out.flux.push(own.flux[i]);
                out.film.push(own.film[i]);
                out.around.push(own.around[i]);
            }
        }
        Some(out)
    }

    fn room(&self, rooms: &[RoomGrid]) -> RoomGrid {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let mut step = f64::INFINITY;
        for r in rooms {
            let (a, b) = r.bounds();
            (low, high) = (low.min(a.into()), high.max(b.into()));
            step = step.min(r.step);
        }
        let size = high - low;
        let step = step.max((size.element_product() / POINTS).cbrt());
        let count = (size / step).floor().max(DVec3::ONE) + 1.0;
        let mut out = RoomGrid {
            origin: low.to_array(),
            step,
            count: count.to_array().map(|n| n as u32),
            ..RoomGrid::default()
        };
        let warm = rooms.iter().all(|r| !r.temperature.is_empty());
        let fast = rooms.iter().all(|r| !r.mach.is_empty());
        let [nx, ny, nz] = out.count;
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let p = out.place([i, j, k]);
                    let own = rooms[self.row(p.into())].at(p);
                    let v = own.unwrap_or(kangal_field::RoomPoint {
                        depth: -step,
                        ..Default::default()
                    });
                    out.depth.push(v.depth as f32);
                    // What `at` carries on beyond the fluid is not computed.
                    let moves = if v.depth > 0.0 { 1.0 } else { 0.0 };
                    out.velocity.push(v.velocity.map(|u| (moves * u) as f32));
                    out.pressure.push(v.pressure as f32);
                    if warm {
                        out.temperature.push(v.temperature as f32);
                    }
                    if fast {
                        out.mach.push((moves * v.mach) as f32);
                    }
                }
            }
        }
        out
    }
}
