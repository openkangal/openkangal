// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model with its parts made flat: every number has its full name
//! (`motor.shaft.w`), joints that are connected become equations, and what is
//! known before the run is worked out.

mod convert;
mod join;
mod lines;
mod named;
mod parts;

use crate::expr::{fits, value, Relation, E};
use crate::tree::{Class, Said};
use crate::EquationError;
use convert::Loops;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Told<T> = Result<T, EquationError>;

/// More is no model for a full matrix.
const MOST: usize = 2000;

/// Steps to unfold a model: parts, names, places of rows, rounds of loops. A few lines can
/// ask for more parts in parts, or loops in loops, than there is time and memory for. A
/// model of 2000 unknowns takes some hundred thousand.
const MOST_WORK: usize = 10_000_000;
/// Parts of all equations together, each as often as it is looked at.
const MOST_PARTS: u64 = 20_000_000;

/// An expression with the part whose names it uses, and which place of a row
/// is meant.
#[derive(Clone, Debug)]
struct Scoped {
    scope: String,
    said: Rc<Said>,
    pick: Vec<usize>,
    loops: Loops,
}

impl Scoped {
    fn new(scope: &str, said: &Rc<Said>) -> Scoped {
        Scoped {
            scope: scope.to_owned(),
            said: Rc::clone(said),
            pick: Vec::new(),
            loops: Loops::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Number,
    Truth,
}

/// What a name stands for.
#[derive(Clone, Debug)]
enum Is {
    /// Worked out before the run.
    Known,
    /// An unknown or an input.
    Value(usize),
    /// Changes only at events.
    Kept(usize),
    /// A truth that is another word for an expression.
    Word(Option<Scoped>),
}

#[derive(Clone, Debug)]
struct Entry {
    is: Is,
    is_flow: bool,
    line: usize,
    value: Option<Scoped>,
    start: Option<Scoped>,
    fixed: Option<Scoped>,
}

#[derive(Clone, Debug, Default)]
pub struct Unknown {
    pub name: String,
    pub start: f64,
    /// Was a start given? If not, any value may be taken for it.
    pub has_start: bool,
    pub is_fixed: bool,
    pub is_input: bool,
    /// It turned out to change only at events.
    pub is_gone: bool,
    /// The unknown that is its derivative.
    pub slope: Option<usize>,
}

/// What happens at an event.
#[derive(Clone, Debug)]
pub enum Act {
    Keep(usize, E),
    Begin(usize, E),
}

/// The first condition that becomes true has its acts done.
#[derive(Clone, Debug, Default)]
pub struct When {
    pub ways: Vec<(Vec<E>, Vec<Act>)>,
}

#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub unknowns: Vec<Unknown>,
    /// Each has to be 0; with what a person calls it.
    pub equations: Vec<(E, String)>,
    /// These only at the start.
    pub first: Vec<(E, String)>,
    pub relations: Vec<Relation>,
    /// Name and start of what changes only at events.
    pub kept: Vec<(String, f64)>,
    pub whens: Vec<When>,
    /// First moment and time from one to the next.
    pub beats: Vec<[f64; 2]>,
    pub held: Vec<(E, String)>,
    /// Every number and truth by its name.
    pub names: BTreeMap<String, E>,
}

/// Values given to parameters from outside, and parameters that are to be
/// found from what is measured, each with its first guess.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub values: Vec<(String, f64)>,
    pub found: Vec<(String, f64)>,
}

struct Flattener<'a> {
    classes: &'a [Rc<Class>],
    changes: &'a Changes,
    entries: BTreeMap<String, Entry>,
    /// Of an array its sizes, by the name without places.
    sizes: BTreeMap<String, Vec<usize>>,
    /// Parts with the equations of their classes, by their names.
    lines: Vec<parts::Own>,
    joints: BTreeSet<String>,
    wires: Vec<[join::End; 2]>,
    /// Numbers that were worked out, and those being worked out.
    known: BTreeMap<String, E>,
    asked: Vec<String>,
    /// How deep it was when the first of those was asked for, and one that has to be
    /// worked out before them (named.rs).
    begun: usize,
    needed: Option<String>,
    deep: usize,
    /// Steps so far.
    work: Cell<usize>,
    out: Flat,
}

pub fn flatten(classes: &[Rc<Class>], changes: &Changes) -> Told<Flat> {
    let Some(model) = classes.last() else {
        return EquationError::model("there is no model in the text yet");
    };
    let mut f = Flattener {
        classes,
        changes,
        entries: BTreeMap::new(),
        sizes: BTreeMap::new(),
        lines: Vec::new(),
        joints: BTreeSet::new(),
        wires: Vec::new(),
        known: BTreeMap::new(),
        asked: Vec::new(),
        begun: 0,
        needed: None,
        deep: 0,
        work: Cell::new(0),
        out: Flat::default(),
    };
    for (name, _) in changes.values.iter().chain(&changes.found) {
        if changes.found.iter().filter(|f| f.0 == *name).count() > 1 {
            return EquationError::model(format!("{name} is to be found twice"));
        }
    }
    f.part(model, "", &[], Vec::new())?;
    for (name, _) in changes.values.iter().chain(&changes.found) {
        let own = f.entries.get(name).map(|e| &e.is);
        let is_parameter = matches!(own, Some(Is::Known))
            || (matches!(own, Some(Is::Value(_))) && changes.found.iter().any(|f| f.0 == *name));
        if !is_parameter {
            return EquationError::model(format!("the model has no parameter {name}"));
        }
    }
    f.number_unknowns()?;
    f.equations()?;
    f.joined()?;
    f.name_all()?;
    f.out.fits()?;
    Ok(f.out)
}

impl Flat {
    /// Can all that is looked at in every step be looked at in a time a person waits for?
    fn fits(&self) -> Told<()> {
        let own = self.equations.iter().chain(&self.first).chain(&self.held);
        let own = own.map(|(e, _)| e);
        let relations = self.relations.iter().flat_map(|r| [&r.a, &r.b]);
        let whens = self.whens.iter().flat_map(|w| &w.ways).flat_map(|w| &w.0);
        let mut parts: u64 = 0;
        for e in own.chain(relations).chain(whens) {
            fits(e)?;
            parts = parts.saturating_add(e.size);
        }
        match parts > MOST_PARTS {
            true => too_large(),
            false => Ok(()),
        }
    }
}

/// The derivative of unknown `i`, made when it is not there yet.
pub fn slope_of(all: &mut Vec<Unknown>, i: usize) -> Told<E> {
    if let Some(own) = all[i].slope {
        return Ok(value(own));
    }
    let of = &all[i];
    if of.is_input {
        return EquationError::model(format!(
            "the input {} would have to be differentiated: put a store behind it, or give its \
             derivative as an input too",
            of.name
        ));
    }
    let name = format!("der({})", of.name);
    all.push(Unknown {
        name,
        ..Unknown::default()
    });
    let own = all.len() - 1;
    all[i].slope = Some(own);
    Ok(value(own))
}

/// `a` and `b` with a point between them.
fn below(scope: &str, name: &str) -> String {
    match scope.is_empty() {
        true => name.to_owned(),
        false => format!("{scope}.{name}"),
    }
}

fn too_large<T>() -> Told<T> {
    EquationError::model(
        "the model is too large: its parts, rows and loops unfold to more than is computed here",
    )
}

impl Flattener<'_> {
    /// Counts `steps` more, before they are done.
    fn spend(&self, steps: usize) -> Told<()> {
        let now = self.work.get().saturating_add(steps);
        self.work.set(now);
        match now > MOST_WORK {
            true => too_large(),
            false => Ok(()),
        }
    }

    /// Starts and what is given with them.
    fn number_unknowns(&mut self) -> Told<()> {
        self.look_for_events()?;
        let names: Vec<String> = self.entries.keys().cloned().collect();
        for name in names {
            let entry = self.entries[&name].clone();
            let start = match &entry.start {
                Some(s) => Some(self.constant(s)?),
                None => None,
            };
            match entry.is {
                Is::Value(i) => {
                    let is_fixed = match &entry.fixed {
                        Some(s) => self.constant(s)? != 0.0,
                        None => false,
                    };
                    let own = &mut self.out.unknowns[i];
                    // A parameter that is looked for has its guess.
                    if !own.has_start {
                        own.start = start.unwrap_or(0.0);
                        own.has_start = start.is_some();
                    }
                    own.is_fixed |= is_fixed;
                }
                Is::Kept(i) => self.out.kept[i].1 = start.unwrap_or(0.0),
                _ => {}
            }
        }
        Ok(())
    }

    fn name_all(&mut self) -> Told<()> {
        let names: Vec<String> = self.entries.keys().cloned().collect();
        for name in names {
            // A truth nothing says and a parameter without a value are
            // missed where they are used.
            if let Ok(own) = self.named(&name, 0) {
                self.out.names.insert(name, own);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
