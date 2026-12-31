// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert Template at every point of a sketch
//! (docs/design/feature-templates.md, section 3): the input that holds a point
//! of a sketch is varied over all its points, the others stay as picked.

use crate::command::Cx;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::SubName;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use kangal_kernel::boolean::chart::{FaceChart, Where};

/// The points one input can go through.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AllPoints {
    /// The input that holds one of them.
    input: usize,
    sketch: FeatureId,
    points: Vec<(ElementId, DVec2)>,
}

impl AllPoints {
    /// Of the first input that holds a point of a sketch with more than one.
    pub fn of(doc: &Document, picked: &[Option<Reference>]) -> Option<AllPoints> {
        picked.iter().enumerate().find_map(|(input, held)| {
            let Some(Reference::Element { sketch, element }) = held else {
                return None;
            };
            let drawn = doc.sketch(*sketch)?;
            let is_point = matches!(drawn.element(*element)?.curve, SketchEntity::Point { .. });
            let points = is_point.then(|| crate::hole::points_of(drawn, true))?;
            (points.len() > 1).then_some(AllPoints {
                input,
                sketch: *sketch,
                points,
            })
        })
    }

    pub fn count(&self) -> usize {
        self.points.len()
    }

    /// What is picked for each place, from what is picked for one.
    pub fn places(&self, picked: &[Reference]) -> Vec<Vec<Reference>> {
        let at = |&(element, _): &(ElementId, DVec2)| {
            let mut place = picked.to_vec();
            place[self.input] = Reference::Element {
                sketch: self.sketch,
                element,
            };
            place
        };
        self.points.iter().map(at).collect()
    }

    /// The number of the point of place `at`, as its sketch counts.
    pub fn number(&self, at: usize) -> u32 {
        self.points[at].0 .0
    }

    /// The places whose point lies beside the flat face among `picked`, seen
    /// along its normal: what is made there may hang in the air. Without such a
    /// face nothing is said.
    pub fn beside(&self, cx: &Cx, picked: &[Reference]) -> Vec<usize> {
        self.off_face(cx, picked).unwrap_or_default()
    }

    fn off_face(&self, cx: &Cx, picked: &[Reference]) -> Option<Vec<usize>> {
        let face = picked.iter().find_map(|r| match r {
            Reference::Sub(SubName::Face(face)) => Some(*face),
            _ => None,
        })?;
        let flat = cx.face_plane(&face)?;
        let shape = cx.build.shape(face.feature)?;
        let crate::naming::SubRef::Face(f) = shape.resolve(&SubName::Face(face)).ok()? else {
            return None;
        };
        let solid = &shape.solid;
        let chart = FaceChart::new(&solid.vertices, &solid.edges, &solid.faces[f]).ok()?;
        let drawn = cx.sketch_plane(self.sketch)?;
        let is_off = |p: DVec2| {
            let onto = flat.point(flat.project(drawn.point(p, 0.0)), 0.0);
            chart.contains(onto) == Where::Out
        };
        let places = self.points.iter().enumerate();
        Some(
            places
                .filter(|(_, (_, p))| is_off(*p))
                .map(|(at, _)| at)
                .collect(),
        )
    }
}
