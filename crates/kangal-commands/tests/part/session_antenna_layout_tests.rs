// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna in the window (docs/design/waves.md, "Ready antennas").

use crate::command::FieldValue;
use crate::material::Target;
use crate::session::Session;

fn volume(s: &Session, i: usize) -> f64 {
    crate::measure::solid_properties(&s.cx.build.shapes[i].solid)
        .unwrap()
        .volume
}

/// Draws antenna `kind` with these fields and gives how many bodies it has.
fn drawn(kind: usize, set: &[(&'static str, FieldValue)]) -> Session {
    let mut s = Session::new();
    assert!(s.run("antenna_layout"));
    let options: &[&str] = &[];
    let selected = kind;
    s.set_field("f_al_kind", FieldValue::Choice { options, selected });
    for (key, v) in set {
        s.set_field(key, *v);
    }
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(s.cx.build.shapes.iter().all(|b| b.solid.is_closed()));
    s
}

#[test]
fn each_antenna_is_drawn_as_bodies_with_materials() {
    // Two rods and a feed; board, feed, patch and ground; a hollow; a row of
    // three; a ring and its feed.
    for (kind, bodies) in [(0, 3), (1, 4), (2, 1), (3, 5), (4, 2)] {
        let mut s = drawn(kind, &[]);
        assert_eq!(s.cx.build.shapes.len(), bodies, "{kind}");
        let materials = &s.cx.doc.state.materials;
        for shape in &s.cx.build.shapes {
            assert!(materials.own(Target::Body(shape.feature)).is_some());
        }
        assert!(s.run("undo"));
        assert!(s.cx.build.shapes.is_empty());
    }
}

/// 20 dB at 10 GHz: 133.877 x 104.750 mm, 165.254 mm from a guide of 22.86 x
/// 10.16, which is half a wave of 39.71 mm long.
#[test]
fn the_inside_of_a_horn_has_its_volume() {
    let s = drawn(
        2,
        &[
            ("f_al_frequency", FieldValue::Number(10.0)),
            ("f_al_gain", FieldValue::Number(20.0)),
            ("f_al_guide_wide", FieldValue::Length(22.86)),
            ("f_al_guide_high", FieldValue::Length(10.16)),
        ],
    );
    let (a, b, wide, high): (f64, f64, f64, f64) = (22.86, 10.16, 133.877, 104.750);
    let middle = 0.25 * (a + wide) * (b + high);
    let flare = 165.254 / 6.0 * (a * b + 4.0 * middle + wide * high);
    let guide = a * b * 0.5 * 39.707;
    let own = volume(&s, 0);
    assert!((own / (flare + guide) - 1.0).abs() < 1e-4, "{own}");
}

#[test]
fn a_wish_without_an_antenna_is_told() {
    let mut s = Session::new();
    assert!(s.run("antenna_layout"));
    s.set_field("f_al_frequency", FieldValue::Number(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_al_none"));
    assert!(s.cx.build.shapes.is_empty());
}
