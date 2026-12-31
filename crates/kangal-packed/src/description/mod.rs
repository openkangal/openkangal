// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a package says of the model in it: the file `modelDescription.xml`
//! of versions 2.0 and 3.0 in one form.

mod check;
mod read;
mod write;

pub use check::{is_c_name, Fault};
pub use read::read;
pub use write::write;

use crate::units::Unit;

/// Its name in the package.
pub const FILE: &str = "modelDescription.xml";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Two,
    Three,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Description {
    pub version: Version,
    pub name: String,
    /// The library compares it at the start: they belong together.
    pub token: String,
    pub text: String,
    /// The program that made it, its author and its licence, as it says.
    pub tool: String,
    pub author: String,
    pub license: String,
    /// It brings its own solver.
    pub in_step: Option<Kind>,
    /// It tells slopes to a solver from outside.
    pub by_slopes: Option<Kind>,
    /// How many numbers tell of events by their sign.
    pub indicators: usize,
    pub units: Vec<Unit>,
    pub experiment: Experiment,
    pub variables: Vec<Variable>,
    pub structure: Structure,
}

/// One of the ways it can be run in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kind {
    /// The name of the library, without its ending.
    pub identifier: String,
    /// The program that made it must be installed.
    pub needs_tool: bool,
    /// The steps between two exchanges can differ.
    pub any_step: bool,
    /// Its state can be kept and gone back to.
    pub keeps_state: bool,
    /// It cannot stand twice in one process.
    pub once: bool,
    /// The step of its own solver, when it says so, s.
    pub inner_step: Option<f64>,
}

/// How its maker would run it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Experiment {
    pub start: Option<f64>,
    pub stop: Option<f64>,
    pub tolerance: Option<f64>,
    pub step: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: String,
    /// What the calls name the value by. Two with the same one are one value.
    pub reference: u32,
    pub text: String,
    pub sort: Sort,
    pub role: Role,
    pub changes: Changes,
    /// Absent where the standard has none for it.
    pub initial: Option<Initial>,
    /// As written; for a list the values with spaces between.
    pub start: Option<String>,
    pub unit: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// It is the slope of this one, by its place in the list.
    pub slope_of: Option<usize>,
    /// More than one number.
    pub is_list: bool,
}

/// What a value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Float64,
    Float32,
    Int8,
    UInt8,
    Int16,
    UInt16,
    /// The one whole number of 2.0.
    Int32,
    UInt32,
    Int64,
    UInt64,
    Boolean,
    /// One of several, by its number.
    Enumeration,
    String,
    Binary,
    Clock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Parameter,
    CalculatedParameter,
    StructuralParameter,
    Input,
    Output,
    Local,
    /// The time.
    Independent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changes {
    Never,
    /// After the start.
    Fixed,
    /// Only from outside, between steps.
    Tunable,
    Discrete,
    Continuous,
}

/// How its value at the start comes about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initial {
    Exact,
    Approx,
    Calculated,
}

/// Which values hang on which, by their places in the list of variables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Structure {
    pub outputs: Vec<Unknown>,
    pub slopes: Vec<Unknown>,
    pub at_start: Vec<Unknown>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unknown {
    pub variable: usize,
    /// Absent: it can hang on everything known.
    pub depends: Option<Vec<usize>>,
}

impl Sort {
    pub fn is_number(self) -> bool {
        !matches!(self, Sort::String | Sort::Binary | Sort::Clock)
    }
}

impl Variable {
    /// Its value at the start, where it is one number.
    pub fn start_number(&self) -> Option<f64> {
        let text = self.start.as_deref().filter(|_| !self.is_list)?.trim();
        match self.sort {
            Sort::Boolean => match text {
                "true" | "1" => Some(1.0),
                "false" | "0" => Some(0.0),
                _ => None,
            },
            sort if sort.is_number() => text.parse().ok(),
            _ => None,
        }
    }

    /// Does it take one number while the model runs?
    pub fn is_input_number(&self) -> bool {
        self.role == Role::Input && self.sort.is_number() && !self.is_list
    }

    /// Can whoever runs the model give it a value before the start?
    pub fn can_be_set(&self) -> bool {
        let free = !matches!(self.role, Role::Independent | Role::StructuralParameter)
            && self.changes != Changes::Never;
        let given = matches!(self.initial, Some(Initial::Exact | Initial::Approx));
        free && self.sort.is_number() && !self.is_list && (given || self.role == Role::Input)
    }
}

impl Description {
    pub fn variable(&self, name: &str) -> Option<&Variable> {
        self.variables.iter().find(|v| v.name == name)
    }

    /// The states, in the order every list of them has.
    pub fn states(&self) -> impl Iterator<Item = usize> + '_ {
        let slopes = self.structure.slopes.iter();
        slopes.filter_map(|s| self.variables.get(s.variable)?.slope_of)
    }
}

#[cfg(test)]
mod tests;
