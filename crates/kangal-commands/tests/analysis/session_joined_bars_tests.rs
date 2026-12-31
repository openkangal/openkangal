// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joined bodies against what is known (docs/design/analysis-bodies.md):
//! two glued bars bend as beam theory says and vibrate as one bar does. A
//! component that moves puts the solution out of date.

use crate::analysis::ModeValue;
use crate::analysis_state::Status;
use crate::bars::{analyse, analysis_of, clamp, product, push_down, Made, LENGTH};
use crate::common::products::move_to;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

/// The deflection of the free end by beam theory with shear, mm: 20 by 10
/// in steel.
fn deflection(force: f64) -> f64 {
    let (e, nu, width, height) = (210_000.0, 0.3, 20.0, 10.0_f64);
    let shear = e / (2.0 * (1.0 + nu));
    let inertia = width * height.powi(3) / 12.0;
    let bending = force * LENGTH.powi(3) / (3.0 * e * inertia);
    bending + force * LENGTH / (5.0 / 6.0 * shear * width * height)
}

#[test]
fn a_part_of_two_bodies_bends_as_one_bar() {
    let mut ws = analysis_of(Made::TwoBodies);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.bodies.len(), 2);
    assert!(a.bodies.iter().all(|b| b.component.is_empty()));
    assert_eq!(a.connections.len(), 1);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let moved = solve(&mut ws).max_displacement;
    let want = deflection(100.0);
    assert!((moved / want - 1.0).abs() < 0.03, "{moved} for {want}");
}

/// The frequencies of the clamped bar.
fn tones(made: Made) -> Vec<ModeValue> {
    let mut ws = analysis_of(made);
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.studies[1].solution.as_ref().expect("computed");
    solution.as_frequency().unwrap().modes.clone()
}

#[test]
fn two_glued_components_vibrate_as_one_bar() {
    let (one, two) = (tones(Made::OneBody), tones(Made::TwoComponents));
    assert!(one[0].frequency > 1.0);
    for (a, b) in one.iter().zip(&two).take(4) {
        let ratio = b.frequency / a.frequency;
        assert!((ratio - 1.0).abs() < 0.01, "{ratio} at {}", a.frequency);
    }
}

#[test]
fn a_changed_load_and_a_second_study_use_the_same_meshes() {
    let mut ws = analysis_of(Made::TwoComponents);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let first = solve(&mut ws).max_displacement;
    let kept = ws.cx.analysis.body_meshes.clone();
    assert_eq!(kept.len(), 2);
    let same = |ws: &Workspace| {
        let now = &ws.cx.analysis.body_meshes;
        let is_same = |(stamp, mesh): (&String, _)| {
            now.get(stamp)
                .is_some_and(|m| std::sync::Arc::ptr_eq(m, mesh))
        };
        now.len() == kept.len() && kept.iter().all(is_same)
    };
    // A second force on top doubles what the first did.
    push_down(&mut ws, 100.0);
    let second = solve(&mut ws).max_displacement;
    assert!((second / first - 2.0).abs() < 1e-6, "{second} for {first}");
    assert!(same(&ws), "a load meshes nothing");
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    assert!(same(&ws), "nor does another study");
}

#[test]
fn a_component_moved_after_computing_puts_the_study_out_of_date() {
    let (mut ws, halves): (Workspace, _) = product();
    let assembly = ws.active_document().unwrap();
    analyse(&mut ws);
    let analysis = ws.active_document().unwrap();
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);

    ws.activate_document(assembly);
    move_to(&mut ws, halves[1], DVec3::new(LENGTH / 2.0, 2.0, 0.0));
    ws.activate_document(analysis);
    ws.sync_products();
    let changed = Status::OutOfDate { computed: true };
    assert_eq!(ws.analysis_status(), Some(changed));
    assert!(ws.run("ana_compute"));
    let said = ws.field_text("f_ana_status");
    let moved = "Out of date. Changed since it was computed: Half.2";
    assert_eq!(said, moved, "it says which one");
    ws.cancel();
    // Its faces are still known where they are now.
    solve(&mut ws);
}
