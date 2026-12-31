// SPDX-License-Identifier: AGPL-3.0-or-later
//! Working with a design graph on a real part (docs/design/design-loop.md):
//! two variables under two limits, stopping and going on, choosing a design
//! in Compare Designs, choosing the analyses, clearing the rounds.

use super::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use super::design_graph_tests::{add, give, height_now, own, result, set, text, wire, FORCE};
use crate::command::FieldValue;
use crate::design_loop::engine::{End, Round, REQUIREMENT, SEARCH, VARIABLE};
use crate::design_loop::{NUMBER, RESULT, STUDY};
use crate::heat_tests::{bar_that_cannot_grow, stress_of_warmth};
use crate::progress::{self, Progress};
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, PortRef, Value};
use std::sync::Arc;
use std::time::Duration;

const YOUNG: f64 = 210_000.0;
const WIDTH: f64 = 20.0;
const DENSITY: f64 = 7.86e-6;

/// The heights of the pads, 10 mm each, as the graph names them.
fn heights(ws: &Workspace) -> Vec<String> {
    let all = ws.cx.graph.dimensions();
    let is_height =
        |d: &&crate::graph_source::Dimension| d.row.name.contains("Pad") && d.row.value == 10.0;
    all.iter().filter(is_height).map(|d| d.name()).collect()
}

pub(super) fn variable(ws: &mut Workspace, of: &str, range: [f64; 2]) -> NodeId {
    let node = add(ws, VARIABLE);
    set(ws, node, "of", text(of));
    set(ws, node, "low", Value::Number(range[0]));
    set(ws, node, "high", Value::Number(range[1]));
    node
}

/// A search for the least mass with `limits` on numbers of the study.
pub(super) fn least_mass(ws: &mut Workspace, limits: &[(&str, f64)], most: i64) -> NodeId {
    let search = add(ws, SEARCH);
    set(ws, search, "most", Value::Integer(most));
    let mass = result(ws, "mass");
    wire(ws, (mass, "value"), (search, "least"));
    for (number, limit) in limits {
        let from = result(ws, number);
        let held = add(ws, REQUIREMENT);
        wire(ws, (from, "value"), (held, "value"));
        give(ws, held, "limit", *limit);
        // One wire more into the same input.
        wire(ws, (held, "use"), (search, "limits"));
    }
    search
}

fn loaded(made: Made) -> Workspace {
    let mut ws = analysis_of(made);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("new_design_graph"));
    ws
}

/// A bar of two halves of different heights: the largest stress and the
/// deflection of its end by beam theory.
fn stepped(root: f64, tip: f64) -> (f64, f64) {
    let half = LENGTH / 2.0;
    let stress = |arm: f64, t: f64| 6.0 * FORCE * arm / (WIDTH * t * t);
    let bending = |t: f64| 3.0 * YOUNG * WIDTH * t.powi(3) / 12.0;
    let outer = FORCE * half.powi(3) / bending(tip);
    let inner = FORCE * (LENGTH.powi(3) - half.powi(3)) / bending(root);
    (stress(LENGTH, root).max(stress(half, tip)), outer + inner)
}

fn mass(root: f64, tip: f64) -> f64 {
    DENSITY * WIDTH * LENGTH / 2.0 * (root + tip)
}

/// The least mass of a fine grid of both heights.
fn by_hand(stress: f64, deflection: f64) -> (f64, [f64; 2]) {
    let steps = || (0..=160).map(|i| 4.0 + 0.05 * f64::from(i));
    let all = steps().flat_map(|root| steps().map(move |tip| [root, tip]));
    let kept = all.filter(|[root, tip]| {
        let (s, d) = stepped(*root, *tip);
        s <= stress && d <= deflection
    });
    let with_mass = kept.map(|at| (mass(at[0], at[1]), at));
    with_mass.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
}

#[test]
fn two_heights_with_least_mass_keep_stress_and_deflection() {
    let mut ws = loaded(Made::TwoBodies);
    let all = heights(&ws);
    assert_eq!(all.len(), 2, "{all:?}");
    for of in &all {
        variable(&mut ws, of, [4.0, 12.0]);
    }
    let (stress, deflection) = (60.0, 0.36);
    let limits = [("max_von_mises", stress), ("max_displacement", deflection)];
    least_mass(&mut ws, &limits, 24);
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    println!("{:?}", ws.status_text);
    let history = &own(&ws).history;
    for r in &history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.holds, r.troubles);
    }
    let best = history.best.as_ref().unwrap();
    assert!(best.allowed);
    let found = &history.series()[best.rounds[0]].design;
    let found = [found[0].1, found[1].1];
    let (least, hand) = by_hand(stress, deflection);
    let own_mass = mass(found[0], found[1]);
    println!("found {found:?} with {own_mass} kg, by hand {hand:?} with {least} kg");
    // The step between the halves and the clamp are not in beam theory.
    assert!(own_mass > 0.9 * least && own_mass < 1.2 * least);
    // The end with less bending is the thinner one, and both are lighter
    // than the bar as it is.
    assert!(found[0] > found[1], "{found:?}");
    assert!(own_mass < mass(10.0, 10.0));
}

fn designs(rounds: &[Round]) -> Vec<f64> {
    rounds.iter().map(|r| r.design[0].1).collect()
}

/// Runs the graph and stops it in its second design.
fn run_and_stop(ws: &mut Workspace) {
    let progress = Arc::new(Progress::paced(Duration::from_millis(300)));
    let watched = progress.clone();
    let stop = std::thread::spawn(move || {
        for _ in 0..60_000 {
            if watched.status().index >= 2 {
                return watched.cancel();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let installed = progress::install(progress);
    ws.run("graph_run");
    drop(installed);
    stop.join().unwrap();
}

#[test]
fn a_stopped_search_keeps_its_designs_and_goes_on() {
    let whole = {
        let mut ws = loaded(Made::OneBody);
        let of = heights(&ws).remove(0);
        variable(&mut ws, &of, [4.0, 14.0]);
        least_mass(&mut ws, &[("max_von_mises", 60.0)], 6);
        assert!(ws.run("graph_run"));
        designs(&own(&ws).history.rounds)
    };
    let mut ws = loaded(Made::OneBody);
    let of = heights(&ws).remove(0);
    variable(&mut ws, &of, [4.0, 14.0]);
    least_mass(&mut ws, &[("max_von_mises", 60.0)], 6);
    run_and_stop(&mut ws);
    let history = own(&ws).history.clone();
    assert_eq!(history.end, Some(End::Stopped));
    assert_eq!(designs(&history.rounds), whole[..1]);
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let after = &own(&ws).history;
    println!("whole {whole:?}\nin two {:?}", designs(&after.rounds));
    assert_eq!(after.rounds[0], history.rounds[0], "not computed again");
    assert_eq!(after.rounds.len(), whole.len());
    assert!(after.best.as_ref().unwrap().allowed);
}

/// Two designs by hand: the model's 10 mm, then 12 mm.
fn two_designs() -> Workspace {
    let mut ws = loaded(Made::OneBody);
    let of = heights(&ws).remove(0);
    let height = variable(&mut ws, &of, [4.0, 14.0]);
    result(&mut ws, "max_von_mises");
    assert!(ws.run("graph_run"));
    give(&mut ws, height, "value", 12.0);
    assert!(ws.run("graph_run_once"));
    assert_eq!(designs(&own(&ws).history.rounds), [10.0, 12.0]);
    ws
}

#[test]
fn a_design_chosen_in_compare_designs_goes_into_the_model() {
    let mut ws = two_designs();
    assert!(ws.run("graph_compare"));
    let rows = ws.list_rows("f_graph_table");
    println!("{:?}", rows.iter().map(|r| &r.text).collect::<Vec<_>>());
    assert_eq!(rows.len(), 2);
    let second = FieldValue::List {
        rows: 2,
        selected: Some(1),
    };
    ws.set_field("f_graph_table", second);
    assert_eq!(ws.cx.graph.shown, Some(1));
    assert_eq!(height_now(&ws), 10.0, "looking changes nothing");
    ws.press("f_graph_give");
    ws.sync_products();
    assert_eq!(ws.error, None);
    assert_eq!(height_now(&ws), 12.0);
    ws.ok();
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(height_now(&ws), 10.0);
}

#[test]
fn analyses_are_chosen_from_those_that_are_open() {
    let mut ws = loaded(Made::OneBody);
    let first = own(&ws).documents.clone();
    assert_eq!(first.len(), 1, "that of the analysis it was made in");
    let choose = |ws: &mut Workspace| {
        assert!(ws.run("graph_documents"));
        assert_eq!(ws.list_rows("f_graph_documents").len(), 1);
        let row = FieldValue::List {
            rows: 1,
            selected: Some(0),
        };
        ws.set_field("f_graph_documents", row);
        ws.ok();
        ws.sync_products();
        assert_eq!(ws.error, None);
    };
    choose(&mut ws);
    assert!(own(&ws).documents.is_empty());
    assert!(heights(&ws).is_empty(), "no analysis, no dimensions");
    choose(&mut ws);
    assert_eq!(own(&ws).documents, first);
    assert_eq!(heights(&ws).len(), 1);
    assert!(ws.run("undo"));
    ws.sync_products();
    assert!(own(&ws).documents.is_empty());
}

#[test]
fn cleared_rounds_come_back_with_undo() {
    let mut ws = two_designs();
    let before = own(&ws).clone();
    assert!(ws.run("graph_clear"));
    let after = own(&ws).clone();
    assert!(after.history.rounds.is_empty() && after.history.designs.is_empty());
    assert_eq!(after.graph, before.graph);
    assert!(!ws.enabled("graph_clear") && !ws.enabled("graph_compare"));
    assert!(ws.run("undo"));
    assert_eq!(own(&ws), &before);
}

/// A graph of the bar whose static case takes the temperatures of a heat case:
/// its height, and the stress and mass of the static case.
fn warmed(warm: bool) -> (Workspace, NodeId, [NodeId; 2]) {
    let mut ws = bar_that_cannot_grow(Made::OneBody, warm);
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(id).unwrap().name.clone();
    assert!(ws.run("new_design_graph"));
    let of = heights(&ws).remove(0);
    let height = variable(&mut ws, &of, [6.0, 14.0]);
    let numbers = ["max_von_mises", "mass"].map(|number| {
        let node = add(&mut ws, RESULT);
        set(&mut ws, node, STUDY, text(&study));
        set(&mut ws, node, NUMBER, text(number));
        node
    });
    (ws, height, numbers)
}

/// Before the static case of a design comes the heat case that goes into it,
/// though no block asks for that one and nothing was computed before.
#[test]
fn a_study_of_a_design_has_what_goes_into_it() {
    let (mut ws, height, [stress, mass]) = warmed(true);
    let want = {
        let analysed = bar_that_cannot_grow(Made::OneBody, true);
        stress_of_warmth(&analysed)
    };
    let mut masses = Vec::new();
    for h in [10.0, 12.0] {
        give(&mut ws, height, "value", h);
        assert!(ws.run("graph_run_once"), "{:?}", ws.status_text);
        let round = own(&ws).history.rounds.last().unwrap();
        assert_eq!(round.troubles, [], "{h}");
        let got = round.number(&PortRef::new(stress, "value")).unwrap();
        assert!((got / want - 1.0).abs() < 0.005, "{got} for {want}");
        masses.push(round.number(&PortRef::new(mass, "value")).unwrap());
    }
    assert!((masses[1] / masses[0] - 1.2).abs() < 1e-6, "{masses:?}");
}

/// A heat case without anything that heats it: no height mends that, so the
/// search ends with the first design and names the heat case.
#[test]
fn a_search_ends_when_no_design_can_be_computed() {
    let (mut ws, _, [_, mass]) = warmed(false);
    let search = add(&mut ws, SEARCH);
    set(&mut ws, search, "most", Value::Integer(8));
    wire(&mut ws, (mass, "value"), (search, "least"));
    ws.run("graph_run");
    let history = &own(&ws).history;
    let Some(End::Failed(trouble)) = &history.end else {
        panic!("{:?} {:?}", history.end, ws.status_text);
    };
    assert!(trouble.why.starts_with("Steady Heat"), "{}", trouble.why);
    assert_eq!(history.rounds.len(), 1);
}

/// With the setting Slopes the search knows after one design that the bending
/// goes with the third power of the height, and says so in Compare Designs.
#[test]
fn a_search_follows_the_changes_with_a_height() {
    let mut ws = loaded(Made::OneBody);
    let all = heights(&ws);
    assert_eq!(all.len(), 1, "{all:?}");
    let height = variable(&mut ws, &all[0], [4.0, 16.0]);
    let limits = [("max_von_mises", 60.0), ("max_displacement", 0.36)];
    let search = least_mass(&mut ws, &limits, 8);
    set(&mut ws, search, "slopes", Value::Bool(true));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = &own(&ws).history;
    let round = &history.rounds[0];
    assert_eq!(round.slopes.missing, [], "{:?}", round.slopes);
    // The mass, then how much of each limit is used; the bar is 10 mm high.
    let relative = |(port, by): &(PortRef, Vec<(NodeId, f64)>)| {
        assert_eq!(by[0].0, height);
        by[0].1 * round.design[0].1 / round.number(port).unwrap()
    };
    let powers: Vec<f64> = round.slopes.of.iter().map(relative).collect();
    println!("{powers:?} {:?}", history.told);
    assert_eq!(powers.len(), 3);
    assert!((powers[0] - 1.0).abs() < 1e-3);
    assert!((powers[2] + 3.0).abs() < 0.2);
    // Where the bar is held the stress has a peak of its own; bending alone
    // gives -2.
    assert!((-3.0..-1.0).contains(&powers[1]));
    assert!(history.best.as_ref().unwrap().allowed);
    assert_eq!(history.told.len(), 3);

    assert!(ws.run("graph_compare"));
    let said = ws.field_text("f_graph_slopes");
    assert!(
        said.lines().count() == 6 && said.contains("kg/mm"),
        "{said}"
    );
}

/// Two joined bodies become lighter step by step from the design as it is,
/// with the changes followed through the joint.
#[test]
fn joined_bodies_become_lighter_step_by_step() {
    let mut ws = loaded(Made::TwoBodies);
    for of in &heights(&ws) {
        variable(&mut ws, of, [4.0, 12.0]);
    }
    let (stress, deflection) = (60.0, 0.36);
    let limits = [("max_von_mises", stress), ("max_displacement", deflection)];
    let search = least_mass(&mut ws, &limits, 10);
    set(&mut ws, search, "steps", Value::Bool(true));
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = &own(&ws).history;
    for r in &history.rounds {
        println!("{:?} {:?} {:?}", r.design, r.holds, r.troubles);
    }
    let missing = &history.rounds[0].slopes.missing;
    assert!(missing.is_empty(), "{missing:?}");
    let best = history.best.as_ref().unwrap();
    assert!(best.allowed);
    let found = &history.series()[best.rounds[0]].design;
    let own_mass = mass(found[0].1, found[1].1);
    let (least, _) = by_hand(stress, deflection);
    println!("{own_mass} kg, by hand {least} kg");
    assert!(own_mass < 1.1 * least && own_mass < 0.95 * mass(10.0, 10.0));
}
