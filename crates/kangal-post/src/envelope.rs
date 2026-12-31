// SPDX-License-Identifier: AGPL-3.0-or-later
//! The worst value at every place over several results.

use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::{FieldInfo, ResultField, Shear};
use crate::measure::Measure;
use crate::model::Model;

/// Which value is the worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Largest,
    Smallest,
    /// Largest without its sign, shown with it.
    LargestAbsolute,
}

/// The worst values and where they come from.
#[derive(Clone, Debug)]
pub struct Envelope {
    /// A scalar at the places of the results.
    pub field: ResultField,
    /// Per entry, the number of the result it was taken from; the first one
    /// among equals.
    pub from: Vec<u32>,
}

/// The worst value of a quantity at every place over several results on the
/// same mesh: load cases, or steps of one study.
pub fn envelope(
    model: &Model,
    name: &str,
    results: &[&ResultField],
    measure: impl Into<Measure>,
    keep: Keep,
) -> Result<Envelope, PostError> {
    let measure = measure.into();
    let Some((first, rest)) = results.split_first() else {
        return Err(PostError::Input("There is no result to look at"));
    };
    let mut worst = measure.values(model, first)?;
    let mut from = vec![0; worst.len()];
    for (number, result) in rest.iter().enumerate() {
        first.check_like(result)?;
        for (i, value) in measure.values(model, result)?.into_iter().enumerate() {
            let worse = match keep {
                Keep::Largest => value > worst[i],
                Keep::Smallest => value < worst[i],
                Keep::LargestAbsolute => value.abs() > worst[i].abs(),
            };
            if worse {
                worst[i] = value;
                from[i] = number as u32 + 1;
            }
        }
    }
    let info = FieldInfo {
        name: name.into(),
        unit: measure.unit(first).into(),
        step: None,
        shear: Shear::Tensor,
    };
    let field = ResultField::new(model, info, first.location(), FieldKind::Scalar, worst)?;
    Ok(Envelope { field, from })
}
