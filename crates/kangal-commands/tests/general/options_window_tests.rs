// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Options window as a whole (docs/design/options.md): pages, search,
//! folded rows, reset, locks, export and import, the units, and the
//! settings of the workbenches with what they do.

use crate::command::{FieldValue, FileRequest, ViewRequest};
use crate::options::{table, Admin, Options, RowValue};
use crate::session::Session;
use std::sync::Arc;

const PRESS: FieldValue = FieldValue::Button { enabled: true };

fn keys(s: &Session) -> Vec<&'static str> {
    s.dialog().unwrap().iter().map(|f| f.key).collect()
}

fn choose(s: &mut Session, key: &str, option: &str) {
    let field = s.dialog_row(key).unwrap_or_else(|| panic!("no row {key}"));
    let FieldValue::Choice { options, .. } = field.value else {
        panic!("{key} is no choice");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("{option} of {options:?}"));
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn on(s: &mut Session, key: &str, on: bool) {
    s.run("options");
    s.set_field(key, FieldValue::Bool(on));
    s.ok();
    assert_eq!(s.active_id(), None, "{:?}", s.error);
}

#[test]
fn the_search_finds_folded_rows_of_every_page() {
    let mut s = Session::new();
    s.run("options");
    // Folded away on its page until asked for.
    assert!(!keys(&s).contains(&"o_undo_steps"));
    s.set_field("o_advanced", FieldValue::Bool(true));
    assert!(keys(&s).contains(&"o_undo_steps"));
    s.set_field("o_advanced", FieldValue::Bool(false));
    s.set_field_text("o_search", "undo");
    assert!(keys(&s).contains(&"o_undo_steps"));
    // Every row is found by its own label, whatever the switch says.
    for row in table::all() {
        s.set_field_text("o_search", crate::i18n::tr(s.lang, row.key));
        assert!(keys(&s).contains(&row.key), "{}", row.key);
    }
    s.set_field_text("o_search", "no such words");
    assert!(keys(&s).contains(&"o_found"));
    // Choosing a page ends the search.
    choose(&mut s, "o_page", "o_files");
    assert_eq!(s.field_text("o_search"), "");
    assert!(keys(&s).contains(&"o_backup"));
}

#[test]
fn a_row_a_page_and_everything_are_reset() {
    let mut s = Session::new();
    s.run("options");
    let zoom = FieldValue::Bool(true);
    s.set_field("o_zoom_invert", zoom);
    s.set_field("o_undo_steps", whole(50));
    s.set_field("o_live_preview", FieldValue::Bool(false));
    assert!(s.row_note("o_zoom_invert").changed);
    // A changed row is shown though it is an advanced one.
    assert!(keys(&s).contains(&"o_undo_steps"));
    s.set_field("o_undo_steps", PRESS);
    assert!(!s.row_note("o_undo_steps").changed);
    s.set_field("o_reset_page", PRESS);
    assert!(!s.row_note("o_live_preview").changed);
    assert!(s.row_note("o_zoom_invert").changed, "another page");
    s.set_field("o_reset", PRESS);
    s.ok();
    assert_eq!(*s.options(), Options::default());
}

fn whole(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 0,
    }
}

#[test]
fn a_locked_row_keeps_the_administrators_value() {
    let admin =
        Admin::from_json(r#"{"options": {"length_unit": "in"}, "locked": ["length_unit"]}"#);
    let mut s = Session::new();
    s.set_options(Options::from_layers("", Arc::new(admin.unwrap())));
    s.run("options");
    let note = s.row_note("o_length_unit");
    assert!(note.locked && !note.changed);
    choose(&mut s, "o_length_unit", "opt_unit_mm");
    s.set_field("o_zoom_invert", FieldValue::Bool(true));
    s.ok();
    assert!(s.options().zoom_invert);
    let row = table::row("length_unit").unwrap();
    assert_eq!(s.options().value(row), s.options().default_of(row));
}

#[test]
fn settings_travel_in_a_file_and_an_import_waits_for_ok() {
    let mut s = Session::new();
    on(&mut s, "o_zoom_invert", true);
    s.run("options");
    s.set_field("o_export", PRESS);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file to write");
    };
    let text = String::from_utf8(bytes).unwrap();
    let mut other = Session::new();
    other.run("options");
    other.set_field("o_import", PRESS);
    assert!(matches!(
        other.cx.file_request.take(),
        Some(FileRequest::Text {
            field: "o_settings_file",
            extensions: &["json"],
        })
    ));
    other.text_file("o_settings_file", "", "not a file");
    assert_eq!(other.error, Some("err_opt_file"));
    other.text_file("o_settings_file", "", &text);
    assert!(!other.options().zoom_invert, "not before OK");
    other.ok();
    assert!(other.options().zoom_invert);
}

#[test]
fn a_unit_system_sets_the_units_and_no_value_of_the_part() {
    let mut s = Session::new();
    let before = s.cx.doc.to_json_at(None);
    s.run("options");
    choose(&mut s, "o_unit_system", "opt_system_ft");
    s.ok();
    let shown = s.value_text(&FieldValue::Length(304.8 + 76.2)).unwrap();
    assert!(shown.starts_with("1'"), "{shown}");
    assert_eq!(s.cx.doc.to_json_at(None), before);
    // One unit changed: the system reads as an own choice.
    s.run("options");
    choose(&mut s, "o_length_unit", "opt_unit_cm");
    let row = s.dialog_row("o_unit_system").unwrap();
    let FieldValue::Choice { options, selected } = row.value else {
        panic!("{row:?}");
    };
    assert_eq!(options[selected], "opt_system_own");
}

/// Opening and accepting a dialog that shows a rounded value changes
/// nothing, in any unit.
#[test]
fn a_field_left_as_it_was_keeps_the_exact_value() {
    let mut o = Options::default();
    for (name, value) in [("length_unit", "ft-in"), ("inch_fraction", "16")] {
        let row = table::row(name).unwrap_or_else(|| panic!("no {name}"));
        let value = row.read(&value.into());
        o.set(row, &value.unwrap_or_else(|| panic!("{name}")))
            .unwrap();
    }
    let f = o.number_format();
    for mm in [123.456789, 0.1, 25.4 / 3.0, -871.23] {
        let text = f.number(crate::units::Quantity::Length, mm);
        let back = f.parse_over(crate::params::ParamKind::Length, &text, mm);
        assert_eq!(back, Ok(mm), "{text}");
    }
}

#[test]
fn the_sketcher_settings_reach_the_running_session() {
    let mut s = Session::new();
    on(&mut s, "o_grid_display", false);
    assert!(!s.cx.grid.display);
    on(&mut s, "o_geometrical", false);
    assert!(!s.cx.grid.geometric);
    // A choice in the palette stays when another setting changes.
    s.cx.grid.display = true;
    on(&mut s, "o_dimensional", false);
    assert!(s.cx.grid.display && !s.cx.grid.dimensional);
}

#[test]
fn the_view_turns_to_a_sketch_only_if_wanted() {
    for square in [true, false] {
        let mut s = Session::new();
        on(&mut s, "o_square_view", square);
        s.click_empty();
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        assert!(s.cx.active_sketch.is_some());
        let turned = matches!(s.cx.last_view_request(), Some(ViewRequest::NormalTo(_)));
        assert_eq!(turned, square);
    }
}

#[test]
fn delete_asks_always_if_wanted() {
    for ask in [false, true] {
        let mut s = Session::new();
        on(&mut s, "o_delete_ask", ask);
        on(&mut s, "o_delete_children", !ask);
        let set = s.cx.doc.add_geometrical_set();
        s.click(set, false);
        s.run("delete");
        assert_eq!(s.active_id(), ask.then_some("delete"));
        if ask {
            let all = s.dialog_row("f_delete_all").unwrap();
            assert_eq!(all.value, FieldValue::Bool(false));
        }
    }
}

/// Every declared default is a value of its row, and a row says in words
/// what it does or stands for.
#[test]
fn every_setting_reads_back_what_it_writes() {
    let o = Options::default();
    for row in table::all() {
        let value = o.value(row);
        if row.over.is_none() {
            let stored = row.write(&value).unwrap_or_else(|| panic!("{}", row.key));
            assert_eq!(row.read(&stored), Some(value.clone()), "{}", row.key);
        }
        if !matches!(value, RowValue::Text(_)) {
            let text = table::value_text(&o, row, &value, crate::i18n::Lang::En);
            assert!(!text.is_empty(), "{}", row.key);
        }
    }
}

#[test]
fn a_pad_starts_with_the_length_of_the_options() {
    let mut s = Session::new();
    let row = table::row("pad_length").expect("a row");
    let mut o = Options::default();
    o.set(row, &RowValue::Number(35.0)).unwrap();
    s.set_options(o);
    s.run("pad");
    let length = s.dialog_row("f_length").expect("a row");
    assert_eq!(length.value, FieldValue::Length(35.0));
}
