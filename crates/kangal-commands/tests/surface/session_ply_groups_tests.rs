// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strips with ends that fan out, zones from a net, a section, and a layup on
//! the smooth face over another one (docs/design/composites.md).

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::Layup;
use crate::session::Session;
use crate::steps::*;

/// A flat sheet of 200 (x) by 90 (z).
fn sheet_of(s: &mut Session) -> FeatureId {
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    wall(s, "xy plane", &line, 90.0)
}

/// The dialog open on it, 0 degrees along x.
fn dialog(s: &mut Session, on: FeatureId) {
    assert!(s.run("cmp_layup"));
    s.click(on, false);
    let across = id_of(s, "yz plane");
    s.click(across, false);
}

/// Lines on the sheet through corners given in x and z.
fn lines(s: &mut Session, corners: &[(f64, f64)]) -> FeatureId {
    let points: Vec<_> = corners.iter().map(|(x, z)| v(*z, *x)).collect();
    sketch_on(s, "zx plane", &run_of_lines(&points))
}

fn field(s: &mut Session, x: [f64; 2]) -> FeatureId {
    let [a, b] = x;
    lines(s, &[(a, 0.0), (a, 90.0), (b, 90.0), (b, 0.0), (a, 0.0)])
}

fn choose(s: &mut Session, key: &str, row: usize) {
    let selected = Some(row);
    s.set_field(key, FieldValue::Table { rows: 9, selected });
}

fn layup(s: &Session, id: FeatureId) -> &Layup {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Layup(x) => x,
        other => panic!("no layup: {other:?}"),
    }
}

#[test]
fn plies_end_over_a_strip() {
    let mut s = Session::new();
    let on = sheet_of(&mut s);
    let zones = [[0.0, 100.0], [100.0, 140.0], [140.0, 200.0]];
    let around = zones.map(|x| field(&mut s, x));
    dialog(&mut s, on);
    s.set_field("f_layup_by", choice(1));
    for (n, contour) in around.into_iter().enumerate() {
        if n > 0 {
            s.press("f_layup_add");
        }
        choose(&mut s, "f_layup_zones", n);
        into_box(&mut s, "f_layup_contour");
        s.click(contour, false);
    }
    s.set_field_text("f_layup_zones[#0, #1]", "[45/-45/0/90]s");
    s.set_field_text("f_layup_zones[#2, #1]", "[45/-45]s");
    choose(&mut s, "f_layup_zones", 1);
    s.set_field("f_layup_strip", FieldValue::Bool(true));
    s.set_field("f_layup_strip_free", FieldValue::Number(25.0));
    assert_eq!(s.field_text("f_layup_note"), "");
    // The pairs of 90 and of 0 end at a quarter and at three quarters of it.
    let borders = s.sheet("f_layup_borders");
    assert_eq!(borders.rows.len(), 1);
    let at = borders.rows[0].cells[5].text.split("; ");
    let at: Vec<f64> = at.map(|t| t.parse().unwrap()).collect();
    assert_eq!(at, [10.0, 30.0]);
    let id = ok(&mut s);
    assert_eq!(layup(&s, id).zones[1].strip, Some(0.25));
    let again = round_trip(&mut s, id);
    assert_eq!(layup(&again, id), layup(&s, id));
}

#[test]
fn cells_of_a_net_become_zones() {
    let mut s = Session::new();
    let on = sheet_of(&mut s);
    let rib = lines(&mut s, &[(120.0, 0.0), (120.0, 90.0)]);
    let spar = lines(&mut s, &[(0.0, 30.0), (200.0, 30.0)]);
    dialog(&mut s, on);
    s.set_field("f_layup_by", choice(1));
    s.set_field_text("f_layup_zones[#0, #1]", "[0/90]");
    into_box(&mut s, "f_layup_net_first");
    s.click(rib, false);
    into_box(&mut s, "f_layup_net_second");
    s.click(spar, false);
    s.press("f_layup_cells");
    assert_eq!(s.field_text("f_layup_note"), "");
    let sheet = s.sheet("f_layup_zones");
    let names: Vec<&str> = sheet
        .rows
        .iter()
        .map(|r| r.cells[0].text.as_str())
        .collect();
    assert_eq!(names, ["Cell 1.1", "Cell 1.2", "Cell 2.1", "Cell 2.2"]);
    // One cell gets a ply more; the common ones stay two plies.
    s.set_field_text("f_layup_zones[#0, #1]", "[0/45/90]");
    let id = ok(&mut s);
    round_trip(&mut s, id);
    assert!(s.run("cmp_thickness"));
    let rows = s.list_rows("f_cmp_map");
    assert_eq!(rows.len(), 2);
    let area = |n: usize| {
        let text = rows[n].text.clone().expect("words");
        text.split('\t').nth(3).unwrap().parse::<f64>().unwrap()
    };
    assert!((area(0) - 120.0 * 30.0).abs() < 0.1);
    assert!((area(1) - (18_000.0 - 3600.0)).abs() < 0.1);
}

#[test]
fn a_section_along_a_line() {
    let mut s = Session::new();
    let on = sheet_of(&mut s);
    let line = lines(&mut s, &[(0.0, 45.0), (200.0, 45.0)]);
    dialog(&mut s, on);
    s.set_field_text("f_layup_laminate", "[0/90/0]");
    ok(&mut s);
    assert!(s.run("cmp_core_sample"));
    into_box(&mut s, "f_cmp_section_curve");
    s.click(line, false);
    assert_eq!(s.field_text("f_cmp_note"), "");
    let chart = s.chart("f_cmp_section");
    assert_eq!(chart.series.len(), 3);
    let high = chart.series[2]
        .points
        .iter()
        .map(|p| p[1])
        .fold(0.0, f64::max);
    // Three plies of 0.125.
    assert!((high - 0.375).abs() < 1e-9, "{high}");
}

/// The second layup begins where the first one ends.
#[test]
fn a_second_layup_lies_on_the_first_one() {
    let mut s = Session::new();
    let on = sheet_of(&mut s);
    dialog(&mut s, on);
    s.set_field_text("f_layup_laminate", "[0/90/90/0]");
    let first = ok(&mut s);
    assert!(s.run("gsd_variable_offset"));
    s.click(on, false);
    into_box(&mut s, "f_offset_over");
    s.click(first, false);
    s.set_field("f_offset_distance", FieldValue::Length(0.0));
    let top = ok(&mut s);
    // Four plies of 0.125 on a flat sheet: a flat face 0.5 above it.
    let off = |s: &Session, id: FeatureId| {
        let all = sheet(s, id).vertices.iter().map(|p| p.y.abs());
        all.fold(0.0, f64::max)
    };
    assert!((off(&s, top) - 0.5).abs() < 1e-6);
    round_trip(&mut s, top);
    dialog(&mut s, top);
    s.set_field_text("f_layup_laminate", "[45/-45]");
    let second = ok(&mut s);
    round_trip(&mut s, second);
    // It follows the first one.
    s.activate(first);
    s.set_field_text("f_layup_laminate", "[0/90]");
    ok(&mut s);
    assert!((off(&s, top) - 0.25).abs() < 1e-6);
}
