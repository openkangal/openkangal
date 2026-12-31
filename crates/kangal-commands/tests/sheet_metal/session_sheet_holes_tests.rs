// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is cut out of a sheet reaches the cutter, whichever tool cut it: the
//! flat pattern as DXF holds the openings of Cutout and round holes of Hole.

use super::sheet_corner_tests::click_edge;
use super::sheet_options_tests::{plate, sketch, volume};
use crate::command::{FieldValue, FileRequest};
use crate::parts;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::Prim;

/// 100 x 60, 2 thick, a wall 20 high bent up with 3 at x = 100.
pub(super) fn angle() -> Session {
    let mut s = Session::new();
    plate(&mut s, 100.0, 60.0, 0);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    click_edge(
        &mut s,
        DVec3::new(100.0, 0.0, 2.0),
        DVec3::new(100.0, 60.0, 2.0),
    );
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s
}

/// The circles of the file, and what the dialog says is missing.
fn circles(s: &mut Session) -> (Vec<(DVec2, f64)>, String) {
    s.click_empty();
    assert!(s.run("sm_flat_dxf"));
    let said = s.field_text("f_sm_dxf_note");
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file");
    };
    let read = crate::export::dxf_import::read(&bytes).unwrap();
    let round = read.strokes.iter().filter_map(|k| match k.prim {
        Prim::Circle { center, radius } => Some((center, radius)),
        _ => None,
    });
    (round.collect(), said)
}

#[test]
fn a_cutout_is_in_the_file_for_the_cutter() {
    let mut s = angle();
    let center = DVec2::new(40.0, 30.0);
    let round = sketch(
        &mut s,
        vec![SketchEntity::Circle {
            center,
            radius: 8.0,
        }],
    );
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(round, false);
    s.ok();
    assert_eq!(s.error, None);
    let (found, said) = circles(&mut s);
    assert_eq!(said, "");
    assert_eq!(found.len(), 1, "the opening is cut");
    assert!((found[0].1 - 8.0).abs() < 1e-4 && found[0].0.distance(center) < 1e-4);
}

#[test]
fn a_hole_of_the_hole_tool_is_in_the_flat_pattern() {
    let mut s = angle();
    let whole = volume(&s);
    parts::hole(&mut s, DVec3::new(90.5, 30.0, 2.0), |s| {
        s.set_field("f_hole_diameter", FieldValue::Length(5.0));
    });
    let gone = std::f64::consts::PI * 6.25 * 2.0;
    let taken = whole - volume(&s);
    assert!((taken - gone).abs() < 1e-3, "{taken} {gone}");
    let (found, said) = circles(&mut s);
    assert_eq!(said, "", "nothing is missing");
    assert_eq!(found.len(), 1, "the hole is cut");
    assert!((found[0].1 - 2.5).abs() < 1e-4);
    assert!(found[0].0.distance(DVec2::new(90.5, 30.0)) < 1e-4);
}

/// Legs of 46 and 33 to the outer faces, T 1.8, R 4.5, a hole square through
/// the upright one, 21 above the outer bottom face: how far it lies from the
/// free edge of the other in the flat. The legs added would say 67.
#[test]
fn a_hole_in_the_second_wall_lies_where_the_neutral_layer_puts_it() {
    for (k, due) in [
        (Some(0.33), 62.401636),
        (Some(0.5), 62.882300),
        (None, 62.669515),
    ] {
        let mut s = Session::new();
        plate(&mut s, 46.0, 60.0, 0);
        let parameters = s.cx.doc.sheet_parameters().map(|(id, _)| id);
        s.activate(parameters.expect("the parameters of the sheet"));
        s.set_field("f_sm_thickness", FieldValue::Length(1.8));
        s.set_field("f_sm_bend_radius", FieldValue::Length(4.5));
        if let Some(k) = k {
            s.set_field("f_sm_k_din", FieldValue::Bool(false));
            s.set_field("f_sm_k_factor", FieldValue::Number(k));
        }
        s.ok();
        assert_eq!(s.error, None);
        s.click_empty();
        assert!(s.run("sm_wall_on_edge"));
        let ends = [0.0, 60.0].map(|y| DVec3::new(46.0, y, 1.8));
        click_edge(&mut s, ends[0], ends[1]);
        s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(33.0));
        s.ok();
        assert_eq!(s.error, None);
        parts::hole(&mut s, DVec3::new(46.0, 30.0, 21.0), |s| {
            s.set_field("f_hole_diameter", FieldValue::Length(5.0));
        });
        let (found, said) = circles(&mut s);
        assert_eq!(said, "", "nothing is missing");
        assert_eq!(found.len(), 1, "the hole is cut");
        let at = found[0].0;
        assert!(at.distance(DVec2::new(due, 30.0)) < 1e-4, "{at} {due}");
    }
}

#[test]
fn an_opening_goes_on_over_a_bend() {
    let mut s = angle();
    let whole = volume(&s);
    // 100 is the outer mould line: the opening runs up the wall.
    let round = sketch(
        &mut s,
        vec![SketchEntity::Circle {
            center: DVec2::new(97.0, 30.0),
            radius: 8.0,
        }],
    );
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(round, false);
    s.ok();
    assert!(s.error.is_some(), "a cutout for one wall stops at the bend");
    s.set_field("f_sm_cutout_over", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let gone = whole - volume(&s);
    let area = std::f64::consts::PI * 64.0;
    assert!((gone / (area * 2.0) - 1.0).abs() < 0.05, "{gone}");
    // Every face of the opening has its own name from the circle.
    let shape = &s.cx.build.shapes[0];
    let cut = s.cx.doc.state.features.last().unwrap().id;
    let own = shape.faces.iter().filter(|f| f.feature == cut);
    assert!(own.count() >= 3, "faces in both walls and the bend");
    let (found, said) = circles(&mut s);
    assert_eq!(said, "");
    // The outline may come as arcs: the flat area says it is whole.
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    let holes: f64 = (flat.region.holes.iter())
        .map(|h| h.exact_area().abs())
        .sum();
    assert!((holes - area).abs() < 1e-6, "{holes} {found:?}");
}
