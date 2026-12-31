// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weights of a map by rows, and the record of where its points were found.
//! See docs/design/field-exchange.md.

use super::{MapError, MapOptions, PointReport};
use crate::Place;

/// Sparse weights, one row per item.
#[derive(Default)]
pub(super) struct Rows {
    /// End of each row in `ids` and `weights`.
    ends: Vec<usize>,
    ids: Vec<u32>,
    weights: Vec<f64>,
}

impl Rows {
    /// Append a row; entries of the same id are added up.
    pub fn push(&mut self, mut row: Vec<(u32, f64)>) {
        row.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let start = self.ids.len();
        for (id, w) in row {
            if self.ids.len() > start && self.ids.last() == Some(&id) {
                if let Some(last) = self.weights.last_mut() {
                    *last += w;
                }
            } else {
                self.ids.push(id);
                self.weights.push(w);
            }
        }
        self.ends.push(self.ids.len());
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn row(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let range = if i == 0 { 0 } else { self.ends[i - 1] }..self.ends[i];
        self.ids[range.clone()]
            .iter()
            .map(|&id| id as usize)
            .zip(self.weights[range].iter().copied())
    }
}

impl PointReport {
    /// Record a looked-up point; false when it is beyond the tolerance.
    pub(super) fn note(&mut self, place: Option<&Place>, tolerance: f64) -> bool {
        self.points += 1;
        let distance = place.map_or(f64::INFINITY, |p| p.distance);
        self.largest_distance = self.largest_distance.max(distance);
        if distance == 0.0 {
            self.inside += 1;
        } else if place.is_some() && distance <= tolerance {
            self.nearest += 1;
            self.largest_used_distance = self.largest_used_distance.max(distance);
        } else {
            self.beyond += 1;
            return false;
        }
        true
    }
}

pub(super) fn check_options(o: &MapOptions) -> Result<(), MapError> {
    // Infinity is allowed and means "always the nearest point".
    if o.tolerance >= 0.0 && o.max_correction >= 0.0 {
        Ok(())
    } else {
        Err(MapError::BadOption)
    }
}

pub(super) fn check_values(values: &[f64], expected: usize) -> Result<(), MapError> {
    if values.len() != expected {
        return Err(MapError::WrongSize {
            expected,
            got: values.len(),
        });
    }
    match values.iter().position(|v| !v.is_finite()) {
        Some(index) => Err(MapError::NotFinite { index }),
        None => Ok(()),
    }
}

/// Weighted sum of each component, and the same of the absolute values.
pub(super) fn totals(
    values: &[f64],
    components: usize,
    weight: impl Fn(usize) -> f64,
) -> (Vec<f64>, Vec<f64>) {
    let mut sum = vec![0.0; components];
    let mut size = vec![0.0; components];
    for (i, item) in values.chunks_exact(components).enumerate() {
        let w = weight(i);
        for (c, v) in item.iter().enumerate() {
            sum[c] += w * v;
            size[c] += (w * v).abs();
        }
    }
    (sum, size)
}
