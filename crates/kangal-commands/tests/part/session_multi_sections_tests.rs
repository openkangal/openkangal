// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multi-sections Solid and Removed Multi-sections Solid
//! (docs/design/multi_sections.md), driven through the session like a
//! user: the dialog and its list, a square to a circle against a numeric
//! reference, three sections, a planar face as a section, closing points
//! and Reverse, vertex coupling, a funnel cut into a block, the refusals in
//! words, undo / redo, save / open, redefine and a pattern.

use super::rib_tests::{circle, last, line, rect, row, sketch, v, XY, YZ};
use crate::command::{FieldValue, SelFilter};
use crate::doc::{FeatureId, FeatureKind, MultiSections, SectionCoupling};
use crate::naming::Role;
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::Bspline;
use kangal_kernel::loft::{loft, LoftSection, LoftSpec};
use std::f64::consts::{PI, TAU};

/// A plane parallel to xy at height `z`.
fn plane_at(s: &mut Session, z: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_plane"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(z));
    s.ok();
    assert_eq!(s.error, None, "the plane at {z} was refused");
    last(s)
}

/// A sketch with `curves` on a plane parallel to xy at height `z` (on xy
/// itself at 0); the sketch's u and v are x and y.
fn sketch_at(s: &mut Session, z: f64, curves: &[SketchEntity]) -> FeatureId {
    if z == 0.0 {
        return sketch(s, XY, curves);
    }
    let plane = plane_at(s, z);
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

/// A square of half side `h` about (`x`, `y`).
fn square(x: f64, y: f64, h: f64) -> Vec<SketchEntity> {
    rect(v(x - h, y - h), v(x + h, y + h))
}

/// Opens `command` with nothing selected and picks `sections` in order.
fn open(s: &mut Session, command: &str, sections: &[FeatureId]) {
    s.click_empty();
    assert!(s.run(command));
    assert_eq!(s.error, None, "an empty selection is no error");
    for &id in sections {
        s.click(id, false);
    }
}

/// [`open`], `fields`, then OK.
fn make(
    s: &mut Session,
    command: &str,
    sections: &[FeatureId],
    fields: &[(&str, FieldValue)],
) -> FeatureId {
    open(s, command, sections);
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(
        s.error,
        None,
        "{command} was refused: {}",
        s.field_text("f_ms_state")
    );
    last(s)
}

/// The volume of the one solid, from a tessellation: the measure
/// integrates trimmed B-spline faces slowly. 48 segments a turn leave a
/// chord error well under the 2e-3 the tests allow (checked against the
/// measure in `a_square_to_a_circle_matches_the_numeric_reference`).
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    kangal_kernel::tess::tessellate_with(solid, 48).volume()
}

fn data(s: &Session, id: FeatureId) -> MultiSections {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::MultiSections(x) | FeatureKind::RemovedMultiSections(x) => x.clone(),
        k => panic!("not a multi-sections solid: {k:?}"),
    }
}

fn near(got: f64, expected: f64, rel: f64) {
    assert!(
        (got - expected).abs() <= rel * expected.abs(),
        "{got} vs {expected}"
    );
}

fn integer(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 999,
    }
}

/// The vertex of the closing point the selected section uses (from 1).
fn closing_used(s: &Session) -> i64 {
    let text = s.field_text("f_ms_closing_used");
    let word = text
        .split_whitespace()
        .nth(1)
        .unwrap_or_else(|| panic!("no vertex in {text:?}"));
    word.parse().unwrap()
}

/// The exact volume of a square (half side `a`, at 0) to a circle (radius
/// `r`, at `h`), both about the z axis: the prismoidal formula with the
/// area halfway along the rulings of the kernel's skin (dense Green's
/// theorem), independent of the faces, the booleans and the measure.
fn square_to_circle(a: f64, r: f64, h: f64) -> f64 {
    let p = [
        DVec3::new(a, a, 0.0),
        DVec3::new(-a, a, 0.0),
        DVec3::new(-a, -a, 0.0),
        DVec3::new(a, -a, 0.0),
    ];
    let sq = LoftSection::new(
        (0..4)
            .map(|i| Bspline::line_segment(p[i], p[(i + 1) % 4], 0.0, 1.0).unwrap())
            .collect(),
    );
    let c = Bspline::circle_arc(DVec3::Z * h, DVec3::X, DVec3::Y, r, 0.0, TAU).unwrap();
    let l = loft(&[sq, LoftSection::new(vec![c])], &LoftSpec::default()).unwrap();
    let n = 20_000;
    let pts: Vec<DVec3> = (0..n)
        .map(|j| {
            let u = j as f64 / n as f64;
            0.5 * (l.skin.eval(DVec2::new(u, 0.0)) + l.skin.eval(DVec2::new(u, 1.0)))
        })
        .collect();
    let mut twice = 0.0;
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        twice += p.x * q.y - q.x * p.y;
    }
    let mid = 0.5 * twice.abs();
    h / 6.0 * (4.0 * a * a + 4.0 * mid + PI * r * r)
}

#[test]
fn the_dialog_opens_empty_with_its_headings_and_waits_for_sections() {
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("multi_sections"));
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), Some("multi_sections"));
    assert_eq!(s.request().pick, Some(SelFilter::Section));
    let rows: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    for key in [
        "f_ms_h_sections",
        "f_ms_sections",
        "f_ms_add",
        "f_ms_add_after",
        "f_ms_add_before",
        "f_ms_replace",
        "f_ms_remove",
        "f_ms_h_coupling",
        "f_ms_coupling",
        "f_ms_h_guides",
        "f_ms_guides",
        "f_ms_spine",
        "f_ms_h_relimitation",
        "f_ms_relimit_start",
        "f_ms_relimit_end",
        "f_ms_h_smooth",
        "f_ms_smooth_angular",
        "f_ms_angular_correction",
        "f_ms_smooth_deviation",
        "f_ms_deviation",
    ] {
        assert!(rows.contains(&key), "no row {key}");
    }
    assert_eq!(row(&s, "f_ms_relimit_start"), Some(FieldValue::Bool(true)));
    assert_eq!(row(&s, "f_ms_relimit_end"), Some(FieldValue::Bool(true)));
    // Nothing selected: the section rows wait.
    assert!(!rows.contains(&"f_ms_reverse"));
    assert_eq!(
        row(&s, "f_ms_add_after"),
        Some(FieldValue::Button { enabled: false })
    );
    // OK says what is missing and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some("err_ms_no_sections"));
    assert!(s.dialog().is_some());
    s.cancel();
    // The removed one opens with its own title.
    s.click_empty();
    assert!(s.run("removed_multi_sections"));
    assert_eq!(s.active_id(), Some("removed_multi_sections"));
    s.ok();
    assert_eq!(s.error, Some("err_ms_no_sections"));
}

#[test]
fn a_square_to_a_circle_matches_the_numeric_reference() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 30.0, &[circle(0.0, 0.0, 8.0)]);
    open(&mut s, "multi_sections", &[a]);
    // One section: the note waits for the second.
    s.ok();
    assert_eq!(s.error, Some("err_ms_few_sections"));
    s.click(b, false);
    let rows = s.list_rows("f_ms_sections");
    assert_eq!(rows.len(), 2);
    assert_eq!(
        s.list_row_text(&rows[0]),
        format!("Section: {}", s.cx.doc.feature(a).unwrap().name)
    );
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let exact = square_to_circle(10.0, 8.0, 30.0);
    near(volume(&s), exact, 2e-3);
    let measured = crate::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume;
    near(measured, exact, 1e-6);
    // The square's corners cut the side into four faces; the caps.
    let faces = &s.cx.build.shapes[0].faces;
    let sides = faces
        .iter()
        .filter(|f| f.feature == id && f.role == Role::Side);
    assert_eq!(sides.count(), 4);
    assert!(faces
        .iter()
        .any(|f| f.feature == id && f.role == Role::StartCap));
    assert!(faces
        .iter()
        .any(|f| f.feature == id && f.role == Role::EndCap));
    // The section sketches stay shown, and the feature is named in the usual
    // way.
    assert!(!s.cx.doc.feature(a).unwrap().hidden);
    assert!(!s.cx.doc.feature(b).unwrap().hidden);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Multi-sections Solid.1");
}

#[test]
fn three_sections_square_circle_smaller_square() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 20.0, &[circle(0.0, 0.0, 9.0)]);
    let c = sketch_at(&mut s, 40.0, &square(0.0, 0.0, 5.0));
    let id = make(&mut s, "multi_sections", &[a, b, c], &[]);
    let vol = volume(&s);
    // Between the volumes of the inner and the outer stepped shapes.
    assert!(vol > 40.0 * 100.0 && vol < 40.0 * 400.0, "{vol}");
    let x = data(&s, id);
    assert_eq!(x.sections.len(), 3);
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.iter().filter(|f| f.feature == id).count(), 6);
}

#[test]
fn a_planar_face_of_the_body_is_a_section() {
    // A 20 x 20 x 10 block about the axis; its top face goes into a circle
    // 20 above it.
    let mut s = Session::new();
    sketch(&mut s, XY, &square(0.0, 0.0, 10.0));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = last(&s);
    let b = sketch_at(&mut s, 30.0, &[circle(0.0, 0.0, 8.0)]);
    let shape = &s.cx.build.shapes[0];
    let body = shape.feature;
    let top = shape
        .faces
        .iter()
        .position(|f| f.feature == pad && f.role == Role::EndCap)
        .expect("the top of the pad");
    s.click_empty();
    assert!(s.run("multi_sections"));
    s.click_sub(body, crate::naming::SubRef::Face(top), false);
    s.click(b, false);
    assert_eq!(s.list_rows("f_ms_sections").len(), 2);
    s.ok();
    assert_eq!(s.error, None, "{}", s.field_text("f_ms_state"));
    near(volume(&s), 4000.0 + square_to_circle(10.0, 8.0, 20.0), 2e-3);
}

#[test]
fn reverse_and_the_closing_point_line_the_sections_up() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 30.0, &square(0.0, 0.0, 4.0));
    let vertices = [(
        "f_ms_coupling",
        FieldValue::Choice {
            options: crate::commands::MS_COUPLINGS,
            selected: 3,
        },
    )];
    open(&mut s, "multi_sections", &[a, b]);
    s.set_field(vertices[0].0, vertices[0].1);
    // The second section is selected: its rows show.
    assert_eq!(row(&s, "f_ms_reverse"), Some(FieldValue::Bool(false)));
    assert_eq!(row(&s, "f_ms_closing"), Some(integer(0)));
    let auto = closing_used(&s);
    // Reverse on one section only: refused, naming it.
    s.set_field("f_ms_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_ms_orientation"));
    let note = s.field_text("f_ms_state");
    let name = s.cx.doc.feature(b).unwrap().name.clone();
    assert!(note.contains("section 2") && note.contains(&name), "{note}");
    // Reverse on both: the same solid.
    s.set_field(
        "f_ms_sections",
        FieldValue::List {
            rows: 2,
            selected: Some(0),
        },
    );
    s.set_field("f_ms_reverse", FieldValue::Bool(true));
    assert_eq!(s.field_text("f_ms_state"), "");
    let pyramid = 10.0 * (400.0 + 64.0 + 160.0);
    // Half a turn from the automatic closing point: twisted, refused.
    s.set_field(
        "f_ms_sections",
        FieldValue::List {
            rows: 2,
            selected: Some(1),
        },
    );
    let half = (auto - 1 + 2) % 4 + 1;
    s.set_field("f_ms_closing", integer(half));
    s.ok();
    assert_eq!(s.error, Some("err_ms_twisted"));
    // A quarter turn: a twisted but sound solid; the closing point used
    // follows.
    let quarter = (auto - 1 + 1) % 4 + 1;
    s.set_field("f_ms_closing", integer(quarter));
    assert_eq!(closing_used(&s), quarter);
    // A vertex the section does not have.
    s.set_field("f_ms_closing", integer(9));
    s.ok();
    assert_eq!(s.error, Some("err_ms_closing"));
    // Back to automatic: the frustum of a pyramid.
    s.set_field("f_ms_closing", integer(0));
    s.ok();
    assert_eq!(s.error, None);
    near(volume(&s), pyramid, 1e-6);
    let x = data(&s, last(&s));
    assert!(x.sections.iter().all(|m| m.reversed && m.closing.is_none()));
    assert_eq!(x.coupling, SectionCoupling::Vertices);
}

#[test]
fn vertex_coupling_needs_equal_vertex_counts() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let tri = [
        line(v(8.0, 0.0), v(-4.0, 6.0)),
        line(v(-4.0, 6.0), v(-4.0, -6.0)),
        line(v(-4.0, -6.0), v(8.0, 0.0)),
    ];
    let b = sketch_at(&mut s, 25.0, &tri);
    open(&mut s, "multi_sections", &[a, b]);
    let coupling = |selected| FieldValue::Choice {
        options: crate::commands::MS_COUPLINGS,
        selected,
    };
    s.set_field("f_ms_coupling", coupling(3));
    s.ok();
    assert_eq!(s.error, Some("err_ms_coupling"));
    let note = s.field_text("f_ms_state");
    let (na, nb) = (
        s.cx.doc.feature(a).unwrap().name.clone(),
        s.cx.doc.feature(b).unwrap().name.clone(),
    );
    assert!(
        note.contains(&format!("{na} (4)")) && note.contains(&format!("{nb} (3)")),
        "{note}"
    );
    // Tangency coupling counts the corners too.
    s.set_field("f_ms_coupling", coupling(1));
    s.ok();
    assert_eq!(s.error, Some("err_ms_coupling"));
    // Ratio coupling takes a square to a triangle.
    s.set_field("f_ms_coupling", coupling(0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(volume(&s) > 0.0);
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_removed_multi_sections_solid_cuts_a_funnel_into_a_block() {
    // A 60 x 40 x 20 block; a cone from radius 4 at z = -5 to 12 at
    // z = 25 about (30, 20) runs through it.
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(0.0, 0.0), v(60.0, 40.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    let a = sketch_at(&mut s, -5.0, &[circle(30.0, 20.0, 4.0)]);
    let b = sketch_at(&mut s, 25.0, &[circle(30.0, 20.0, 12.0)]);
    let id = make(&mut s, "removed_multi_sections", &[a, b], &[]);
    assert!(matches!(
        s.cx.doc.feature(id).unwrap().kind,
        FeatureKind::RemovedMultiSections(_)
    ));
    let r = |z: f64| 4.0 + (z + 5.0) * 8.0 / 30.0;
    let (r0, r1) = (r(0.0), r(20.0));
    let funnel = PI * 20.0 / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1);
    near(volume(&s), 48000.0 - funnel, 2e-3);
    // The funnel's wall is named after the feature.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces
        .iter()
        .any(|f| f.feature == id && f.role == Role::Side));
}

#[test]
fn a_removed_multi_sections_solid_cuts_a_square_funnel_into_a_block() {
    // The same block; a square funnel, half side 4 at z = -5 to 12 at
    // z = 25 about (30, 20): planar walls, an exact volume.
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(0.0, 0.0), v(60.0, 40.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    let a = sketch_at(&mut s, -5.0, &square(30.0, 20.0, 4.0));
    let b = sketch_at(&mut s, 25.0, &square(30.0, 20.0, 12.0));
    let id = make(&mut s, "removed_multi_sections", &[a, b], &[]);
    let h = |z: f64| 4.0 + (z + 5.0) * 8.0 / 30.0;
    let (a0, a1) = ((2.0 * h(0.0)).powi(2), (2.0 * h(20.0)).powi(2));
    let funnel = 20.0 / 3.0 * (a0 + a1 + (a0 * a1).sqrt());
    near(volume(&s), 48000.0 - funnel, 1e-9);
    let faces = &s.cx.build.shapes[0].faces;
    let walls = faces
        .iter()
        .filter(|f| f.feature == id && f.role == Role::Side);
    assert_eq!(walls.count(), 4);
    // Without a solid before it there is nothing to cut.
    let mut t = Session::new();
    let a = sketch_at(&mut t, 0.0, &square(0.0, 0.0, 4.0));
    let b = sketch_at(&mut t, 10.0, &square(0.0, 0.0, 2.0));
    open(&mut t, "removed_multi_sections", &[a, b]);
    t.ok();
    assert_eq!(t.error, Some("err_ms_no_body"));
}

#[test]
fn the_list_actions_and_the_refusals_in_words() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 20.0, &[circle(0.0, 0.0, 8.0)]);
    let c = sketch_at(&mut s, 40.0, &square(0.0, 0.0, 5.0));
    let two = sketch_at(
        &mut s,
        60.0,
        &[circle(-5.0, 0.0, 2.0), circle(5.0, 0.0, 2.0)],
    );
    let open_chain = sketch_at(
        &mut s,
        80.0,
        &[
            line(v(0.0, 0.0), v(5.0, 0.0)),
            line(v(5.0, 0.0), v(5.0, 5.0)),
        ],
    );
    let names = |s: &Session| -> Vec<FeatureId> {
        s.list_rows("f_ms_sections")
            .iter()
            .map(|r| match r.items[0] {
                crate::command::Pick::Feature(id) => id,
                p => panic!("{p:?}"),
            })
            .collect()
    };
    open(&mut s, "multi_sections", &[a, c]);
    assert_eq!(names(&s), vec![a, c]);
    // Add before the selected (the last) section.
    s.set_field("f_ms_add_before", FieldValue::Button { enabled: true });
    assert_eq!(
        s.prompt(),
        "Select the section to add before the selected one"
    );
    s.click(b, false);
    assert_eq!(names(&s), vec![a, b, c]);
    // A listed section picked again leaves the list.
    s.click(b, false);
    assert_eq!(names(&s), vec![a, c]);
    // Add after the first.
    s.set_field(
        "f_ms_sections",
        FieldValue::List {
            rows: 2,
            selected: Some(0),
        },
    );
    s.set_field("f_ms_add_after", FieldValue::Button { enabled: true });
    s.click(b, false);
    assert_eq!(names(&s), vec![a, b, c]);
    // Replace the selected (the middle) one with two circles: refused in
    // words, naming the section.
    s.set_field("f_ms_replace", FieldValue::Button { enabled: true });
    s.click(two, false);
    assert_eq!(names(&s), vec![a, two, c]);
    s.ok();
    assert_eq!(s.error, Some("err_ms_one_profile"));
    assert!(s.field_text("f_ms_state").contains("section 2"));
    s.set_field("f_ms_replace", FieldValue::Button { enabled: true });
    s.click(open_chain, false);
    s.ok();
    assert_eq!(s.error, Some("err_ms_not_closed"));
    // Remove the selected section.
    s.set_field("f_ms_remove", FieldValue::Button { enabled: true });
    assert_eq!(names(&s), vec![a, c]);
    // The tangent box is offered on an end section only.
    s.set_field(
        "f_ms_sections",
        FieldValue::List {
            rows: 2,
            selected: Some(0),
        },
    );
    assert!(row(&s, "f_ms_tangent").is_some());
    // A section is no guide or spine: said on OK.
    s.set_field(
        "f_ms_guides",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(s.request().pick, Some(SelFilter::CenterCurve));
    s.click(b, false);
    s.ok();
    assert!(s.error.is_some());
    s.set_field(
        "f_ms_guides",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.set_field(
        "f_ms_spine",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(b, false);
    s.ok();
    assert!(s.error.is_some());
    s.set_field(
        "f_ms_spine",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    // The values are kept, also without a guide or a spine they act on.
    s.set_field("f_ms_smooth_angular", FieldValue::Bool(true));
    s.set_field(
        "f_ms_angular_correction",
        FieldValue::Angle(1.0_f64.to_radians()),
    );
    s.set_field("f_ms_relimit_end", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    let x = data(&s, last(&s));
    assert!(x.smooth_angular && !x.relimit_end);
    assert!((x.angular_correction - 1.0_f64.to_radians()).abs() < 1e-12);
    assert!(x.guides.is_empty() && x.spine.is_none());
}

#[test]
fn a_bent_spine_is_smoothed_up_to_the_angular_correction() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 30.0, &square(0.0, 0.0, 10.0));
    // Up along z with a corner of one degree halfway.
    let off = 15.0 * 1.0_f64.to_radians().tan();
    let points = [v(0.0, 0.0), v(0.0, 15.0), v(off, 30.0)];
    let lines = [line(points[0], points[1]), line(points[1], points[2])];
    let spine = sketch(&mut s, YZ, &lines);
    open(&mut s, "multi_sections", &[a, b]);
    s.set_field(
        "f_ms_spine",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(spine, false);
    let refused = |s: &mut Session| {
        s.ok();
        assert_eq!(s.error, Some("err_gsd_sweep_guide_corner"));
        s.error = None;
    };
    refused(&mut s);
    s.set_field("f_ms_smooth_angular", FieldValue::Bool(true));
    s.set_field("f_ms_smooth_deviation", FieldValue::Bool(true));
    s.set_field("f_ms_deviation", FieldValue::Length(0.05));
    // The corner turns more than half a degree, less than two.
    refused(&mut s);
    s.set_field(
        "f_ms_angular_correction",
        FieldValue::Angle(2.0_f64.to_radians()),
    );
    s.ok();
    assert_eq!(s.error, None);
    near(volume(&s), 30.0 * 400.0, 0.02);
}

#[test]
fn undo_redo_save_open_redefine_and_delete() {
    let mut s = Session::new();
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 30.0, &square(0.0, 0.0, 6.0));
    // Drawn before the feature, added when it is redefined.
    let c = sketch_at(&mut s, 50.0, &square(0.0, 0.0, 3.0));
    let id = make(&mut s, "multi_sections", &[a, b], &[]);
    let vol = volume(&s);
    near(vol, 10.0 * (400.0 + 144.0 + 240.0), 1e-9);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("redo"));
    near(volume(&s), vol, 1e-12);
    // Save and open: the same feature, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    near(volume(&t), vol, 1e-12);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);
    // Redefinition: the list holds the sections; a third one is added.
    let features = s.cx.doc.state.features.len();
    s.activate(id);
    assert_eq!(s.active_id(), Some("multi_sections"));
    assert_eq!(s.list_rows("f_ms_sections").len(), 2);
    s.click(c, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        s.cx.doc.state.features.len(),
        features,
        "redefined, not added"
    );
    assert_eq!(data(&s, id).sections.len(), 3);
    // A smooth skin through the three squares: more than before, less
    // than the two straight frusta's bounding prisms.
    let three = volume(&s);
    assert!(
        three > vol + 20.0 * 36.0 && three < 30.0 * 400.0 + 20.0 * 144.0,
        "{three}"
    );
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_ms_remove", FieldValue::Button { enabled: true });
    s.cancel();
    assert_eq!(data(&s, id).sections.len(), 3);
    // Delete takes it away; undo brings it back.
    s.click(id, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("undo"));
    assert_eq!(data(&s, id).sections.len(), 3);
}

#[test]
fn a_rectangular_pattern_copies_a_multi_sections_solid() {
    // A plate below the xy plane; a square-to-square boss on it (a
    // frustum of a pyramid).
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(-20.0, -20.0), v(80.0, 20.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    let plate = 100.0 * 40.0 * 5.0;
    let a = sketch_at(&mut s, 0.0, &square(0.0, 0.0, 10.0));
    let b = sketch_at(&mut s, 30.0, &square(0.0, 0.0, 4.0));
    let boss = make(&mut s, "multi_sections", &[a, b], &[]);
    let one = 10.0 * (400.0 + 64.0 + 160.0);
    near(volume(&s), plate + one, 1e-9);
    // Nothing selected, the object box takes the Multi-sections, the last
    // feature with a tool, as it does a pad (it opened empty).
    s.click_empty();
    assert!(s.run("rect_pattern"));
    let object = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_pat_objects")
        .map(|f| f.value);
    assert!(
        matches!(
            object,
            Some(FieldValue::Slot {
                filled: Some(crate::command::Pick::Feature(f)),
                ..
            }) if f == boss
        ),
        "{object:?}"
    );
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.set_field(
        "f_pat_instances1",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 1000,
        },
    );
    s.set_field("f_pat_spacing1", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None, "the pattern was refused");
    near(volume(&s), plate + 3.0 * one, 1e-9);
}

/// A whole part: a 60 x 40 x 20 block with a funnel cut
/// through it (Removed Multi-sections Solid) and a square-to-circle boss
/// on its top face, its first section that face (Multi-sections Solid).
fn whole_part() -> Session {
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(0.0, 0.0), v(60.0, 40.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    let pad = last(&s);
    let a = sketch_at(&mut s, -5.0, &[circle(15.0, 20.0, 3.0)]);
    let b = sketch_at(&mut s, 25.0, &[circle(15.0, 20.0, 9.0)]);
    make(&mut s, "removed_multi_sections", &[a, b], &[]);
    // The boss: the square 36..52 x 12..28 on the top face is a pad's top.
    sketch_at(&mut s, 0.0, &square(44.0, 20.0, 8.0));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(25.0));
    s.ok();
    let post = last(&s);
    let c = sketch_at(&mut s, 40.0, &[circle(44.0, 20.0, 6.0)]);
    let shape = &s.cx.build.shapes[0];
    let body = shape.feature;
    let top = shape
        .faces
        .iter()
        .position(|f| f.feature == post && f.role == Role::EndCap)
        .expect("the top of the post");
    s.click_empty();
    assert!(s.run("multi_sections"));
    s.click_sub(body, crate::naming::SubRef::Face(top), false);
    s.click(c, false);
    s.ok();
    assert_eq!(s.error, None, "{}", s.field_text("f_ms_state"));
    let _ = pad;
    s
}

fn whole_volume() -> f64 {
    let r = |z: f64| 3.0 + (z + 5.0) * 6.0 / 30.0;
    let (r0, r1) = (r(0.0), r(20.0));
    let funnel = PI * 20.0 / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1);
    48000.0 - funnel + 256.0 * 5.0 + square_to_circle(8.0, 6.0, 15.0)
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn the_whole_part_has_a_funnel_and_a_boss() {
    let s = whole_part();
    near(volume(&s), whole_volume(), 2e-3);
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_saved_part_keeps_its_multi_sections_solids() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    near(volume(&s), whole_volume(), 2e-3);
}

/// The caps of a Multi-sections Solid are element 1, as every feature's caps
/// are (`Multi-sections Solid.1\EndCap.1`, not `EndCap.0`).
#[test]
fn the_caps_are_element_1() {
    use crate::naming::FaceName;
    use crate::sketch::ElementId;
    let s = whole_part();
    let boss = last(&s);
    let cap = |role| FaceName::new(boss, role, ElementId(1), 0);
    let faces = &s.cx.build.shape(boss).expect("the boss is built").faces;
    assert!(faces.contains(&cap(Role::EndCap)), "{faces:?}");
    assert!(
        !faces
            .iter()
            .any(|f| f.feature == boss && f.element == ElementId(0)),
        "{faces:?}"
    );
    let words = crate::body::face_words(&s.cx.doc, &cap(Role::EndCap));
    let label = words.text(crate::i18n::Lang::En);
    assert!(label.ends_with("\\EndCap.1"), "{label}");
}

/// What the last OK made: a curve goes to a geometrical set, not to the end of
/// the tree.
fn made(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [crate::command::SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A curve through the points `text` lists (a table's rows).
fn table_curve(s: &mut Session, text: &str, closed: bool) -> FeatureId {
    s.click_empty();
    assert!(s.run("gsd_table_curve"));
    s.set_field_text("f_tc_text", text);
    s.set_field("f_tc_closed", FieldValue::Bool(closed));
    s.ok();
    assert_eq!(s.error, None);
    made(s)
}

/// A square of half side `h` at height `z` through four points.
fn polyline(s: &mut Session, z: f64, h: f64, closed: bool) -> FeatureId {
    let mut points = Vec::new();
    for (x, y) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
        s.click_empty();
        assert!(s.run("ref_point"));
        for (key, value) in [("f_pt_x", x), ("f_pt_y", y), ("f_pt_z", z)] {
            s.set_field(key, FieldValue::Length(value));
        }
        s.ok();
        points.push(made(s));
    }
    s.click_empty();
    assert!(s.run("gsd_polyline"));
    for p in points {
        s.click(p, false);
    }
    s.set_field("f_gsd_closed", FieldValue::Bool(closed));
    s.ok();
    assert_eq!(s.error, None);
    made(s)
}

/// The volume of the one solid beside the curves, and its number of faces.
fn solid_of(s: &Session) -> (f64, usize) {
    assert_eq!(s.cx.build.errors, vec![]);
    let is_solid =
        |x: &&kangal_kernel::brep::Solid| x.kind() == Some(kangal_kernel::brep::BodyKind::Solid);
    let mut solids = s.cx.build.shapes.iter().map(|b| &b.solid).filter(is_solid);
    let solid = solids.next().expect("a solid");
    assert!(solids.next().is_none());
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let volume = kangal_kernel::tess::tessellate_with(solid, 48).volume();
    (volume, solid.faces.len())
}

#[test]
fn closed_planar_curves_are_sections() {
    let mut s = Session::new();
    let below = polyline(&mut s, 0.0, 10.0, true);
    let above = polyline(&mut s, 30.0, 5.0, true);
    make(&mut s, "multi_sections", &[below, above], &[]);
    // A frustum of a pyramid, its corners kept as edges.
    let (volume, faces) = solid_of(&s);
    near(volume, 30.0 / 3.0 * (400.0 + 100.0 + 200.0), 1e-9);
    assert_eq!(faces, 6);

    // A round curve from a table with a sketch.
    let mut s = Session::new();
    let mut text = String::from("x,y,z\n");
    for k in 0..72 {
        let a = TAU * k as f64 / 72.0;
        text += &format!("{:.9},{:.9},20\n", 10.0 * a.cos(), 10.0 * a.sin());
    }
    let table = table_curve(&mut s, &text, true);
    let foot = sketch_at(&mut s, 0.0, &[circle(0.0, 0.0, 10.0)]);
    make(&mut s, "multi_sections", &[foot, table], &[]);
    near(solid_of(&s).0, PI * 100.0 * 20.0, 2e-3);
}

#[test]
fn what_is_no_section_is_told() {
    let mut s = Session::new();
    let foot = polyline(&mut s, 0.0, 10.0, true);
    let gap = polyline(&mut s, 30.0, 5.0, false);
    open(&mut s, "multi_sections", &[foot, gap]);
    let note = s.field_text("f_ms_state");
    assert!(note.contains("not closed"), "{note}");
    s.cancel();
    let bent = table_curve(&mut s, "x,y,z\n5,0,30\n0,5,33\n-5,0,30\n0,-5,33", true);
    open(&mut s, "multi_sections", &[foot, bent]);
    let note = s.field_text("f_ms_state");
    assert!(note.contains("not planar"), "{note}");
    // A plane is no section: the click says what can be one.
    let plane = s.cx.doc.state.features[0].id;
    s.click(plane, false);
    assert_eq!(s.error, Some("err_ms_section_kind"));
    assert_eq!(s.list_rows("f_ms_sections").len(), 2);
}
