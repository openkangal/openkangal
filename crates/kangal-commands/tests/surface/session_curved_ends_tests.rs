// SPDX-License-Identifier: AGPL-3.0-or-later
//! A multi-sections surface that leaves an end with the curvature of its
//! support (docs/design/gsd-depth.md §1).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec2;

/// Half a tube of radius `r` about z over y > 0, `h` high.
fn vault(s: &mut Session, r: f64, h: f64) -> FeatureId {
    let arc = SketchEntity::Arc {
        center: v(0.0, 0.0),
        start: v(r, 0.0),
        end: v(-r, 0.0),
    };
    wall(s, "xy plane", &[arc], h)
}

/// How far the surface `f` has left the tube of radius 20 at the height 21,
/// 1 above its first section.
fn leaves(s: &Session, f: FeatureId) -> f64 {
    let surface = &sheet(s, f).faces[0].surface;
    let d = surface.domain();
    let u = 0.5 * (d.u[0] + d.u[1]);
    let (mut a, mut b) = (d.v[0], d.v[1]);
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        if surface.eval(DVec2::new(u, m)).z < 21.0 {
            a = m;
        } else {
            b = m;
        }
    }
    let p = surface.eval(DVec2::new(u, a));
    (DVec2::new(p.x, p.y).length() - 20.0).abs()
}

#[test]
fn a_loft_leaves_a_tube_with_the_tubes_curvature() {
    let mut s = Session::new();
    let low = vault(&mut s, 20.0, 20.0);
    let high = vault(&mut s, 30.0, 50.0);
    assert!(s.run("gsd_multi_sections"));
    click_edge(&mut s, low, p3(0.0, 20.0, 20.0));
    click_edge(&mut s, high, p3(0.0, 30.0, 50.0));
    let rows = |s: &Session| {
        s.dialog()
            .expect("a dialog")
            .iter()
            .map(|f| f.key)
            .collect::<Vec<_>>()
    };
    assert!(!rows(&s).contains(&"f_gsd_ms_start_curvature"));
    into_box(&mut s, "f_gsd_ms_start_tangent");
    s.click(low, false);
    assert!(rows(&s).contains(&"f_gsd_ms_start_curvature"));
    assert!(!rows(&s).contains(&"f_gsd_ms_end_curvature"));
    let loft = ok(&mut s);
    let tangent = leaves(&s, loft);
    s.activate(loft);
    s.set_field("f_gsd_ms_start_curvature", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let curved = leaves(&s, loft);
    println!("1 mm above the seam: tangent {tangent:.5} mm, curved {curved:.5} mm");
    assert!(curved < 0.35 * tangent, "{curved} vs {tangent}");
}
