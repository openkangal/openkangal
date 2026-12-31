// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lattice from Result in the window (docs/design/geometry-from-results.md):
//! an arm that is bent gets thick walls at its clamp.

use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::pad;
use crate::doc::FeatureKind;
use crate::implicit::{Grade, GridKind, ImplicitBody};
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 60.0;
const HIGH: f64 = 20.0;
const THICK: f64 = 20.0;

fn side(s: &mut Session) {
    assert!(s.run("profile"));
    let corners = [(0.0, 0.0), (LONG, 0.0), (LONG, HIGH), (0.0, HIGH)];
    for (x, y) in corners.into_iter().chain([corners[0]]) {
        s.point(DVec2::new(x, y), 0.01);
    }
}

/// The arm, clamped at `x = 0` and pressed from above near its end.
fn arm() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, side, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(0.0, 0.5 * HIGH, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(0.5 * LONG, HIGH, 0.5 * THICK), DVec3::Y);
    ws.set_field("f_ana_pressure", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    ws
}

/// The fills the analysed part has.
fn fills(ws: &Workspace) -> Vec<ImplicitBody> {
    let part = ws.cx.analysis.source.as_ref().unwrap().link.id.clone();
    let all = ws.documents().into_iter();
    let mut docs = all.filter_map(|d| ws.document(d.id)).map(|s| &s.cx.doc);
    let own = docs.find(|d| d.meta.id == part).unwrap();
    let of = |f: &crate::doc::Feature| match &f.kind {
        FeatureKind::Implicit(b) => Some(b.clone()),
        _ => None,
    };
    own.state.features.iter().filter_map(of).collect()
}

#[test]
fn walls_follow_the_stress_into_the_part() {
    let mut ws = arm();
    // There is nothing to follow yet.
    ws.run("ana_lattice_from_result");
    assert_eq!(ws.active_id(), None);
    assert_eq!(ws.notice, Some("err_ana_no_result"));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }

    assert!(ws.run("ana_lattice_from_result"));
    assert_eq!(ws.error, None);
    // Walls that leave no pattern are refused.
    ws.set_field("f_ana_sizes_high", FieldValue::Length(9.0));
    ws.ok();
    assert!(ws.active_id().is_some());
    ws.set_field("f_ana_sizes_low", FieldValue::Length(0.5));
    ws.set_field("f_ana_sizes_high", FieldValue::Length(2.0));
    assert!(ws.field_text("f_ana_sizes_filled").contains('%'));
    ws.ok();
    ws.take_file_request();
    assert_eq!(ws.error, None);

    let all = fills(&ws);
    assert_eq!(all.len(), 1);
    let own = &all[0];
    assert_eq!(own.grading.thickness, Grade::Stored);
    assert_eq!(own.grids[0].kind, GridKind::Field);
    assert_eq!(
        (own.param("Wall"), own.param("WallMost")),
        (Some(0.5), Some(2.0))
    );
    assert!(own.origin.is_some());

    // Thick at the clamp, thin at the free end.
    let sizes =
        crate::implicit::voxel::Dense::<f32>::from_bytes(own.grids[0].data.as_slice()).unwrap();
    let frame = *sizes.frame();
    let mean = |from: f64, to: f64| {
        let all = (0..frame.len()).filter(|e| {
            let p = frame.centre(frame.cube(*e));
            (from..to).contains(&p.x)
        });
        let own: Vec<f64> = all.map(|e| f64::from(sizes.values()[e])).collect();
        own.iter().sum::<f64>() / own.len() as f64
    };
    let (clamp, free) = (mean(2.0, 10.0), mean(50.0, 58.0));
    assert!(clamp > free + 0.4, "{clamp} and {free}");

    assert!(ws.run("undo"));
    assert!(fills(&ws).is_empty());
}
