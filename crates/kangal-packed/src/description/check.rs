// SPDX-License-Identifier: AGPL-3.0-or-later
//! What must hold in a description before anything is made of it.

use super::{Description, Initial, Role, Variable, Version};
use std::collections::HashSet;
use std::fmt;

/// The longest name of a library we give out.
const LONGEST: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// It can be run in none of the two ways.
    NoKind,
    /// The name of its library would be none in C.
    Identifier(String),
    /// Two variables have this name.
    Twice(String),
    /// This variable needs a value at the start and has none.
    NoStart(String),
    /// This one is worked out and has a value at the start all the same.
    Start(String),
    /// The structure names it among the slopes, and it is the slope of none.
    NoSlope(String),
    /// Its value at the start is not of its sort.
    Value(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::NoKind => write!(f, "it can be run neither in step nor by its slopes"),
            Fault::Identifier(n) => write!(f, "'{n}' is no name for a library"),
            Fault::Twice(n) => write!(f, "two variables are called {n}"),
            Fault::NoStart(n) => write!(f, "{n} has no value at the start"),
            Fault::Start(n) => write!(f, "{n} is worked out and has a value at the start"),
            Fault::NoSlope(n) => write!(f, "{n} stands among the slopes and is of no state"),
            Fault::Value(n) => write!(f, "the value of {n} at the start is none of its sort"),
        }
    }
}

/// Is `name` a name in C, as that of a library must be?
pub fn is_c_name(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !name.starts_with(|c: char| c.is_ascii_digit())
        && (1..=LONGEST).contains(&name.len())
        && name.chars().all(fits)
}

/// The same for one from elsewhere: any length, but no way out of its folder.
fn is_library(name: &str) -> bool {
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !name.is_empty() && name.chars().all(fits)
}

impl Description {
    pub fn check(&self) -> Result<(), Fault> {
        if self.in_step.is_none() && self.by_slopes.is_none() {
            return Err(Fault::NoKind);
        }
        for kind in self.in_step.iter().chain(&self.by_slopes) {
            if !is_library(&kind.identifier) {
                return Err(Fault::Identifier(kind.identifier.clone()));
            }
        }
        let mut names = HashSet::new();
        for v in &self.variables {
            if !names.insert(v.name.as_str()) {
                return Err(Fault::Twice(v.name.clone()));
            }
            self.check_start(v)?;
        }
        for s in &self.structure.slopes {
            let v = &self.variables[s.variable];
            if v.slope_of.is_none() {
                return Err(Fault::NoSlope(v.name.clone()));
            }
        }
        Ok(())
    }

    fn check_start(&self, v: &Variable) -> Result<(), Fault> {
        let name = || v.name.clone();
        let given = matches!(v.initial, Some(Initial::Exact | Initial::Approx));
        let needs = given || v.role == Role::Input;
        // Of bytes and clocks nothing is read here; lists can have their
        // values by a size that is set later.
        let told = v.sort.is_number() && !v.is_list;
        match &v.start {
            None if needs && told => Err(Fault::NoStart(name())),
            // Files of 2.0 often have one that says nothing.
            Some(_) if !needs && self.version == Version::Three => Err(Fault::Start(name())),
            Some(_) if told && v.start_number().is_none() => Err(Fault::Value(name())),
            _ => Ok(()),
        }
    }
}
