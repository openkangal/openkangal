// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block Macro (docs/design/artisan-core.md, "Macro"): a short text in
//! the language of Tools > Macros that computes values from its inputs. It
//! has no host but its inputs and outputs, so it can change nothing: what
//! changes the part, files and questions are no functions here.

mod examples;
mod names;
mod run;
mod values;

pub use examples::{Example, EXAMPLES};

use crate::artisan_nodes::opt;
use crate::item::block::add;
use kangal_artisan::node::{Access, Group, NodeDef};
use kangal_artisan::{Node, Registry, Value, ValueType as T};
use names::{Input, Output};

pub const MACRO: &str = "script.macro@1";
pub const TEXT: &str = "macro";
pub const INPUTS: &str = "inputs";
pub const OUTPUTS: &str = "outputs";

/// The text option `name` of `node`.
fn option<'a>(node: &'a Node, name: &str) -> &'a str {
    match node.options.get(name) {
        Some(Value::Text(t)) => t,
        _ => match name {
            TEXT => EXAMPLES[0].text,
            INPUTS => EXAMPLES[0].inputs,
            _ => EXAMPLES[0].outputs,
        },
    }
}

/// The three texts of the block `node`: inputs, outputs, macro.
pub fn of_node(node: &Node) -> [&str; 3] {
    [INPUTS, OUTPUTS, TEXT].map(|name| option(node, name))
}

/// What is wrong with a macro and its inputs and outputs, before it runs.
pub fn check(inputs: &str, outputs: &str, text: &str) -> Result<(), String> {
    run::program(&run::source(inputs, outputs, text)).map(|_| ())
}

fn shape(node: &Node, def: &mut NodeDef) {
    let [inputs, outputs, _] = of_node(node);
    // A list that cannot be read gives no ports; the run says why.
    for Input {
        name,
        is_list,
        usual,
    } in names::inputs(inputs).unwrap_or_default()
    {
        let access = match is_list {
            true => Access::List,
            false => Access::Item,
        };
        let before = def.inputs.len();
        let summary = "A value the macro calls by this name.";
        add(&mut def.inputs, &name, T::Any, access, summary);
        if let Some(port) = def.inputs.get_mut(before) {
            port.default = usual;
        }
    }
    for Output { name, is_point } in names::outputs(outputs).unwrap_or_default() {
        let ty = match is_point {
            true => T::Point,
            false => T::Any,
        };
        let summary = "What the macro has given this name.";
        add(&mut def.outputs, &name, ty, Access::List, summary);
    }
}

fn block() -> NodeDef {
    let text = |t: &str| Value::Text(t.to_owned());
    let first = &EXAMPLES[0];
    NodeDef {
        id: MACRO,
        title: "Macro",
        summary: "Computes values with a short macro, in the language of Tools > Macros: loops, conditions and functions where blocks would be many.",
        group: Group::Maths,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options: vec![
            opt(
                INPUTS,
                text(first.inputs),
                "The inputs by name, with commas: width = 20, sizes: list. The value after = is used without a wire.",
            ),
            opt(
                OUTPUTS,
                text(first.outputs),
                "The outputs by name, with commas: area, places: point. The macro gives each a value; a point is a list of three numbers.",
            ),
            opt(TEXT, text(first.text), "The macro."),
        ],
        run: run::run,
    }
}

pub fn register(r: &mut Registry) {
    r.add_shaped(block(), shape);
}

#[cfg(test)]
mod tests;
