// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the stored options.

#![allow(clippy::field_reassign_with_default)]

use super::*;

fn changed() -> Options {
    Options {
        language: Lang::Tr,
        field_decimals: 5,
        reading_decimals: 2,
        length_unit: crate::units::LengthUnit::Inch,
        angle_unit: crate::units::AngleUnit::Rad,
        live_preview: false,
        view_mode: ViewMode::Wireframe,
        perspective: true,
        background: Background::Single,
        background_color: [200, 210, 190],
        zebra_stripes: 20,
        zebra_angle: 30,
        comb_scale: 250,
        origin_display: OriginDisplay::Both,
        grid_primary: 25.0,
        grid_graduations: 5,
        snap_to_point: false,
        snap_3d: false,
        show_constraints: false,
        zoom_invert: true,
        rotation_percent: 150,
        recovery: false,
        backup: false,
        step_ap242: true,
        log_level: LogLevel::Debug,
        manual_update: true,
        ..Options::default()
    }
}

#[test]
fn the_defaults_are_what_the_program_did_before_options_existed() {
    let d = Options::default();
    assert_eq!((d.field_decimals, d.reading_decimals), (3, 4));
    let grid = crate::command::GridSettings::default();
    assert_eq!(
        (d.grid_primary, d.grid_graduations),
        (grid.primary, grid.graduations)
    );
    assert_eq!(d.snap_to_point, grid.snap);
    assert_eq!(d.snap_3d, grid.snap_3d);
    let display = crate::command::Display::default();
    assert_eq!(
        (d.view_mode, d.perspective),
        (display.mode, display.perspective)
    );
    assert_eq!(d.language, Lang::En);
    assert_eq!(d.origin_display, OriginDisplay::Axis);
    assert_eq!(d.rotation_factor(), 1.0);
    assert_eq!(d.zoom_sign(), 1.0);
    assert!(d.live_preview, "the preview follows the values");
}

#[test]
fn options_round_trip_through_json() {
    let o = changed();
    assert_eq!(Options::from_json(&o.to_json()), o);
    let d = Options::default();
    assert_eq!(Options::from_json(&d.to_json()), d);
}

#[test]
fn a_file_with_few_or_damaged_values_reads_with_defaults() {
    // Only some fields: what is the default is not written.
    let o = Options::from_json(r#"{"version": 1, "language": "tr", "field_decimals": 2}"#);
    assert_eq!(o.language, Lang::Tr);
    assert_eq!(o.field_decimals, 2);
    assert_eq!(o.reading_decimals, 4);
    assert_eq!(o.grid_primary, 100.0);
    assert!(o.live_preview);
    // Not JSON, not an object.
    assert_eq!(Options::from_json("nonsense"), Options::default());
    assert_eq!(Options::from_json("[1, 2]"), Options::default());
    // Wrong types fall back, numbers out of range are clamped.
    let o = Options::from_json(
        r#"{"language": 3, "field_decimals": "x", "view_mode": "cubist",
            "grid_primary": -4, "grid_graduations": 9000, "rotation_percent": 1,
            "perspective": "yes", "background": "plaid"}"#,
    );
    let mut expected = Options::default();
    expected.grid_graduations = 100;
    expected.rotation_percent = 25;
    assert_eq!(o, expected);
}

#[test]
fn the_origin_display_is_stored_and_read_back() {
    for mode in OriginDisplay::ALL {
        let mut o = Options::default();
        o.origin_display = mode;
        assert_eq!(Options::from_json(&o.to_json()).origin_display, mode);
    }
    assert_eq!(
        Options::from_json(r#"{"origin_display": "squares"}"#).origin_display,
        OriginDisplay::Axis,
        "an unknown name is the default"
    );
    assert!(OriginDisplay::Axis.has_axes() && !OriginDisplay::Axis.has_squares());
    assert!(!OriginDisplay::Planes.has_axes() && OriginDisplay::Planes.has_squares());
    assert!(OriginDisplay::Both.has_axes() && OriginDisplay::Both.has_squares());
}

#[test]
fn backgrounds_are_stored_and_say_whether_they_are_light() {
    for b in Background::ALL {
        let mut o = Options::default();
        o.background = b;
        o.background_color = [1, 2, 250];
        let back = Options::from_json(&o.to_json());
        assert_eq!((back.background, back.background_color), (b, [1, 2, 250]));
    }
    assert!(!Background::Gradient.is_light([DEFAULT_SINGLE_BACKGROUND; 2]));
    assert!(Background::Light.is_light([DEFAULT_SINGLE_BACKGROUND; 2]));
    assert!(Background::Single.is_light([[0; 3], [240, 240, 240]]));
    assert!(!Background::Single.is_light([[255; 3], [30, 30, 60]]));
    assert!(Background::Two.is_light([[255; 3], [120; 3]]));
    assert!(!Background::Two.is_light([[60; 3], [120; 3]]));
    assert_eq!(parse_hex("#a0B1c2"), Some([0xa0, 0xb1, 0xc2]));
    assert_eq!(parse_hex("12345"), None);
    assert_eq!(hex([0, 128, 255]), "#0080FF");
}

#[test]
fn unknown_fields_are_kept() {
    let text = r#"{"version": 9, "language": "en", "future_setting": {"a": [1, 2]}}"#;
    let mut o = Options::from_json(text);
    let back: Value = serde_json::from_str(&o.to_json()).unwrap();
    assert_eq!(back["future_setting"], json!({"a": [1, 2]}));
    // Reset keeps them as well.
    o.field_decimals = 1;
    o.reset();
    let back: Value = serde_json::from_str(&o.to_json()).unwrap();
    assert_eq!(back["future_setting"], json!({"a": [1, 2]}));
    assert_eq!(o.field_decimals, 3);
}
