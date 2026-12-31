// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin that sends out the sound and what stands around it. Design:
//! `docs/design/sound.md`, "Into the open".

use super::piece::{Mirror, Piece};
use super::Surface;
use crate::resonances::extent2;
use crate::SoundError;
use kangal_field::vec3::{add, dot, norm, V3};

/// What is around the part besides free space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    Free,
    /// A large plane, given by a point on it and its normal towards the part:
    /// `hard` as a floor, or one that yields without a pressure, as the
    /// surface of the sea does from below. The part may stand on it.
    Plane {
        point: V3,
        normal: V3,
        hard: bool,
    },
    /// The skin is flat and lies in a large rigid wall.
    InWall,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub pieces: Vec<Piece>,
    /// For every triangle of the surface it was made of its piece, if it has
    /// one: those without an area or on the floor have none.
    pub of_triangle: Vec<Option<u32>>,
    pub(crate) around: Around,
    /// The plane and the sign of the image in it.
    pub(crate) mirror: Option<(Mirror, f64)>,
    pub centre: V3,
    /// Half the diagonal of the box around it.
    pub radius: f64,
    /// The longest edge of a triangle.
    pub longest: f64,
}

/// A skin counts as closed when its areas as vectors add up to less than this
/// part of the whole area.
const CLOSED: f64 = 1e-3;
/// Lengths below this part of the size are nothing.
const ON: f64 = 1e-6;

impl Skin {
    /// The triangles face the fluid.
    pub fn of(surface: &Surface, around: Around) -> Result<Skin, SoundError> {
        let count = surface.points.len();
        let there = |t: &[u32; 3]| t.iter().all(|i| (*i as usize) < count);
        if !surface.triangles.iter().all(there) {
            return Err(SoundError::BadReference("a corner of the skin".into()));
        }
        let mirror = match around {
            Around::Plane {
                point,
                normal,
                hard,
            } => {
                let length = norm(normal);
                if !(length > 0.0 && length.is_finite()) {
                    return Err(SoundError::BadValue("the direction of the floor".into()));
                }
                let normal = normal.map(|v| v / length);
                Some((Mirror { point, normal }, if hard { 1.0 } else { -1.0 }))
            }
            _ => None,
        };
        let radius = 0.5 * extent2(&surface.points).sqrt();
        let mut pieces = Vec::with_capacity(surface.triangles.len());
        let mut of_triangle = Vec::with_capacity(surface.triangles.len());
        for t in &surface.triangles {
            let corners = t.map(|i| surface.points[i as usize]);
            let mut on_floor = false;
            if let Some((plane, _)) = &mirror {
                let before = corners.map(|c| plane.before(c));
                if before.iter().any(|b| *b < -ON * radius) {
                    return Err(SoundError::BadSkin("goes through the floor"));
                }
                on_floor = before.iter().all(|b| *b <= ON * radius);
            }
            let piece = Piece::of(corners).filter(|_| !on_floor);
            of_triangle.push(piece.map(|_| pieces.len() as u32));
            pieces.extend(piece);
        }
        if pieces.is_empty() {
            return Err(SoundError::BadSkin("has no area"));
        }
        let mut whole = 0.0;
        let (mut sum, mut middle) = ([0.0; 3], [0.0; 3]);
        for p in &pieces {
            whole += p.area;
            add(&mut sum, p.area, p.normal);
            add(&mut middle, p.area, p.centre);
        }
        match around {
            Around::InWall => {
                let flat = |p: &Piece| {
                    let off = dot(p.normal, pieces[0].normal);
                    let away = [0, 1, 2].map(|k| p.centre[k] - pieces[0].centre[k]);
                    off > 1.0 - 1e-6 && dot(away, pieces[0].normal).abs() <= 1e-4 * radius
                };
                if !pieces.iter().all(flat) {
                    return Err(SoundError::BadSkin(
                        "is not flat, so it is no part of a wall",
                    ));
                }
            }
            Around::Plane { .. } | Around::Free => {
                // The hole over the floor faces the floor.
                if let Some((plane, _)) = &mirror {
                    let along = dot(sum, plane.normal);
                    add(&mut sum, -along, plane.normal);
                }
                if norm(sum) > CLOSED * whole {
                    return Err(SoundError::BadSkin("is not closed"));
                }
            }
        }
        Ok(Skin {
            longest: pieces.iter().map(|p| p.size).fold(0.0, f64::max),
            centre: middle.map(|m| m / whole),
            pieces,
            of_triangle,
            around,
            mirror,
            radius,
        })
    }

    /// Triangles in the length of a wave. Six are the usual least, with an
    /// error of a few per cent for triangles with one value each (S.
    /// Marburg, J. Comput. Acoust. 10 (2002) 25).
    pub fn per_wave(&self, frequency: f64, speed: f64) -> f64 {
        speed / (frequency * self.longest)
    }
}

/// Triangles in a wave length below which the sound outside is not to be
/// trusted, and from which on it is good.
pub const LEAST: f64 = 6.0;
pub const GOOD: f64 = 8.0;

#[cfg(test)]
#[path = "skin_tests.rs"]
mod tests;
