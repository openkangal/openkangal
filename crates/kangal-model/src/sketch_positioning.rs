// SPDX-License-Identifier: AGPL-3.0-or-later
//! Positioned sketches (Sketch Positioning, type Positioned): where a
//! sketch's origin and H / V axes lie on its support, chosen by the user
//! instead of the implicit positioning (docs/design/sketch-positioning.md).

use crate::body::Body;
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::reference::Resolver;
use kangal_kernel::geom::Plane;
pub use kangal_sketch::refs::Positioning;
use std::sync::Arc;

/// The frame of the sketch, from the implicit one `plane`.
fn frame(
    positioning: &Positioning,
    resolver: &Resolver,
    plane: Plane,
) -> Result<Plane, &'static str> {
    if let Some(fixed) = positioning.fixed {
        let [origin, x, y] = fixed.map(glam::DVec3::from);
        return Ok(Plane { origin, x, y });
    }
    let normal = plane.x.cross(plane.y).normalize_or_zero();
    let mut out = plane;
    if let Some(r) = &positioning.origin {
        out.origin = match &positioning.origin_cross {
            Some(other) => resolver.sketch_crossing(r, other, &plane)?,
            None if positioning.origin_centre => resolver.sketch_centre(r, &plane)?,
            None if positioning.origin_middle => resolver.sketch_middle(r, &plane)?,
            None => resolver.sketch_origin(r, &plane)?,
        };
    }
    if let Some(r) = &positioning.along {
        let d = if positioning.along_normal {
            resolver.sketch_normal(r, &out)?
        } else {
            resolver.sketch_direction(r, &out, positioning.along_trace)?
        };
        let d = (d - normal * d.dot(normal))
            .try_normalize()
            .ok_or("err_pos_direction")?;
        if positioning.along_v {
            out.y = d;
            out.x = d.cross(normal);
        } else {
            out.x = d;
            out.y = normal.cross(d);
        }
    }
    if positioning.swap {
        std::mem::swap(&mut out.x, &mut out.y);
    }
    if positioning.reverse_h {
        out.x = -out.x;
    }
    if positioning.reverse_v {
        out.y = -out.y;
    }
    Ok(out)
}

/// `plane` positioned as `positioning` says, references looked up with
/// `body`; unchanged for a sliding sketch.
#[doc(hidden)]
pub fn placed(
    doc: &Document,
    built: &Build,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
    positioning: Option<&Positioning>,
    plane: Plane,
) -> Result<Plane, &'static str> {
    match positioning {
        Some(p) => frame(p, &Resolver { doc, built, body }, plane),
        None => Ok(plane),
    }
}
