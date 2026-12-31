// SPDX-License-Identifier: AGPL-3.0-or-later
//! From where a picture without a window looks at the model, and at how much
//! of it: a standard view, or any direction as a turned view in the window;
//! all of the model, or one feature, nearer or farther.

use kangal_core::doc::FeatureId;
use kangal_core::product::component_of;
use kangal_core::session::Session;
use kangal_core::DVec3;

#[derive(Clone, Debug, PartialEq)]
pub struct Look<'a> {
    /// A standard view; what `from` leaves open.
    pub view: &'a str,
    /// From the model to the eye, instead of a standard view.
    pub from: Option<DVec3>,
    /// The picture is filled with this feature; the rest stays in it where
    /// it lies in sight.
    pub on: Option<FeatureId>,
    /// So many times nearer than what fills the picture.
    pub zoom: f64,
    /// The whole model, although a section is on in the view.
    pub whole: bool,
}

impl<'a> From<&'a str> for Look<'a> {
    fn from(view: &'a str) -> Look<'a> {
        Look {
            view,
            from: None,
            on: None,
            zoom: 1.0,
            whole: false,
        }
    }
}

impl Look<'_> {
    /// Screen right and up.
    pub(crate) fn axes(&self, s: &Session) -> Result<(DVec3, DVec3), String> {
        let Some(from) = self.from else {
            return standard(s, self.view);
        };
        let from = from.try_normalize().filter(|d| d.is_finite());
        let from = from.ok_or("the direction has no length")?;
        // Upright, as the window turns: Z up where it can be.
        let right = DVec3::Z.cross(from);
        Ok(match right.length() < 1e-6 {
            true => (DVec3::X, DVec3::Y * from.z.signum()),
            false => (right.normalize(), from.cross(right).normalize()),
        })
    }

    /// The points the picture is fitted to; none: all that is drawn.
    pub(crate) fn fitted(&self, s: &Session) -> Result<Option<Vec<DVec3>>, String> {
        let Some(on) = self.on else { return Ok(None) };
        // A component that is a product stands for all of its parts.
        let shapes: Vec<_> = match s.cx.doc.product().is_some() {
            true => {
                let all = s.cx.build.shapes.iter();
                all.filter(|p| component_of(p.feature) == component_of(on))
                    .collect()
            }
            false => s.cx.build.shape(on).into_iter().collect(),
        };
        let points = shapes.into_iter().flat_map(|shape| {
            let faces = shape.mesh.each_corners().flatten();
            faces.chain(shape.mesh.each_edge().flat_map(|(ends, _)| ends))
        });
        let points: Vec<DVec3> = points.collect();
        match points.is_empty() {
            true => Err("this feature has no shape to look at".into()),
            false => Ok(Some(points)),
        }
    }

    /// How the picture is told: `iso`, or the direction.
    pub(crate) fn name(&self) -> String {
        match self.from {
            None => self.view.to_owned(),
            Some(d) => {
                let [x, y, z] = d.to_array().map(crate::state::fmt);
                format!("[{x}, {y}, {z}]")
            }
        }
    }
}

fn standard(s: &Session, view: &str) -> Result<(DVec3, DVec3), String> {
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    Ok(match view {
        "iso" => (DVec3::new(-1.0, 1.0, 0.0), DVec3::new(-1.0, -1.0, 2.0)),
        "front" => (y, z),
        "back" => (-y, z),
        "left" => (x, z),
        "right" => (-x, z),
        "top" => (x, y),
        "bottom" => (x, -y),
        "sketch" => {
            let plane =
                s.cx.active_sketch
                    .and_then(|id| s.cx.sketch_plane(id))
                    .ok_or("view 'sketch' needs a sketch being edited")?;
            (plane.x, plane.y)
        }
        _ => return Err(format!("unknown view '{view}'")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_looks_as_the_standard_view_of_that_side() {
        let s = Session::new();
        for view in ["iso", "front", "back", "left", "right", "top", "bottom"] {
            let (right, up) = Look::from(view).axes(&s).unwrap();
            let (right, up) = (right.normalize(), up.normalize());
            let look = Look {
                from: Some(right.cross(up) * 3.0),
                ..Look::from(view)
            };
            let (r, u) = look.axes(&s).unwrap();
            assert!(r.distance(right) < 1e-9 && u.distance(up) < 1e-9, "{view}");
        }
        let nowhere = Look {
            from: Some(DVec3::ZERO),
            ..Look::from("iso")
        };
        assert!(nowhere.axes(&s).is_err());
    }
}
