// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one number a picture, a path or a list shows of a field.

use glam::DVec3;
use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::axes::Axes;
use crate::error::PostError;
use crate::field::{ResultField, Shear};
use crate::model::{Model, Place};
use crate::safety::Criterion;
use crate::tensor::{principal, tresca, von_mises};

/// What to read from a value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Quantity {
    /// One component, counted from 0; 0 is the value of a scalar.
    Component(usize),
    /// Length of a vector.
    Magnitude,
    /// Von Mises stress.
    VonMises,
    /// Tresca stress.
    Tresca,
    /// Principal value 0 (largest), 1 or 2 (smallest) of a tensor.
    Principal(usize),
    /// The principal value largest without its sign, shown with it.
    LargestPrincipal,
    /// Mean of the three normal components.
    Mean,
    /// Safety factor of a stress. `most` stands for every larger factor and
    /// for places without stress.
    Safety { criterion: Criterion, most: f64 },
}

/// A quantity, read in an axis system if one is given. The field is
/// interpolated first and the quantity is taken of the result.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub quantity: Quantity,
    pub axes: Option<Axes>,
}

impl From<Quantity> for Measure {
    fn from(quantity: Quantity) -> Measure {
        Measure {
            quantity,
            axes: None,
        }
    }
}

impl Measure {
    /// Unit of the number read from `field`; empty for a safety factor.
    pub fn unit<'a>(&self, field: &'a ResultField) -> &'a str {
        match self.quantity {
            Quantity::Safety { .. } => "",
            _ => &field.info().unit,
        }
    }

    /// Refuses a field of another mesh and a quantity it does not have.
    pub(crate) fn check(&self, model: &Model, field: &ResultField) -> Result<(), PostError> {
        field.check(model)?;
        let tensor = field.kind() == FieldKind::Tensor;
        let stress = tensor && field.info().shear == Shear::Tensor;
        let reason = match self.quantity {
            Quantity::Component(i) if i >= field.kind().components() => {
                "it does not have this component"
            }
            Quantity::Magnitude if field.kind() != FieldKind::Vector => {
                "only a vector has a length"
            }
            Quantity::VonMises | Quantity::Tresca | Quantity::Safety { .. } if !stress => {
                "this quantity needs a stress"
            }
            Quantity::Principal(_) | Quantity::LargestPrincipal | Quantity::Mean if !tensor => {
                "only a tensor has principal values and a mean"
            }
            Quantity::Principal(i) if i > 2 => "a tensor has three principal values",
            Quantity::Safety { criterion, most } => {
                criterion.check()?;
                if most.is_finite() && most > 0.0 {
                    return Ok(());
                }
                "the largest safety factor shown must be greater than zero"
            }
            _ => return Ok(()),
        };
        Err(PostError::Measure {
            field: field.name().into(),
            reason,
        })
    }

    /// The number of a value at `p`; the measure must have been checked.
    pub(crate) fn read(&self, field: &ResultField, p: DVec3, value: &[f64; 6]) -> f64 {
        let shear = field.info().shear;
        match self.quantity {
            Quantity::Component(i) => match &self.axes {
                Some(axes) => axes.turn(field.kind(), shear, p, value)[i],
                None => value[i],
            },
            Quantity::Magnitude => DVec3::new(value[0], value[1], value[2]).length(),
            Quantity::VonMises => von_mises(value),
            Quantity::Tresca => tresca(value),
            Quantity::Principal(i) => principal(value, shear).values[i],
            Quantity::LargestPrincipal => {
                let [first, _, third] = principal(value, shear).values;
                if first >= -third {
                    first
                } else {
                    third
                }
            }
            Quantity::Mean => (value[0] + value[1] + value[2]) / 3.0,
            Quantity::Safety { criterion, most } => {
                let used = criterion.use_of(value);
                if used * most > 1.0 {
                    1.0 / used
                } else {
                    most
                }
            }
        }
    }

    /// The number in an element.
    pub(crate) fn at(
        &self,
        model: &Model,
        field: &ResultField,
        element: u32,
        natural: DVec3,
        p: DVec3,
    ) -> f64 {
        self.read(field, p, &field.at(model, element, natural))
    }

    /// The number at a place.
    pub fn value(
        &self,
        model: &Model,
        field: &ResultField,
        place: &Place,
    ) -> Result<f64, PostError> {
        self.check(model, field)?;
        model.check_elements(std::iter::once(place.element))?;
        Ok(self.at(model, field, place.element, place.natural, place.point))
    }

    /// The number at every entry of the field (node, element, element node).
    pub fn values(&self, model: &Model, field: &ResultField) -> Result<Vec<f64>, PostError> {
        self.check(model, field)?;
        // Only axes that turn from place to place ask where an entry is.
        let point = |i| match self.axes {
            Some(_) => field.entry_point(model, i),
            None => DVec3::ZERO,
        };
        Ok((0..field.entry_count())
            .map(|i| self.read(field, point(i), &field.entry(i)))
            .collect())
    }
}
