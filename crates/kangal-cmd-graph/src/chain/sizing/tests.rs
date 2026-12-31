// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the sizing blocks.

use super::*;
use kangal_artisan::exec::Executor;
use kangal_artisan::{CancelToken, Graph, Node, NodeId, PortRef, Wire};
use kangal_turbo::sizing::{jet, pump, Total};

fn node(id: u32, ty: &str, values: &[(&str, f64)]) -> Node {
    let mut n = Node::new(NodeId(id), ty);
    for (port, v) in values {
        n.constants.insert((*port).into(), vec![Value::Number(*v)]);
    }
    n
}

fn run_all(nodes: Vec<Node>, wires: &[(u32, &str, u32, &str)]) -> impl Fn(u32, &str) -> f64 {
    let mut blocks = Blocks::standard();
    add(&mut blocks);
    let mut graph = Graph {
        nodes,
        ..Graph::default()
    };
    for (from, out, to, into) in wires {
        graph.wires.push(Wire {
            from: PortRef::new(NodeId(*from), out),
            to: PortRef::new(NodeId(*to), into),
        });
    }
    let seen = Executor::default().run(blocks.registry(), &graph, &CancelToken::new());
    move |id, port| {
        let own = &seen.nodes[&NodeId(id)];
        let tree = own
            .output(port)
            .unwrap_or_else(|| panic!("{:?}", own.state));
        let first = tree.values().next().and_then(Value::as_number);
        first.unwrap_or_else(|| panic!("{:?}", own.state))
    }
}

#[test]
fn a_pump_has_the_measures_of_its_formulas() {
    let duty = [("flow", 0.02), ("head", 30.0), ("speed", 2900.0)];
    let value = run_all(vec![node(1, "sizing.pump@1", &duty)], &[]);
    let hand = pump::design(
        &pump::Duty {
            density: 998.0,
            volume_flow: 0.02,
            head: 30.0,
            speed: 2900.0 * PI / 30.0,
            suction_head: None,
        },
        &pump::Choice::default(),
    )
    .unwrap();
    assert!((value(1, "diameter") - 1e3 * hand.diameter).abs() < 1e-6);
    assert!((value(1, "power") - hand.power).abs() < 1e-6 * hand.power);
}

/// The general blocks one after the other come to the same engine as the
/// cycle that is written down for one.
#[test]
fn a_chain_of_blocks_is_a_small_engine() {
    let nodes = vec![
        node(
            1,
            "sizing.compressor@1",
            &[
                ("mass_flow", 0.4),
                ("pressure_ratio", 3.0),
                ("diameter", 90.0),
            ],
        ),
        node(
            2,
            "sizing.heating@1",
            &[
                ("mass_flow", 0.4),
                ("wanted", 1050.0),
                ("loss", 0.06),
                ("efficiency", 0.93),
            ],
        ),
        node(3, "sizing.axial_turbine@1", &[("tip", 90.0)]),
        node(4, "sizing.nozzle@1", &[]),
        node(5, "math.divide@1", &[("b", 0.97)]),
    ];
    let wires = [
        (1, "outlet_temperature", 2, "temperature"),
        (1, "outlet_pressure", 2, "pressure"),
        (2, "outlet_flow", 3, "mass_flow"),
        (2, "outlet_temperature", 3, "temperature"),
        (2, "outlet_pressure", 3, "pressure"),
        (1, "power", 5, "a"),
        (5, "result", 3, "power"),
        (1, "speed", 3, "speed"),
        (2, "outlet_flow", 4, "mass_flow"),
        (3, "outlet_temperature", 4, "temperature"),
        (3, "outlet_pressure", 4, "pressure"),
    ];
    let value = run_all(nodes, &wires);
    let duty = jet::Duty {
        ambient: Total {
            t: 288.15,
            p: 101_325.0,
        },
        mass_flow: 0.4,
        pressure_ratio: 3.0,
        turbine_inlet: 1050.0,
        diameter: 0.09,
        turbine_diameter: 0.09,
    };
    let whole = jet::design(
        &duty,
        &jet::Parts::default(),
        &Default::default(),
        &Default::default(),
    )
    .unwrap();
    let thrust = value(4, "thrust");
    assert!(
        (thrust / whole.cycle.thrust - 1.0).abs() < 0.02,
        "{thrust} N against {} N",
        whole.cycle.thrust
    );
}

#[test]
fn a_duty_no_wheel_can_do_is_refused_in_words() {
    assert!(why(SizingError::BadInput("head")).contains("head"));
    let w = Warning {
        limit: Limit::Cavitation,
        value: 2.0,
        allowed: 4.0,
    };
    assert!(in_words(&w).contains("vapour"));
}

#[test]
fn an_axial_compressor_has_its_stages() {
    let duty = [
        ("mass_flow", 20.0),
        ("pressure_ratio", 6.0),
        ("speed", 11_459.0),
        ("heat_capacity", 1004.7),
    ];
    let value = run_all(vec![node(1, "sizing.axial_compressor@1", &duty)], &[]);
    assert_eq!(value(1, "stages"), 7.0);
    assert!((value(1, "outlet_temperature") - 512.184).abs() < 1e-3);
    assert!((value(1, "efficiency") - 0.859_829).abs() < 1e-6);
}

/// Vanes that stand let the energy as it is; without turning the flow stays even.
#[test]
fn a_row_that_does_nothing_changes_nothing() {
    let duty = [
        ("mass_flow", 1000.0 * 5.0 * PI * 0.12),
        ("speed", 0.0),
        ("hub", 400.0),
        ("tip", 800.0),
        ("length", 100.0),
        ("angle_hub", 0.0),
        ("angle_mean", 0.0),
        ("angle_tip", 0.0),
        ("density", 1000.0),
    ];
    let value = run_all(vec![node(1, "sizing.hub_to_tip@1", &duty)], &[]);
    // The layers at the walls take 2 % of the ring before it and 4 % behind it.
    assert!((value(1, "through_before") - 5.0 / 0.98).abs() < 1e-3);
    assert!((value(1, "through_behind") - 5.0 / 0.96).abs() < 1e-3);
    assert!(value(1, "work").abs() < 1e-9 && value(1, "rise").abs() < 1e-6);
}
