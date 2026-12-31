// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ports and settings of a cluster (docs/design/artisan-core.md §19):
//! named as its definition says, typed as the ports of the blocks inside
//! that they stand for.

use super::{Definition, Inner, Outlet, Setting, CLUSTER, DEFINITION};
use crate::artisan::registry;
use crate::artisan_nodes::node;
use kangal_artisan::node::{Access, Call, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{Node, Value, ValueType};
use kangal_base::intern;

/// The option of a cluster whose blocks were put in place: the names of the
/// outputs it passes on (JSON).
pub(crate) const PASSES: &str = "passes";

/// The most different names a program run keeps, as of catalogues.
const MOST_NAMES: usize = 200_000;

fn kept(text: &str) -> Option<&'static str> {
    intern::text_within(text, MOST_NAMES)
}

fn any(name: &'static str, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ValueType::Any, Access::Tree, summary)
}

/// The value typed at input `port` of the block `n`.
fn typed(n: &Node, port: &str) -> Option<Value> {
    match n.constants.get(port).map(Vec::as_slice) {
        Some([one]) => Some(one.clone()),
        _ => None,
    }
}

fn input(d: &Definition, o: &Outlet) -> Option<PortSpec> {
    let name = kept(&o.name)?;
    let inner = d.node(o.port.node)?;
    let def = registry().of(inner);
    let Some(own) = def.as_ref().and_then(|d| d.input(&o.port.port)) else {
        return Some(any(name, "An input of a block in the cluster.").optional());
    };
    let is_wired = d.blocks.wires.iter().any(|w| w.to == o.port);
    let has_value = inner.constants.contains_key(&o.port.port);
    Some(PortSpec {
        name,
        default: typed(inner, &o.port.port).or_else(|| own.default.clone()),
        optional: own.optional || is_wired || has_value,
        ..own.clone()
    })
}

fn output(d: &Definition, o: &Outlet) -> Option<PortSpec> {
    let name = kept(&o.name)?;
    let def = d.node(o.port.node).and_then(|n| registry().of(n));
    let own = def.as_ref().and_then(|d| d.output(&o.port.port));
    Some(match own {
        Some(own) => PortSpec {
            name,
            ..own.clone()
        },
        None => any(name, "An output of a block in the cluster."),
    })
}

/// The setting `s` of the cluster; none: the block has no such setting, or
/// no value it could be told by.
pub(super) fn setting(d: &Definition, s: &Setting) -> Option<OptionSpec> {
    let inner = d.node(s.node)?;
    let def = registry().of(inner)?;
    let (default, summary) = match &s.of {
        Inner::Option(name) => {
            let own = def.options.iter().find(|o| o.name == name)?;
            let now = inner.options.get(name).unwrap_or(&own.default);
            (now.clone(), own.summary)
        }
        Inner::Input(name) => {
            let own = def.input(name)?;
            let now = typed(inner, name).or_else(|| own.default.clone())?;
            (now, own.summary)
        }
    };
    Some(OptionSpec {
        name: kept(&s.name)?,
        default,
        summary,
    })
}

/// The names a cluster passes on whose blocks are in place.
fn passed(n: &Node) -> Vec<String> {
    match n.options.get(PASSES) {
        Some(Value::Text(t)) => serde_json::from_str(t).unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub(crate) fn shape(n: &Node, def: &mut NodeDef) {
    let Some(d) = Definition::of(n) else {
        for name in passed(n).iter().filter_map(|n| kept(n)) {
            def.inputs.push(any(name, "").optional());
            def.outputs.push(any(name, ""));
        }
        return;
    };
    def.inputs = d.inputs.iter().filter_map(|o| input(&d, o)).collect();
    def.outputs = d.outputs.iter().filter_map(|o| output(&d, o)).collect();
    let settings = d.settings.iter().filter_map(|s| setting(&d, s));
    def.options.extend(settings);
}

/// Passes what the blocks behind it give on to the outputs.
fn pass_on(c: &mut Call) -> Result<(), String> {
    if !c.option_text(DEFINITION).is_empty() {
        return Err("the cluster cannot be opened: it is damaged, or too many lie in it".into());
    }
    let names: Vec<String> = serde_json::from_str(&c.option_text(PASSES)).unwrap_or_default();
    for name in names {
        if let (Some(i), Some(o)) = (c.input_named(&name), c.output_named(&name)) {
            let t = c.tree(i);
            c.set_tree(o, t);
        }
    }
    Ok(())
}

/// The cluster block, for the part's registry.
pub(crate) fn cluster_node() -> NodeDef {
    let own = |name, summary| OptionSpec {
        name,
        default: Value::Text(String::new()),
        summary,
    };
    node(
        CLUSTER,
        "Cluster",
        Group::Input,
        "Holds several blocks as one, with the ports and settings its maker gave it.",
        Vec::new(),
        Vec::new(),
        vec![
            own(DEFINITION, "The blocks in it, as they are saved."),
            own(PASSES, "What it passes on, for the program itself."),
        ],
        pass_on,
    )
}
