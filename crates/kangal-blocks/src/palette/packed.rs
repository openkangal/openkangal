// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model packed by the open exchange standard as a block. Its ports are the
//! variables a person names. It is foreign code: whoever computes the diagram
//! says whether it may run ([`super::Open`]).

use super::never;
use crate::BlockError;
use kangal_artisan::node::{Access, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::value::{convert, Value, ValueType};
use kangal_artisan::{Graph, Node, Registry};
use kangal_base::intern;

pub const PACKED: &str = "time.packed_model@1";

/// What a block asks of a packed model.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub file: String,
    /// Variables of the model, in the order of the ports.
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    /// Values for its parameters, in its own units.
    pub values: Vec<(String, f64)>,
    /// It reads and gives every so many seconds.
    pub beat: f64,
}

/// Different names from files that are kept: more are left out.
const MOST_NAMES: usize = 20_000;
const MOST_PORTS: usize = 64;

pub(super) fn register(r: &mut Registry) {
    let option = |name, default: Value, summary| OptionSpec {
        name,
        default,
        summary,
    };
    let text = |t: &str| Value::Text(t.to_owned());
    let def = NodeDef {
        id: PACKED,
        title: "Packed Model",
        summary: "A model from another program, packed by the open exchange standard (.fmu). It goes on by itself from beat to beat, so what comes out of it is a beat late. It is foreign code: it runs only from the command line, for a file a person allowed by its hash.",
        group: Group::Control,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options: vec![
            option("file", text(""), "The file of the model"),
            option("inputs", text(""), "Names of its inputs with semicolons between them; each is a port"),
            option("outputs", text(""), "Names of its outputs in the same way"),
            option("values", text(""), "Values for its parameters in its own units: mass = 2; length = 0.5"),
            option("beat", Value::Number(0.01), "From one exchange to the next, s"),
        ],
        run: never,
    };
    r.add_shaped(def, shape);
}

fn text(node: &Node, name: &str) -> String {
    let own = node.options.get(name);
    own.map(Value::to_string).unwrap_or_default()
}

fn names(node: &Node, option: &str) -> Vec<String> {
    let text = text(node, option);
    let all = text.split(';').map(str::trim).filter(|n| !n.is_empty());
    all.take(MOST_PORTS).map(str::to_owned).collect()
}

fn shape(node: &Node, def: &mut NodeDef) {
    let port = |name: String, what| {
        let name = intern::text_within(&name, MOST_NAMES)?;
        let own = PortSpec::new(name, ValueType::Number, Access::Item, what);
        Some(own)
    };
    let inputs = names(node, "inputs").into_iter();
    let inputs = inputs.filter_map(|n| port(n, "An input of the model, in its own unit"));
    def.inputs.extend(inputs);
    let outputs = names(node, "outputs").into_iter();
    let outputs = outputs.filter_map(|n| port(n, "An output of the model, in its own unit"));
    def.outputs.extend(outputs);
}

impl Wanted {
    /// What `node` asks; `name` is for a reason.
    pub(super) fn of(node: &Node, name: &str) -> Result<Wanted, BlockError> {
        let wrong = |why: &str| BlockError::drawn(format!("{name}: {why}"));
        let file = text(node, "file").trim().to_owned();
        if file.is_empty() {
            return wrong("which file?");
        }
        let (inputs, outputs) = (names(node, "inputs"), names(node, "outputs"));
        let twice = |all: &[String]| (1..all.len()).any(|i| all[..i].contains(&all[i]));
        if twice(&inputs) || twice(&outputs) {
            return wrong("a variable is named twice");
        }
        if outputs.is_empty() {
            return wrong("name the outputs that are used");
        }
        let mut values = Vec::new();
        let given = text(node, "values");
        for pair in given.split(';').filter(|p| !p.trim().is_empty()) {
            let own = pair.split_once('=');
            let own = own.and_then(|(n, v)| Some((n.trim().to_owned(), v.trim().parse().ok()?)));
            match own {
                Some((n, v)) if f64::is_finite(v) => values.push((n, v)),
                _ => return wrong("values are written as mass = 2; length = 0.5"),
            }
        }
        let beat = match node.options.get("beat") {
            Some(v) => match convert(v, ValueType::Number) {
                Ok(Value::Number(v)) => v,
                _ => return wrong("its beat is a number"),
            },
            None => 0.01,
        };
        Ok(Wanted {
            file,
            inputs,
            outputs,
            values,
            beat,
        })
    }
}

/// The files of the packed models in `graph`.
pub fn wanted(graph: &Graph) -> Vec<String> {
    let all = graph.nodes.iter().filter(|n| n.ty == PACKED);
    let mut out: Vec<String> = all.map(|n| text(n, "file").trim().to_owned()).collect();
    out.sort();
    out.dedup();
    out
}
