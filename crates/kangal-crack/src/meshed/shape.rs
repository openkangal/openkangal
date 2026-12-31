// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of the usual cracks at a place of a part
//! (docs/design/cracks.md, "In the mesh"). They reach out of the part where
//! the crack is open to a face; what is left of them inside is the crack, so
//! the same ellipse is half of one at a face and a quarter at an edge.

use super::Contour;
use crate::error::CrackError;
use crate::place::Place;
use glam::{DQuat, DVec2};

/// mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flat {
    /// An ellipse around the place.
    Round { depth: f64, half_length: f64 },
    /// An ellipse inside, its middle this far below the place.
    Inside {
        half_height: f64,
        half_length: f64,
        below: f64,
    },
    /// Right through the wall, so far to both sides of the place.
    Through { half_length: f64 },
    /// So deep all along the wall.
    Side { depth: f64 },
}

/// How the plane of a crack lies, radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turned {
    /// About the way into the wall.
    pub around: f64,
    /// About the line in which it meets the face.
    pub leaning: f64,
}

/// A crack through the wall reaches out of it by this part of the wall.
const OUT: f64 = 0.25;

impl Flat {
    /// Its smallest measure, which the elements at the front go by.
    pub fn smallest(&self, place: &Place) -> f64 {
        match *self {
            Flat::Round { depth, half_length } => depth.min(half_length),
            Flat::Inside {
                half_height,
                half_length,
                ..
            } => half_height.min(half_length),
            Flat::Through { half_length } => half_length.min(place.thickness),
            Flat::Side { depth } => depth,
        }
    }

    pub fn at(&self, place: &Place, turned: Turned) -> Result<Contour, CrackError> {
        let sizes = match *self {
            Flat::Round { depth, half_length } => vec![depth, half_length],
            Flat::Inside {
                half_height,
                half_length,
                below,
            } => vec![half_height, half_length, below],
            Flat::Through { half_length } => vec![half_length],
            Flat::Side { depth } => vec![depth],
        };
        if !sizes.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(CrackError::Input("the size of the crack"));
        }
        let lean = turned.leaning.cos();
        if !(lean > 0.1 && turned.around.is_finite()) {
            return Err(CrackError::Input("the angle of the crack to the face"));
        }
        let into = place.spot.inwards;
        let x = DQuat::from_axis_angle(into, turned.around) * -place.along;
        let y = DQuat::from_axis_angle(x, turned.leaning) * into;
        let at = place.spot.point;
        // The way through a wall is longer for a crack that leans.
        let through = place.thickness / lean;
        match *self {
            Flat::Round { depth, half_length } => {
                Contour::ellipse(at, x, y, DVec2::new(half_length, depth))
            }
            Flat::Inside {
                half_height,
                half_length,
                below,
            } => {
                if below <= half_height * lean {
                    return Err(CrackError::Mesh(
                        "a crack inside the wall must lie deeper than half its height".into(),
                    ));
                }
                let middle = at + below * into;
                Contour::ellipse(middle, x, y, DVec2::new(half_length, half_height))
            }
            Flat::Through { half_length } => {
                let from = DVec2::new(-half_length, -OUT * through);
                let to = DVec2::new(half_length, (1.0 + OUT) * through);
                Contour::rectangle(at, x, y, [from, to])
            }
            Flat::Side { depth } => {
                let far = (1.0 + OUT) * place.width + depth;
                let (from, to) = (DVec2::new(-far, -depth), DVec2::new(far, depth));
                Contour::rectangle(at, x, y, [from, to])
            }
        }
    }
}
