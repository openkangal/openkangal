// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values along a line or a polyline over its length.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::ResultField;
use crate::measure::Measure;
use crate::model::{Model, Place};

/// Each point is looked for in the mesh.
const MOST_POINTS: usize = 1_000_000;

/// A point of a path. Without a place it is outside the solid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    /// Length along the path from its start.
    pub length: f64,
    pub point: DVec3,
    pub place: Option<Place>,
}

/// A path found once in the mesh; any field can then be read along it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Path {
    pub points: Vec<PathPoint>,
}

impl Path {
    /// `count` points (at least 2) spread evenly over the length of a
    /// polyline, and its corners. Points off the solid by up to `reach` are
    /// taken to the skin.
    pub fn polyline(
        model: &Model,
        corners: &[DVec3],
        count: usize,
        reach: f64,
    ) -> Result<Path, PostError> {
        if corners.iter().any(|p| !p.is_finite()) {
            return Err(PostError::Input("A point of the path is not a number"));
        }
        if count < 2 {
            return Err(PostError::Input("A path needs at least two points"));
        }
        if count > MOST_POINTS {
            return Err(PostError::Input("A path has at most a million points"));
        }
        let mut at = vec![0.0];
        for pair in corners.windows(2) {
            at.push(at[at.len() - 1] + pair[0].distance(pair[1]));
        }
        let total = at[at.len() - 1];
        if total <= 0.0 {
            return Err(PostError::Input("The path has no length"));
        }
        let near = 1e-9 * total;
        let mut points: Vec<PathPoint> = Vec::new();
        let mut add = |length: f64, point: DVec3| {
            if points.last().is_none_or(|last| length - last.length > near) {
                points.push(PathPoint {
                    length,
                    point,
                    place: model.locate(point, reach),
                });
            }
        };
        let mut step = 1;
        for (i, pair) in corners.windows(2).enumerate() {
            add(at[i], pair[0]);
            // The last even point is the end itself.
            while step < count - 1 {
                let length = total * step as f64 / (count - 1) as f64;
                if length >= at[i + 1] - near {
                    if length <= at[i + 1] + near {
                        step += 1;
                    }
                    break;
                }
                step += 1;
                let t = (length - at[i]) / (at[i + 1] - at[i]);
                add(length, pair[0].lerp(pair[1], t));
            }
        }
        add(total, corners[corners.len() - 1]);
        Ok(Path { points })
    }

    /// `count` points on the straight line from `start` to `end`.
    pub fn line(
        model: &Model,
        start: DVec3,
        end: DVec3,
        count: usize,
        reach: f64,
    ) -> Result<Path, PostError> {
        Path::polyline(model, &[start, end], count, reach)
    }

    /// The value at each point; none outside the solid.
    pub fn values(
        &self,
        model: &Model,
        field: &ResultField,
        measure: impl Into<Measure>,
    ) -> Result<Vec<Option<f64>>, PostError> {
        let measure = measure.into();
        measure.check(model, field)?;
        let places = self.points.iter().filter_map(|p| p.place);
        model.check_elements(places.map(|at| at.element))?;
        Ok(self
            .points
            .iter()
            .map(|p| {
                p.place
                    .map(|at| measure.at(model, field, at.element, at.natural, at.point))
            })
            .collect())
    }
}
