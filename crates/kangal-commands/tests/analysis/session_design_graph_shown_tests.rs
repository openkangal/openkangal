// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a design graph shows of itself (docs/design/design-loop.md, "On the
//! canvas"): the way round it that has no wire, the best design after a
//! search and what a finer mesh says of it, how many designs a search needs,
//! and sums that are only those of the part as it is drawn.

use super::bars::{analysis_of, clamp, push_down, Made};
use super::design_graph_tests::{add, give, height, own, result, set, FORCE};
use super::design_graph_use_tests::{least_mass, variable};
use crate::design_loop::engine::SEARCH;
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, NodeState, PortRef, Value};

fn graph_of_bar() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("new_design_graph"));
    ws
}

/// A height between 4 and 14 mm, the least mass, a limit on the stress.
fn searched(most: i64) -> (Workspace, NodeId, NodeId) {
    let mut ws = graph_of_bar();
    let of = height(&ws);
    let variable = variable(&mut ws, &of, [4.0, 14.0]);
    let search = least_mass(&mut ws, &[("max_von_mises", 60.0)], most);
    (ws, variable, search)
}

#[test]
fn the_circle_leads_through_the_design_and_back() {
    let (mut ws, variable, search) = searched(6);
    let way = ws.design_graph_report().way_round;
    assert_eq!(way.designs.len(), 1);
    let design = &way.designs[0];
    assert_eq!(design.variables, [variable]);
    assert_eq!(design.results.len(), 2, "mass and stress");
    assert!(design.lines.iter().any(|l| l == "Static.1"), "{design:?}");
    assert_eq!(way.tried, [(search, variable)]);
    // A value of its own: the search does not change it, the design follows
    // from it as before.
    give(&mut ws, variable, "value", 8.0);
    let way = ws.design_graph_report().way_round;
    assert!(way.tried.is_empty());
    assert_eq!(way.designs[0].variables, [variable]);
}

#[test]
fn after_a_search_the_best_design_is_shown_and_looked_at_once_more() {
    let (mut ws, _, _) = searched(6);
    assert!(ws.run("graph_run"), "{:?}", ws.status_text);
    let history = own(&ws).history.clone();
    let best = history.best.clone().unwrap();
    assert!(best.allowed);
    let report = ws.design_graph_report();
    let rounds = report.rounds.clone().unwrap();
    assert_eq!(rounds.shown, history.first + best.rounds[0] + 1);
    assert_eq!(
        (rounds.count, rounds.best),
        (history.rounds.len(), Some(true))
    );
    // The same design on a finer mesh: nearly the same mass, another stress.
    let round = &history.series()[best.rounds[0]];
    let finer = best.finer.expect("computed on a finer mesh");
    assert_eq!(finer.design, round.design);
    assert!(finer.holds.is_some(), "{:?}", finer.troubles);
    let results = &report.way_round.designs[0].results;
    let numbers = |n: &NodeId| {
        let port = PortRef::new(*n, "value");
        [round, &finer].map(|r| r.number(&port).unwrap())
    };
    let all: Vec<[f64; 2]> = results.iter().map(numbers).collect();
    println!("usual and finer: {all:?}, {:?}", ws.status_text);
    assert!(all.iter().any(|[a, b]| a != b), "the mesh is another one");
    assert!(all.iter().all(|[a, b]| (a - b).abs() < 0.3 * a));
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("finer mesh"), "{said}");
    // Run again computes nothing.
    assert!(ws.run("graph_run"));
    assert_eq!(own(&ws).history.best, history.best);
}

#[test]
fn the_search_says_how_many_designs_it_needs() {
    let (mut ws, _, search) = searched(2);
    let state = |ws: &Workspace| {
        let report = ws.design_graph_report();
        let own = report.node(search).unwrap().clone();
        (own.state, own.hints)
    };
    let (now, hints) = state(&ws);
    assert!(
        matches!(&now, NodeState::Warning(w) if w[0].contains('3')),
        "{now:?}"
    );
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].0, "most");
    set(&mut ws, search, "most", Value::Integer(3));
    let (now, hints) = state(&ws);
    assert_eq!(now, NodeState::Ok);
    assert_eq!(hints.len(), 1, "it stays to be read");
    // Nothing to change: nothing to count.
    let mut ws = graph_of_bar();
    let alone = add(&mut ws, SEARCH);
    let report = ws.design_graph_report();
    assert!(report.node(alone).unwrap().hints.is_empty());
}

#[test]
fn the_mass_of_a_part_cut_along_a_plane_is_told_as_drawn() {
    let caption = |ws: &Workspace, n: NodeId| {
        let report = ws.design_graph_report();
        report.node(n).unwrap().caption.clone().unwrap()
    };
    let mut ws = graph_of_bar();
    let mass = result(&mut ws, "mass");
    assert!(!caption(&ws, mass).contains("as drawn"));
    let mut ws = analysis_of(Made::OneBody);
    let a = ws.cx.doc.analysis_mut().unwrap();
    let held = crate::analysis::Restraint::SurfaceSlider;
    let id = a.studies[0].id;
    a.study_mut(id)
        .unwrap()
        .restraints
        .push(crate::analysis::Item {
            id: 9001,
            name: "Surface Slider.1".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: held,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    assert!(ws.run("new_design_graph"));
    let cut = result(&mut ws, "mass");
    assert!(caption(&ws, cut).contains("as drawn"));
    let force = result(&mut ws, "reaction");
    assert!(caption(&ws, force).contains("as drawn"));
    let other = result(&mut ws, "max_von_mises");
    assert!(!caption(&ws, other).contains("as drawn"));
}
