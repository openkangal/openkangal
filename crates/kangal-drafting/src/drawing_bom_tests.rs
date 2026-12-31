// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a bill of material: labels, order, columns and pieces.

use super::*;

fn row(name: &str, quantity: usize, number: Option<&str>, level: usize) -> BomRow {
    BomRow {
        part_number: name.into(),
        quantity,
        key: name.to_lowercase(),
        number: number.map(str::to_owned),
        level,
        ..BomRow::default()
    }
}

fn column(t: &Table, k: usize) -> Vec<&str> {
    t.rows.iter().map(|r| r[k].as_str()).collect()
}

#[test]
fn a_row_says_its_number_or_its_place() {
    let places = [
        row("Frame", 1, None, 0),
        row("Gearbox", 2, None, 0),
        row("Case", 1, None, 1),
        row("Bolt", 8, None, 1),
        row("Jig", 1, None, 0),
    ];
    assert_eq!(labels(&places), ["1", "2", "2.1", "2.2", "3"]);
    let mut numbered = places.to_vec();
    numbered[1].number = Some("P-101".into());
    assert_eq!(labels(&numbered), ["-", "P-101", "P-101.1", "P-101.2", "-"]);
    assert!(labels(&[]).is_empty());
}

#[test]
fn each_level_is_put_in_order_by_itself() {
    let rows = [
        row("Pump", 1, Some("P-10"), 0),
        row("Wheel", 1, None, 1),
        row("Case", 1, None, 1),
        row("Bolt", 4, Some("P-9"), 0),
        row("Cap", 1, None, 0),
    ];
    let names = |order| {
        let look = BomLook {
            order,
            levels: true,
            ..BomLook::default()
        };
        let t = table(&rows, &look, &[], &BTreeMap::new());
        let names = column(&t, 1);
        names[1..]
            .iter()
            .map(|n| n.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let by_number = names(BomOrder::Number);
    assert_eq!(by_number, ["Bolt", "Pump", "Wheel", "Case", "Cap"]);
    let by_part = names(BomOrder::PartNumber);
    assert_eq!(by_part, ["Bolt", "Cap", "Pump", "Case", "Wheel"]);
}

#[test]
fn columns_are_typed_and_written_back() {
    let text = "Number, part number = Name : 40, Supplier, Total Mass : 22.5";
    let columns = BomLook::read_columns(text).unwrap();
    assert_eq!(columns[1].source, "Part Number");
    assert_eq!(columns[1].title.as_deref(), Some("Name"));
    assert_eq!((columns[1].width, columns[2].width), (Some(40.0), None));
    let look = BomLook {
        columns,
        ..BomLook::default()
    };
    let again = "Number, Part Number = Name : 40, Supplier, Total Mass : 22.5";
    assert_eq!(look.columns_text(), again);
    assert_eq!(BomLook::read_columns(" , "), Ok(Vec::new()));
    for bad in ["Mass : wide", "Mass : 0", "Mass : -3"] {
        assert_eq!(BomLook::read_columns(bad), Err("err_drw_bom_width"));
    }
    assert_eq!(BomLook::read_columns("= Name"), Err("err_drw_bom_column"));

    let mut bolt = row("Bolt", 8, None, 0);
    bolt.texts.insert("Supplier".into(), "Acme".into());
    let cells = [("Bolt".to_owned(), vec!["zinc".to_owned()])].into();
    let t = table(&[bolt], &look, &["Finish".to_owned()], &cells);
    assert_eq!(
        t.rows[0],
        ["Number", "Name", "Supplier", "Total Mass", "Finish"]
    );
    assert_eq!(t.rows[1], ["1", "Bolt", "Acme", "", "zinc"]);
}

#[test]
fn a_long_list_goes_on_beside_itself() {
    let rows: Vec<BomRow> = (0..7).map(|i| row(&format!("A{i}"), 1, None, 0)).collect();
    let whole = table(&rows, &BomLook::default(), &[], &BTreeMap::new());
    let widths = whole.column_widths(&Style::default());
    assert_eq!(pieces(whole.clone(), 0, &Style::default()).len(), 1);
    assert_eq!(pieces(whole.clone(), 7, &Style::default()).len(), 1);
    let split = pieces(whole, 3, &Style::default());
    let counts: Vec<usize> = split.iter().map(|(_, t)| t.rows.len()).collect();
    assert_eq!(counts, [4, 4, 2], "a header each");
    assert_eq!(split[2].1.rows[1][1], "A6");
    let step = widths.iter().sum::<f64>() + SPLIT_GAP;
    assert!((split[2].0.x - 2.0 * step).abs() < 1e-9);
}
