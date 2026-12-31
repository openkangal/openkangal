// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing graphs in tests.

#![allow(dead_code)] // Not every test program uses all of it.

use kangal_artisan::node::OptionSpec;
use kangal_artisan::{Access, CancelToken, Group, NodeDef, NodeId, PortRef, PortSpec, Value};
use kangal_loop::*;

pub const RESULT: &str = "test.result@1";

fn blocks() -> Blocks {
    let mut out = Blocks::standard();
    let number = kangal_artisan::ValueType::Number;
    out.add(
        NodeDef {
            id: RESULT,
            title: "Result",
            summary: "A number of the design",
            group: Group::Analysis,
            inputs: Vec::new(),
            outputs: vec![PortSpec::new("value", number, Access::Item, "It")],
            options: vec![OptionSpec {
                name: "number",
                default: Value::Text(String::new()),
                summary: "Which one",
            }],
            run: give_found,
        },
        Role::Ask,
    );
    out
}

/// A graph being drawn.
pub struct Drawn {
    pub blocks: Blocks,
    pub graph: DesignGraph,
    /// The first variable and the stress that comes of it.
    pub variable: NodeId,
    pub stress: NodeId,
}

impl Drawn {
    /// A variable for `of` and a block that asks for the stress.
    pub fn new(of: &str) -> Drawn {
        let mut out = Drawn {
            blocks: blocks(),
            graph: DesignGraph::default(),
            variable: NodeId(0),
            stress: NodeId(0),
        };
        out.variable = out.varied(of);
        out.stress = out.result("stress");
        out
    }

    pub fn varied(&mut self, of: &str) -> NodeId {
        let out = self.node(VARIABLE);
        self.set(out, "of", Value::Text(of.into()));
        out
    }

    /// `value` must be at most `limit`.
    pub fn at_most(&mut self, value: NodeId, limit: f64) -> NodeId {
        let out = self.node(REQUIREMENT);
        self.wire((value, "value"), (out, "value"));
        self.give(out, "limit", limit);
        out
    }

    pub fn node(&mut self, ty: &str) -> NodeId {
        let graph = &mut self.graph.blocks.graph;
        graph.add_node(self.blocks.registry(), ty).unwrap()
    }

    pub fn set(&mut self, node: NodeId, option: &str, value: Value) {
        let graph = &mut self.graph.blocks.graph;
        let set = graph.set_option(self.blocks.registry(), node, option, value);
        set.unwrap();
    }

    pub fn give(&mut self, node: NodeId, port: &str, value: f64) {
        let graph = &mut self.graph.blocks.graph;
        let values = vec![Value::Number(value)];
        let given = graph.set_constant(self.blocks.registry(), node, port, values);
        given.unwrap();
    }

    pub fn wire(&mut self, from: (NodeId, &str), to: (NodeId, &str)) {
        let ends = [from, to].map(|(n, p)| PortRef::new(n, p));
        let [from, to] = ends;
        self.graph.connect(&self.blocks, from, to).unwrap();
    }

    /// The thickness of the next round is `from`, that of the first `start`.
    pub fn feed_back(&mut self, from: (NodeId, &str), start: f64) {
        let from = PortRef::new(from.0, from.1);
        let to = PortRef::new(self.variable, "value");
        let start = vec![Value::Number(start)];
        let wired = self.graph.connect_back(&self.blocks, from, to, start);
        wired.unwrap();
    }

    pub fn result(&mut self, number: &str) -> NodeId {
        let out = self.node(RESULT);
        self.set(out, "number", Value::Text(number.into()));
        out
    }

    /// `a` op `b`; `b` a number.
    pub fn maths(&mut self, op: &str, a: (NodeId, &str), b: f64) -> NodeId {
        let out = self.node(op);
        self.wire(a, (out, "a"));
        self.give(out, "b", b);
        out
    }

    pub fn run(&self, world: &mut dyn World, history: &mut History, how: How) -> End {
        let mut runner = Runner::new();
        let cancel = CancelToken::new();
        let mut steps = 0;
        let mut watch = |s: Step| steps += usize::from(matches!(s, Step::Finished(_)));
        let end = runner.run(
            &self.graph,
            &self.blocks,
            world,
            history,
            how,
            &mut watch,
            &cancel,
        );
        end.unwrap()
    }
}
