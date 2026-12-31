// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks whose ports follow from their settings
//! (docs/design/artisan-core.md, 3, "Ports of a block's own").

use kangal_artisan::node::OptionSpec;
use kangal_artisan::*;

const ROW: &str = "test.row@1";

/// Gives a number for each name of its setting: 1, 2, 3 ...
fn row() -> NodeDef {
    NodeDef {
        id: ROW,
        title: "Row",
        summary: "",
        group: Group::Input,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options: vec![OptionSpec {
            name: "names",
            default: Value::Text(String::new()),
            summary: "",
        }],
        run: |c| {
            let count = ["bore", "width"]
                .iter()
                .filter_map(|n| c.output_named(n))
                .count();
            for i in 0..count {
                c.set(i, Value::Number(i as f64 + 1.0));
            }
            Ok(())
        },
    }
}

fn shape(node: &Node, def: &mut NodeDef) {
    let Some(Value::Text(names)) = node.options.get("names") else {
        return;
    };
    for name in names.split_whitespace() {
        let name: &'static str = match name {
            "bore" => "bore",
            "width" => "width",
            _ => "other",
        };
        let port = PortSpec::new(name, ValueType::Number, Access::Item, "");
        def.outputs.push(port);
    }
}

fn registry() -> Registry {
    let mut r = Registry::standard();
    r.add_shaped(row(), shape);
    r
}

fn names(g: &mut Graph, r: &Registry, node: NodeId, names: &str) {
    let names = Value::Text(names.into());
    g.set_option(r, node, "names", names).unwrap();
}

#[test]
fn ports_come_and_go_with_the_settings() {
    let r = registry();
    let mut g = Graph::default();
    let block = g.add_node(&r, ROW).unwrap();
    let sum = g.add_node(&r, "math.add@1").unwrap();
    let from = PortRef::new(block, "width");
    let to = PortRef::new(sum, "a");
    // There is no such port yet.
    assert!(g.connect(&r, from.clone(), to.clone()).is_err());
    names(&mut g, &r, block, "bore width");
    g.connect(&r, from, to).unwrap();
    g.set_constant(&r, sum, "b", vec![Value::Number(10.0)])
        .unwrap();
    let mut executor = Executor::default();
    let cancel = CancelToken::new();
    let result = PortRef::new(sum, "result");
    let e = executor.run(&r, &g, &cancel);
    let value = e.output(&result).unwrap().values().next().cloned();
    assert_eq!(value, Some(Value::Number(12.0)));
    // The port goes, its wire stays, and the block behind says why.
    names(&mut g, &r, block, "bore");
    assert_eq!(g.wires.len(), 1);
    let e = executor.run(&r, &g, &cancel);
    let state = e.state(sum);
    let says = |w: &str| w.contains("no longer gives 'width'");
    assert!(
        matches!(state, Some(NodeState::Error(w)) if says(w)),
        "{state:?}"
    );
    // Back again: as before.
    names(&mut g, &r, block, "bore width");
    let e = executor.run(&r, &g, &cancel);
    assert_eq!(e.output(&result).unwrap().item_count(), 1);
}

#[test]
fn a_block_without_a_shape_has_the_ports_of_its_type() {
    let r = registry();
    let mut g = Graph::default();
    let sum = g.add_node(&r, "math.add@1").unwrap();
    let own = r.of(g.node(sum).unwrap()).unwrap();
    let of_type = r.get("math.add@1").unwrap();
    assert_eq!(own.inputs.len(), of_type.inputs.len());
}
