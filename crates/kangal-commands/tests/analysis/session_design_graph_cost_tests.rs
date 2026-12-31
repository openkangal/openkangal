// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a part costs in a design graph (docs/design/cost.md, "In a design
//! graph"): a limit, or the goal of a search, beside stress and mass.

use super::bars::{analyse, clamp, part, push_down};
use super::design_graph_tests::*;
use crate::command::FieldValue;
use crate::design_loop::engine::{End, REQUIREMENT, SEARCH, VARIABLE};
use crate::design_loop::{OF, VALUE};
use crate::workspace::Workspace;
use kangal_artisan::Value;

/// The bar sawn off a longer one of its section (docs/design/cost.md, "Cut
/// from a bar"), at 3 a kilogram and 60 an hour on the saw.
fn costed_bar() -> Workspace {
    let mut ws = part(1);
    ws.click_empty();
    assert!(ws.run("make_cost"));
    for (name, price) in [("Price of steel", "3"), ("Saw, an hour", "60")] {
        ws.set_field_text(&format!("f_make_rests[{name}, Value]"), price);
        assert_eq!(ws.error, None, "{name}");
    }
    ws.set_field("f_make_split", FieldValue::Bool(true));
    ws.ok();
    assert_eq!(ws.error, None);
    analyse(&mut ws);
    ws
}

/// Its section over its length and a saw cut of 3 mm, 7.85 g/cm³.
fn material_at(height: f64) -> f64 {
    20.0 * height * (120.0 + 3.0) * 7.85e-6 * 3.0
}

#[test]
fn the_cost_of_a_design_follows_its_height_without_a_study() {
    let mut ws = costed_bar();
    assert!(ws.run("new_design_graph"));
    let variable = add(&mut ws, VARIABLE);
    let of = height(&ws);
    set(&mut ws, variable, "of", text(&of));
    let cost = add(&mut ws, VALUE);
    set(&mut ws, cost, OF, text("MaterialCost.1"));
    for t in [12.0, 6.0] {
        give(&mut ws, variable, "value", t);
        assert!(ws.run("graph_run_once"), "{:?}", ws.status_text);
        let round = own(&ws).history.rounds.last().unwrap();
        let port = kangal_artisan::PortRef::new(cost, "value");
        let found = round.number(&port).expect("a cost");
        let hand = material_at(t);
        assert!((found - hand).abs() < 1e-3 * hand, "{found} for {hand}");
    }
    assert_eq!(height_now(&ws), 10.0, "the part is as it was");
}

#[test]
fn a_search_finds_the_cheapest_bar_that_holds() {
    let mut ws = costed_bar();
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("new_design_graph"));
    let variable = add(&mut ws, VARIABLE);
    let of = height(&ws);
    set(&mut ws, variable, "of", text(&of));
    set(&mut ws, variable, "low", Value::Number(3.0));
    set(&mut ws, variable, "high", Value::Number(20.0));
    let stress = result(&mut ws, "max_von_mises");
    let limit = add(&mut ws, REQUIREMENT);
    wire(&mut ws, (stress, "value"), (limit, "value"));
    give(&mut ws, limit, "limit", 60.0);
    let cost = add(&mut ws, VALUE);
    set(&mut ws, cost, OF, text("Cost.1"));
    let search = add(&mut ws, SEARCH);
    set(&mut ws, search, "most", Value::Integer(12));
    wire(&mut ws, (cost, "value"), (search, "least"));
    wire(&mut ws, (limit, "use"), (search, "limits"));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = own(&ws).history.clone();
    assert!(!matches!(history.end, Some(End::Failed(_))));
    let best = history.best.as_ref().unwrap();
    assert!(best.allowed);
    let found = history.series()[best.rounds[0]].design[0].1;
    // Bending at the clamp by hand: 6 F L / (b t²) = 60.
    let hand = (6.0 * FORCE * 120.0 / (20.0 * 60.0_f64)).sqrt();
    assert!(found > 0.95 * hand && found < 1.4 * hand, "{found} {hand}");
}
