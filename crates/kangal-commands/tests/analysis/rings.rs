// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings about Z for the tests of what turns and of what stands under
//! pressure: a flat disc with a hole, or a short tube, lying on a soft bed.

use crate::analysis::{FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{circle, pad};
use crate::naming::SubRef;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Face;
use kangal_kernel::surface::Surface;

pub(super) fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// The analysis of a ring from `radii[0]` to `radii[1]` with what `more`
/// draws on it, elements of `size`.
pub(super) fn ring(
    radii: [f64; 2],
    thick: f64,
    more: impl FnOnce(&mut Session),
    size: f64,
) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let both = |s: &mut Session| {
        circle(DVec2::ZERO, radii[0])(s);
        circle(DVec2::ZERO, radii[1])(s);
    };
    pad(&mut ws, false, both, thick);
    more(&mut ws);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(size));
    ws.ok();
    accepted(&ws);
    // So soft that it only keeps the ring from flying off.
    assert!(ws.run("ana_elastic"));
    let between = 0.5 * (radii[0] + radii[1]);
    click_at(&mut ws, DVec3::X * between, -DVec3::Z);
    number(&mut ws, "f_ana_stiff_across", 0.1);
    number(&mut ws, "f_ana_stiff_along", 0.1);
    ws.ok();
    accepted(&ws);
    ws
}

/// A click on the round face of radius `r`, of whichever body.
pub(super) fn click_round(ws: &mut Workspace, r: f64) {
    let is_round =
        |f: &Face| matches!(&f.surface, Surface::Cylinder(c) if (c.radius - r).abs() < 1e-6);
    let found = ws.cx.build.shapes.iter().find_map(|shape| {
        let face = shape.solid.faces.iter().position(is_round)?;
        Some((shape.feature, face))
    });
    let (feature, face) = found.expect("a round face");
    ws.click_sub(feature, SubRef::Face(face), false);
}

/// Computes the current study, which is one of the described kinds.
pub(super) fn solved(ws: &mut Workspace) -> FormValues {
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
