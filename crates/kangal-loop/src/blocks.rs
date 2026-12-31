// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks of a design graph and what each is to the rounds.

use crate::choice::{allowed, nearest};
use crate::{choice, goal, requirement};
use kangal_artisan::node::OptionSpec;
use kangal_artisan::registry::ShapeFn;
use kangal_artisan::{Access, Call, Group, NodeDef, PortSpec, Registry, Tree, Value, ValueType};
use std::collections::BTreeMap;

pub const VARIABLE: &str = "loop.variable@1";
pub const ROUND: &str = "loop.round@1";
pub const REPEAT: &str = "loop.repeat@1";
pub const SEARCH: &str = "loop.goal_search@1";

/// Options the rounds hand to a block begin with this. No block declares them,
/// so no edit can set them; those of a file from elsewhere are taken out
/// ([`crate::DesignGraph::drop_handed`]).
pub(crate) const HANDED: char = '=';
pub(crate) const NOW: &str = "=now";
pub(crate) const NUMBER: &str = "=round";
pub(crate) const FOUND: &str = "=found";
/// How many values an answer has.
pub(crate) const COUNT: &str = "=count";
pub(crate) const FAILED: &str = "=failed";

/// The options of a variable that hold its value: the smallest and the
/// largest one, and how far apart they are.
pub(crate) const VARIABLE_RANGE: [&str; 3] = ["low", "high", "step"];

/// What a block is to the rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Gives a dimension of the design its value: option `of`, output
    /// `value`.
    Variable,
    /// Has no inputs; its outputs are answers of the world.
    Ask,
    /// Has inputs and is computed by the world from them, after the blocks
    /// before it: a study in a chain.
    Task,
    /// Knows the number of the round.
    Round,
    /// Says when the rounds end.
    Repeat,
    /// Chooses the designs: tries variables without a value of their own.
    Search,
    /// Gives what belongs to one of several names: input and output `item`,
    /// all names on the output `fits`, and the setting `search` that leaves
    /// the choice to Goal Search.
    Choice,
}

/// The blocks a program knows.
#[derive(Clone, Debug)]
pub struct Blocks {
    registry: Registry,
    roles: BTreeMap<&'static str, Role>,
    /// What travels on an input or output, by block and port: the name of a
    /// kind of quantity.
    taken: BTreeMap<(&'static str, &'static str), &'static str>,
    given: BTreeMap<(&'static str, &'static str), &'static str>,
}

impl Default for Blocks {
    fn default() -> Blocks {
        Blocks::standard()
    }
}

impl Blocks {
    /// The pure blocks of `kangal-artisan` and those of this crate.
    pub fn standard() -> Blocks {
        let mut registry = Registry::standard();
        registry.add(requirement::block());
        let mut out = Blocks {
            registry,
            roles: BTreeMap::new(),
            taken: BTreeMap::new(),
            given: BTreeMap::new(),
        };
        out.add(variable(), Role::Variable);
        out.add(round(), Role::Round);
        out.add(repeat(), Role::Repeat);
        out.add(goal::block(), Role::Search);
        out.add(choice::block(), Role::Choice);
        out
    }

    /// Adds a block with a role; blocks without one go into
    /// [`Blocks::registry_mut`]. A block that asks usually runs
    /// [`give_found`].
    pub fn add(&mut self, def: NodeDef, role: Role) {
        self.roles.insert(def.id, role);
        self.registry.add(def);
    }

    /// As [`Blocks::add`], for a block whose ports follow from its settings.
    pub fn add_shaped(&mut self, def: NodeDef, shape: ShapeFn, role: Role) {
        self.roles.insert(def.id, role);
        self.registry.add_shaped(def, shape);
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn registry_mut(&mut self) -> &mut Registry {
        &mut self.registry
    }

    pub fn role(&self, ty: &str) -> Option<Role> {
        self.roles.get(ty).copied()
    }

    /// Input `port` of `block` takes only `what`, such as a temperature.
    pub fn takes(&mut self, block: &'static str, port: &'static str, what: &'static str) {
        self.taken.insert((block, port), what);
    }

    /// Output `port` of `block` gives `what`.
    pub fn gives(&mut self, block: &'static str, port: &'static str, what: &'static str) {
        self.given.insert((block, port), what);
    }

    /// What input `port` of `block` takes; none: anything of its type.
    pub fn taken(&self, block: &str, port: &str) -> Option<&'static str> {
        named(&self.taken, block, port)
    }

    /// What output `port` of `block` gives, if it is said.
    pub fn given(&self, block: &str, port: &str) -> Option<&'static str> {
        named(&self.given, block, port)
    }
}

fn named(
    all: &BTreeMap<(&'static str, &'static str), &'static str>,
    block: &str,
    port: &str,
) -> Option<&'static str> {
    let mut own = all.iter().filter(|((b, p), _)| *b == block && *p == port);
    own.next().map(|(_, what)| *what)
}

/// The option that hands over a place of an output: its number, that of the
/// branch in it, that of the value in the branch.
pub(crate) fn output_name(place: &[usize]) -> String {
    let parts: Vec<String> = place.iter().map(usize::to_string).collect();
    format!("={}", parts.join("."))
}

pub(crate) fn option(name: &'static str, default: Value, summary: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        default,
        summary,
    }
}

/// Option `name` when the rounds handed it over.
fn handed(c: &Call, name: &str) -> Option<Value> {
    c.handed(name)
}

/// Runs a block that asks: puts the answer of the world on its first
/// output.
pub fn give_found(c: &mut Call) -> Result<(), String> {
    if let Some(why) = handed(c, FAILED) {
        return Err(why.to_string());
    }
    // The answer is a list, handed over one value per option.
    let count = match handed(c, COUNT) {
        Some(Value::Integer(n)) => n,
        _ => return Err("not computed yet".into()),
    };
    if count < 1 {
        return Err("the answer has no values".into());
    }
    let values: Vec<Value> = (0..count).map(|i| c.option(&found(i))).collect();
    c.set_tree(0, Tree::list(values));
    Ok(())
}

/// The option that hands over value `i` of an answer.
pub(crate) fn found(i: i64) -> String {
    format!("{FOUND}{i}")
}

fn variable() -> NodeDef {
    NodeDef {
        id: VARIABLE,
        title: "Design Variable",
        summary: "Gives a dimension of the design its value for this round",
        group: Group::Input,
        inputs: vec![PortSpec::new(
            "value",
            ValueType::Number,
            Access::Tree,
            "The value; without one that of the model",
        )
        .optional()],
        outputs: vec![PortSpec::new(
            "value",
            ValueType::Number,
            Access::Item,
            "The value the design is made with",
        )],
        options: vec![
            option("of", Value::Text(String::new()), "The dimension"),
            option(
                "low",
                Value::Text(String::new()),
                "The smallest value allowed",
            ),
            option(
                "high",
                Value::Text(String::new()),
                "The largest value allowed",
            ),
            option(
                "step",
                Value::Number(0.0),
                "Only values this far apart, counted from the smallest one (0: any)",
            ),
            option(
                "values",
                Value::Text(String::new()),
                "Only these values, such as the thicknesses a sheet is sold in: 1; 1.5; 2; 3. They go before the range",
            ),
        ],
        run: give_value,
    }
}

/// An end of a range: a number, or empty for none.
fn end(c: &Call, name: &str) -> Result<Option<f64>, String> {
    match c.option(name) {
        Value::Text(t) if t.trim().is_empty() => Ok(None),
        v => match v.as_number() {
            Some(n) if n.is_finite() => Ok(Some(n)),
            _ => Err(format!("'{v}' is no value for '{name}'")),
        },
    }
}

fn give_value(c: &mut Call) -> Result<(), String> {
    let given: Vec<Value> = c.tree(0).values().cloned().collect();
    let wanted = match given.as_slice() {
        [] => handed(c, NOW).and_then(|v| v.as_number()),
        [one] => one.as_number(),
        more => {
            let n = more.len();
            return Err(format!("{n} values; a design has one for each dimension"));
        }
    };
    let wanted = wanted.ok_or("no value yet")?;
    let step = c.option_num("step");
    for (name, v) in [("value", wanted), ("step", step)] {
        if !v.is_finite() {
            return Err(format!("the {name} is no finite number"));
        }
    }
    let allowed = allowed(&c.option("values"))?;
    if let Some(value) = nearest(wanted, &allowed) {
        if (value - wanted).abs() > 1e-9 * wanted.abs() {
            c.warn(format!(
                "{wanted} is not in the list: {value} is next to it"
            ));
        }
        c.set(0, Value::Number(value));
        return Ok(());
    }
    let (low, high) = (end(c, "low")?, end(c, "high")?);
    if matches!((low, high), (Some(l), Some(h)) if l > h) {
        return Err("the smallest value allowed is above the largest".into());
    }
    let value = held(wanted, low, high, step);
    if (value - wanted).abs() > 0.5 * step + 1e-12 * wanted.abs() {
        c.warn(format!("{wanted} is outside the range: held at {value}"));
    }
    c.set(0, Value::Number(value));
    Ok(())
}

/// `v` within the range, on a step counted from its low end.
fn held(v: f64, low: Option<f64>, high: Option<f64>, step: f64) -> f64 {
    let low_or = |other: f64| low.unwrap_or(other);
    let inside = v.max(low_or(v)).min(high.unwrap_or(f64::INFINITY));
    if step <= 0.0 {
        return inside;
    }
    let from = low_or(0.0);
    let most = high.map_or(f64::INFINITY, |h| {
        ((h - from) / step * (1.0 + 1e-12)).floor()
    });
    from + ((inside - from) / step).round().min(most) * step
}

fn round() -> NodeDef {
    NodeDef {
        id: ROUND,
        title: "Round",
        summary: "The number of the round, from 1: to go through a list of designs",
        group: Group::Sequences,
        inputs: Vec::new(),
        outputs: vec![PortSpec::new(
            "round",
            ValueType::Integer,
            Access::Item,
            "1 in the first round",
        )],
        options: Vec::new(),
        run: |c| {
            let number = handed(c, NUMBER).unwrap_or(Value::Integer(1));
            c.set(0, number);
            Ok(())
        },
    }
}

/// The usual settings of the rounds.
pub(crate) const MOST: i64 = 20;
pub(crate) const SETTLED: f64 = 0.1;

fn repeat() -> NodeDef {
    NodeDef {
        id: REPEAT,
        title: "Repeat",
        summary: "Says when the rounds end",
        group: Group::Output,
        inputs: vec![PortSpec::new(
            "until",
            ValueType::Bool,
            Access::Tree,
            "The conditions; the rounds end when all of them are true",
        )
        .optional()],
        outputs: vec![PortSpec::new(
            "holds",
            ValueType::Bool,
            Access::Item,
            "Are all conditions true?",
        )],
        options: vec![
            option("most", Value::Integer(MOST), "The most rounds"),
            option(
                "settled",
                Value::Number(SETTLED),
                "The values fed back have settled when none changes by more than this, in percent",
            ),
            option(
                "both",
                Value::Bool(false),
                "Go on until the conditions hold and the values have settled",
            ),
        ],
        run: |c| {
            let all: Vec<Value> = c.tree(0).values().cloned().collect();
            if !all.is_empty() {
                let holds = all.iter().all(|v| *v == Value::Bool(true));
                c.set(0, Value::Bool(holds));
            }
            Ok(())
        },
    }
}
