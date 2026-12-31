// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing in depth (docs/design/additive.md) in the window: strains along
//! and across the tracks, cuts in order, the oven, drawn supports, and the
//! shape to print as faces.

use crate::analysis::{FormCell, FormValues};
use crate::analysis_state::Status;
use crate::bars::{analyse_joined, analysis_of, part, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::doc::FeatureKind;
use crate::fatigue_tests::{edit, material};
use crate::results_tests::set_choice;
use crate::rings::{number, solved};
use crate::shaping::DeformKind;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

/// A Printing study of the document in cubes of 2.5 mm, without pictures.
fn printing(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_printing"));
    ws.set_field("f_ana_printing_cell", FieldValue::Length(2.5));
    ws.set_field(
        "f_ana_printing_pictures",
        FieldValue::Integer {
            value: 0,
            min: 0,
            max: 40,
        },
    );
    ws.ok();
    accepted(ws);
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn of(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

#[test]
fn a_bar_shrinks_along_its_tracks() {
    let mut ws = analysis_of(Made::OneBody);
    printing(&mut ws);
    edit(&mut ws);
    assert!(!has(&ws, "f_ana_printing_along_track"));
    set_choice(&mut ws, "f_ana_printing_given", "ana_printing_tracks");
    ws.set_field("f_ana_printing_yields", FieldValue::Bool(false));
    number(&mut ws, "f_ana_printing_along_track", 0.004);
    number(&mut ws, "f_ana_printing_across_track", 0.0);
    ws.set_field("f_ana_printing_turn", FieldValue::Angle(0.0));
    ws.ok();
    accepted(&ws);
    let along = of(&solved(&mut ws), "warp");
    edit(&mut ws);
    let quarter = std::f64::consts::FRAC_PI_2;
    ws.set_field("f_ana_printing_first_track", FieldValue::Angle(quarter));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // The bar is six times as long as it is wide.
    let across = of(&v, "warp");
    assert!(across < 0.4 * along, "{across} for {along}");
    assert!(!v.numbers.contains_key("yielded"), "it never yields");
    assert!(of(&v, "rise") >= 0.0 && !v.charts["rises"][0].1.is_empty());
}

#[test]
fn an_oven_on_the_plate_takes_the_stresses() {
    let mut ws = analysis_of(Made::OneBody);
    printing(&mut ws);
    // Steel does not say how it creeps: refused, by name.
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_printing_oven", "ana_printing_oven_held");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    material(&mut ws, "Alloy 800H");
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_printing_oven", "ana_printing_oven_none");
    set_choice(&mut ws, "f_ana_printing_cut", "ana_printing_cut_plate");
    assert!(has(&ws, "f_ana_printing_cuts"));
    ws.ok();
    accepted(&ws);
    let cold = solved(&mut ws);
    assert_eq!(cold.tables["build"].len(), 2);
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_printing_oven", "ana_printing_oven_table");
    ws.set_field_text("f_ana_course_oven", "0 20; 1 726.85; 11 726.85; 12 20");
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    let hot = solved(&mut ws);
    assert_eq!(hot.tables["build"].len(), 3, "one state more: the oven");
    // On the plate, before and after the oven. The metal holds 21.7 ksi cold and 13.0 at
    // 538 °C, which it passes on its way: a part of 0.599. The same cubes in a program apart:
    // 153.6 MPa go down to 92.1. Ten hours of creep take a quarter where nothing presses on,
    // but nothing at the hardest place. Cut off, the bar yields again in places and bends as before: its
    // way is the shrinking on the plate, which no oven takes back.
    let stress = |row: usize| match &hot.tables["build"][row][3] {
        FormCell::Number(v) => *v,
        FormCell::Text(t) => panic!("{t}"),
    };
    let left = stress(1) / stress(0);
    assert!((left - 0.600).abs() < 0.03, "{left}");
    assert!(hot.said.iter().any(|s| s.text.contains("creep rate")));
}

/// The other half of the bar only holds the first one.
#[test]
fn a_drawn_support_is_no_part() {
    let mut ws = part(2);
    analyse_joined(&mut ws, false);
    printing(&mut ws);
    let whole = of(&solved(&mut ws), "mass");
    assert!(ws.run("ana_printing_supports"));
    click_at(&mut ws, DVec3::new(120.0, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // Half of the bar is support now, and all of it is still laid down.
    let support = of(&v, "support");
    assert!((support / 12_000.0 - 1.0).abs() < 0.02, "{support}");
    assert!((of(&v, "mass") / whole - 1.0).abs() < 0.02);
}

#[test]
fn the_shape_to_print_comes_as_faces() {
    let mut ws = analysis_of(Made::OneBody);
    printing(&mut ws);
    let warp = of(&solved(&mut ws), "warp");
    let ana = ws.active_document().unwrap();
    assert!(ws.run("ana_against_warp"));
    assert!(!has(&ws, "f_ana_against_rest"));
    set_choice(&mut ws, "f_ana_against_as", "ana_against_faces");
    let reading = |key: &str| {
        ws.dialog().unwrap().iter().find_map(|f| match f.value {
            FieldValue::Reading { value, .. } if f.key == key => Some(value),
            _ => None,
        })
    };
    let rest = reading("f_ana_against_rest").expect("how far the faces are off");
    let most = reading("f_ana_against_most").expect("the farthest way");
    // The ways against the warping are as long as this.
    assert!((most / warp - 1.0).abs() < 1e-6, "{most} for {warp}");
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    let nodes = fields.skin.nodes.len();
    assert!(rest < 0.25 * warp, "{rest} for {warp}, {nodes} nodes");
    ws.ok();
    accepted(&ws);
    ws.sync_products();
    assert_eq!(ws.error, None);
    let part = ws.documents().into_iter().find(|d| d.id != ana).unwrap().id;
    assert!(ws.activate_document(part));
    let made = ws.cx.doc.state.features.last().unwrap();
    let FeatureKind::Deform(cage) = &made.kind else {
        panic!("{:?}", made.kind);
    };
    assert!(cage.kind == DeformKind::Cage && cage.skin);
    let far = cage
        .cage
        .iter()
        .flat_map(|c| c.by)
        .fold(0.0, |m: f64, v| m.max(v.abs()));
    assert!(far > 0.0 && far < 4.0 * warp, "{far} for {warp}");
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
}
