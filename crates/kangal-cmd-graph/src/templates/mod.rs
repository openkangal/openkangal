// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chains to begin with (docs/design/design-loop.md, "Templates"): general
//! blocks, wired for a common question. What they are to work on stands open
//! under a name; Fill Inputs of the graph gives it. A chain of one's own is
//! kept the same way: as a graph with names on its blocks.

mod engine;
mod loaded_part;
mod pumped_flow;

use crate::builder::Builder;
use kangal_artisan::{NodeId, Value};
use std::collections::BTreeMap;

pub(crate) struct Template {
    /// The text keys of its name and of what it does.
    pub name: &'static str,
    pub about: &'static str,
    parts: &'static [Part],
    /// From an output to an input: the names of the parts and their ports.
    wires: &'static [[(&'static str, &'static str); 2]],
}

/// A block with its settings.
struct Part {
    /// What it is called on the graph; no two are the same.
    name: &'static str,
    ty: &'static str,
    /// In columns and rows.
    at: [f32; 2],
    options: &'static [(&'static str, Set)],
    numbers: &'static [(&'static str, f64)],
}

#[derive(Clone, Copy)]
enum Set {
    Number(f64),
    Yes,
}

const fn part(name: &'static str, ty: &'static str, at: [f32; 2]) -> Part {
    Part {
        name,
        ty,
        at,
        options: &[],
        numbers: &[],
    }
}

impl Part {
    const fn set(self, options: &'static [(&'static str, Set)]) -> Part {
        Part { options, ..self }
    }

    const fn with(self, numbers: &'static [(&'static str, f64)]) -> Part {
        Part { numbers, ..self }
    }
}

pub(crate) static ALL: &[&Template] = &[
    &loaded_part::TEMPLATE,
    &pumped_flow::TEMPLATE,
    &engine::TEMPLATE,
];

/// So far apart are the columns and rows of a template.
const APART: [f32; 2] = [300.0, 150.0];

impl Template {
    pub fn insert(&self, b: &mut Builder) -> Result<(), String> {
        let top = b.below();
        let mut made: BTreeMap<&str, NodeId> = BTreeMap::new();
        for p in self.parts {
            let at = [p.at[0] * APART[0], top + p.at[1] * APART[1]];
            let node = b.add(p.ty, at)?;
            b.name(node, p.name)?;
            for (name, set) in p.options {
                let value = match set {
                    Set::Number(v) => Value::Number(*v),
                    Set::Yes => Value::Bool(true),
                };
                b.option(node, name, value)?;
            }
            for (port, v) in p.numbers {
                b.number(node, port, *v)?;
            }
            made.insert(p.name, node);
        }
        let find = |(part, port): (&str, &'static str)| {
            let node = made.get(part).copied();
            let node = node.ok_or_else(|| format!("the template has no block {part}"))?;
            Ok::<_, String>((node, port))
        };
        for [from, to] in self.wires {
            b.wire(find(*from)?, find(*to)?)?;
        }
        Ok(())
    }
}
