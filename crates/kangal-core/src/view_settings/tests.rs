// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the view: rows, storing, the section's rules.

use super::*;
use crate::command::{FieldValue, ViewMode};
use crate::options::Options;
use glam::DVec3;
use kangal_kernel::geom::Ray;

/// Through the text the options are stored as.
fn stored_and_read(s: &ViewSettings) -> ViewSettings {
    let mut o = Options::default();
    s.keep_in(&mut o);
    ViewSettings::of(&Options::from_json(&o.to_json()))
}

#[test]
fn every_row_reads_back_what_it_writes_and_keys_are_unique() {
    for (i, r) in ROWS.iter().enumerate() {
        assert!(ROWS[..i].iter().all(|o| o.key != r.key), "{} twice", r.key);
        let other = match (r.kind, r.default()) {
            (Kind::Bool, Value::Bool(on)) => Value::Bool(!on),
            (Kind::Whole { max, .. }, _) => Value::Number(max as f64),
            (Kind::Length { max, .. }, _)
            | (Kind::Angle { max, .. }, _)
            | (Kind::Number { max, .. }, _) => Value::Number(max),
            (Kind::Choice(options), _) => Value::Choice(options.len() - 1),
            (Kind::Colour { .. }, _) => Value::Colour(Some([1, 2, 3])),
            (kind, value) => panic!("{}: {kind:?} holds {value:?}", r.key),
        };
        let mut s = ViewSettings::default();
        r.set(&mut s, other);
        assert_eq!((r.get)(&s), other, "{}", r.key);
        // What a dialog shows of it comes back the same.
        let shown = r.field(&s);
        let mut t = ViewSettings::default();
        r.take(&mut t, shown);
        match ((r.get)(&t), other) {
            (Value::Number(a), Value::Number(b)) => assert!((a - b).abs() < 1e-9, "{}", r.key),
            (a, b) => assert_eq!(a, b, "{}", r.key),
        }
        // And the store keeps it.
        assert_eq!(stored_and_read(&s), s, "{}", r.key);
    }
}

#[test]
fn a_row_keeps_its_limits_and_refuses_other_kinds() {
    let mut s = ViewSettings::default();
    let width = row("v_edge_width").unwrap();
    width.take(
        &mut s,
        FieldValue::Integer {
            value: 90,
            min: 0,
            max: 99,
        },
    );
    assert_eq!(s.edge_width, 6);
    width.take(&mut s, FieldValue::Bool(true));
    assert_eq!(s.edge_width, 6);
    row("v_view_angle")
        .unwrap()
        .set(&mut s, Value::Number(f64::NAN));
    assert_eq!(s.view_angle, ViewSettings::VIEW_ANGLE);
}

#[test]
fn a_damaged_store_costs_only_the_damaged_values() {
    let text = r#"{"view_edge_width": 3, "view_lights": "candle", "view_angle": 900, "later": 1}"#;
    let s = ViewSettings::of(&Options::from_json(text));
    assert_eq!(s.edge_width, 3);
    assert_eq!(s.lights, Lights::One);
    assert_eq!(s.view_angle, ViewSettings::VIEW_ANGLE);
    assert_eq!(
        ViewSettings::of(&Options::from_json("no json")),
        ViewSettings::default()
    );
}

#[test]
fn the_state_of_the_session_is_not_stored() {
    let mut s = ViewSettings::default();
    assert!(s.apply("view_section_on") && s.apply("view_layout_four"));
    assert!(s.apply("view_full_screen") && s.apply("view_magnifier"));
    assert_eq!(s.checked("view_layout_four"), Some(true));
    assert_eq!(s.checked("view_layout_one"), Some(false));
    assert_eq!(stored_and_read(&s), s.stored());
    assert_eq!(s.stored(), ViewSettings::default());
    assert!(!s.apply("pad"));
}

#[test]
fn the_five_first_modes_draw_what_they_did() {
    let of = |mode| RenderStyle::of(mode, RenderStyle::CUSTOM);
    let s = of(ViewMode::ShadingWithEdges);
    assert!(s.hides() && s.edges && s.smooth_edges && !s.hidden_edges && !s.points);
    assert!(!of(ViewMode::Shading).any_edges());
    assert!(of(ViewMode::HiddenEdges).hidden_edges);
    assert!(!of(ViewMode::Wireframe).hides());
    assert!(of(ViewMode::ShadingWithMaterial).material);
    assert!(of(ViewMode::HiddenLinesRemoved).hides());
    assert!(!of(ViewMode::ShadingSharpEdges).smooth_edges);
}

#[test]
fn a_ray_through_a_section_runs_where_the_section_keeps() {
    let mut s = Section {
        on: true,
        ..Section::default()
    };
    let ray = Ray {
        origin: DVec3::new(100.0, 5.0, 5.0),
        dir: DVec3::NEG_X,
    };
    // One plane at x = 0: what is right of it goes.
    assert_eq!(s.spans(&ray), vec![[100.0, f64::INFINITY]]);
    assert!(s.keeps(DVec3::new(-1.0, 0.0, 0.0), 0.0));
    assert!(!s.keeps(DVec3::new(1.0, 0.0, 0.0), 0.0));
    s.cuts[0].flip = true;
    assert_eq!(s.spans(&ray), vec![[0.0, 100.0]]);
    s.cuts[0].flip = false;
    // A corner: only what is right of x = 0 and beyond y = 0 goes.
    s.cuts[1].on = true;
    s.keep = Keep::Any;
    assert_eq!(s.spans(&ray), vec![[100.0, f64::INFINITY]]);
    let beside = Ray {
        origin: DVec3::new(100.0, -5.0, 5.0),
        ..ray
    };
    assert_eq!(s.spans(&beside), vec![[0.0, f64::INFINITY]]);
    // The same two planes together leave a quarter, which this ray misses.
    s.keep = Keep::Common;
    assert!(s.spans(&ray).is_empty());
    s.on = false;
    assert_eq!(s.spans(&ray), vec![[0.0, f64::INFINITY]]);
}

#[test]
fn smoothness_is_chosen_like_a_view_mode() {
    let mut s = ViewSettings::default();
    assert_eq!(s.checked("view_smooth_automatic"), Some(true));
    assert!(s.apply("view_smooth_finest"));
    assert_eq!(s.accuracy, Accuracy::Finest);
    assert_eq!(s.checked("view_smooth_automatic"), Some(false));
    assert_eq!(s.checked("view_smooth_finest"), Some(true));
    // An exact number is none of the steps.
    s.accuracy = Accuracy::Fixed;
    assert_eq!(s.checked("view_smooth_fast"), Some(false));
    assert_eq!(stored_and_read(&s).accuracy, Accuracy::Fixed);
}

/// What was chosen before there were steps by the screen.
#[test]
fn accuracies_stored_before_are_read_as_they_were_meant() {
    let of = |text: &str| ViewSettings::of(&Options::from_json(text));
    let standard = of(r#"{"view_accuracy": "standard"}"#);
    assert_eq!(standard.accuracy, Accuracy::Standard);
    let facets = of(r#"{"view_accuracy": "by_size", "view_facets": 90}"#);
    assert_eq!((facets.accuracy, facets.facets), (Accuracy::BySize, 90));
    let fixed = of(r#"{"view_accuracy": "fixed", "view_sag": 0.2}"#);
    assert_eq!((fixed.accuracy, fixed.sag), (Accuracy::Fixed, 0.2));
    // Nothing was chosen: smooth by itself.
    assert_eq!(of("{}").accuracy, Accuracy::Automatic);
}
