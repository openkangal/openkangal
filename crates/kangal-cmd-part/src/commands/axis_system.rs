// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of the Axis System dialog (`commands::reference`) by type:
//! axes given by elements, or numbers for the origin and the turns
//! (docs/design/features.md §18).

use crate::command::{Field, FieldValue};
use crate::doc::Reference;
use crate::reference::AxisSystemDef;

/// The types, in the order of the definitions.
pub const TYPES: &[&str] = &["as_type_standard", "as_type_euler"];

/// The Reverse rows of the three axes, in X, Y, Z order.
const REVERSED: [&str; 3] = ["f_as_x_reversed", "f_as_y_reversed", "f_as_z_reversed"];
const AT: [&str; 3] = ["f_as_at_x", "f_as_at_y", "f_as_at_z"];
const ANGLES: [&str; 3] = ["f_as_angle1", "f_as_angle2", "f_as_angle3"];

/// The numbers and marks of the dialog, kept across a change of type.
#[derive(Clone, Copy, Debug, Default)]
pub struct Values {
    reversed: [bool; 3],
    at: [f64; 3],
    angles: [f64; 3],
}

impl Values {
    /// Takes the values of `def`; its type and the elements of its boxes.
    pub fn load(&mut self, def: &AxisSystemDef) -> (usize, Vec<(&'static str, Reference)>) {
        let mut held = Vec::new();
        let mut put = |key, r: &Option<Reference>| held.extend(r.clone().map(|r| (key, r)));
        let ty = match def {
            AxisSystemDef::Standard {
                origin,
                x,
                y,
                z,
                reversed,
            } => {
                put("f_as_origin", origin);
                put("f_as_x", x);
                put("f_as_y", y);
                put("f_as_z", z);
                self.reversed = *reversed;
                0
            }
            AxisSystemDef::Euler { origin, at, angles } => {
                put("f_as_origin", origin);
                self.at = *at;
                self.angles = *angles;
                1
            }
        };
        (ty, held)
    }

    /// The definition of type `ty`, with the elements of the boxes.
    pub fn definition(&self, ty: usize, held: impl Fn(&str) -> Option<Reference>) -> AxisSystemDef {
        let origin = held("f_as_origin");
        if ty == 1 {
            return AxisSystemDef::Euler {
                origin,
                at: self.at,
                angles: self.angles,
            };
        }
        AxisSystemDef::Standard {
            origin,
            x: held("f_as_x"),
            y: held("f_as_y"),
            z: held("f_as_z"),
            reversed: self.reversed,
        }
    }

    pub fn rows(&self, ty: usize) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        if ty == 1 {
            let at = AT.into_iter().zip(self.at);
            let angles = ANGLES.into_iter().zip(self.angles);
            return at
                .map(|(key, v)| field(key, FieldValue::Length(v)))
                .chain(angles.map(|(key, v)| field(key, FieldValue::Angle(v))))
                .collect();
        }
        let reversed = REVERSED.into_iter().zip(self.reversed);
        reversed
            .map(|(key, v)| field(key, FieldValue::Bool(v)))
            .collect()
    }

    /// Takes a value typed into one of the rows.
    pub fn set(&mut self, key: &str, value: &FieldValue) {
        let place = |keys: [&str; 3]| keys.iter().position(|k| *k == key);
        match value {
            FieldValue::Bool(v) => {
                if let Some(i) = place(REVERSED) {
                    self.reversed[i] = *v;
                }
            }
            FieldValue::Length(v) => {
                if let Some(i) = place(AT) {
                    self.at[i] = *v;
                }
            }
            FieldValue::Angle(v) => {
                if let Some(i) = place(ANGLES) {
                    self.angles[i] = *v;
                }
            }
            _ => {}
        }
    }
}
