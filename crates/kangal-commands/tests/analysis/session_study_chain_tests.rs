// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chains of studies in a design graph (docs/design/design-loop.md,
//! "Chains"): the studies of an analysis put in as blocks, run with other
//! loads and dimensions, a flow that loads a part, and the templates.

use crate::analysis::item;
use crate::artisan::ArtisanEdit;
use crate::bars::{analysis_of, choose_row, clamp, push_down, Made, LENGTH};
use crate::bearing_tests::{bouncing, rotor_on_bearings};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::common::studies::begin_study;
use crate::design_graph_tests::{add, edit, give, own, set, text, wire, FORCE};
use crate::design_loop::engine::{Round, REQUIREMENT, SEARCH, VARIABLE};
use crate::doc::LimitType;
use crate::fatigue_tests::material;
use crate::flow_tests::{block, oil, put};
use crate::results_tests::set_choice;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, PortRef, Value};
use std::sync::Arc;

const STATIC: &str = "study.static@1";
const FREQUENCY: &str = "study.frequency@1";
const FATIGUE: &str = "study.fatigue@1";
const CONDITION: &str = "design.condition@1";

/// The blocks of this type.
fn of_type(ws: &Workspace, ty: &str) -> Vec<NodeId> {
    let nodes = own(ws).graph.graph().nodes.iter();
    nodes.filter(|n| n.ty == ty).map(|n| n.id).collect()
}

fn only(ws: &Workspace, ty: &str) -> NodeId {
    let all = of_type(ws, ty);
    assert_eq!(all.len(), 1, "{ty}");
    all[0]
}

/// Studies as a Graph, with all of them put in.
fn as_a_graph(ws: &mut Workspace) {
    assert!(ws.run("ana_chain"));
    assert_eq!(ws.active_id(), Some("graph_chain"));
    ws.ok();
    accepted(ws);
}

fn run_once(ws: &mut Workspace) -> Round {
    assert!(ws.run("graph_run_once"), "{:?}", ws.status_text);
    let round = own(ws).history.rounds.last().unwrap().clone();
    println!("{:?} {:?}", ws.status_text, round.troubles);
    round
}

fn numbers(round: &Round, node: NodeId, port: &str) -> Vec<f64> {
    let all = round.value(&PortRef::new(node, port)).unwrap_or_default();
    all.iter().filter_map(Value::as_number).collect()
}

/// The choice of `option` of `node` whose name has all of `words`.
fn pick_choice(ws: &mut Workspace, node: NodeId, option: &str, words: &[&str]) {
    let block = own(ws).graph.graph().node(node).unwrap().clone();
    let all = ws.design_graph_choices(&block, option);
    let fits = |name: &str| words.iter().all(|w| name.contains(w));
    let found = all.iter().find(|c| fits(&c.name));
    let names: Vec<&String> = all.iter().map(|c| &c.name).collect();
    let value = found.unwrap_or_else(|| panic!("no {words:?} in {names:?}"));
    set(ws, node, option, text(&value.value));
}

/// The bar of S355, held and pushed down, with its frequencies and its life.
fn bracket() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, "Steel S355");
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    let strength = ws.current_study().unwrap();
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    ws.click_empty();
    ws.click(item(strength), false);
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Fatigue");
    ws.ok();
    ws.ok();
    accepted(&ws);
    ws
}

#[test]
fn a_bracket_is_strong_stiff_and_lasting() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let [strength, modes, life] = [STATIC, FREQUENCY, FATIGUE].map(|ty| only(&ws, ty));
    let linked = |from: NodeId, to: NodeId| {
        let wires = own(&ws).graph.graph().wires.iter();
        wires
            .clone()
            .any(|w| w.from.node == from && w.to.node == to)
    };
    // As the analysis links them.
    assert!(linked(strength, life));

    let first = run_once(&mut ws);
    assert!(first.troubles.is_empty());
    let stress = numbers(&first, strength, "max_von_mises")[0];
    let hand = 6.0 * FORCE * LENGTH / (20.0 * 100.0);
    assert!(
        stress > 0.9 * hand && stress < 2.0 * hand,
        "{stress} {hand}"
    );
    assert!(numbers(&first, life, "fatigue_safety")[0] > 0.0);

    // The same again: every study is known and none is solved.
    let solved = ws.cx.graph.chains.clone();
    let tasks = own(&ws).history.tasks.len();
    assert!(!solved.is_empty() && tasks == 3);
    let again = run_once(&mut ws);
    assert_eq!(again.values, first.values);
    let now = &ws.cx.graph.chains;
    assert_eq!(own(&ws).history.tasks.len(), tasks);
    assert!(now.len() == solved.len());
    assert!(now.iter().zip(&solved).all(|(a, b)| Arc::ptr_eq(a, b)));

    // Twice the force: stress and life follow, the frequencies stay.
    let force = add(&mut ws, CONDITION);
    pick_choice(&mut ws, force, "of", &["Force", "Z"]);
    give(&mut ws, force, "value", -2.0 * FORCE);
    wire(&mut ws, (force, "condition"), (strength, "conditions"));
    let loaded = run_once(&mut ws);
    let twice = numbers(&loaded, strength, "max_von_mises")[0];
    assert!((twice / stress - 2.0).abs() < 1e-6, "{twice} {stress}");
    assert_eq!(
        numbers(&loaded, modes, "frequencies"),
        numbers(&first, modes, "frequencies")
    );
    let safety = |r: &Round| numbers(r, life, "fatigue_safety")[0];
    assert!(safety(&loaded) < 0.6 * safety(&first));
    // The analysis has nothing of it.
    let named = &ws.cx.graph.named[0];
    assert!(named.studies().iter().all(|s| s.solution.is_none()));
}

#[test]
fn a_goal_at_the_end_makes_it_lighter() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let strength = only(&ws, STATIC);
    let height = add(&mut ws, VARIABLE);
    let dimensions = ws.cx.graph.dimensions();
    let is_height =
        |d: &&crate::graph_source::Dimension| d.row.name.contains("Pad") && d.row.value == 10.0;
    let name = dimensions.iter().find(is_height).unwrap().name();
    drop(dimensions);
    set(&mut ws, height, "of", text(&name));
    set(&mut ws, height, "low", Value::Number(5.0));
    set(&mut ws, height, "high", Value::Number(14.0));
    let limit = add(&mut ws, REQUIREMENT);
    give(&mut ws, limit, "limit", 60.0);
    let goal = add(&mut ws, SEARCH);
    wire(&mut ws, (strength, "max_von_mises"), (limit, "value"));
    wire(&mut ws, (limit, "use"), (goal, "limits"));
    wire(&mut ws, (strength, "mass"), (goal, "least"));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let best = own(&ws).history.best.clone().expect("a best design");
    let found = own(&ws).history.series()[best.rounds[0]].design[0].1;
    let hand = (6.0 * FORCE * LENGTH / (20.0 * 60.0)).sqrt();
    assert!(best.allowed, "{found}");
    assert!(found > 0.95 * hand && found < 1.4 * hand, "{found} {hand}");
}

/// The pressure of a flow loads the block it runs through.
#[test]
fn a_flow_presses_on_the_part() {
    let mut ws = block();
    material(&mut ws, "Steel S355");
    assert!(ws.run("ana_clamp"));
    let side = glam::DVec3::new(0.0, 10.0, 30.0);
    crate::bolted_joint::click_at(&mut ws, side, glam::DVec3::NEG_X);
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", 1.0)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    as_a_graph(&mut ws);
    let flow = only(&ws, "study.flow_through@1");
    let strength = only(&ws, STATIC);
    wire(&mut ws, (flow, "pressure"), (strength, "pressure"));
    let round = run_once(&mut ws);
    assert!(round.troubles.is_empty());
    let loss = 1e-6 * numbers(&round, flow, "pressure_loss")[0];
    let stress = numbers(&round, strength, "max_von_mises")[0];
    // The bore of a thick block, rim stress p (R² + r²) / (R² - r²).
    let rim = loss * (100.0 + 25.0) / (100.0 - 25.0);
    assert!(stress > 0.3 * rim && stress < 4.0 * rim, "{stress} {rim}");
}

/// What does not belong together is refused when the wire is drawn.
#[test]
fn a_wire_that_does_not_fit_says_why() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let [strength, life] = [STATIC, FATIGUE].map(|ty| only(&ws, ty));
    let try_wire = |ws: &mut Workspace, from: &str, to: (NodeId, &str)| {
        let change = ArtisanEdit::Connect {
            from: PortRef::new(strength, from),
            to: PortRef::new(to.0, to.1),
        };
        ws.graph_edit(&crate::design_loop::LoopEdit::Blocks { change })
    };
    let why = try_wire(&mut ws, "loaded", (life, "solution")).unwrap_err();
    assert!(why.contains("loaded") && why.contains("solution"), "{why}");
    let modes = only(&ws, FREQUENCY);
    let why = try_wire(&mut ws, "solution", (modes, "modes")).unwrap_err();
    assert!(!why.is_empty());
}

#[test]
fn a_template_is_filled_in() {
    let mut ws = bracket();
    assert!(ws.run("ana_chain"));
    // The one below the studies of the analysis.
    choose_row(&mut ws, "f_graph_chains", 1);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("graph_fill"));
    let inputs = ws.list_rows("f_graph_inputs");
    assert_eq!(inputs.len(), 4, "a dimension and three studies");
    for i in 0..inputs.len() {
        choose_row(&mut ws, "f_graph_inputs", i);
        choose_row(&mut ws, "f_graph_input_choices", 0);
    }
    ws.ok();
    accepted(&ws);
    let nodes = &own(&ws).graph.graph().nodes;
    let has = |ty: &str, option: &str| {
        let n = nodes.iter().find(|n| n.ty == ty).unwrap();
        !n.options[option].to_string().is_empty()
    };
    assert!(has(STATIC, "study") && has(FATIGUE, "study") && has(VARIABLE, "of"));
}

/// Every template can be put in, one below the other.
#[test]
fn every_template_goes_in() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_design_graph"));
    for row in 0..3 {
        assert!(ws.run("graph_chain"));
        choose_row(&mut ws, "f_graph_chains", row);
        ws.ok();
        accepted(&ws);
    }
    let own = own(&ws).graph.graph();
    assert!(own.nodes.len() > 25 && own.wires.len() > 30);
    let sized = own.nodes.iter().find(|n| n.ty == "sizing.pump@1");
    assert!(sized.is_some());
}

/// The size of a pump becomes the dimensions of the design.
#[test]
fn a_sizing_gives_a_dimension_its_value() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let pump = add(&mut ws, "sizing.pump@1");
    for (port, v) in [("flow", 0.02), ("head", 30.0), ("speed", 2900.0)] {
        give(&mut ws, pump, port, v);
    }
    let width = add(&mut ws, VARIABLE);
    pick_choice(&mut ws, width, "of", &["Pad"]);
    wire(&mut ws, (pump, "width"), (width, "value"));
    let round = run_once(&mut ws);
    assert!(round.troubles.is_empty());
    let wanted = numbers(&round, pump, "width")[0];
    assert!((round.design[0].1 - wanted).abs() < 1e-9 && wanted > 5.0);
}

/// A force that changes over time is one state after the other, and what
/// goes on from the study follows.
#[test]
fn a_force_over_time_is_a_state_for_each_time() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let [strength, life] = [STATIC, FATIGUE].map(|ty| only(&ws, ty));
    let plain = numbers(&run_once(&mut ws), strength, "max_von_mises")[0];
    let force = add(&mut ws, "design.condition_over_time@1");
    pick_choice(&mut ws, force, "of", &["Force", "Z"]);
    for (port, all) in [("time", [0.0, 5.0, 10.0]), ("value", [-1.0, -3.0, -2.0])] {
        let factor = if port == "value" { FORCE } else { 1.0 };
        let change = ArtisanEdit::SetConstant {
            node: force,
            port: port.into(),
            values: all.map(|v| Value::Number(factor * v)).into(),
        };
        edit(&mut ws, change);
    }
    wire(&mut ws, (force, "condition"), (strength, "conditions"));
    let round = run_once(&mut ws);
    assert!(round.troubles.is_empty());
    assert_eq!(numbers(&round, strength, "states"), [0.0, 5.0, 10.0]);
    let stress = numbers(&round, strength, "max_von_mises");
    for (got, times) in stress.iter().zip([1.0, 3.0, 2.0]) {
        assert!((got / plain - times).abs() < 1e-6, "{stress:?} {plain}");
    }
    assert_eq!(numbers(&round, life, "fatigue_safety").len(), 3);
}

/// Results of the chain become solutions of the analysis: its own studies
/// where nothing differs, a new one where a load does.
#[test]
fn results_go_into_the_analysis() {
    let mut ws = bracket();
    as_a_graph(&mut ws);
    let strength = only(&ws, STATIC);
    run_once(&mut ws);
    assert!(ws.run("graph_put"), "{:?} {:?}", ws.error, ws.status_text);
    let solved = |ws: &Workspace| {
        let all = ws.cx.graph.named[0].studies();
        let solved = all.iter().filter(|s| s.solution.is_some()).count();
        (all.len(), solved)
    };
    assert_eq!(solved(&ws), (3, 3), "{:?}", ws.status_text);

    let force = add(&mut ws, CONDITION);
    pick_choice(&mut ws, force, "of", &["Force", "Z"]);
    give(&mut ws, force, "value", -2.0 * FORCE);
    wire(&mut ws, (force, "condition"), (strength, "conditions"));
    run_once(&mut ws);
    assert!(ws.run("graph_put"), "{:?}", ws.status_text);
    // The strength and the life under the other force; the frequencies are
    // those the analysis has.
    assert_eq!(solved(&ws), (5, 5), "{:?}", ws.status_text);
    assert!(ws.run("undo"));
    assert_eq!(solved(&ws), (3, 3));
}

/// One wire brings a calculated bearing to both bearings of a shaft, over
/// its whole speed; under two loads the shaft has two critical speeds.
#[test]
fn calculated_bearings_carry_the_shaft_of_a_chain() {
    let (mut ws, k) = rotor_on_bearings();
    as_a_graph(&mut ws);
    let [ball, rotor] = ["study.rolling@1", "study.rotor@1"].map(|ty| only(&ws, ty));
    let into = |ws: &Workspace| {
        let wires = own(ws).graph.graph().wires.iter();
        wires
            .filter(|w| w.to == PortRef::new(rotor, "bearing"))
            .count()
    };
    assert_eq!(into(&ws), 1);
    let change = ArtisanEdit::SetConstant {
        node: ball,
        port: "radial".into(),
        values: [500.0, 900.0].map(Value::Number).into(),
    };
    edit(&mut ws, change);
    let round = run_once(&mut ws);
    let speeds = numbers(&round, rotor, "critical_speed");
    assert_eq!(speeds.len(), 2, "{speeds:?}");
    // The first is the one of the bearings as they are; more load makes the
    // balls a little stiffer, not the soft ring they stand in.
    let want = bouncing(k);
    assert!((speeds[0] / want - 1.0).abs() < 0.015, "{speeds:?} {want}");
    assert!(
        speeds[1] >= speeds[0] && speeds[1] < 1.05 * speeds[0],
        "{speeds:?}"
    );
}

const PLATE: f64 = 100.0;

/// A square plate with a hole through its middle stands for the wheel of a
/// small pump; held at one side, turning, with oil through the hole.
fn plate_of_a_pump() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad_of(&mut ws, PLATE, PLATE, 12.0, None);
    assert!(ws.run("hole"));
    let middle = glam::DVec3::new(PLATE / 2.0, PLATE / 2.0, 12.0);
    let top = crate::common::plates::plane_face(&ws, glam::DVec3::Z, middle);
    let pad = ws.cx.build.shapes[0].feature;
    ws.click_sub_at(pad, top, middle, false);
    let last = LimitType::ALL
        .iter()
        .position(|l| *l == LimitType::UpToLast);
    ws.set_field(
        "f_hole_extension",
        FieldValue::Choice {
            options: crate::commands::HOLE_EXTENSIONS,
            selected: last.unwrap(),
        },
    );
    ws.set_field("f_hole_diameter", FieldValue::Length(40.0));
    ws.ok();
    accepted(&ws);
    crate::bars::analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(12.0));
    ws.ok();
    accepted(&ws);
    material(&mut ws, "Steel S355");
    assert!(ws.run("ana_clamp"));
    let side = glam::DVec3::new(0.0, PLATE / 2.0, 6.0);
    click_at(&mut ws, side, glam::DVec3::NEG_X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_rotation"));
    set_choice(&mut ws, "f_ana_axis", "ana_dir_z");
    crate::rings::number(&mut ws, "f_ana_speed", 100.0);
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    let bottom = glam::DVec3::new(5.0, 5.0, 0.0);
    for (command, at, normal) in [
        ("ana_inlet", bottom, glam::DVec3::NEG_Z),
        ("ana_open_end", bottom.with_z(12.0), glam::DVec3::Z),
    ] {
        assert!(ws.run(command));
        click_at(&mut ws, at, normal);
        ws.ok();
        accepted(&ws);
    }
    ws
}

/// The whole pump template, from the duty to the safety: sized, made with
/// the measures, the flow through it, its pressure and the speed on the part.
#[test]
fn a_pump_is_computed_from_its_duty() {
    let mut ws = plate_of_a_pump();
    assert!(ws.run("ana_chain"));
    choose_row(&mut ws, "f_graph_chains", 2);
    ws.ok();
    accepted(&ws);
    let named = |ws: &Workspace, name: &str| {
        let names = &own(ws).graph.blocks.layout.names;
        let found = names.iter().find(|(_, n)| *n == name);
        *found.unwrap_or_else(|| panic!("no block {name}")).0
    };
    let [pump, wheel, width, eye, flow, speed, strength] = [
        "Pump",
        "Wheel diameter",
        "Outlet width",
        "Eye diameter",
        "Flow through it",
        "Speed of the wheel",
        "Strength",
    ]
    .map(|n| named(&ws, n));
    // A small one: 2 l/s against 10 m. The plate has no outer diameter.
    give(&mut ws, pump, "flow", 0.002);
    give(&mut ws, pump, "head", 10.0);
    edit(&mut ws, ArtisanEdit::RemoveNode { node: wheel });
    pick_choice(&mut ws, width, "of", &["Pad"]);
    pick_choice(&mut ws, eye, "of", &["Hole", "Diameter"]);
    set(&mut ws, flow, "study", text("Flow through a Part.1"));
    set(&mut ws, strength, "study", text("Static.1"));
    pick_choice(&mut ws, speed, "of", &["Rotation", "speed"]);
    // Coarse: it is the way through that counts here.
    give(&mut ws, flow, "cell_size", 6.0);
    give(&mut ws, flow, "at_walls", 0.0);
    let round = run_once(&mut ws);
    assert!(round.troubles.is_empty());
    let sized = numbers(&round, pump, "eye_diameter")[0];
    assert!(round.design.iter().any(|d| (d.1 - sized).abs() < 1e-9));
    assert!(sized > 20.0 && sized < 80.0, "{sized}");
    assert!(numbers(&round, flow, "pressure_loss")[0] > 0.0);
    // Steel at 2900 turns a minute, 50 mm from the axis: a few MPa.
    let stress = numbers(&round, strength, "max_von_mises")[0];
    assert!(stress > 0.1 && stress < 100.0, "{stress}");
    let judged = named(&ws, "Strong enough");
    let kept = round.value(&PortRef::new(judged, "kept")).unwrap();
    assert_eq!(kept, [Value::Bool(true)]);
}
