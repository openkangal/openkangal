// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform by a bulge (docs/design/ducts-and-edits.md, "A bulge").

use crate::command::FieldValue;
use crate::session::Session;
use crate::shaping::DeformKind;
use crate::sketch::SketchEntity;
use crate::steps::*;

/// A square of 100 by 100, bulged by 5: 5 in the middle, over a volume of
/// `5 (100 · 64/140)²`.
#[test]
fn a_panel_bulges_and_keeps_its_border() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(100.0, 0.0)]);
    // It lies in z = 0.
    let plate = wall(&mut s, "yz plane", &line, 100.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(DeformKind::Bulge.index()));
    s.click(plate, false);
    s.set_field("f_deform_distance", FieldValue::Length(5.0));
    assert!(s.dialog_row("f_deform_bulge_border").is_none(), "whole");
    assert!(s.dialog_row("f_deform_bulge_off").is_none(), "exact");
    let made = ok(&mut s);
    // Which side is off the face the way of the extrusion decides.
    let surface = &sheet(&s, made).faces[0].surface;
    let off = [5.0, -5.0].map(|z| {
        let top = p3(50.0, 50.0, z);
        surface.eval(surface.project(top)).distance(top)
    });
    assert!(off[0].min(off[1]) < 1e-6, "{off:?}");
    let mesh = kangal_kernel::tess::tessellate(sheet(&s, made));
    let volume: f64 = (mesh.tris.iter())
        .map(|t| {
            let across = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).z.abs() / 2.0;
            across * t.p.iter().map(|p| p.z.abs()).sum::<f64>() / 3.0
        })
        .sum();
    assert!((volume / 10_448.98 - 1.0).abs() < 0.05, "{volume}");
    // The edges are the straight ones they were.
    let edges = &sheet(&s, made).edges;
    let long: f64 = (edges.iter())
        .map(|e| kangal_kernel::wireframe::length(&e.curve, e.t0, e.t1))
        .sum();
    near(long, 400.0);
    round_trip(&mut s, made);

    // Round the whole way: no border to keep.
    let ring = [SketchEntity::Circle {
        center: v(300.0, 0.0),
        radius: 20.0,
    }];
    let tube = wall(&mut s, "xy plane", &ring, 40.0);
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(DeformKind::Bulge.index()));
    s.click(tube, false);
    refused(&mut s, "err_deform_bulge_round");
}
