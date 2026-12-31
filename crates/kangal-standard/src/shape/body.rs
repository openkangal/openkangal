// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid whose faces remember which curve of which piece made them,
//! through every boolean.

use super::outline::Outline;
use crate::family::Refusal;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::{boolean, BooleanResult, Operand, Operation};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::{prism, FaceTag};
use kangal_kernel::profile::Region;
use kangal_kernel::revolve::revolve;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// The numbers of one piece's faces start at a multiple of this.
pub const PIECE: u32 = 100;
/// A face that a boolean cut in several gets numbers this far apart.
const PARTS: u32 = 10_000;

#[derive(Clone, Debug)]
pub struct Body {
    pub solid: Solid,
    /// For every face, the number of its piece and curve.
    tags: Vec<u32>,
}

/// The half plane x > 0, y along Z.
const HALF_PLANE: Plane = Plane {
    origin: DVec3::ZERO,
    x: DVec3::X,
    y: DVec3::Z,
};

pub(super) fn failed(e: impl std::fmt::Display) -> Refusal {
    Refusal::Shape(e.to_string())
}

/// Sides by their curve, the two ends after them.
fn number(piece: u32, tag: &FaceTag) -> u32 {
    piece * PIECE
        + match tag {
            FaceTag::Side { curve } => *curve as u32,
            FaceTag::StartCap { .. } => PIECE - 2,
            FaceTag::EndCap { .. } => PIECE - 1,
        }
}

impl Body {
    /// The outline, in (radius, z), turned about the axis Z.
    pub fn turned(piece: u32, outline: Outline) -> Result<Body, Refusal> {
        Body::turned_region(piece, outline.region())
    }

    /// A region in (radius, z) turned about the axis Z.
    pub fn turned_region(piece: u32, region: Region) -> Result<Body, Refusal> {
        Body::revolved(piece, region, HALF_PLANE)
    }

    /// A region of `plane` turned once about the line through its origin along
    /// its y.
    pub fn revolved(piece: u32, region: Region, plane: Plane) -> Result<Body, Refusal> {
        if region.outer.points.is_empty() {
            return Err(Refusal::Shape("an outline without corners".into()));
        }
        let (solid, tags) =
            revolve(&plane, &[region], DVec2::ZERO, DVec2::Y, TAU).map_err(failed)?;
        let tags = tags.iter().map(|t| number(piece, t)).collect();
        Ok(Body { solid, tags })
    }

    /// The outline, in (x, y), drawn from `z0` up to `z1`.
    pub fn drawn(piece: u32, outline: Outline, z0: f64, z1: f64) -> Body {
        Body::drawn_from(piece, &[outline.region()], &Plane::XY, z0, z1)
    }

    /// A region in (x, y) drawn from `z0` up to `z1`.
    pub fn plate(piece: u32, region: Region, z0: f64, z1: f64) -> Body {
        Body::drawn_from(piece, &[region], &Plane::XY, z0, z1)
    }

    /// A region in (x, z) drawn along -Y, from `y0` to `y1` counted that way.
    pub fn standing(piece: u32, region: Region, y0: f64, y1: f64) -> Body {
        Body::drawn_from(piece, &[region], &HALF_PLANE, y0, y1)
    }

    /// The outline, in (y, z), drawn along X.
    pub fn flat(piece: u32, outline: Outline, x0: f64, x1: f64) -> Body {
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: DVec3::Z,
        };
        Body::drawn_from(piece, &[outline.region()], &plane, x0, x1)
    }

    /// Regions of `plane` drawn along its normal.
    fn drawn_from(piece: u32, regions: &[Region], plane: &Plane, z0: f64, z1: f64) -> Body {
        let (solid, tags) = prism(plane, regions, z0, z1);
        let tags = tags.iter().map(|t| number(piece, t)).collect();
        Body { solid, tags }
    }

    pub fn with(self, other: &Body) -> Result<Body, Refusal> {
        self.combined(Operation::Unite, other)
    }

    pub fn without(self, other: &Body) -> Result<Body, Refusal> {
        self.combined(Operation::Subtract, other)
    }

    pub fn common(self, other: &Body) -> Result<Body, Refusal> {
        self.combined(Operation::Intersect, other)
    }

    fn combined(self, operation: Operation, other: &Body) -> Result<Body, Refusal> {
        match boolean(operation, &self.solid, &other.solid).map_err(failed)? {
            BooleanResult::Empty => Err(Refusal::Shape("nothing is left".into())),
            BooleanResult::Solid { solid, history } => {
                let tags = history
                    .faces
                    .iter()
                    .map(|f| match f.source.operand {
                        Operand::A => self.tags[f.source.face],
                        Operand::B => other.tags[f.source.face],
                    })
                    .collect();
                Ok(Body { solid, tags })
            }
        }
    }

    /// A solid made elsewhere, its faces numbered in their order.
    pub(super) fn of_one_piece(piece: u32, solid: Solid) -> Body {
        let tags = (0..solid.faces.len() as u32)
            .map(|k| piece * PIECE + k)
            .collect();
        Body { solid, tags }
    }

    /// A body whose faces have their numbers already.
    pub(super) fn numbered(solid: Solid, tags: Vec<u32>) -> Body {
        Body { solid, tags }
    }

    /// Parts of one unit that do not touch: the balls and rings of a
    /// bearing.
    pub fn beside(parts: &[Body]) -> Body {
        let solids: Vec<&Solid> = parts.iter().map(|p| &p.solid).collect();
        Body {
            solid: Solid::side_by_side(&solids),
            tags: parts.iter().flat_map(|p| p.tags.iter().copied()).collect(),
        }
    }

    /// Every face its own number: the parts of a face that was cut are told
    /// apart by their place.
    pub fn face_numbers(&self) -> Vec<u32> {
        let mut parts: BTreeMap<u32, u32> = BTreeMap::new();
        self.tags
            .iter()
            .map(|&tag| {
                let part = parts.entry(tag).or_default();
                let number = tag + *part * PARTS;
                *part += 1;
                number
            })
            .collect()
    }
}
