// SPDX-License-Identifier: AGPL-3.0-or-later
//! From where the angles of the plies are measured.

use crate::error::LayupError;
use crate::skin::{turned_about, Spot};
use glam::DVec3;
use kangal_kernel::wireframe::Piece;

/// Places closer than this (mm) are the same.
const HERE: f64 = 1e-6;
/// Directions whose mean is shorter than this against each of them cancel.
const CANCEL: f64 = 1e-3;

/// The direction of 0 degrees at every point of a skin.
#[derive(Clone, Debug, PartialEq)]
pub enum Rosette {
    /// This direction laid into the surface: flat and slightly curved parts.
    Direction(DVec3),
    /// The direction of a curve at its point nearest to the place: along a
    /// spar, a tube, a rib.
    Along(Vec<Piece>),
    /// Round an axis, anticlockwise seen against its direction (unit length).
    Round { through: DVec3, axis: DVec3 },
    /// Away from an axis (unit length), square to it; without one, away from
    /// the point.
    Radial { from: DVec3, axis: Option<DVec3> },
    /// Another one, turned by a table.
    Turned { base: Box<Rosette>, table: Turns },
}

/// Angles at places, in degrees from the rosette they turn. Between the places
/// the directions are mixed, the near ones counting more by the square of the
/// distance; a direction and its opposite are the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turns(pub Vec<(DVec3, f64)>);

impl Turns {
    /// At a place, degrees between -90 and 90.
    pub fn at(&self, p: DVec3) -> Result<f64, LayupError> {
        if let Some((_, angle)) = self.0.iter().find(|(q, _)| q.distance(p) <= HERE) {
            return Ok(*angle);
        }
        // An angle and the one half a turn on are one direction, so twice the
        // angle is mixed.
        let (mut sum, mut all) = (glam::DVec2::ZERO, 0.0);
        for (q, angle) in &self.0 {
            let weight = 1.0 / q.distance_squared(p);
            sum += weight * glam::DVec2::from_angle(2.0 * angle.to_radians());
            all += weight;
        }
        if sum.length() <= CANCEL * all {
            return Err(LayupError::Value(
                "the directions of the table cancel at a place between them: give one there",
            ));
        }
        Ok(0.5 * sum.to_angle().to_degrees())
    }
}

impl Rosette {
    fn free(&self, at: DVec3) -> Option<DVec3> {
        match self {
            Rosette::Direction(d) => Some(*d),
            Rosette::Along(pieces) => {
                let near = pieces.iter().map(|(curve, [a, b])| {
                    let (low, high) = (a.min(*b), a.max(*b));
                    let t = curve.project_in(at, low, high);
                    let along = curve.d1(t) * (b - a).signum();
                    (curve.eval(t).distance_squared(at), along)
                });
                near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
            }
            Rosette::Round { through, axis } => Some(axis.cross(at - *through)),
            Rosette::Radial { from, axis } => {
                let out = at - *from;
                Some(axis.map_or(out, |d| out - d * out.dot(d)))
            }
            Rosette::Turned { base, .. } => base.free(at),
        }
    }

    /// 0 degrees at a place, in the surface, unit length.
    pub fn zero(&self, spot: &Spot) -> Result<DVec3, LayupError> {
        if let Rosette::Turned { base, table } = self {
            let by = table.at(spot.point)?.to_radians();
            return Ok(turned_about(spot.normal, base.zero(spot)?, by));
        }
        let free = self.free(spot.point).unwrap_or(DVec3::ZERO);
        // On the axis, or as good as on it, there is no direction.
        let gone = match self {
            Rosette::Round { .. } | Rosette::Radial { .. } => free.length() <= HERE,
            _ => free == DVec3::ZERO,
        };
        let laid = free.reject_from(spot.normal);
        if gone || laid.length() <= 1e-6 * free.length() {
            return Err(LayupError::Value(
                "the direction of 0 degrees stands square to the surface somewhere, or has no \
                 way there, as on the axis it goes round",
            ));
        }
        Ok(laid.normalize())
    }

    /// The direction of a ply with this angle (degrees).
    pub fn direction(&self, spot: &Spot, angle: f64) -> Result<DVec3, LayupError> {
        Ok(turned_about(
            spot.normal,
            self.zero(spot)?,
            angle.to_radians(),
        ))
    }
}
