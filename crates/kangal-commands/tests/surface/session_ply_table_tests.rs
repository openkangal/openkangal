// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies told over zones, stairs, an order from numbers, seams for the roll,
//! and what is read from them: the thickness map, the kit list, the contours in
//! space, the plies cut after curing (docs/design/composites.md).

use crate::command::{FieldValue, FileRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::Layup;
use crate::session::Session;
use crate::steps::*;

/// The dialog open on a flat sheet of 200 (x) by 100 (z), 0 degrees along x.
fn dialog(s: &mut Session) {
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let across = id_of(s, "yz plane");
    s.click(across, false);
}

/// A rectangle on the sheet, from and to in x and z.
fn field(s: &mut Session, x: [f64; 2], z: [f64; 2]) -> FeatureId {
    let corners = [
        (z[0], x[0]),
        (z[1], x[0]),
        (z[1], x[1]),
        (z[0], x[1]),
        (z[0], x[0]),
    ];
    let around = corners.map(|(a, b)| v(a, b));
    sketch_on(s, "zx plane", &run_of_lines(&around))
}

fn layup(s: &Session, id: FeatureId) -> &Layup {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Layup(x) => x,
        other => panic!("no layup: {other:?}"),
    }
}

fn choose(s: &mut Session, key: &str, row: usize) {
    let selected = Some(row);
    s.set_field(key, FieldValue::Table { rows: 9, selected });
}

/// The cells of the rows of a list.
fn cells(s: &Session, key: &str) -> Vec<Vec<String>> {
    let text = |r: &crate::command::ListRow| r.text.clone().expect("words");
    let split = |t: String| t.split('\t').map(str::to_owned).collect();
    s.list_rows(key).iter().map(text).map(split).collect()
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or_else(|_| panic!("no number: {text}"))
}

fn text_of(s: &mut Session, ending: &str) -> String {
    match s.cx.file_request.take() {
        Some(FileRequest::Export {
            extension, bytes, ..
        }) if extension == ending => String::from_utf8(bytes).unwrap(),
        other => panic!("no {ending}: {other:?}"),
    }
}

/// Three zones side by side; the second is without the 90, the third without
/// the 0 as well.
#[test]
fn a_table_of_plies_over_three_zones() {
    let mut s = Session::new();
    let zones = [[0.0, 120.0], [120.0, 180.0], [180.0, 200.0]];
    let around = zones.map(|x| field(&mut s, x, [0.0, 100.0]));
    dialog(&mut s);
    s.set_field("f_layup_by", choice(2));
    for (n, contour) in around.into_iter().enumerate() {
        if n > 0 {
            s.press("f_layup_add");
        }
        choose(&mut s, "f_layup_zones", n);
        into_box(&mut s, "f_layup_contour");
        s.click(contour, false);
    }
    // Rows 45, -45, 0, 90, 90, 0, -45, 45; column 4 is the second zone.
    assert_eq!(s.sheet("f_layup_table").rows.len(), 8);
    for cell in ["#3, #4", "#4, #4", "#3, #5", "#4, #5", "#2, #5", "#5, #5"] {
        s.set_field_text(&format!("f_layup_table[{cell}]"), "");
        assert_eq!(s.error, None);
    }
    let laminate = |s: &Session, n: usize| s.sheet("f_layup_zones").rows[n].cells[1].text.clone();
    assert_eq!(laminate(&s, 1), "[45/-45/0]s");
    assert_eq!(laminate(&s, 2), "[45/-45]s");
    // Two borders; at the first the 90 end, at the second the 0.
    let borders = s.sheet("f_layup_borders");
    assert_eq!(borders.rows.len(), 2);
    assert_eq!(borders.rows[0].cells[6].text, "");
    // The table goes out and comes back.
    s.press("f_layup_table_save");
    let table = text_of(&mut s, "csv");
    assert!(table.starts_with("ply;material;angle;Zone.1;Zone.2;Zone.3\n"));
    assert!(table.contains(";0;1;1;\n"));
    s.text_file("f_layup_table", "D:/plies.csv", &table);
    assert_eq!(s.field_text("f_layup_note"), "");
    s.text_file("f_layup_table", "D:/plies.csv", "ply;material;angle;Rib\n");
    assert!(s.field_text("f_layup_note").contains("Rib"));
    let id = ok(&mut s);
    let again = round_trip(&mut s, id);
    assert_eq!(layup(&again, id), layup(&s, id));

    // Each pair ends at its border: nothing runs over it.
    assert!(s.run("cmp_thickness"));
    let map = cells(&s, "f_cmp_map");
    let found: Vec<[f64; 3]> = map
        .iter()
        .map(|r| [1, 2, 3].map(|c| number(&r[c])))
        .collect();
    let wanted = [
        [8.0, 1.0, 12_000.0],
        [6.0, 0.75, 6000.0],
        [4.0, 0.5, 2000.0],
    ];
    for (a, b) in found.iter().zip(wanted) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 0.1), "{found:?}");
    }
    assert_eq!(found.len(), 3);
}

#[test]
fn stairs_and_an_order_from_numbers() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_counts", "0: 10, 45: 4, -45: 4, 90: 2");
    s.press("f_layup_find_order");
    assert_eq!(s.field_text("f_layup_note"), "");
    assert_eq!(s.field_text("f_layup_rules"), "All kept");
    assert_eq!(s.sheet("f_layup_plies").rows.len(), 20);
    s.set_field_text("f_layup_counts", "0: 18, 45: 2, -45: 2");
    s.press("f_layup_find_order");
    assert!(s.field_text("f_layup_note").contains("equal layers"));

    s.set_field_text("f_layup_laminate", "[0_4]");
    choose(&mut s, "f_layup_plies", 0);
    s.set_field("f_layup_stair_step", FieldValue::Length(5.0));
    s.press("f_layup_stairs");
    let id = ok(&mut s);
    let back: Vec<f64> = layup(&s, id).plies.iter().map(|p| p.back).collect();
    assert_eq!(back, [0.0, 5.0, 10.0, 15.0]);
    assert!(s.run("cmp_ply_book"));
    let areas: Vec<f64> = cells(&s, "f_cmp_book")
        .iter()
        .map(|r| number(&r[3]))
        .collect();
    for (a, b) in areas.iter().zip([20_000.0, 17_100.0, 14_400.0, 11_900.0]) {
        assert!((a - b).abs() < 1.0, "{areas:?}");
    }
}

/// `[0_2]` on 200 x 100 from a roll 60 wide, pieces of 20 and more: the first
/// ply has one seam in the middle, the second two of them 20 beside it.
/// Also a field in the middle that nothing uses yet.
fn wide() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    let bolt = field(&mut s, [90.0, 110.0], [45.0, 55.0]);
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0_2]");
    s.set_field_text("f_layup_values[#22, #1]", "60");
    assert_eq!(s.error, None);
    s.set_field("f_layup_seams", FieldValue::Bool(true));
    s.set_field("f_layup_seams_least", FieldValue::Length(20.0));
    let id = ok(&mut s);
    (s, id, bolt)
}

#[test]
fn a_ply_wider_than_its_roll_is_divided() {
    let (mut s, id, bolt) = wide();
    assert_eq!(layup(&s, id).joint, 20.0);
    s.activate(id);
    let said = s.field_text("f_layup_seams_said");
    assert!(
        said.contains("Ply.1: 1") && said.contains("Ply.2: 2"),
        "{said}"
    );
    assert!(said.contains("20"), "{said}");
    s.cancel();
    assert!(s.run("cmp_ply_book"));
    let rows = cells(&s, "f_cmp_book");
    assert_eq!(rows.len(), 5);
    let across = |r: &Vec<String>| number(r[5].split(" x ").nth(1).unwrap());
    let mut sizes: Vec<f64> = rows.iter().map(across).collect();
    sizes.sort_by(f64::total_cmp);
    for (a, b) in sizes.iter().zip([40.0, 40.0, 60.0, 60.0, 60.0]) {
        assert!((a - b).abs() < 0.1, "{sizes:?}");
    }
    s.cancel();

    // A field in the middle is kept free: no place is left for one seam.
    s.activate(id);
    into_box(&mut s, "f_layup_keep");
    s.click(bolt, false);
    assert!(s.field_text("f_layup_in_fields").contains("No ply"));
    let said = s.field_text("f_layup_seams_said");
    assert!(said.contains("Ply.1: 2"), "{said}");
}

#[test]
fn patterns_lie_on_their_roll() {
    let (mut s, ..) = wide();
    assert!(s.run("cmp_roll"));
    assert_eq!(s.field_text("f_cmp_note"), "");
    let rolls = cells(&s, "f_cmp_rolls");
    assert_eq!((rolls.len(), rolls[0][1].as_str()), (1, "5"));
    // Five pieces of 200, none beside another, with four gaps of 5.
    assert!((number(&rolls[0][3]) - 1020.0).abs() < 1.0, "{rolls:?}");
    let kit = cells(&s, "f_cmp_kit");
    assert_eq!((kit.len(), kit[0][1].as_str()), (5, "Ply.1-1"));
    s.press("f_cmp_roll_save");
    assert!(text_of(&mut s, "dxf").contains("Ply.2-3"));
}

/// A square of 20 milled through the finished part.
#[test]
fn the_ply_book_says_what_a_pocket_leaves() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0/90]");
    ok(&mut s);
    let square = field(&mut s, [90.0, 110.0], [40.0, 60.0]);
    s.click(square, false);
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(12.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    assert!(s.field_text("f_cmp_later").contains("Pocket.1"));
    let rows = cells(&s, "f_cmp_book");
    for r in &rows {
        assert!((number(&r[3]) - 20_000.0).abs() < 1.0, "{r:?}");
        assert!((number(&r[8]) - 19_600.0).abs() < 5.0, "{r:?}");
    }
    // The second ply lies on the first.
    s.press("f_cmp_contours");
    let text = text_of(&mut s, "csv");
    let points = |ply: &str| text.lines().filter(|l| l.starts_with(ply)).count();
    assert_eq!((points("Ply.1;"), points("Ply.2;")), (5, 5));
    s.cancel();
    // Nothing is left in the middle of the pocket.
    assert!(s.run("cmp_core_sample"));
    assert!(s.field_text("f_cmp_later").contains("2 layers fewer"));
}
