// SPDX-License-Identifier: AGPL-3.0-or-later
//! The value at a picked point.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::ResultField;
use crate::model::{Model, Place};

/// A value at a point, with the nearest node of its element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probe {
    pub place: Place,
    /// The components of the field there; [`crate::Measure::value`] reads any
    /// other quantity at the place.
    pub components: Vec<f64>,
    pub nearest_node: u32,
}

/// Reads a field at `point`, or at the nearest point of the skin within
/// `reach`.
pub fn probe(
    model: &Model,
    field: &ResultField,
    point: DVec3,
    reach: f64,
) -> Result<Probe, PostError> {
    field.check(model)?;
    let place = model.locate(point, reach).ok_or(PostError::Outside {
        point: point.into(),
    })?;
    let nodes = model.element(place.element);
    let nearest_node = nodes.iter().copied().fold(nodes[0], |best, n| {
        let far = |n| model.node(n).distance_squared(place.point);
        if far(n) < far(best) {
            n
        } else {
            best
        }
    });
    Ok(Probe {
        place,
        components: field.value(model, &place)?,
        nearest_node,
    })
}
