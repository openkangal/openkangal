// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line of the rows "Turns about" (`kangal-model/src/analysis/forms/turning_axis.rs`).

use crate::analysis::Settings;
use crate::analysis_axis::axis_of_faces;
use crate::build::Shape;
use glam::DVec3;
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;

/// A point of it and its direction, of length 1: that of the `faces` of the first
/// body among them, or the one typed. `name` is that of the load.
pub(crate) fn line(
    name: &str,
    s: &Settings,
    shapes: &[&Shape],
    faces: &[BodyFace],
) -> Result<(DVec3, DVec3), AnalysisError> {
    let typed = match s.chosen("axis") {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        "z" => DVec3::Z,
        _ => {
            let found = faces.first().and_then(|first| {
                let own = faces.iter().filter(|f| f.body == first.body);
                let own: Vec<usize> = own.map(|f| f.face).collect();
                let (point, along) = axis_of_faces(shapes.get(first.body)?, &own)?;
                Some((point, along.try_normalize()?))
            });
            return found.ok_or_else(|| {
                AnalysisError::Condition(format!(
                    "{name}: its faces have no axis: choose X, Y or Z for it"
                ))
            });
        }
    };
    let at = ["at_x", "at_y", "at_z"].map(|id| s.get(id));
    Ok((at.into(), typed))
}
