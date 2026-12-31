// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks as they are drawn: a graph of the design canvas read as a
//! [`Diagram`].
//!
//! A wire between numbers has a direction. A wire between joints has none:
//! the joints it leads to are one. So that a joint can be reached from both
//! sides, a block with one joint has it as an input and as an output, and one
//! with two has the first as an input and the second as an output.

mod digital;
mod electric;
mod given;
mod heat;
mod machines;
mod magnets;
mod maths;
mod models;
mod packed;
mod read;
mod signals;
mod wiring;

pub use digital::FOUND;
pub use given::Given;
pub use models::LONG_TEXT;
pub use packed::{wanted, Wanted, PACKED};
pub use read::{read, Open, Seen};
pub use wiring::{connect, lacks, wrong_wire};

use crate::joints::{HardStop, Spring};
use crate::part::{Domain, Part};
use crate::BlockError;
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::value::{Value, ValueType};
use kangal_artisan::Registry;
use std::sync::OnceLock;

/// Shows what goes into it.
pub const LOOK: &str = "time.look@1";
/// Where a loop is opened.
pub const MARK: &str = "time.loop_cut@1";

/// A sort of block.
pub(crate) struct Sort {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub group: Group,
    /// Numbers that go in, in the order of the part.
    pub takes: &'static [Takes],
    /// Numbers that come out, with what they are.
    pub gives: &'static [(&'static str, &'static str)],
    pub joints: Joints,
    pub options: &'static [Setting],
    pub make: fn(&Given) -> Made,
}

pub(crate) type Made = Result<Box<dyn Part>, BlockError>;

/// Name, the value without a wire, and what it is.
pub(crate) struct Takes(pub &'static str, pub Option<f64>, pub &'static str);

/// Name, the usual value, and what it is.
pub(crate) struct Setting(pub &'static str, pub Usual, pub &'static str);

#[derive(Clone, Copy)]
pub(crate) enum Usual {
    Number(f64),
    Text(&'static str),
}

#[derive(Clone, Copy)]
pub(crate) enum Joints {
    None,
    One(Domain),
    Two(Domain, Domain),
}

impl Joints {
    /// The joint an input port is, and what it is of.
    pub fn at_input(self, port: &str) -> Option<(usize, Domain)> {
        let (own, d) = match self {
            Joints::None => return None,
            Joints::One(d) => (one_names(d)[0], d),
            Joints::Two(d, _) => (two_names(d)[0], d),
        };
        (own == port).then_some((0, d))
    }

    /// The same of an output port.
    pub fn at_output(self, port: &str) -> Option<(usize, Domain)> {
        let (own, j, d) = match self {
            Joints::None => return None,
            Joints::One(d) => (one_names(d)[1], 0, d),
            Joints::Two(_, d) => (two_names(d)[1], 1, d),
        };
        (own == port).then_some((j, d))
    }

    /// The names of its ports with what they are of: input and output.
    fn ports(self) -> Option<[(&'static str, Domain); 2]> {
        match self {
            Joints::None => None,
            Joints::One(d) => Some(one_names(d).map(|n| (n, d))),
            Joints::Two(a, b) => Some([(two_names(a)[0], a), (two_names(b)[1], b)]),
        }
    }
}

fn one_names(d: Domain) -> [&'static str; 2] {
    match d {
        Domain::Turning => ["shaft", "shaft_on"],
        Domain::Sliding => ["rod", "rod_on"],
        Domain::Warm => ["heat", "heat_on"],
    }
}

fn two_names(d: Domain) -> [&'static str; 2] {
    match d {
        Domain::Turning => ["shaft_a", "shaft_b"],
        Domain::Sliding => ["rod_a", "rod_b"],
        Domain::Warm => ["heat_a", "heat_b"],
    }
}

pub(crate) fn name_of(d: Domain) -> &'static str {
    match d {
        Domain::Turning => "a shaft that turns",
        Domain::Sliding => "a rod that slides",
        Domain::Warm => "a place with a temperature",
    }
}

/// Every sort but the packed model, which has ports of its own.
fn sorts() -> impl Iterator<Item = &'static Sort> {
    let all = [
        signals::SORTS,
        maths::SORTS,
        machines::TURNING,
        machines::SLIDING,
        heat::SORTS,
        digital::SORTS,
        electric::SORTS,
        magnets::SORTS,
    ];
    all.into_iter().flatten()
}

pub(crate) fn sort(id: &str) -> Option<&'static Sort> {
    sorts().find(|s| s.id == id)
}

/// They run with the study, all together and over time.
fn never(_: &mut Call) -> Result<(), String> {
    Err("this block is computed with its study".into())
}

fn joint_port(name: &'static str, d: Domain) -> PortSpec {
    let what = match d {
        Domain::Turning => "The shaft, wired both ways: what is joined turns as one",
        Domain::Sliding => "The rod, wired both ways: what is joined moves as one",
        Domain::Warm => "The place, wired both ways: what is joined has one temperature",
    };
    PortSpec::new(name, ValueType::Handle, Access::Item, what).optional()
}

fn definition(s: &Sort) -> NodeDef {
    let number = |name: &'static str, summary: &'static str| {
        PortSpec::new(name, ValueType::Number, Access::Item, summary)
    };
    let mut inputs: Vec<PortSpec> = Vec::new();
    let mut outputs: Vec<PortSpec> = Vec::new();
    if let Some([a, b]) = s.joints.ports() {
        inputs.push(joint_port(a.0, a.1));
        outputs.push(joint_port(b.0, b.1));
    }
    for Takes(name, usual, summary) in s.takes {
        let port = number(name, summary);
        inputs.push(match usual {
            Some(v) => port.default(Value::Number(*v)),
            None => port,
        });
    }
    outputs.extend(s.gives.iter().map(|(name, summary)| number(name, summary)));
    let option = |o: &Setting| OptionSpec {
        name: o.0,
        default: match o.1 {
            Usual::Number(v) => Value::Number(v),
            Usual::Text(t) => Value::Text(t.to_owned()),
        },
        summary: o.2,
    };
    NodeDef {
        id: s.id,
        title: s.title,
        summary: s.summary,
        group: s.group,
        inputs,
        outputs,
        options: s.options.iter().map(option).collect(),
        run: never,
    }
}

/// All blocks a diagram may have.
pub fn registry() -> &'static Registry {
    static ALL: OnceLock<Registry> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut r = Registry::new();
        sorts().for_each(|s| r.add(definition(s)));
        packed::register(&mut r);
        models::register(&mut r);
        r
    })
}

/// The spring between two joints of one sort.
fn spring(of: Domain, g: &Given) -> Made {
    Ok(Box::new(Spring {
        of: [of; 2],
        stiffness: g.above_0("stiffness")?,
        stretched: g.number("stretched")?,
    }))
}

/// The hard ends of a way.
fn hard_stop(of: Domain, g: &Given) -> Made {
    let ends = [g.number("low")?, g.number("high")?];
    let (back, rests) = (g.number("gives_back")?, g.number("rests_below")?);
    let own = HardStop::new(of, ends, back, rests, g.number("start")?);
    own.map(|p| Box::new(p) as Box<dyn Part>)
}

fn boxed<P: Part + 'static>(p: P) -> Made {
    Ok(Box::new(p))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
