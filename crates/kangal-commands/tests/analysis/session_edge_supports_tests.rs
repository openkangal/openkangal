// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges and corners as supports (docs/design/analysis-options.md, "Edges
//! and corners"): a steel bar of 120 by 20 by 10 on two of its lower edges
//! bends as 5 F L³ / (384 E I) says.

use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

const FORCE: f64 = 100.0;

/// The straight edge or the corner of the bar whose points are `at`.
pub(super) fn part_of_bar(ws: &Workspace, at: &[DVec3]) -> (FeatureId, SubRef) {
    let shape = &ws.cx.build.shapes[0];
    let is = |v: usize, p: DVec3| shape.solid.vertices[v].distance(p) < 1e-6;
    let found = match *at {
        [p] => {
            let corner = (0..shape.solid.vertices.len()).find(|v| is(*v, p));
            SubRef::Vertex(corner.expect("the corner"))
        }
        [a, b] => {
            let between = |e: &kangal_kernel::brep::Edge| {
                (is(e.start, a) && is(e.end, b)) || (is(e.start, b) && is(e.end, a))
            };
            let edge = shape.solid.edges.iter().position(between);
            SubRef::Edge(edge.expect("the edge"))
        }
        _ => panic!("one point or two"),
    };
    (shape.feature, found)
}

/// Displacement, open, on what has its points at `at`; `held` directions.
pub(super) fn hold(ws: &mut Workspace, at: &[DVec3], held: [bool; 3]) {
    assert!(ws.run("ana_displacement"));
    let (feature, part) = part_of_bar(ws, at);
    ws.click_sub(feature, part, false);
    let keys = ["f_ana_hold_1", "f_ana_hold_2", "f_ana_hold_3"];
    for (key, on) in keys.into_iter().zip(held) {
        ws.set_field(key, FieldValue::Bool(on));
    }
    assert!(!ws.analysis_symbols().is_empty(), "it is drawn");
    ws.ok();
    accepted(ws);
}

#[test]
fn a_bar_on_two_edges_bends_as_the_formula_says() {
    let mut ws = analysis_of(Made::OneBody);
    let line = |x: f64| [DVec3::new(x, 0.0, 0.0), DVec3::new(x, 20.0, 0.0)];
    assert!(ws.run("ana_clamp"));
    let (feature, edge) = part_of_bar(&ws, &line(0.0));
    ws.click_sub(feature, edge, false);
    ws.ok();
    accepted(&ws);
    // A hinge alone lets it turn.
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    ws.set_field("f_ana_force_z", FieldValue::Number(-FORCE));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert!(!matches!(ws.analysis_status(), Some(Status::UpToDate)));
    ws.cancel();

    hold(&mut ws, &line(LENGTH), [false, false, true]);
    let v = solve(&mut ws);
    for r in &v.reactions {
        assert!((r.force[2] - FORCE / 2.0).abs() < 0.01 * FORCE, "{r:?}");
    }
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let steel = crate::analysis_state::material(a, &a.studies[0], source).expect("steel");
    let inertia = 20.0 * 10f64.powi(3) / 12.0;
    let bent = 5.0 * FORCE * LENGTH.powi(3) / (384.0 * steel.young_modulus * inertia);
    let shear = steel.young_modulus / (2.0 * (1.0 + steel.poisson_ratio));
    let sheared = 1.2 * FORCE * LENGTH / (8.0 * shear * 200.0);
    let want = bent + sheared;
    println!("{} mm, by hand {want} mm", v.max_displacement);
    assert!((v.max_displacement / want - 1.0).abs() < 0.05);
}

/// Three corners hold a part whose loads are in balance; the tree and the
/// file keep them.
#[test]
fn corners_hold_a_part_in_balance() {
    let mut ws = analysis_of(Made::OneBody);
    hold(&mut ws, &[DVec3::ZERO], [true; 3]);
    hold(&mut ws, &[DVec3::X * LENGTH], [false, true, true]);
    hold(&mut ws, &[DVec3::Y * 20.0], [false, false, true]);
    for (x, force) in [(0.0, -1000.0), (LENGTH, 1000.0)] {
        assert!(ws.run("ana_force"));
        let out = DVec3::X * f64::signum(force);
        click_at(&mut ws, DVec3::new(x, 10.0, 5.0), out);
        ws.set_field("f_ana_force_x", FieldValue::Number(force));
        ws.ok();
        accepted(&ws);
    }
    let a = ws.cx.doc.analysis().unwrap();
    let held = &a.studies[0].restraints;
    assert!(held.iter().all(|r| r.supports[0].is_corner()));
    let v = solve(&mut ws);
    for r in &v.reactions {
        assert!(r.force.iter().all(|f| f.abs() < 0.01), "{r:?}");
    }
}

/// The last restraint of the current study, on an edge, is named as the reason
/// why it cannot be computed.
pub(super) fn refuses_the_edge(ws: &mut Workspace) {
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let last = a.study(id).unwrap().restraints.last();
    let name = last.unwrap().name.clone();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains(&name), "{name}: {status}");
    assert!(status.contains("edge"), "{status}");
}

/// The middle of a bar has no edges to hold: the restraint is not left out,
/// though the clamp beside it would do.
#[test]
fn a_frame_refuses_an_edge() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frame"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    let line = [DVec3::X * LENGTH, DVec3::new(LENGTH, 20.0, 0.0)];
    hold(&mut ws, &line, [false, false, true]);
    refuses_the_edge(&mut ws);
}
