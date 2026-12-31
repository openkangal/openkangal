// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bends of the sheet metal bodies of an analysed part, from the records of
//! their sheets: a study can count with the wall and the metal the bending left
//! (docs/design/thin-part-case.md, "Bends as they were made").

use crate::analysis_source::Source;
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sheet_metal::body_sheet;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use serde::{Deserialize, Serialize};

/// Lengths that agree so well are equal, mm.
const SAME: f64 = 1e-4;

/// A bend of the sheet of a body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BentWall {
    /// The body its solid is shown under.
    pub body: FeatureId,
    /// A place on its axis, and the way of it.
    pub axis: [[f64; 3]; 2],
    /// Inside, mm.
    pub radius: f64,
    /// Of the sheet, mm.
    pub thickness: f64,
    pub k: f64,
}

/// A bend with its faces on the solid a study takes.
#[derive(Clone, Debug, PartialEq)]
pub struct BentFaces<'a> {
    pub bend: &'a BentWall,
    /// The faces on its inner side; a bend without a radius has none.
    pub inner: Vec<usize>,
    pub outer: Vec<usize>,
}

impl BentWall {
    /// Of the part session `s` holds.
    pub fn of(s: &Session) -> Vec<BentWall> {
        let (doc, build) = (&s.cx.doc, &s.cx.build);
        let mut out = Vec::new();
        for solid in &build.shapes {
            let Some(sheet) = body_sheet(doc, build, solid.feature) else {
                continue;
            };
            out.extend(sheet.part.bends.iter().map(|b| BentWall {
                body: solid.feature,
                axis: [b.axis_origin.to_array(), b.axis_dir.to_array()],
                radius: b.radius,
                thickness: b.thickness,
                k: b.k,
            }));
        }
        out
    }

    /// The round faces of `solid` about its axis, `radius` from it.
    fn faces(&self, solid: &Shape, radius: f64) -> Vec<usize> {
        let [at, way] = self.axis.map(DVec3::from_array);
        let own = |s: &Surface| match s {
            Surface::Cylinder(c) => {
                (c.frame.origin - at).cross(way).length() < SAME
                    && c.frame.z.cross(way).length() < 1e-6
                    && (c.radius - radius).abs() < SAME
            }
            _ => false,
        };
        let all = solid.solid.faces.iter().enumerate();
        all.filter(|(_, f)| own(&f.surface)).map(|f| f.0).collect()
    }
}

impl Source {
    /// The bends of `solid` that are still on it: it may be in a simpler shape
    /// than it is drawn in.
    pub fn bends(&self, solid: &Shape) -> Vec<BentFaces<'_>> {
        let own = self.bent.iter().filter(|b| b.body == solid.feature);
        let found = own.map(|bend| BentFaces {
            bend,
            inner: bend.faces(solid, bend.radius),
            outer: bend.faces(solid, bend.radius + bend.thickness),
        });
        found.filter(|b| !b.outer.is_empty()).collect()
    }
}
