// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Filling study in the window (docs/design/moulding.md): a plate of
//! polystyrene filled from the middle of its upper face.

use crate::analysis::{FormCell, FormValues, Values, Weight};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::fatigue_tests::edit;
use crate::material::{apply, builtin, Target};
use crate::rotor_tests::solution_of;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 60.0;
const WIDE: f64 = 40.0;
const THICK: f64 = 2.0;

fn plate(material: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let outline = rectangle(DVec2::ZERO, DVec2::new(LONG, WIDE));
    pad(&mut ws, false, outline, THICK);
    meshed(ws, material)
}

/// All of `material`, an analysis of it and a mesh of 3 mm.
fn meshed(mut ws: Workspace, material: &str) -> Workspace {
    let own = builtin(material).unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(3.0));
    ws.ok();
    accepted(&ws);
    ws
}

fn gate(ws: &mut Workspace) {
    assert!(ws.run("ana_mould_gate"));
    click_at(ws, DVec3::new(0.3 * LONG, 0.3 * WIDE, THICK), DVec3::Z);
    ws.ok();
    accepted(ws);
}

fn values(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_plate_fills_from_its_middle_or_stays_short() {
    let mut ws = plate("PS");
    assert!(ws.disabled_reason("ana_mould_gate").is_some());
    assert!(begin_study(&mut ws, "ana_case_moulding"));
    ws.set_field("f_ana_mould_time", FieldValue::Number(0.8));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    gate(&mut ws);
    let v = values(&mut ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("full") - 1.0).abs() < 1e-6);
    let volume = LONG * WIDE * THICK;
    assert!((one("volume") / volume - 1.0).abs() < 1e-6);
    for id in ["thinnest", "thickest"] {
        assert!((one(id) - THICK).abs() < 0.05, "{id}: {}", one(id));
    }
    // Held pressure at the end takes a little longer than the steady flow.
    assert!((0.79..1.2).contains(&one("time")), "{}", one("time"));
    let pressure = one("pressure");
    assert!((3.0..150.0).contains(&pressure), "{pressure}");
    // N: at the gate it is highest, so the mean is well below.
    let force = one("force");
    let most = pressure * LONG * WIDE;
    assert!(
        force > 0.1 * most && force < 0.8 * most,
        "{force} of {most}"
    );
    // The last places are the corners, at the rim.
    assert_eq!(one("caught"), 0.0);
    let FormCell::Number(x) = v.tables["air"][0][1] else {
        panic!("{:?}", v.tables["air"]);
    };
    assert!(x < 0.1 * LONG || x > 0.9 * LONG, "{x}");
    assert_eq!(v.tables["states"].len(), 8);
    assert_eq!(v.step, 7);

    // Packed and cooled as the usual settings say. A plate that is the same
    // everywhere shrinks and hardly bends.
    for id in ["firm", "mass", "smaller", "warp", "sink"] {
        assert!(v.numbers.contains_key(id), "{id}: {:?}", v.said);
    }
    assert!(one("firm") > one("time"));
    // kg: polystyrene has about 1.05 g/cm³.
    let mass = 1.05e-6 * volume;
    assert!((one("mass") / mass - 1.0).abs() < 0.06, "{}", one("mass"));
    let smaller = one("smaller");
    assert!((0.0..0.02).contains(&smaller), "{smaller}");
    assert!(one("warp") < 0.01 * LONG, "{}", one("warp"));

    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Mould Filling.1");
    }
    assert!(ws.preview.is_some());
    ws.cancel();

    // A machine that is too weak.
    edit(&mut ws);
    ws.set_field("f_ana_mould_most", FieldValue::Number(0.2 * pressure));
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    let full = v.numbers["full"][0];
    assert!(full > 0.02 && full < 0.99, "{full}");
    assert!(v.numbers["pressure"][0] <= 0.2 * pressure * 1.001);
    assert!(v.said.iter().any(|s| s.weight == Weight::Critical));
    // What is not full is not packed.
    assert!(!v.numbers.contains_key("firm"));
}

#[test]
fn a_material_without_a_melt_is_asked_for() {
    let mut ws = plate("Steel S355");
    assert!(begin_study(&mut ws, "ana_case_moulding"));
    ws.ok();
    accepted(&ws);
    gate(&mut ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
}

/// A plate that is the same everywhere is best filled from its middle.
#[test]
fn the_search_finds_the_middle_of_a_plate() {
    let mut ws = plate("PS");
    assert!(begin_study(&mut ws, "ana_case_gate_search"));
    ws.set_field("f_ana_gate_tries", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_gate_faces"));
    click_at(&mut ws, DVec3::new(0.3 * LONG, 0.3 * WIDE, THICK), DVec3::Z);
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("x") - 0.5 * LONG).abs() < 0.2 * LONG, "{}", one("x"));
    assert!((one("y") - 0.5 * WIDE).abs() < 0.3 * WIDE, "{}", one("y"));
    // On the face that was picked.
    assert!((one("z") - THICK).abs() < 1e-6, "{}", one("z"));
    assert!((1..=2).contains(&v.tables["places"].len()));
}

/// A bar of 30 by 6 by 4 leads the melt to the edge of the plate.
#[test]
fn a_runner_fills_the_plate_beside_it() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let outline = rectangle(DVec2::ZERO, DVec2::new(LONG, WIDE));
    pad(&mut ws, false, outline, THICK);
    ws.click_empty();
    assert!(ws.run("insert_body"));
    let outline = rectangle(DVec2::new(-30.0, 17.0), DVec2::new(0.0, 23.0));
    pad(&mut ws, false, outline, 4.0);
    let mut ws = meshed(ws, "PS");
    assert!(begin_study(&mut ws, "ana_case_moulding"));
    ws.ok();
    accepted(&ws);
    for command in ["ana_mould_gate", "ana_mould_runner"] {
        assert!(ws.run(command));
        click_at(&mut ws, DVec3::new(-30.0, 20.0, 2.0), -DVec3::X);
        ws.ok();
        accepted(&ws);
    }
    let v = values(&mut ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("full") - 1.0).abs() < 1e-6);
    assert!((one("volume") / (LONG * WIDE * THICK) - 1.0).abs() < 1e-6);
    assert!((one("runners") / (30.0 * 6.0 * 4.0) - 1.0).abs() < 1e-6);
    // Of the part alone.
    assert!(
        (one("thickest") - THICK).abs() < 0.05,
        "{}",
        one("thickest")
    );
    // Runners fall off: they are no part of the room of a mould.
    assert!(ws.run("ana_against_warp"));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_against_one_mould"));
    ws.cancel();
}

#[test]
fn a_mould_is_bent_against_the_warping_of_its_part() {
    let mut ws = plate("PS");
    let ana = ws.active_document().unwrap();
    assert!(begin_study(&mut ws, "ana_case_moulding"));
    ws.ok();
    accepted(&ws);
    gate(&mut ws);
    let warp = values(&mut ws).numbers["warp"][0];
    assert!(warp > 0.0);
    assert!(ws.run("ana_against_warp"));
    // The largest way is a number of the window, not a text.
    let rows = ws.dialog().unwrap();
    let most = rows.iter().find(|f| f.key == "f_ana_against_most");
    let Some(FieldValue::Reading { value, .. }) = most.map(|f| f.value) else {
        panic!("no largest way: {rows:?}");
    };
    assert!(
        value > 0.0 && value <= warp * (1.0 + 1e-9),
        "{value} for {warp}"
    );
    ws.ok();
    accepted(&ws);
    ws.sync_products();
    assert_eq!(ws.error, None);
    let part = ws.documents().into_iter().find(|d| d.id != ana).unwrap().id;
    assert!(ws.activate_document(part));
    let made = ws.cx.doc.state.features.iter().find_map(|f| match &f.kind {
        crate::doc::FeatureKind::Mesh(m) => Some(m.mesh.clone()),
        _ => None,
    });
    let made = made.expect("the room of the mould");
    assert!(made.is_closed());
    let far = made.vertices.iter().map(|p| {
        let inside = p.clamp(DVec3::ZERO, DVec3::new(LONG, WIDE, THICK));
        (*p - inside).length()
    });
    let far = far.fold(0.0, f64::max);
    assert!(far > 0.0 && far <= warp * (1.0 + 1e-9), "{far} for {warp}");
}
