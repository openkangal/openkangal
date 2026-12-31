// SPDX-License-Identifier: AGPL-3.0-or-later
//! Manufacturing Check, Shop Values and the drawer, driven like a user
//! (docs/design/manufacturability.md).

use crate::command::{FieldValue, FileRequest};
use crate::session::Session;
use crate::steps::*;
use crate::workspace::Workspace;

fn block(s: &mut Session) {
    from_rectangle(s, [(0.0, 0.0), (60.0, 40.0)], "pad", 3.0, false);
}

/// Gives every price a value: 60 for an hour, 4 for a kilogram, a mould 8000.
fn ask_prices(s: &mut Session) {
    assert!(s.run("make_shop"));
    let rows = s.sheet("f_make_values").rows;
    let prices = rows.iter().filter(|r| r.cells.len() > 5);
    let prices = prices.map(|r| (r.cells[0].text.clone(), r.cells[2].text.clone()));
    for (n, (_, unit)) in prices.collect::<Vec<_>>().into_iter().enumerate() {
        let priced = |r: &&crate::command::SheetRow| r.cells.len() > 5;
        let all = s.sheet("f_make_values").rows;
        let at = all
            .iter()
            .position(|r| Some(r) == all.iter().filter(priced).nth(n));
        let value = match unit.as_str() {
            "h" => "60",
            "kg" | "m²" => "4",
            _ => "8000",
        };
        s.set_field_text(&format!("f_make_values[#{}, Value]", at.unwrap()), value);
        assert_eq!(s.error, None);
    }
    s.ok();
}

/// The last cell of a row: its cost.
fn cost(s: &Session, words: &str) -> f64 {
    let row = row_of(s, "f_make_ways", words).expect(words);
    let text = s.list_rows("f_make_ways")[row].text.clone().unwrap();
    text.rsplit('\t').next().unwrap().parse().unwrap()
}

#[test]
fn every_way_stands_beside_the_others() {
    // Prices are dated by the clock, which the program sets when it starts.
    kangal_core::platform::use_system_clock();
    let mut s = Session::new();
    ask_prices(&mut s);
    block(&mut s);
    assert!(s.run("make_check"));
    // Three ways to machine, three to print, two to mould; it is no sheet.
    assert_eq!(s.list_rows("f_make_ways").len(), 8);
    let (one, mould) = (cost(&s, "Milling, 3 axes\t"), cost(&s, "Plastic moulding"));
    assert!(mould > one, "a mould for ten pieces");
    let printed = row_of(&s, "f_make_ways", "Printing in resin").unwrap();
    choose(&mut s, "f_make_ways", printed);
    s.set_field_text("f_make_rests[Pieces in a batch, Value]", "100000");
    assert_eq!(s.error, None);
    assert!(cost(&s, "Plastic moulding") < cost(&s, "Milling, 3 axes\t"));
    // Into the check of the way chosen, with the values typed here.
    s.press("f_make_open");
    assert_eq!(s.active_id(), Some("make_printing"));
    let dialog = s.dialog().unwrap();
    let way = dialog.iter().find(|f| f.key == "f_make_way").unwrap();
    assert!(matches!(way.value, FieldValue::Choice { selected: 1, .. }));
    assert!(s.field_text("f_make_price").contains("100000"));
    // From when the prices are is said: of one day, or from one to another
    // when those typed here are younger than the ones it came with.
    let said = s.field_text("f_make_price");
    let dated = said.contains("Prices of 20") || said.contains("Prices from 20");
    assert!(dated, "{said}");
}

#[test]
fn the_values_of_the_shop_are_kept_and_travel_as_a_file() {
    let mut s = Session::new();
    assert!(s.run("make_shop"));
    s.set_field_text("f_make_shop_name", "Hall 2");
    s.set_field_text("f_make_values[Smallest end mill, Value]", "6");
    assert_eq!(s.error, None);
    assert!(s.field_text("f_make_origin").contains("https://"));
    s.press("f_make_shop_save");
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file is written");
    };
    assert_eq!(extension, "kshop");
    s.ok();
    assert_eq!(s.error, None);

    // Kept for the next time, and back to the usual value.
    assert!(s.run("make_shop"));
    assert_eq!(s.field_text("f_make_shop_name"), "Hall 2");
    s.press("f_make_all_usual");
    s.ok();

    let mut other = Session::new();
    assert!(other.run("make_shop"));
    other.text_file("f_make_shop_file", "a.kshop", "no shop");
    assert_eq!(other.error, Some("err_make_shop_file"));
    let text = String::from_utf8(bytes).unwrap();
    other.text_file("f_make_shop_file", "a.kshop", &text);
    assert_eq!(other.error, None);
    let sheet = other.sheet("f_make_values");
    let mill = sheet
        .rows
        .iter()
        .find(|r| r.cells[0].text == "Smallest end mill");
    assert!(mill.unwrap().cells[1].text.starts_with('6'));
}

#[test]
fn a_row_of_the_drawer_opens_the_tab_and_the_check() {
    let mut ws = Workspace::new();
    for id in kangal_core::start_manufacturing::checks() {
        assert!(ws.start_check(id), "{id}");
        assert_eq!(ws.ribbon_tab(), Some("tab_manufacturing"));
        assert_eq!(ws.start_shown().map(|e| e.name), Some("wb_manufacturing"));
        assert_eq!(ws.active_id(), Some(id));
        ws.cancel();
    }
    assert_eq!(kangal_core::start_manufacturing::checks().count(), 6);
    assert!(!ws.start_check("pad"), "only the checks");
}
