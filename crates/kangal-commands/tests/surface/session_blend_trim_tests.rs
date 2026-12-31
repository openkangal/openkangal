// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blends that trim their supports
//! (docs/design/gsd-offset-extrapolate-blend.md §6): the spout of a tank.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::PI;

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

fn hidden(s: &Session, f: FeatureId) -> bool {
    s.cx.doc.feature(f).unwrap().hidden
}

/// The wall of a tank in the plane y = 0, 60 by 60 about the y axis.
fn tank(s: &mut Session) -> FeatureId {
    let line = run_of_lines(&[v(-30.0, 0.0), v(30.0, 0.0)]);
    let sketch = sketch_on(s, "xy plane", &line);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    ok(s)
}

/// A circle about the y axis, in the zx plane.
fn circle(s: &mut Session, r: f64) -> FeatureId {
    let center = v(0.0, 0.0);
    sketch_on(s, "zx plane", &[SketchEntity::Circle { center, radius: r }])
}

/// A tube of radius 6 about the y axis, 20 long, with one end on the tank's
/// plane moved out by 15.
fn spout(s: &mut Session) -> (FeatureId, usize) {
    let foot = circle(s, 6.0);
    s.click(foot, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(35.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(-15.0));
    let tube = ok(s);
    let solid = sheet(s, tube);
    let near = (solid.free_edges().into_iter())
        .min_by(|&a, &b| {
            let y = |e: usize| solid.edges[e].eval(solid.edges[e].t0).y.abs();
            y(a).total_cmp(&y(b))
        })
        .unwrap();
    (tube, near)
}

#[test]
fn a_spout_blended_into_a_tank_takes_the_disc_out() {
    let mut s = Session::new();
    let wall = tank(&mut s);
    near(area(&s, wall), 3600.0);
    let ring = circle(&mut s, 14.0);
    let (tube, rim) = spout(&mut s);
    assert!(s.run("gsd_blend"));
    s.click(ring, false);
    s.click(wall, false);
    s.click_sub(tube, crate::naming::SubRef::Edge(rim), false);
    let blend = ok(&mut s);
    let alone = area(&s, blend);
    assert!(!hidden(&s, wall));
    // Trimmed, the wall with its hole belongs to the result.
    s.activate(blend);
    s.set_field("f_blend_trim1", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    let whole = area(&s, blend);
    let expected = alone + 3600.0 - PI * 14.0 * 14.0;
    assert!((whole - expected).abs() < 1e-2, "{whole} vs {expected}");
    assert!(hidden(&s, wall) && !hidden(&s, tube));
    let opened = saved_and_opened(&s);
    sheet(&opened, blend);
    near(area(&opened, blend), whole);
    // Off again, the wall comes back.
    s.activate(blend);
    s.set_field("f_blend_trim1", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    assert!(!hidden(&s, wall));
    near(area(&s, blend), alone);
}

#[test]
fn a_curve_that_ends_inside_its_support_is_refused_by_name() {
    let mut s = Session::new();
    let wall = tank(&mut s);
    let short = sketch_on(
        &mut s,
        "zx plane",
        &run_of_lines(&[v(0.0, -10.0), v(0.0, 10.0)]),
    );
    let up = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(-10.0, 20.0), v(10.0, 20.0)]),
    );
    assert!(s.run("gsd_blend"));
    s.click(short, false);
    s.click(wall, false);
    s.click(up, false);
    s.set_field("f_blend_trim2", FieldValue::Bool(true));
    refused(&mut s, "err_blend_trim_support");
    s.set_field("f_blend_trim2", FieldValue::Bool(false));
    s.set_field("f_blend_trim1", FieldValue::Bool(true));
    refused(&mut s, "err_blend_trim_ends");
}
