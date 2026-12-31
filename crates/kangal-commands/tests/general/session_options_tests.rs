// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Options, driven like a user and like an agent: the dialog edits a
//! draft, OK applies and hands the options to the front end, Cancel drops
//! them, and nothing here reaches the document.

#![allow(clippy::field_reassign_with_default)]

use crate::command::{FieldValue, ViewMode};
use crate::i18n::{tr, Lang};
use crate::options::{Background, Options};
use crate::session::Session;

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 6,
    }
}

fn pick(s: &Session, key: &str, option: &str) -> FieldValue {
    let value = row(s, key);
    let FieldValue::Choice { options, .. } = value else {
        panic!("{key} is {value:?}");
    };
    let selected = options
        .iter()
        .position(|o| *o == option)
        .unwrap_or_else(|| panic!("{key} has no option {option}"));
    FieldValue::Choice { options, selected }
}

/// The value of a row of the open dialog, on the page shown or not.
fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog_row(key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

#[test]
fn options_is_a_tools_menu_command_and_not_a_ribbon_button() {
    assert!(crate::workbench::tools_menu_commands().contains(&"options"));
    assert!(crate::ribbon::group_of("options").is_none());
    let mut s = Session::new();
    assert!(s.run("options"));
    assert_eq!(s.active_id(), Some("options"));
    // It is a dialog with pages, its rows and OK / Cancel.
    let FieldValue::Choice { options, .. } = row(&s, "o_page") else {
        panic!("no list of pages");
    };
    for page in [
        "o_general",
        "o_units",
        "o_display",
        "o_sketcher",
        "o_navigation",
        "o_part",
        "o_files",
    ] {
        assert!(options.contains(&page), "{page}: {options:?}");
    }
    // The same in the Sketcher.
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("sketch"));
    assert!(s.run("options"));
}

#[test]
fn ok_applies_and_cancel_discards() {
    let mut s = Session::new();
    s.run("options");
    s.set_field("o_field_decimals", int(5));
    s.set_field("o_zoom_invert", FieldValue::Bool(true));
    // Nothing is applied before OK.
    assert_eq!(s.options().field_decimals, 3);
    assert!(!s.options().zoom_invert);
    assert!(s.take_options_change().is_none());
    s.cancel();
    assert_eq!(*s.options(), Options::default());
    assert!(s.take_options_change().is_none());
    // The next dialog starts from the options, not from the cancelled draft.
    s.run("options");
    assert_eq!(row(&s, "o_field_decimals"), int(3));
    s.set_field("o_field_decimals", int(5));
    s.set_field("o_zoom_invert", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.options().field_decimals, 5);
    assert!(s.options().zoom_invert);
    // The front end is told once, to store them.
    let stored = s.take_options_change().expect("OK changed the options");
    assert_eq!(&stored, s.options());
    assert!(s.take_options_change().is_none());
}

#[test]
fn decimals_change_what_a_dialog_field_shows() {
    let mut s = Session::new();
    let v = FieldValue::Length(1.23456789);
    assert_eq!(s.value_text(&v).unwrap(), "1.235");
    let reading = FieldValue::Reading {
        value: 1.23456789,
        unit: crate::command::Unit::Length,
        approx: false,
    };
    assert_eq!(s.value_text(&reading).unwrap(), "1.2346 mm");
    assert_eq!(
        s.value_text(&FieldValue::Angle(1.0_f64.to_radians() * 1.23456789))
            .unwrap(),
        "1.235"
    );
    s.run("options");
    s.set_field("o_field_decimals", int(1));
    s.set_field("o_reading_decimals", int(2));
    s.ok();
    assert_eq!(s.value_text(&v).unwrap(), "1.2");
    assert_eq!(s.value_text(&reading).unwrap(), "1.23 mm");
    // A picked point is written with the reading decimals as well.
    let point = crate::command::Pick::Point(glam::DVec3::new(1.23456, 0.0, 0.0));
    assert_eq!(s.pick_name(&point), "(1.23, 0, 0)");
    // Not numbers: no text.
    assert!(s.value_text(&FieldValue::Bool(true)).is_none());
}

#[test]
fn the_measure_label_in_the_view_follows_the_reading_decimals() {
    use crate::measure::{item_with, Element};
    let report = item_with(
        &Element::Point(glam::DVec3::new(1.23456, 2.0, 3.0)),
        crate::units::NumberFormat::metric(2),
    );
    assert_eq!(report.overlay.labels[0].1, "(1.23, 2, 3)");
    let report = item_with(
        &Element::Point(glam::DVec3::new(1.23456, 2.0, 3.0)),
        crate::units::NumberFormat::metric(4),
    );
    assert_eq!(report.overlay.labels[0].1, "(1.2346, 2, 3)");
}

#[test]
fn language_switches_the_texts() {
    let mut s = Session::new();
    assert_eq!(tr(s.lang, "menu_tools"), "Tools");
    s.run("options");
    s.set_field("o_language", pick(&s, "o_language", "opt_lang_tr"));
    assert_eq!(s.lang, Lang::En, "not before OK");
    s.ok();
    assert_eq!(s.lang, Lang::Tr);
    assert_eq!(tr(s.lang, "menu_tools"), "Araçlar");
    // The options window itself is translated.
    assert_eq!(tr(s.lang, "options_title"), "Seçenekler");
    s.run("options");
    s.set_field("o_language", pick(&s, "o_language", "opt_lang_en"));
    s.ok();
    assert_eq!(s.lang, Lang::En);
}

#[test]
fn the_grid_view_and_snap_defaults_apply_to_a_new_session() {
    let mut options = Options::default();
    options.grid_primary = 25.0;
    options.grid_graduations = 5;
    options.snap_to_point = false;
    options.view_mode = ViewMode::Wireframe;
    options.perspective = true;
    options.background = Background::Single;
    options.language = Lang::Tr;
    let mut s = Session::new();
    s.set_options(options);
    assert_eq!(s.cx.grid.primary, 25.0);
    assert_eq!(s.cx.grid.step(), 5.0);
    assert!(!s.cx.grid.snap);
    assert_eq!(s.cx.display.mode, ViewMode::Wireframe);
    assert!(s.cx.display.perspective);
    assert_eq!(s.lang, Lang::Tr);
    // Loading them is not a change to store.
    assert!(s.take_options_change().is_none());
    // A new sketch in this session starts with that grid.
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    assert_eq!(s.cx.grid.step(), 5.0);
    assert_eq!(
        s.cx.grid.nearest(glam::DVec2::new(6.2, 1.4)),
        glam::DVec2::new(5.0, 0.0)
    );
}

#[test]
fn ok_changes_only_what_the_user_changed_and_grid_options_keep_working() {
    let mut s = Session::new();
    s.set_options(Options::default());
    // The running session's grid was set through Grid Options (a Sketcher
    // command).
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("grid_options"));
    s.set_field("f_grid_primary", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.cx.grid.primary, 50.0);
    // The view mode was chosen in the view.
    assert!(s.run("view_hidden_edges"));
    // OK in Options with only the decimals changed leaves both alone.
    s.run("options");
    s.set_field("o_field_decimals", int(2));
    s.ok();
    assert_eq!(s.cx.grid.primary, 50.0);
    assert_eq!(s.cx.display.mode, ViewMode::HiddenEdges);
    // Changing the default view mode applies it to this session as well.
    s.run("options");
    s.set_field("o_view_mode", pick(&s, "o_view_mode", "view_shading"));
    s.set_field("o_projection", pick(&s, "o_projection", "view_perspective"));
    s.ok();
    assert_eq!(s.cx.display.mode, ViewMode::Shading);
    assert!(s.cx.display.perspective);
    assert_eq!(s.cx.grid.primary, 50.0);
}

#[test]
fn reset_to_defaults_applies_on_ok_only() {
    let mut s = Session::new();
    s.run("options");
    s.set_field("o_field_decimals", int(6));
    s.set_field("o_grid_primary", FieldValue::Length(7.0));
    s.set_field("o_show_constraints", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.options().field_decimals, 6);
    s.run("options");
    s.set_field("o_reset", FieldValue::Button { enabled: true });
    assert_eq!(row(&s, "o_field_decimals"), int(3));
    assert_eq!(row(&s, "o_grid_primary"), FieldValue::Length(100.0));
    assert_eq!(row(&s, "o_show_constraints"), FieldValue::Bool(true));
    // Reset alone changes nothing.
    assert_eq!(s.options().field_decimals, 6);
    s.ok();
    assert_eq!(*s.options(), Options::default());
    assert_eq!(s.cx.grid.primary, 100.0);
    // The Cancel of a second dialog after Reset keeps the options.
    s.run("options");
    s.set_field("o_field_decimals", int(2));
    s.set_field("o_reset", FieldValue::Button { enabled: true });
    s.cancel();
    assert_eq!(*s.options(), Options::default());
}

#[test]
fn a_bad_grid_spacing_is_refused_and_the_dialog_stays() {
    let mut s = Session::new();
    s.run("options");
    s.set_field("o_grid_primary", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.active_id(), Some("options"));
    assert_eq!(s.error, Some("err_grid"));
    assert_eq!(*s.options(), Options::default());
}

#[test]
fn options_never_reach_the_document() {
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let before = s.cx.doc.to_json_at(None);
    let modified = s.cx.doc.is_modified();
    s.run("options");
    for (key, value) in [
        ("o_field_decimals", int(0)),
        ("o_grid_primary", FieldValue::Length(3.0)),
        ("o_zoom_invert", FieldValue::Bool(true)),
    ] {
        s.set_field(key, value);
    }
    s.ok();
    assert_eq!(s.cx.doc.to_json_at(None), before);
    assert_eq!(s.cx.doc.is_modified(), modified);
    // And no option is a field of the file format.
    assert!(!before.contains("field_decimals"));
}

#[test]
fn the_origin_display_option_says_what_the_view_draws() {
    let mut s = Session::new();
    // The default: arrows and corner patches.
    assert!(s.run("options"));
    assert_eq!(row(&s, "o_origin"), pick(&s, "o_origin", "opt_origin_axis"));
    s.cancel();
    let shown = s.visible();
    assert!(shown.origin_axes && !shown.plane_squares);
    assert_eq!(shown.planes.len(), 3, "the planes stay pickable");
    for (option, axes, squares) in [
        ("opt_origin_planes", false, true),
        ("opt_origin_both", true, true),
        ("opt_origin_axis", true, false),
    ] {
        assert!(s.run("options"));
        s.set_field("o_origin", pick(&s, "o_origin", option));
        s.ok();
        let shown = s.visible();
        assert_eq!(
            (shown.origin_axes, shown.plane_squares),
            (axes, squares),
            "{option}"
        );
        assert_eq!(shown.planes.len(), 3);
        assert!(
            s.take_options_change().is_some(),
            "stored with the preferences"
        );
    }
    // A hidden plane is not drawn; the arrows are shown, and the swapped
    // space shows what was hidden, so there the arrows are left out.
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("hide_show"));
    assert_eq!(s.visible().planes.len(), 2);
    assert!(s.visible().origin_axes);
    assert!(s.run("swap_visible_space"));
    let shown = s.visible();
    assert_eq!(shown.planes.len(), 1, "the hidden plane");
    assert!(!shown.origin_axes);
}

/// The part origin's X, Y, Z axes (FrameRef without a system).
fn origin_axis(part: crate::reference::FramePart) -> crate::reference::FrameRef {
    crate::reference::FrameRef::origin(part)
}

#[test]
fn hide_show_on_an_origin_arrow_hides_the_three_and_the_swapped_space_brings_them_back() {
    use crate::reference::FramePart;
    let mut s = Session::new();
    assert!(!s.enabled("hide_show"), "nothing selected");
    s.click_frame(origin_axis(FramePart::Y), false);
    assert!(s.enabled("hide_show"), "an arrow of the part origin");
    assert!(s.run("hide_show"));
    assert!(s.cx.doc.state.origin_axes_hidden);
    let shown = s.visible();
    assert!(!shown.origin_axes, "the three arrows go together");
    assert_eq!(shown.planes.len(), 3, "the planes stay");
    assert_eq!(s.checked("view_origin_axes"), Some(false));
    // Undo brings them back, redo hides them again.
    assert!(s.run("undo"));
    assert!(s.visible().origin_axes);
    assert!(s.run("redo"));
    assert!(!s.visible().origin_axes);
    // The swapped space shows them: picked there and shown again.
    assert!(s.run("swap_visible_space"));
    let shown = s.visible();
    assert!(shown.origin_axes, "hidden arrows are in the no-show space");
    assert!(shown.planes.is_empty(), "the planes are shown, not swapped");
    s.click_empty();
    s.click_frame(origin_axis(FramePart::Z), false);
    assert!(s.run("hide_show"));
    assert!(!s.cx.doc.state.origin_axes_hidden);
    assert!(
        !s.visible().origin_axes,
        "shown: no longer in the swapped space"
    );
    assert!(s.run("swap_visible_space"));
    assert!(s.visible().origin_axes);
    // An arrow and a plane at once: both switch, one undo step.
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.click_frame(origin_axis(FramePart::X), true);
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("hide_show"));
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    let shown = s.visible();
    assert!(!shown.origin_axes);
    assert_eq!(shown.planes.len(), 2);
}

#[test]
fn view_origin_axes_toggles_the_arrows_with_undo_and_is_saved() {
    let mut s = Session::new();
    assert_eq!(s.checked("view_origin_axes"), Some(true));
    let clean = s.document_text();
    assert!(!clean.contains("origin_axes_hidden"), "absent when shown");
    // No selection needed.
    assert!(s.enabled("view_origin_axes"));
    assert!(s.run("view_origin_axes"));
    assert_eq!(s.checked("view_origin_axes"), Some(false));
    assert!(!s.visible().origin_axes);
    assert!(s.cx.doc.is_modified());
    // Saved and opened again: still hidden.
    let text = s.document_text();
    assert!(text.contains("\"origin_axes_hidden\": true"));
    let mut back = Session::new();
    assert!(back.opened(&text, None));
    assert!(back.cx.doc.state.origin_axes_hidden);
    assert!(!back.visible().origin_axes);
    assert_eq!(back.checked("view_origin_axes"), Some(false));
    assert!(back.run("view_origin_axes"));
    assert!(back.visible().origin_axes);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.visible().origin_axes);
    assert!(!s.cx.doc.is_modified());
    // The option still decides first: Planes draws no arrows either way.
    let mut options = crate::options::Options::default();
    options.origin_display = crate::options::OriginDisplay::Planes;
    s.set_options(options);
    assert!(!s.visible().origin_axes);
    assert_eq!(s.checked("view_origin_axes"), Some(true));
    // Not in the Sketcher, like Hide/Show.
    let xy = s.cx.doc.state.features[0].id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    assert!(!s.enabled("view_origin_axes"));
}

/// Background: Dark gradient, Light gradient or a single colour with the
/// colour picker row, shown only for the single colour.
#[test]
fn a_single_colour_background_has_a_colour_row_and_ok_stores_it() {
    let mut s = Session::new();
    assert!(s.run("options"));
    s.set_field("o_page", pick(&s, "o_page", "o_view_appearance"));
    let has = |s: &Session| {
        let rows = s.dialog().unwrap();
        rows.iter().any(|f| f.key == "o_background_color")
    };
    assert!(!has(&s), "no colour for a gradient");
    let single = pick(&s, "o_background", "opt_bg_single");
    s.set_field("o_background", single);
    assert!(has(&s));
    assert_eq!(
        row(&s, "o_background_color"),
        FieldValue::Colour {
            rgb: crate::options::DEFAULT_SINGLE_BACKGROUND,
            default: false,
            mixed: false,
            can_default: false,
        }
    );
    s.set_field(
        "o_background_color",
        FieldValue::Colour {
            rgb: [230, 235, 240],
            default: false,
            mixed: false,
            can_default: false,
        },
    );
    s.ok();
    let o = s.options();
    assert_eq!(o.background, Background::Single);
    assert_eq!(o.background_color, [230, 235, 240]);
    assert!(o.background_is_light());
    // Light gradient.
    assert!(s.run("options"));
    s.set_field("o_page", pick(&s, "o_page", "o_view_appearance"));
    let light = pick(&s, "o_background", "opt_bg_light");
    s.set_field("o_background", light);
    assert!(!has(&s));
    s.ok();
    assert_eq!(s.options().background, Background::Light);
}
