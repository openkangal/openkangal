// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a sweep and a loft do with their paths and ends: smoothed, cut at
//! limits, pulled, started at a point (docs/design/gsd-depth.md §1, §3).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;

fn circle(r: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: r,
    }
}

/// The least and the greatest x of a result.
fn reach(s: &Session, f: FeatureId) -> [f64; 2] {
    let x = sheet(s, f).vertices.iter().map(|p| p.x);
    x.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
        [a.min(x), b.max(x)]
    })
}

#[test]
fn a_sweep_rounds_the_corner_of_its_guide() {
    let mut s = Session::new();
    let profile = sketch_on(&mut s, "yz plane", &[circle(2.0)]);
    let run = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0), v(80.0, 10.0)]);
    let guide = sketch_on(&mut s, "xy plane", &run);
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(guide, false);
    refused(&mut s, "err_gsd_sweep_guide_corner");
    s.set_field("f_gsd_path_smooth", FieldValue::Length(0.2));
    let sweep = ok(&mut s);
    let whole = reach(&s, sweep);
    println!("the whole sweep runs in x over {whole:?}");
    assert!(whole[0] < 0.01 && whole[1] > 79.0);
    let opened = round_trip(&mut s, sweep);
    assert_eq!(reach(&opened, sweep), whole);
}

#[test]
fn a_sweep_is_cut_between_two_points() {
    let mut s = Session::new();
    let ends = [10.0, 60.0].map(|x| point_at(&mut s, p3(x, 0.0, 0.0)));
    let profile = sketch_on(&mut s, "yz plane", &[circle(2.0)]);
    let guide = sketch_on(
        &mut s,
        "xy plane",
        &run_of_lines(&[v(0.0, 0.0), v(80.0, 0.0)]),
    );
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(guide, false);
    into_box(&mut s, "f_gsd_sweep_limit1");
    s.click(ends[0], false);
    into_box(&mut s, "f_gsd_sweep_limit2");
    s.click(ends[1], false);
    let sweep = ok(&mut s);
    let [a, b] = reach(&s, sweep);
    near(a, 10.0);
    near(b, 60.0);
    round_trip(&mut s, sweep);
}

#[test]
fn a_loft_is_pulled_at_its_end_and_starts_where_it_is_told() {
    let mut s = Session::new();
    let low = wall(&mut s, "xy plane", &[circle(20.0)], 20.0);
    let high = wall(&mut s, "xy plane", &[circle(30.0)], 50.0);
    let r = 20.0 * std::f64::consts::FRAC_1_SQRT_2;
    let from = point_at(&mut s, p3(r, r, 20.0));
    assert!(s.run("gsd_multi_sections"));
    click_edge(&mut s, low, p3(20.0, 0.0, 20.0));
    click_edge(&mut s, high, p3(30.0, 0.0, 50.0));
    into_box(&mut s, "f_gsd_ms_start_tangent");
    s.click(low, false);
    s.set_field("f_gsd_ms_section", whole_number(1));
    into_box(&mut s, "f_gsd_ms_closing_point");
    s.click(from, false);
    s.set_field("f_gsd_ms_start_tension", FieldValue::Number(5.0));
    refused(&mut s, "err_gsd_tension");
    s.set_field("f_gsd_ms_start_tension", FieldValue::Number(2.0));
    let loft = ok(&mut s);
    let solid = sheet(&s, loft);
    let corner = p3(r, r, 20.0);
    let off = solid.vertices.iter().map(|p| p.distance(corner));
    let off = off.fold(f64::INFINITY, f64::min);
    println!("a corner of the loft lies {off:.2e} from the closing point");
    assert!(off < 1e-5);
    round_trip(&mut s, loft);
}
