// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lens Row (docs/design/optics.md), driven through the session like a user:
//! forms, the table, the focal length, the pieces of glass with their
//! materials, a lens changed, saved and opened, and the refusals in words.

use crate::command::FieldValue;
use crate::common::plates::field;
use crate::doc::{FeatureId, FeatureKind};
use crate::lens::{others, Lens};
use crate::material::Target;
use crate::session::Session;

fn choose(s: &mut Session, key: &str, at: usize) {
    let FieldValue::Choice { options, .. } = field(s, key) else {
        panic!("{key} is no list")
    };
    let selected = at;
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn length(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Length(v) => v,
        other => panic!("{key}: {other:?}"),
    }
}

/// The dialog open on a form: 1 a single lens, 2 a pair, 3 three lenses.
fn started(form: usize) -> Session {
    let mut s = Session::new();
    assert!(s.run("lens"));
    choose(&mut s, "f_lens_form", form);
    s
}

/// The lens that keeps the row.
fn accepted(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let features = &s.cx.doc.state.features;
    let first =
        |f: &&crate::doc::Feature| matches!(&f.kind, FeatureKind::Lens(l) if l.of.is_none());
    features.iter().find(first).unwrap().id
}

fn data(s: &Session, id: FeatureId) -> &Lens {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Lens(x) => x,
        k => panic!("not a lens: {k:?}"),
    }
}

fn material(s: &Session, id: FeatureId) -> String {
    let body = s.cx.doc.body_of(id).unwrap();
    let own = s.cx.doc.state.materials.own(Target::Body(body));
    own.unwrap().name.clone()
}

fn volumes(s: &Session) -> Vec<f64> {
    let shapes = s.cx.build.shapes.iter();
    shapes
        .map(|b| {
            assert_eq!(kangal_kernel::check_solid(&b.solid), Ok(()));
            crate::measure::solid_properties(&b.solid).unwrap().volume
        })
        .collect()
}

#[test]
fn a_cemented_pair_is_two_bodies_of_glass() {
    let mut s = started(2);
    assert!((length(&s, "f_lens_focal") - 100.0).abs() < 1.0);
    let first = accepted(&mut s);
    let rest = others(&s.cx.doc, first);
    assert_eq!(rest.len(), 1);
    assert_eq!(volumes(&s).len(), 2);
    assert_eq!(material(&s, first), "N-BK7");
    assert_eq!(material(&s, rest[0].0), "F2");
}

#[test]
fn the_whole_lens_follows_its_row() {
    let mut s = started(2);
    let first = accepted(&mut s);
    let before = volumes(&s);
    let second = others(&s.cx.doc, first)[0].0;
    // Any piece opens the whole lens; twice the focal length is twice the
    // size.
    s.activate(second);
    let focal = length(&s, "f_lens_focal");
    s.set_field("f_lens_focal", FieldValue::Length(2.0 * focal));
    s.set_field_text("f_lens_rows[#1, #3]", "SF10");
    assert_eq!(accepted(&mut s), first);
    for (a, b) in volumes(&s).iter().zip(&before) {
        assert!((a / b - 8.0).abs() < 1e-6, "{a} {b}");
    }
    assert_eq!(material(&s, second), "SF10");
    assert_eq!(others(&s.cx.doc, first).len(), 1);
    assert_eq!(data(&s, first).row.rows[1].glass, "SF10");
}

#[test]
fn a_piece_added_to_the_row_gets_its_body() {
    let mut s = started(1);
    let first = accepted(&mut s);
    s.activate(first);
    // Another lens of water behind the last surface.
    s.set_field_text("f_lens_rows[#1, #2]", "3");
    s.press("f_lens_add");
    s.press("f_lens_add");
    s.set_field_text("f_lens_rows[#2, #3]", "PMMA");
    accepted(&mut s);
    let rest = others(&s.cx.doc, first);
    assert_eq!(rest.len(), 1);
    assert_eq!(material(&s, rest[0].0), "PMMA");
}

#[test]
fn refusals_are_in_words() {
    let mut s = started(1);
    s.set_field_text("f_lens_rows[#0, #6]", "200");
    s.ok();
    assert_eq!(s.error, Some("err_lens_deep"));
    s.set_field_text("f_lens_rows[#0, #6]", "25");
    // Faces that meet before the rim.
    s.set_field_text("f_lens_rows[#0, #2]", "0.5");
    s.ok();
    assert_eq!(s.error, Some("err_lens_rim"));
}
