// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of a design table keep their numbers (table_rows.rs).

use super::table::{read_text, DesignTable};
use super::ParamId;

fn table(text: &str) -> DesignTable {
    let (columns, rows) = read_text(text).unwrap();
    DesignTable {
        id: ParamId(1),
        name: "DesignTable.1".into(),
        comment: String::new(),
        columns,
        rows,
        links: Vec::new(),
        row: ParamId(2),
        row_ids: Vec::new(),
        rows_made: 0,
        file: None,
        extra: Default::default(),
    }
}

fn take(t: &mut DesignTable, text: &str) {
    let (columns, rows) = read_text(text).unwrap();
    t.take_rows(columns, rows);
}

#[test]
fn a_named_row_keeps_its_number_when_the_table_is_sorted_or_cut() {
    let mut t = table("Name;Length (mm)\nS;150\nM;200\nL;250\n");
    assert_eq!(t.ids(), [1, 2, 3]);
    assert!(t.row_ids.is_empty(), "nothing to keep yet");
    take(&mut t, "Name;Length (mm)\nL;250\nM;210\nS;150\n");
    assert_eq!(t.ids(), [3, 2, 1]);
    assert_eq!((t.row_at(3), t.row_name(0)), (Some(0), "L".to_owned()));
    // M goes, and no row added later gets its number. S stands where M
    // stood: its name goes before its place.
    take(&mut t, "Name;Length (mm)\nL;250\nS;150\n");
    assert_eq!((t.ids(), t.row_at(2)), (vec![3, 1], None));
    take(&mut t, "Name;Length (mm)\nL;250\nXL;300\nS;150\n");
    assert_eq!(t.ids(), [3, 4, 1]);
}

#[test]
fn a_renamed_row_stays_the_row_at_its_place() {
    let mut t = table("Name;Length (mm)\nS;150\nL;250\n");
    take(&mut t, "Name;Length (mm)\nS;150\nLong;250\n");
    assert_eq!(t.ids(), [1, 2]);
    assert_eq!(t.row_name(1), "Long");
}

#[test]
fn rows_without_names_are_told_by_their_cells() {
    let mut t = table("Bore;Wall\n10;2\n10;3\n");
    // Two rows with one bore: the wall tells them apart and names them.
    assert_eq!(t.name_column(), Some(1));
    t.rows.push(vec!["10".into(), "3".into()]);
    assert_eq!(t.name_column(), None);
    assert_eq!(t.row_name(2), "Row 3");
    take(&mut t, "Bore;Wall\n10;3\n10;3\n10;2\n");
    // The second did not move; the others are found by their cells.
    assert_eq!(t.ids(), [3, 2, 1]);
}
