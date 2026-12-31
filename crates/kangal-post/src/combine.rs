// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sums of results with factors, and two results compared.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::ResultField;
use crate::measure::Measure;
use crate::model::Model;

/// The sum of results times factors, component by component. Right for load
/// cases of a linear study. The step of the first is kept.
pub fn combine(
    model: &Model,
    name: &str,
    parts: &[(f64, &ResultField)],
) -> Result<ResultField, PostError> {
    let Some(((_, first), rest)) = parts.split_first() else {
        return Err(PostError::Input("There is no result to add"));
    };
    first.check(model)?;
    for (_, other) in rest {
        first.check_like(other)?;
    }
    if parts.iter().any(|(factor, _)| !factor.is_finite()) {
        return Err(PostError::Input("A factor is not a number"));
    }
    let mut sum = vec![0.0; first.data().len()];
    for (factor, field) in parts {
        for (s, v) in sum.iter_mut().zip(field.data()) {
            *s += factor * v;
        }
    }
    // Two numbers near the largest there is add up to none.
    if sum.iter().any(|s| !s.is_finite()) {
        return Err(PostError::NotFinite { field: name.into() });
    }
    Ok(first.with_data(name.into(), sum))
}

/// A quantity of two results side by side.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    /// Second less first at every entry of the fields.
    pub difference: Vec<f64>,
    /// The difference largest without its sign, shown with it.
    pub largest: f64,
    /// Entry and place of it.
    pub entry: u32,
    pub point: DVec3,
    /// Root of the mean square of the differences over all entries.
    pub rms: f64,
    /// Largest difference over the largest value of the first result, both
    /// without sign; none when the first is zero everywhere.
    pub relative: Option<f64>,
}

/// Compares a quantity of two results on the same mesh. This is the difference
/// of the quantities; for the quantity of the difference (von Mises of a
/// stress change) use [`combine`] with factors 1 and -1.
pub fn compare(
    model: &Model,
    first: &ResultField,
    second: &ResultField,
    measure: impl Into<Measure>,
) -> Result<Comparison, PostError> {
    let measure = measure.into();
    first.check_like(second)?;
    let before = measure.values(model, first)?;
    let after = measure.values(model, second)?;
    let difference: Vec<f64> = before.iter().zip(&after).map(|(a, b)| b - a).collect();
    let mut entry = 0;
    for (i, d) in difference.iter().enumerate() {
        if d.abs() > difference[entry].abs() {
            entry = i;
        }
    }
    let largest = difference[entry];
    let reference = before.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    let squares: f64 = difference.iter().map(|d| d * d).sum();
    Ok(Comparison {
        largest,
        entry: entry as u32,
        point: first.entry_point(model, entry),
        rms: (squares / difference.len() as f64).sqrt(),
        relative: (reference > 0.0).then(|| largest.abs() / reference),
        difference,
    })
}
