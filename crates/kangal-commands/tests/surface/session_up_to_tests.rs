// SPDX-License-Identifier: AGPL-3.0-or-later
//! Extrude and Extrapolate up to a surface (docs/design/surface-options.md
//! §14): walls under a vault, against the closed form of their area.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;

/// Half a tube of radius `r` about z, from z = -20 to 20, over y > 0.
fn vault(s: &mut Session, r: f64) -> FeatureId {
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(r, 0.0),
        end: v(-r, 0.0),
    };
    let sketch = sketch_on(s, "xy plane", &[arc]);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    ok(s)
}

/// The area over the x axis from -30 to 30 under a circle of radius `r`.
fn under(r: f64) -> f64 {
    let x = 30.0f64;
    x * (r * r - x * x).sqrt() + r * r * (x / r).asin()
}

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

/// The line from x = -30 to 30 on the zx plane, square to it goes y.
fn foot(s: &mut Session) -> FeatureId {
    sketch_on(s, "zx plane", &run_of_lines(&[v(0.0, -30.0), v(0.0, 30.0)]))
}

#[test]
fn a_wall_is_extruded_up_to_a_vault_and_follows_it() {
    let mut s = Session::new();
    let roof = vault(&mut s, 50.0);
    let foot = foot(&mut s);
    s.click(foot, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1_type", choice(1));
    // An empty box waits.
    refused(&mut s, "err_gsd_missing");
    // A curved face stands for the whole vault.
    click_face(&mut s, roof, p3(0.0, 50.0, 0.0));
    let wall = ok(&mut s);
    near(area(&s, wall), under(50.0));
    let mut opened = round_trip(&mut s, wall);

    // A lower limit too: a plane 0 to the other side is the profile itself.
    opened.activate(wall);
    opened.set_field("f_gsd_limit2_type", choice(1));
    opened.click(id_of(&opened, "zx plane"), false);
    opened.ok();
    assert!(opened.error.is_some());
    opened.set_field("f_gsd_limit2_type", choice(0));
    opened.set_field("f_gsd_limit2", FieldValue::Length(5.0));
    opened.error = None;
    opened.ok();
    assert_eq!(opened.error, None);
    near(area(&opened, wall), under(50.0) + 60.0 * 5.0);
}

#[test]
fn a_wall_wider_than_the_vault_is_refused_by_name() {
    let mut s = Session::new();
    let roof = vault(&mut s, 25.0);
    let foot = foot(&mut s);
    s.click(foot, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1_type", choice(1));
    s.click(roof, false);
    s.ok();
    assert_eq!(s.error, Some("err_extrapolate_not_through"));
}

#[test]
fn a_wall_is_extrapolated_up_to_a_vault() {
    let mut s = Session::new();
    let roof = vault(&mut s, 50.0);
    let foot = foot(&mut s);
    s.click(foot, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let wall = ok(&mut s);
    assert!(s.run("gsd_extrapolate"));
    click_edge(&mut s, wall, p3(0.0, 20.0, 0.0));
    s.set_field("f_extrapolate_limit", choice(1));
    into_box(&mut s, "f_extrapolate_up_to");
    click_face(&mut s, roof, p3(0.0, 50.0, 0.0));
    let longer = ok(&mut s);
    near(area(&s, longer), under(50.0));
}

/// A line at 20 from the z axis, 10 high, turned up to the plane x = 0: a
/// quarter of a tube. Then up to a slanted wall over y = x: an eighth.
#[test]
fn a_band_is_turned_up_to_a_plane_and_a_wall() {
    let mut s = Session::new();
    let diagonal = run_of_lines(&[v(0.0, 0.0), v(40.0, 40.0)]);
    let slanted = wall(&mut s, "xy plane", &diagonal, 30.0);
    let a = point_at(&mut s, p3(20.0, 0.0, 5.0));
    let b = point_at(&mut s, p3(20.0, 0.0, 15.0));
    assert!(s.run("gsd_polyline"));
    s.click(a, false);
    s.click(b, false);
    let line = ok(&mut s);
    assert!(s.run("gsd_revolve"));
    s.click(line, false);
    into_box(&mut s, "f_revolve_axis");
    let z = crate::reference::FrameRef::origin(crate::reference::FramePart::Z);
    s.click_frame(z, false);
    s.set_field("f_gsd_angle1_type", choice(1));
    refused(&mut s, "err_gsd_missing");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    let band = ok(&mut s);
    let turn = |s: &Session| area(s, band) / 200.0;
    println!("turned by {}", turn(&s));
    near(turn(&s), std::f64::consts::FRAC_PI_2);
    round_trip(&mut s, band);
    s.activate(band);
    into_box(&mut s, "f_gsd_angle1_up_to");
    s.click(slanted, false);
    s.ok();
    assert_eq!(s.error, None);
    near(turn(&s), std::f64::consts::FRAC_PI_4);
}
