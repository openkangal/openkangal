// SPDX-License-Identifier: AGPL-3.0-or-later
//! The expression node of a part's graphs: its messages are registered texts.

use crate::artisan::{registry, EXPRESSION};
use kangal_artisan::{CancelToken, Executor, NodeState, PortRef, Value};

#[test]
fn the_expression_node_uses_the_formula_language() {
    let reg = registry();
    let mut g = kangal_artisan::Graph::default();
    let n = g.add_node(reg, EXPRESSION).unwrap();
    g.set_constant(reg, n, "a", vec![Value::Number(3.0)])
        .unwrap();
    g.set_constant(reg, n, "b", vec![Value::Number(4.0)])
        .unwrap();
    g.set_option(
        reg,
        n,
        "expression",
        Value::Text("sqrt(a^2 + B^2) * 2".into()),
    )
    .unwrap();
    let ev = Executor::default().run(reg, &g, &CancelToken::new());
    let out = ev.output(&PortRef::new(n, "result")).unwrap();
    assert_eq!(out.values().next(), Some(&Value::Number(10.0)));
    g.set_option(reg, n, "expression", Value::Text("a +".into()))
        .unwrap();
    let ev = Executor::default().run(reg, &g, &CancelToken::new());
    assert!(matches!(ev.state(n), Some(NodeState::Error(_))));
    g.set_option(reg, n, "expression", Value::Text("q * 2".into()))
        .unwrap();
    let ev = Executor::default().run(reg, &g, &CancelToken::new());
    assert!(matches!(ev.state(n), Some(NodeState::Error(e)) if e.contains("q")));
}
