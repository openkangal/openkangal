// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size a scaling gives the body (docs/design/transform.md §7, "Wanted
//! size"): along the normal of a plane, or the longest side of the body
//! about a point. Typed, it sets the ratio; the ratio alone is stored.

use crate::body::Body;
use crate::command::{Cx, Field, FieldValue};
use crate::doc::{FeatureId, Reference};
use crate::transformation::{self, Geometry};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::extents;
use std::sync::Arc;

const ALONG: &str = "f_scale_size_normal";
const LONGEST: &str = "f_scale_size_longest";

/// How long the body is where the scaling stretches it, as of `body` and
/// `reference`: measured again only when one of them changes.
struct Measured {
    body: Arc<Body>,
    reference: Reference,
    key: &'static str,
    now: f64,
}

#[derive(Default)]
pub struct ScalingSize(Option<Measured>);

impl ScalingSize {
    pub fn sync(&mut self, cx: &Cx, editing: Option<FeatureId>, reference: Option<&Reference>) {
        let (Some(body), Some(reference)) = (cx.build.input(&cx.doc, editing), reference) else {
            self.0 = None;
            return;
        };
        let known = |m: &Measured| Arc::ptr_eq(&m.body, &body) && m.reference == *reference;
        if self.0.as_ref().is_some_and(known) {
            return;
        }
        let at = transformation::resolve(&cx.doc, &cx.build, Some(&body), editing, reference);
        let (key, dirs) = match at {
            Ok(Geometry::Plane(plane)) => (ALONG, vec![plane.normal().normalize_or_zero()]),
            Ok(Geometry::Point(_)) => (LONGEST, DVec3::AXES.to_vec()),
            _ => {
                self.0 = None;
                return;
            }
        };
        let sides = dirs.iter().map(|d| extent(&body.solid, *d));
        let now = sides.collect::<Option<Vec<f64>>>();
        self.0 = now.map(|sides| Measured {
            body: body.clone(),
            reference: reference.clone(),
            key,
            now: sides.into_iter().fold(0.0, f64::max),
        });
    }

    /// The Wanted size row at the ratio `ratio`.
    pub fn row(&self, ratio: f64) -> Option<Field> {
        let m = self.0.as_ref().filter(|m| m.now > 0.0)?;
        Some(Field {
            key: m.key,
            value: FieldValue::Length(m.now * ratio),
        })
    }

    /// The ratio that gives the size typed into the row `key`.
    pub fn ratio(&self, key: &str, value: &FieldValue) -> Option<f64> {
        let m = self.0.as_ref().filter(|m| m.key == key && m.now > 0.0)?;
        match value {
            FieldValue::Length(size) => Some(size / m.now),
            _ => None,
        }
    }
}

/// How long `solid` is along the unit `dir`.
fn extent(solid: &Solid, dir: DVec3) -> Option<f64> {
    let (spans, _) = extents::along(solid, &[dir])?;
    let [lo, hi] = spans[0];
    Some(hi - lo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_cylinder;

    #[test]
    fn a_lying_cylinder_is_as_high_as_it_is_thick() {
        let frame = Frame::new(DVec3::new(3.0, 4.0, 5.0), DVec3::X, DVec3::Y).unwrap();
        let bar = make_cylinder(&frame, 7.0, 40.0).unwrap();
        for (dir, length) in [(DVec3::X, 40.0), (DVec3::Y, 14.0), (DVec3::Z, 14.0)] {
            assert!((extent(&bar, dir).unwrap() - length).abs() < 1e-8);
        }
    }
}
