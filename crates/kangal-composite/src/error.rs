// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a laminate could not be made or judged.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum CompositeError {
    /// No layer at all.
    Empty,
    /// A layer names a material that is not in the list.
    UnknownMaterial { layer: usize, material: usize },
    /// A layer without a thickness above zero.
    Thickness { layer: usize },
    /// The angle of a layer is no number.
    Angle { layer: usize },
    /// Stiffnesses that no material can have; the material's name.
    Elasticity(String),
    /// A value of a material that is needed and not there.
    Missing {
        material: String,
        value: &'static str,
    },
    /// The criterion is made for layers with one direction of fibres.
    OneDirectionOnly { material: String },
    /// A setting outside of what it may be.
    Setting(&'static str),
    /// The laminate has no stiffness left in some direction.
    NoStiffness,
    /// A written laminate that cannot be read: where (in characters) and why.
    Written { at: usize, why: &'static str },
    /// A name in a written laminate that no stack has.
    UnknownStack(String),
    /// A stack that is a part of itself.
    Ring(String),
    /// A line of a table that cannot be read, counted from 1.
    Row { line: usize, why: String },
    /// A ply, sequence or group that is not there.
    Reference(&'static str),
}

impl fmt::Display for CompositeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use CompositeError::*;
        match self {
            Empty => write!(f, "the laminate has no layers"),
            UnknownMaterial { layer, .. } => {
                write!(f, "layer {} names a material that is not there", layer + 1)
            }
            Thickness { layer } => write!(f, "layer {} needs a thickness", layer + 1),
            Angle { layer } => write!(f, "layer {} needs an angle", layer + 1),
            Elasticity(name) => write!(f, "the stiffness of {name} is not possible"),
            Missing { material, value } => write!(f, "{material} has no {value}"),
            OneDirectionOnly { material } => write!(
                f,
                "this criterion is for layers with fibres in one direction; {material} is not one"
            ),
            Setting(what) => write!(f, "{what}"),
            NoStiffness => write!(f, "the laminate has no stiffness left"),
            Written { at, why } => write!(f, "at character {}: {why}", at + 1),
            UnknownStack(name) => write!(f, "no stack is called {name}"),
            Ring(name) => write!(f, "the stack {name} is a part of itself"),
            Row { line, why } => write!(f, "line {line}: {why}"),
            Reference(what) => write!(f, "the {what} is not there"),
        }
    }
}

impl std::error::Error for CompositeError {}
