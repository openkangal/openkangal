// SPDX-License-Identifier: AGPL-3.0-or-later
//! Goal Search over a part whose graph gives other faces in some designs
//! (docs/design/naming.md, "Picks that rest on a number"): what a study
//! stands on must be the same face in every design, and a design without it
//! is no design at all, however light it is.
//!
//! The bar is 80 long, 20 high and as wide as the parameter `Width`. It has a
//! hollow in its middle; one narrower than 23 mm has a hole right through
//! instead: ten faces, not twelve.

use super::bars::analyse;
use super::bolted_joint::{click_at, steel};
use super::design_graph_tests::{own, result};
use super::design_graph_use_tests::{least_mass, variable};
use super::static_case_tests::accepted;
use super::sure_picks_tests::{bar, edit};
use crate::artisan::{ArtisanEdit, EXPRESSION, PARAMETER};
use crate::command::FieldValue;
use crate::design_loop::engine::Round;
use crate::params::ParamKind;
use crate::workspace::Workspace;
use glam::DVec3;
use kangal_artisan::{NodeId, PortRef, Value};

/// N, down.
const FORCE: f64 = 100.0;
/// Narrower ones have the hole.
const TURNS: f64 = 23.0;

/// The bar with its width and the depth of what is cut out of it led from
/// the parameter.
fn varied_bar(ws: &mut Workspace, width: f64) {
    ws.add_parameter_value(ParamKind::Length, Some("Width"), width)
        .unwrap();
    let bar = bar(ws);
    let g = bar.graph;
    let mut add = |ty: &str, name: &str, value: &str| {
        let ty = ty.into();
        let node = NodeId(edit(ws, g, ArtisanEdit::AddNode { ty, at: None }).unwrap());
        let (name, value) = (name.into(), Value::Text(value.into()));
        edit(ws, g, ArtisanEdit::SetOption { node, name, value });
        node
    };
    let width = add(PARAMETER, "parameter", "Width");
    // 30 below the turn and 10 above it, all but at once.
    let depth = "min(30, max(10, 30 - 1000 * (a - 23)))";
    let depth = add(EXPRESSION, "expression", depth);
    let mut wire = |from: (NodeId, &str), to: (NodeId, &str)| {
        let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
        edit(ws, g, ArtisanEdit::Connect { from, to });
    };
    wire((width, "value"), (bar.body, "y"));
    wire((width, "value"), (depth, "a"));
    wire((depth, "result"), (bar.tool, "z"));
    accepted(ws);
}

/// The search for the lightest bar from 16 to 30 wide, held at its left end
/// and pushed down at `at`. The deflection is asked for too.
fn searched(at: (DVec3, DVec3)) -> (Workspace, NodeId) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    varied_bar(&mut ws, 26.0);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::X * -40.0, DVec3::NEG_X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, at.0, at.1);
    ws.set_field("f_ana_force_z", FieldValue::Number(-FORCE));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("new_design_graph"));
    let of = {
        let all = ws.cx.graph.dimensions();
        let width = all.iter().find(|d| d.row.name == "Width");
        width.expect("the parameter").name()
    };
    variable(&mut ws, &of, [16.0, 30.0]);
    least_mass(&mut ws, &[("max_displacement", 1.0)], 10);
    let deflection = result(&mut ws, "max_displacement");
    ws.run("graph_run");
    for r in &own(&ws).history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.holds, r.troubles);
    }
    (ws, deflection)
}

fn width(r: &Round) -> f64 {
    r.design[0].1
}

/// The width of the best design.
fn best(ws: &Workspace) -> f64 {
    let history = &own(ws).history;
    let best = history.best.as_ref().expect("a best design");
    assert!(best.allowed);
    width(&history.series()[best.rounds[0]])
}

/// The deflection of the end of a full bar that is pushed down 45 from its
/// clamp: bending and shear.
fn by_hand(width: f64) -> f64 {
    let (young, long, high) = (210_000.0, 80.0, 20.0_f64);
    let at = 45.0;
    let bending = 2.0 * FORCE * at * at * (3.0 * long - at) / (young * width * high.powi(3));
    let shear = 1.2 * FORCE * at * 2.6 / (young * width * high);
    bending + shear
}

/// The right wall is face 9 of the hollow and 7 of the hole, whose 9 is the
/// left one. Held to its number, the force would stand 10 nearer the clamp
/// there, and the end would go down by a third less.
#[test]
fn the_force_stands_on_the_same_wall_in_every_design() {
    let (ws, deflection) = searched((DVec3::X * 5.0, DVec3::NEG_X));
    let rounds = &own(&ws).history.rounds;
    let narrow = rounds.iter().filter(|r| width(r) < TURNS).count();
    assert!(narrow > 0 && narrow < rounds.len(), "both shapes are tried");
    for r in rounds {
        assert_eq!(r.troubles, [], "{}", width(r));
        let found = r.number(&PortRef::new(deflection, "value")).unwrap();
        let hand = by_hand(width(r));
        println!("{}: {found} mm, by hand {hand} mm", width(r));
        // The hollow is near the middle of the height: it costs little.
        assert!((found / hand - 1.0).abs() < 0.12, "{found} for {hand}");
    }
    let least = rounds.iter().map(width).fold(f64::INFINITY, f64::min);
    assert_eq!(best(&ws), least, "the narrowest is the lightest");
}

/// The force stands on the floor of the hollow, which the lighter designs do
/// not have.
#[test]
fn a_design_that_loses_a_face_is_not_the_best() {
    let (ws, _) = searched((DVec3::Z * -5.0, DVec3::Z));
    let rounds = &own(&ws).history.rounds;
    let (narrow, wide): (Vec<_>, Vec<_>) = rounds.iter().partition(|r| width(r) < TURNS);
    assert!(!narrow.is_empty() && !wide.is_empty(), "both are tried");
    for r in &narrow {
        let told: Vec<&str> = r.troubles.iter().map(|t| t.why.as_str()).collect();
        assert!(told.iter().any(|t| t.contains("Force.1")), "{told:?}");
        assert_eq!(r.holds, None);
    }
    assert!(wide.iter().all(|r| r.troubles.is_empty()));
    let best = best(&ws);
    assert!(best >= TURNS, "{best}");
}
