// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Path study and Lighting study in the window (docs/design/optics.md): a
//! lens made with Lens Row and looked at, and a block that shines.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Face;
use kangal_kernel::surface::Surface;

fn solved(ws: &mut Workspace) -> FormValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// Clicks the round face of the lens whose top is the origin: light comes in there.
fn click_front(ws: &mut Workspace) {
    let is_front = |f: &Face| match &f.surface {
        Surface::Sphere(s) => (s.frame.origin.length() - s.radius).abs() < 1e-6,
        _ => false,
    };
    let shapes = ws.cx.build.shapes.iter();
    let mut found = shapes.filter_map(|b| {
        let face = b.solid.faces.iter().position(is_front)?;
        Some((b.feature, face))
    });
    let (body, face) = found.next().expect("the lens begins at the origin");
    ws.click_sub(body, SubRef::Face(face), false);
}

/// The lens of 100 mm that Lens Row starts with, drawn, is a lens of 100 mm
/// again when light goes through its solid; its glass comes from its
/// material.
#[test]
fn a_lens_row_keeps_its_focal_length_as_a_solid() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("lens"));
    let Some(FieldValue::Length(wanted)) = ws
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_lens_focal")
        .map(|f| f.value)
    else {
        panic!("no focal length");
    };
    assert!((wanted - 100.0).abs() < 0.5, "{wanted}");
    ws.ok();
    accepted(&ws);
    analyse(&mut ws);
    assert!(ws.disabled_reason("ana_light_in").is_some());
    assert!(begin_study(&mut ws, "ana_case_light_path"));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("ana_light_in"));
    click_front(&mut ws);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let focal = v.numbers["focal_length"][0];
    assert!((focal / wanted - 1.0).abs() < 1e-6, "{focal} {wanted}");
    assert_eq!(v.tables["surfaces"].len(), 2);
    assert!(v.numbers["worst_spot"][0] > 0.0);

    assert!(ws.run("ana_results"));
    assert!(!ws.field_text("ana_light_focal").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// A lens in a tube that goes on 36 mm behind it: seen from the side the tube
/// stands in the way, and the results name it.
#[test]
fn a_tube_about_the_lens_takes_light_from_the_edge() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let ring = |s: &mut crate::session::Session| {
        circle(DVec2::ZERO, 15.0)(s);
        circle(DVec2::ZERO, 13.0)(s);
    };
    pad(&mut ws, false, ring, 40.0);
    assert!(ws.run("lens"));
    ws.ok();
    accepted(&ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_light_path"));
    ws.set_field("f_ana_light_laser", FieldValue::Bool(true));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_in"));
    click_front(&mut ws);
    ws.set_field("f_ana_light_field", FieldValue::Angle(0.3));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let one = |id: &str| v.numbers[id][0];
    // On the axis the light gets narrower: nothing is in its way.
    assert!(one("passes") > 85.0, "{}", one("passes"));
    // Without the tube more than cos⁴ of 0.3, 83 %, less what the rims take.
    assert!(one("edge_light") < 75.0, "{}", one("edge_light"));
    let by_tube = v.tables["stopped"].iter().any(|row| match &row[1] {
        FormCell::Text(what) => !what.contains("rim of"),
        FormCell::Number(_) => false,
    });
    assert!(by_tube, "{:?}", v.tables["stopped"]);
    assert_eq!(v.tables["field"].len(), 3);
    assert!(v.charts["curved"].len() == 2 && v.charts.contains_key("bright"));
    // The waist of the laser stands near the focus of the lens.
    assert!((one("laser_place") / one("back_focus") - 1.0).abs() < 0.05);
}

/// A block alone in the dark: all the light of its upper face goes out into
/// the open, half of it within 45 degrees of the normal (Lambert: sin² 45°).
#[test]
fn the_light_of_a_block_goes_out_into_the_open() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::splat(20.0)),
        5.0,
    );
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_lighting"));
    ws.set_field(
        "f_ana_lighting_rays",
        FieldValue::Integer {
            value: 50,
            min: 1,
            max: 1_000_000,
        },
    );
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_source"));
    click_at(&mut ws, DVec3::new(10.0, 10.0, 5.0), DVec3::Z);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let one = |id: &str| v.numbers[id][0];
    assert!((one("sent") - 100.0).abs() < 1e-6);
    assert!((one("leaves") - 100.0).abs() < 1e-6, "{}", one("leaves"));
    // I = flux / pi on the axis.
    let peak = one("peak_intensity");
    assert!(
        (peak / (100.0 / std::f64::consts::PI) - 1.0).abs() < 0.15,
        "{peak}"
    );
}

/// A lamp by its file over a floor, a plane to measure on and an eye.
#[test]
fn a_room_with_a_measured_lamp_and_an_eye() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::splat(2000.0)),
        5.0,
    );
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_lighting"));
    ws.set_field(
        "f_ana_lighting_rays",
        FieldValue::Integer {
            value: 200,
            min: 1,
            max: 1_000_000,
        },
    );
    ws.ok();
    accepted(&ws);
    let floor = DVec3::new(1000.0, 1000.0, 5.0);
    let choice = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    assert!(ws.run("ana_light_source"));
    click_at(&mut ws, floor, DVec3::Z);
    ws.set_field("f_ana_light_pattern", choice(4));
    let file = "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 1 2 0 0 0\n1 1 9\n\
                0 45 90\n0\n100 100 100\n";
    ws.set_field_text("f_ana_lamp_rows", file);
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    // A plane under which the lamp shines gets nothing: its light goes up.
    assert!(ws.run("ana_light_plane"));
    click_at(&mut ws, floor, DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_eye"));
    click_at(&mut ws, floor, DVec3::Z);
    ws.set_field("f_ana_eye_z", FieldValue::Length(3000.0));
    ws.set_field("f_ana_eye_x", FieldValue::Length(1000.0));
    ws.set_field("f_ana_eye_y", FieldValue::Length(1000.0));
    ws.set_field("f_ana_eye_up", choice(2));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let sent = 200.0 * std::f64::consts::PI;
    assert!((v.numbers["sent"][0] - sent).abs() < 1e-6);
    assert_eq!(v.numbers["plane_mean"][0], 0.0);
    // The face sends 100 cd towards the eye 2.995 m away, a little less of
    // its rims: I/d² and more than half of it.
    let crate::analysis::FormCell::Number(lux) = v.tables["eyes"][0][1] else {
        panic!("the eye gets light");
    };
    assert!(lux > 5.0 && lux < 100.0 / 2.995f64.powi(2), "{lux}");
    let picture = v.file.as_ref().unwrap();
    assert!(picture.extension == "svg" && picture.text.contains("data:image/png"));
}

/// A sun under the ground is refused with how far; over it the pane gets the
/// lx typed by the cosine.
#[test]
fn daylight_needs_a_sun_over_the_ground() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::splat(1000.0)),
        5.0,
    );
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_lighting"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_light_sky"));
    click_at(&mut ws, DVec3::new(500.0, 500.0, 5.0), DVec3::Z);
    assert!(!ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_ana_sky_hour"));
    ws.set_field("f_ana_sky_sun", FieldValue::Number(50_000.0));
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_ana_sky_hour"));
    ws.ok();
    accepted(&ws);
    // Day 80 at 45 degrees north: the sun at noon about 45 degrees high, so
    // about 10 000 + 50 000 sin 45 lx on 1 m².
    let v = solved(&mut ws);
    let sent = v.numbers["sent"][0];
    assert!((sent / 45_355.0 - 1.0).abs() < 0.02, "{sent}");
}
