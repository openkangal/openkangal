// SPDX-License-Identifier: AGPL-3.0-or-later
//! The marks of a Curvature Analysis: where surfaces and curves bend most and
//! where curves turn over (docs/design/gsd-offset-extrapolate-blend.md §5).
//! They come from the surfaces and curves themselves; what was found of a shape
//! is kept until the shape changes, as the search takes its time.

use super::surface_analysis::AnalysisCommand;
use crate::build::Shape;
use crate::command::{number_text, Field, FieldValue, Overlay, Unit};
use glam::DVec3;
use kangal_kernel::curve_marks::{curve_marks, CurveMarks};
use kangal_kernel::gsd_ops::most_bent::{most_bent, BendSearch};

/// What was found of one shape.
struct Read {
    shape: Shape,
    faces: BendSearch,
    /// Of every edge of a wire.
    curves: Vec<CurveMarks>,
}

impl Read {
    fn of(shape: &Shape) -> Read {
        let solid = &shape.solid;
        let edges: &[_] = match solid.faces.is_empty() {
            true => &solid.edges,
            false => &[],
        };
        Read {
            shape: shape.clone(),
            faces: most_bent(solid),
            curves: edges
                .iter()
                .map(|e| curve_marks(&e.curve, e.t0, e.t1))
                .collect(),
        }
    }
}

/// The marks of all shapes looked at.
#[derive(Default)]
pub(super) struct Peaks(Vec<Read>);

impl Peaks {
    /// Reads the shapes that were not read yet, and forgets the others.
    pub fn refresh(&mut self, shapes: &[Shape]) {
        let mut before = std::mem::take(&mut self.0);
        for shape in shapes {
            let known = before.iter().position(|r| Shape::ptr_eq(&r.shape, shape));
            self.0.push(match known {
                Some(at) => before.swap_remove(at),
                None => Read::of(shape),
            });
        }
    }

    /// The most bent place of all, and its curvature.
    fn most(&self) -> Option<(DVec3, f64)> {
        let faces = self.0.iter().filter_map(|r| r.faces.most);
        let curves = self.0.iter().flat_map(|r| &r.curves);
        let sharpest = curves.filter_map(|c| c.most.map(|s| (s.point, s.curvature)));
        (faces.map(|m| (m.at, m.bend)).chain(sharpest)).max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Marks the places: a point each, and the radius beside it.
    pub fn draw(&self, overlay: &mut Overlay) {
        let radius = |bend: f64| format!("R {} mm", number_text(1.0 / bend, 3));
        let most = self.most();
        if let Some((at, bend)) = most {
            overlay.points.push(at);
            overlay.labels.push((at, radius(bend)));
        }
        for c in self.0.iter().flat_map(|r| &r.curves) {
            overlay.points.extend(&c.turns);
            for peak in &c.peaks {
                // The sharpest one has its mark.
                if most.is_none_or(|m| m.0 != peak.point) {
                    overlay.points.push(peak.point);
                    overlay.labels.push((peak.point, radius(peak.curvature)));
                }
            }
        }
    }

    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let count = |key, n: usize| row(key, FieldValue::Count(n));
        let radius = self.most().map(|m| 1.0 / m.1);
        let mut rows = vec![row(
            "f_an_min_radius",
            AnalysisCommand::reading(radius, Unit::Length),
        )];
        let curves = || self.0.iter().flat_map(|r| &r.curves);
        if curves().next().is_some() {
            rows.push(count("f_an_peaks", curves().map(|c| c.peaks.len()).sum()));
            rows.push(count("f_an_turns", curves().map(|c| c.turns.len()).sum()));
        }
        // What the radius does not speak for.
        let pointed: usize = self.0.iter().map(|r| r.faces.without_value).sum();
        if pointed > 0 {
            rows.push(count("f_an_pointed", pointed));
        }
        let unread: usize = self.0.iter().map(|r| r.faces.unread).sum();
        if unread > 0 {
            rows.push(count("f_an_unread", unread));
        }
        rows
    }
}
