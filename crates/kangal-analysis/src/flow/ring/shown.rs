// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow of one passage in pictures of the whole wheel. Speeds are those one sees
//! who turns with the wheel.

use super::super::outcome::OnSkin;
use super::super::sampled::{Sampling, Turned};
use super::super::{KELVIN, PER_MM};
use super::Passage;
use glam::{DMat3, DVec3};
use kangal_field::{RoomGrid, WallPiece, WallState};
use kangal_flow::{Flow, WallValue, Walls};
use std::collections::BTreeMap;

/// Points of the room in a picture, at most.
const POINTS: f64 = 200_000.0;
/// So far a piece of wall may lie from where it is looked for, in cells.
const REACH: i64 = 2;

/// The pieces of the walls by boxes.
struct Pieces<'a> {
    size: f64,
    boxes: BTreeMap<[i64; 3], Vec<&'a WallValue>>,
}

impl<'a> Pieces<'a> {
    fn new(flow: &'a Flow, size: f64) -> Pieces<'a> {
        let mut boxes: BTreeMap<[i64; 3], Vec<&WallValue>> = BTreeMap::new();
        for w in &flow.walls {
            boxes.entry(key(w.centre, size)).or_default().push(w);
        }
        Pieces { size, boxes }
    }

    /// The nearest one to `p` that looks the way of `into`, a direction into the
    /// material.
    fn near(&self, p: DVec3, into: DVec3) -> Option<&'a WallValue> {
        let [i, j, k] = key(p, self.size);
        let around = -REACH..=REACH;
        let mut best: Option<(f64, &WallValue)> = None;
        for a in around.clone() {
            for b in around.clone() {
                for c in around.clone() {
                    for w in self.boxes.get(&[i + a, j + b, k + c]).into_iter().flatten() {
                        if w.area.dot(into) <= 0.3 * w.area.length() {
                            continue;
                        }
                        let far = w.centre.distance_squared(p);
                        if best.is_none_or(|(d, _)| far < d) {
                            best = Some((far, w));
                        }
                    }
                }
            }
        }
        best.map(|(_, w)| w)
    }
}

fn key(p: DVec3, size: f64) -> [i64; 3] {
    (p / size).to_array().map(|v| v.floor() as i64)
}

impl Passage<'_> {
    /// How warm the walls are told to be, K.
    fn wall_warmth(&self) -> Option<f64> {
        self.case.pressed.as_ref().and_then(|p| p.walls)
    }

    /// The piece of the first passage that stands for the place `p` of a wall, with
    /// `into` the material, and what turns its vectors to there.
    fn piece<'a>(
        &self,
        pieces: &Pieces<'a>,
        p: DVec3,
        into: DVec3,
    ) -> (Option<&'a WallValue>, DMat3) {
        let (p, turned) = self.walls.first(p);
        (pieces.near(p, turned.transpose() * into), turned)
    }

    /// The heat between the gas and all triangles of the skins, for the heat of the part.
    pub(super) fn warm_walls(&self, flow: &Flow) -> Option<WallState> {
        self.wall_warmth()?;
        let pieces = Pieces::new(flow, self.near);
        let mut out = WallState::default();
        for (t, corners) in self.skins.triangles.iter().enumerate() {
            let [a, b, c] = corners.map(|n| self.skins.nodes[n as usize]);
            let area = 0.5 * (b - a).cross(c - a);
            let middle = (a + b + c) / 3.0;
            let into = -area.normalize_or_zero();
            let (Some(w), turned) = self.piece(&pieces, middle * PER_MM, into) else {
                continue;
            };
            out.pieces.push(WallPiece {
                body: self.skins.body[t],
                face: self.skins.faces[t],
                centre: middle.to_array(),
                area: area.to_array(),
            });
            // Pa to MPa, W/m² to mW/mm².
            out.pressure.push(w.pressure * 1e-6);
            out.shear.push((turned * w.shear * 1e-6).to_array());
            out.temperature.push(w.temperature + KELVIN);
            out.around.push(w.fluid_temperature + KELVIN);
            out.flux.push(-w.heat * 1e-3);
            out.film.push(w.film * 1e-3);
        }
        Some(out)
    }

    /// Pressure, friction and heat on the skins; zero where the room does not reach.
    pub(super) fn on_skin(&self, flow: &Flow) -> OnSkin {
        let pieces = Pieces::new(flow, self.near);
        let warm = self.wall_warmth();
        let mut out = OnSkin::default();
        for t in &self.skins.triangles {
            let own = t.map(|n| self.skins.nodes[n as usize] * PER_MM);
            let [a, b, c] = own;
            let into = -(b - a).cross(c - a).normalize_or_zero();
            let middle = (a + b + c) / 3.0;
            let (_, back) = self.walls.first(middle);
            for p in own {
                // Each corner a little towards the middle, so that it is of this face.
                let p = p.lerp(middle, 0.05);
                let p = self.way.through + back.transpose() * (p - self.way.through);
                let (p, turned) = self.walls.first(p);
                let to = turned.transpose() * (back.transpose() * into);
                let w = pieces.near(p, to);
                out.pressure.push(w.map_or(0.0, |w| w.pressure));
                let shear = w.map_or(DVec3::ZERO, |w| back * (turned * w.shear));
                out.shear.push(shear);
                if let Some(warm) = warm {
                    let own = w.map_or([warm, 0.0, 0.0], |w| {
                        [w.temperature + KELVIN, w.heat, w.film]
                    });
                    out.temperature.push(own[0]);
                    out.flux.push(own[1]);
                    out.film.push(own[2]);
                }
            }
        }
        out
    }

    pub(super) fn room_grid(&self, flow: &Flow) -> RoomGrid {
        let around = |p: DVec3| -> (DVec3, DMat3) { self.walls.first(p) };
        let axis = self.turning();
        let sampling = Sampling {
            mesh: &self.region.mesh,
            flow,
            walls: &self.walls,
            openings: &[],
            zero: KELVIN,
            gas: self.case.pressed.as_ref().map(|p| (p.gas, 0.0)),
            felt: &[],
            turned: Some(Turned {
                first: &around,
                seen_from: &|p| axis.velocity(p),
            }),
        };
        let (low, high) = self.walls.bounds();
        let more = self.outline.tip * 0.25;
        sampling.grid(low - more, high + more, 0.6 * self.near, POINTS)
    }
}
