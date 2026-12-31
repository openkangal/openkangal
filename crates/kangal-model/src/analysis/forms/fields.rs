// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values by place that only described kinds give, such as an electric
//! field, or that only some solutions of another kind have: what they are,
//! and those of one step.

use super::super::kinds;
use super::STUDIES;
use crate::units::Quantity;
use glam::DVec3;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// What a value by place is.
#[derive(Debug)]
pub struct FieldForm {
    /// Its name in files, unlike that of any other field; it never changes.
    pub id: &'static str,
    /// The text key of its name.
    pub name: &'static str,
    /// The values are in the unit this quantity is held in.
    pub quantity: Quantity,
    /// Is it never negative?
    pub is_size: bool,
    /// Does it point somewhere at each node? Arrows can then be drawn.
    pub is_directed: bool,
    /// Are the small values the ones to look at?
    pub small_is_bad: bool,
}

/// One of the fields the forms have.
#[derive(Clone, Copy)]
pub struct FieldId(pub &'static FieldForm);

impl PartialEq for FieldId {
    fn eq(&self, other: &FieldId) -> bool {
        self.0.id == other.0.id
    }
}

impl Eq for FieldId {}

impl std::fmt::Debug for FieldId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.id)
    }
}

impl FieldId {
    pub fn find(id: &str) -> Option<FieldId> {
        let forms = STUDIES.iter().flat_map(|f| f.fields);
        let mut all = forms.chain(kinds::FIELDS);
        all.find(|f| f.id == id).map(|f| FieldId(f))
    }
}

impl Serialize for FieldId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0.id)
    }
}

impl<'d> Deserialize<'d> for FieldId {
    fn deserialize<D: Deserializer<'d>>(d: D) -> Result<FieldId, D::Error> {
        let id = String::deserialize(d)?;
        FieldId::find(&id).ok_or_else(|| serde::de::Error::custom(format!("no field {id}")))
    }
}

/// The values of a field in one step, one per node.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldValues {
    pub of: FieldId,
    /// Of a field with a direction its length.
    pub sizes: Vec<f64>,
    /// Empty when it has no direction.
    pub along: Vec<DVec3>,
}

impl FieldValues {
    pub fn plain(of: &'static FieldForm, sizes: Vec<f64>) -> FieldValues {
        FieldValues {
            of: FieldId(of),
            sizes,
            along: Vec::new(),
        }
    }

    /// A field with a direction at each node.
    pub fn directed(of: &'static FieldForm, along: Vec<DVec3>) -> FieldValues {
        FieldValues {
            of: FieldId(of),
            sizes: along.iter().map(|v| v.length()).collect(),
            along,
        }
    }
}
