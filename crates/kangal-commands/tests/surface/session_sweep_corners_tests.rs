// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces of a plain explicit sweep of a profile with corners
//! (docs/design/surfaces.md §4): one for each curve; two in older files.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;
use glam::DVec2;
use kangal_kernel::measure::{sheet_properties, solid_mass_properties};
use std::f64::consts::PI;

/// A rectangle of 6 by 4 across the start of `guide`, swept along it.
fn swept(s: &mut Session, guide: &[SketchEntity]) -> FeatureId {
    let around = [
        (-3.0, 0.0),
        (3.0, 0.0),
        (3.0, 4.0),
        (-3.0, 4.0),
        (-3.0, 0.0),
    ];
    let profile = sketch_on(s, "yz plane", &run_of_lines(&around.map(|(x, y)| v(x, y))));
    let guide = sketch_on(s, "xy plane", guide);
    assert!(s.run("gsd_sweep"));
    s.click(profile, false);
    s.click(guide, false);
    ok(s)
}

/// Straight 40, then a half turn of radius 12.
fn hook() -> Vec<SketchEntity> {
    let mut out = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    let center = v(40.0, 12.0);
    let at = |a: f64| center + 12.0 * DVec2::from_angle(a);
    out.push(SketchEntity::Arc {
        center,
        start: at(-0.5 * PI),
        end: at(0.5 * PI),
    });
    out
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-4 * b, "{a} for {b}");
}

fn by_curve(s: &Session, sweep: FeatureId) -> bool {
    match &s.cx.doc.feature(sweep).unwrap().kind {
        FeatureKind::Sweep(x) => x.by_curve,
        other => panic!("a sweep: {other:?}"),
    }
}

/// The volume of the body `sweep` closes to.
fn closed(s: &mut Session, sweep: FeatureId) -> f64 {
    assert!(s.run("pd_close_surface"));
    s.click(sweep, false);
    ok(s);
    let body = s.cx.doc.main_body().unwrap();
    let shape = s.cx.build.body(body).expect("a body");
    solid_mass_properties(&shape.solid).unwrap().volume
}

/// The middle of the rectangle runs along the guide, so the body is 24 times as
/// large as the guide is long.
#[test]
fn a_rectangle_has_four_faces_along_a_line_and_a_curve() {
    let line = run_of_lines(&[v(0.0, 0.0), v(80.0, 0.0)]);
    for (guide, long) in [(line, 80.0), (hook(), 40.0 + 12.0 * PI)] {
        // Four along every curve of the guide.
        let faces = 4 * guide.len();
        let mut s = Session::new();
        let sweep = swept(&mut s, &guide);
        assert_eq!(sheet(&s, sweep).faces.len(), faces);
        close(
            sheet_properties(sheet(&s, sweep)).unwrap().area,
            20.0 * long,
        );
        round_trip(&mut s, sweep);
        close(closed(&mut s, sweep), 24.0 * long);
    }
}

/// `file` as it was written before a sweep said how it is cut.
fn before(file: &str) -> String {
    fn strip(x: &mut serde_json::Value, found: &mut usize) {
        match x {
            serde_json::Value::Object(o) => {
                *found += usize::from(o.remove("by_curve").is_some());
                o.values_mut().for_each(|x| strip(x, found));
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| strip(x, found)),
            _ => {}
        }
    }
    let mut file = serde_json::from_str(file).unwrap();
    let mut found = 0;
    strip(&mut file, &mut found);
    assert_eq!(found, 1, "the sweep says it");
    file.to_string()
}

#[test]
fn a_sweep_of_an_older_file_keeps_its_two_faces() {
    let line = run_of_lines(&[v(0.0, 0.0), v(80.0, 0.0)]);
    let mut s = Session::new();
    let sweep = swept(&mut s, &line);
    assert!(by_curve(&s, sweep));
    let mut old = Session::new();
    assert!(old.opened(&before(&s.document_text()), None));
    assert_eq!(old.cx.build.errors, vec![]);
    assert!(!by_curve(&old, sweep));
    assert_eq!(sheet(&old, sweep).faces.len(), 2);
    // Changed, it is still the old one.
    old.activate(sweep);
    old.set_field("f_gsd_sweep_angle", FieldValue::Angle(0.25));
    assert_eq!(ok(&mut old), sweep);
    assert_eq!(sheet(&old, sweep).faces.len(), 2);
    let mut opened = round_trip_of_edit(&mut old, sweep);
    assert!(!by_curve(&opened, sweep));
    close(closed(&mut opened, sweep), 24.0 * 80.0);
}
