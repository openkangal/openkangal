// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with what bodies are made of beside their material: bars inside, a coat,
//! the plies of a Layup (docs/design/directions.md, "Bars inside";
//! docs/design/composites.md, "Layers in a solid").

use crate::analysis::Analysis;
use crate::analysis_state::{missing, Missing};
use crate::bars::{analyse, analysis_of, clamp, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::plies_in_study_tests::{strip, FORCE, LONG, WIDE};
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn notes(ws: &Workspace) -> Vec<String> {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    study.solution.as_ref().unwrap().notes.clone()
}

/// The bar of steel under 1000 N along it.
fn pulled() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    number(&mut ws, "f_ana_force_x", 1000.0);
    ws.ok();
    accepted(&ws);
    ws
}

/// 200 mm² of steel and a bar of 4 mm that is about five times as stiff share the
/// force by their stiffness.
#[test]
fn a_bar_inside_carries_its_part() {
    let mut ws = pulled();
    let plain = solve(&mut ws).max_displacement;
    assert!(ws.run("ana_bars_inside"));
    ws.set_field_text("f_ana_bars_points", "0.5 10 5; 119.5 10 5");
    ws.set_field("f_ana_bars_diameter", FieldValue::Length(4.0));
    number(&mut ws, "f_ana_bars_young", 1e6);
    number(&mut ws, "f_ana_bars_strength", 100.0);
    ws.ok();
    accepted(&ws);
    let stiff = solve(&mut ws);
    let steel = 1000.0 * LENGTH / (200.0 * plain);
    let area = std::f64::consts::PI * 4.0;
    let shared = 200.0 * steel / (200.0 * steel + area * (1e6 - steel));
    let found = stiff.max_displacement / plain;
    assert!((found / shared - 1.0).abs() < 0.06, "{found} for {shared}");
    // The bar takes about 19 MPa of its 100.
    let safety = stiff.safety.unwrap();
    assert!((3.5..7.0).contains(&safety), "{safety}");
    let told = notes(&ws);
    assert!(told.iter().any(|n| n.contains("carries up to")), "{told:?}");
}

#[test]
fn a_bar_that_leaves_the_body_is_refused_by_name() {
    let mut ws = pulled();
    assert!(ws.run("ana_bars_inside"));
    ws.set_field_text("f_ana_bars_points", "10 10 5; 140 10 5");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.solution.is_none());
}

/// A coat of 0.5 mm on the face at `z`, with the 200 GPa it starts with.
fn coat(ws: &mut Workspace, z: f64) {
    assert!(ws.run("ana_face_coat"));
    click_at(
        ws,
        DVec3::new(0.5 * LENGTH, 10.0, z),
        DVec3::Z * (z - 5.0).signum(),
    );
    ws.set_field("f_ana_coat_thickness", FieldValue::Length(0.5));
    ws.ok();
    accepted(ws);
}

/// A coat on one face takes its part of the pull beside the middle: the bar gets
/// shorter than without it, but bends to the other side, which moves its end more.
/// With the same coat on the other face it stays straight.
#[test]
fn a_coat_stiffens_the_face_it_lies_on() {
    let mut ws = pulled();
    let plain = solve(&mut ws).max_displacement;
    let steel = 1000.0 * LENGTH / (200.0 * plain);
    // By beam theory about the middle of the bar: 20 by 0.5 of coat, 5 mm off.
    let (own, layer) = (200.0 * steel, 200_000.0 * 10.0);
    let bending = steel * 20.0 * 1000.0 / 12.0;
    let (along, both, round) = (own + layer, layer * 5.0, bending + layer * 25.0);
    let shared = along * round - both * both;
    let (stretch, curve) = (1000.0 * round / shared, 1000.0 * both / shared);
    // The uncoated side is stretched the most.
    let longer = (stretch + 5.0 * curve) * LENGTH;
    let expected = longer.hypot(0.5 * curve * LENGTH * LENGTH);
    coat(&mut ws, 10.0);
    let bent = solve(&mut ws).max_displacement;
    assert!(
        (bent / expected - 1.0).abs() < 0.02,
        "{bent} for {expected}"
    );
    coat(&mut ws, 0.0);
    let straight = solve(&mut ws).max_displacement;
    let expected = plain * own / (own + 2.0 * layer);
    assert!(
        (straight / expected - 1.0).abs() < 0.01,
        "{straight} for {expected}"
    );
}

/// Sixteen plies along the force: the solid stretches as a bar of the ply does, not
/// as the steel its body has.
#[test]
fn a_solid_takes_the_plies_of_its_layup() {
    let (mut ws, middle) = strip(&[]);
    steel(&mut ws);
    analyse(&mut ws);
    let end = |x: f64| DVec3::new(x, middle, 0.5 * WIDE);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, end(0.0), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, end(LONG), DVec3::X);
    number(&mut ws, "f_ana_force_x", FORCE);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_plies_in_body"));
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    // 100 MPa on 181 GPa.
    let longer = 100.0 * LONG / 181_000.0;
    let moved = v.max_displacement;
    assert!((moved / longer - 1.0).abs() < 0.03, "{moved} for {longer}");
    // At the most the 1500 MPa of the ply over its 100, less at the clamp.
    let safety = v.safety.unwrap();
    assert!(safety > 5.0 && safety < 15.2, "{safety}");
    let told = notes(&ws);
    let weakest = |n: &String| n.contains("the weakest of its plies");
    assert!(told.iter().any(weakest), "{told:?}");
    // A stiffness or a stress of the whole body has no meaning beside them: said
    // before it is computed, and not when the plies are not asked for.
    let mut a = ws.cx.doc.analysis().unwrap().clone();
    let solid = ws.cx.analysis.source.as_ref().unwrap().solid(None).unwrap();
    let body = a.add_body("Strip".into(), Vec::new(), solid.feature);
    let refused = |a: &Analysis| {
        let lacks = missing(a, &a.studies[0], &ws.cx.analysis);
        lacks.contains(&Missing::PliesOwnState("Strip".into()))
    };
    assert!(!refused(&a));
    a.body_mut(body).unwrap().locked = Some([80.0, 0.0, 0.0]);
    assert!(refused(&a));
    a.studies[0].loads.retain(|l| !l.what.is_of_body());
    assert!(!refused(&a));
}
