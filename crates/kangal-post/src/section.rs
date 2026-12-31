// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections by a plane and the solid cut away in front of one.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::cut::Level;
use crate::error::PostError;
use crate::field::ResultField;
use crate::measure::Measure;
use crate::model::Model;
use crate::sheet::{Patch, Sheet};

/// A plane through a point with a unit normal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    point: DVec3,
    normal: DVec3,
}

impl Plane {
    pub fn new(point: DVec3, normal: DVec3) -> Result<Plane, PostError> {
        match normal.try_normalize() {
            Some(normal) if point.is_finite() => Ok(Plane { point, normal }),
            _ => Err(PostError::Input("The plane needs a point and a normal")),
        }
    }

    pub fn point(&self) -> DVec3 {
        self.point
    }

    pub fn normal(&self) -> DVec3 {
        self.normal
    }

    /// Distance of `p` in front of the plane.
    pub fn height(&self, p: DVec3) -> f64 {
        self.normal.dot(p - self.point)
    }

    fn with_level<T>(&self, model: &Model, use_it: impl FnOnce(&Level) -> T) -> T {
        let at_node = (0..model.node_count())
            .map(|n| self.height(model.node(n as u32)))
            .collect();
        let at = |element, natural| self.height(model.position(element, natural));
        use_it(&Level::new(model, at_node, 1e-10 * model.size(), &at))
    }
}

/// The solid cut by a plane.
#[derive(Clone, Debug)]
pub struct Section {
    plane: Plane,
    sheet: Sheet,
}

impl Section {
    /// Empty when the plane misses the solid. A plane along an outer face
    /// gives that face.
    pub fn new(model: &Model, plane: Plane) -> Section {
        let sheet = plane.with_level(model, |level| {
            let mut sheet = level.surface(model);
            sheet
                .triangles
                .extend(level.outer_faces_in_surface(model).triangles);
            sheet
        });
        Section { plane, sheet }
    }

    pub fn plane(&self) -> Plane {
        self.plane
    }

    /// The same plane with other triangles.
    pub(crate) fn with_sheet(&self, sheet: Sheet) -> Section {
        Section {
            plane: self.plane,
            sheet,
        }
    }

    /// The triangles, turned to the plane's normal.
    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }
}

/// The solid behind a plane; what lies in front of it (on the side of its
/// normal) is taken away.
#[derive(Clone, Debug)]
pub struct CutAway {
    /// What is left of the skin.
    pub skin: Sheet,
    /// The cut face, looking forward. With the skin it closes the solid.
    pub cap: Sheet,
}

impl CutAway {
    /// Skin and cut face with the values of a field.
    pub fn paint(
        &self,
        model: &Model,
        field: &ResultField,
        measure: impl Into<Measure>,
    ) -> Result<[Patch; 2], PostError> {
        let measure = measure.into();
        Ok([
            self.skin.paint(model, field, measure)?,
            self.cap.paint(model, field, measure)?,
        ])
    }
}

pub fn cut_away(model: &Model, plane: Plane) -> CutAway {
    plane.with_level(model, |level| CutAway {
        skin: level.skin_below(model),
        cap: level.surface(model),
    })
}

/// The outside of the whole elements whose centre is behind the plane: shows
/// the elements themselves.
pub fn elements_behind(model: &Model, plane: Plane) -> Sheet {
    let behind =
        (0..model.element_count() as u32).filter(|&e| plane.height(model.centre(e)) <= 0.0);
    let faces = model.outer_faces_of(behind);
    Sheet::of_faces(model, &faces).unwrap_or_default()
}
