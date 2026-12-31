// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first node set (artisan-core.md §5): pure nodes, each a function of
//! its inputs and options. The nodes that need a part (the expression and
//! the part parameter) are added by kangal-core.
//!
//! Ids are `<group>.<name>@1`. Every node carries its own help: a summary,
//! and a summary per port and option.

mod choice;
mod inputs;
mod list_edit;
mod lists;
mod maths;
mod numbers;
mod planes;
mod sequences;
mod sets;
mod texts;
mod tree_edit;
mod trees;
mod vectors;

pub use choice::{dropdown_items, DROPDOWN, PANEL};
pub use trees::VIEWER;

use crate::node::{Access, Group, NodeDef, OptionSpec, PortSpec, RunFn};
use crate::registry::Registry;
use crate::value::{Value, ValueType};

pub(crate) fn item(name: &'static str, ty: ValueType, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ty, Access::Item, summary)
}

pub(crate) fn list(name: &'static str, ty: ValueType, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ty, Access::List, summary)
}

pub(crate) fn tree(name: &'static str, ty: ValueType, summary: &'static str) -> PortSpec {
    PortSpec::new(name, ty, Access::Tree, summary)
}

pub(crate) fn opt(name: &'static str, default: Value, summary: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        default,
        summary,
    }
}

pub(crate) fn def(
    id: &'static str,
    title: &'static str,
    group: Group,
    summary: &'static str,
    inputs: Vec<PortSpec>,
    outputs: Vec<PortSpec>,
    run: RunFn,
) -> NodeDef {
    NodeDef {
        id,
        title,
        summary,
        group,
        inputs,
        outputs,
        options: Vec::new(),
        run,
    }
}

/// Adds every node of this crate.
pub fn register(r: &mut Registry) {
    inputs::register(r);
    maths::register(r);
    sequences::register(r);
    lists::register(r);
    trees::register(r);
    vectors::register(r);
    list_edit::register(r);
    sets::register(r);
    tree_edit::register(r);
    choice::register(r);
    numbers::register(r);
    planes::register(r);
    texts::register(r);
}

#[cfg(test)]
pub(crate) mod testing {
    //! Runs one node on given inputs, outside a graph.
    use crate::node::{Call, Input, Output};
    use crate::registry::Registry;
    use crate::value::Value;
    use crate::CancelToken;
    use std::collections::BTreeMap;

    pub struct Ran {
        pub outputs: Vec<Output>,
        pub warnings: Vec<String>,
    }

    impl Ran {
        pub fn item(&self, o: usize) -> Value {
            match &self.outputs[o] {
                Output::Item(v) => v.clone(),
                other => panic!("output {o} is {other:?}, not an item"),
            }
        }

        pub fn list(&self, o: usize) -> Vec<Value> {
            match &self.outputs[o] {
                Output::List(v) => v.clone(),
                other => panic!("output {o} is {other:?}, not a list"),
            }
        }

        pub fn none(&self, o: usize) -> bool {
            matches!(self.outputs[o], Output::None)
        }
    }

    pub fn run_with(
        id: &str,
        inputs: Vec<Input>,
        options: &[(&str, Value)],
    ) -> Result<Ran, String> {
        let reg = Registry::standard();
        let def = reg.get(id).unwrap_or_else(|| panic!("no node {id}"));
        let options: BTreeMap<String, Value> = options
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        let mut warnings = Vec::new();
        let cancel = CancelToken::new();
        let mut c = Call::new(def, inputs, &options, &mut warnings, &cancel);
        (def.run)(&mut c)?;
        let outputs = c.into_outputs();
        Ok(Ran { outputs, warnings })
    }

    pub fn run(id: &str, inputs: Vec<Input>) -> Ran {
        run_with(id, inputs, &[]).unwrap()
    }

    pub fn n(v: f64) -> Input {
        Input::Item(Value::Number(v))
    }

    pub fn num(v: Value) -> f64 {
        v.as_number().expect("a number")
    }
}

#[cfg(test)]
mod tests {
    use crate::registry::{valid_id, Registry};
    use crate::value::can_convert;

    #[test]
    fn every_node_is_well_formed() {
        let reg = Registry::standard();
        assert!(reg.defs().count() >= 50, "{}", reg.defs().count());
        for d in reg.defs() {
            assert!(valid_id(d.id), "{}", d.id);
            assert!(!d.title.is_empty() && !d.summary.is_empty(), "{}", d.id);
            assert!(d.summary.ends_with('.'), "{} summary", d.id);
            let mut names: Vec<&str> = d.inputs.iter().map(|p| p.name).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), d.inputs.len(), "{} input names", d.id);
            for p in d.inputs.iter().chain(&d.outputs) {
                assert!(!p.summary.is_empty(), "{}.{}", d.id, p.name);
                if let Some(v) = &p.default {
                    assert!(can_convert(v.ty(), p.ty), "{}.{} default", d.id, p.name);
                }
            }
            for o in &d.options {
                assert!(!o.summary.is_empty(), "{} option {}", d.id, o.name);
            }
        }
        assert!(valid_id("math.add@1"));
        assert!(!valid_id("math.add"));
        assert!(!valid_id("Math.add@1"));
        assert!(!valid_id("math.add@0"));
        assert!(!valid_id("add@1"));
    }
}
