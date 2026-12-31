// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table text, cells, conditions and rule statements (docs/design/
//! design-table.md), without a session.

use super::condition;
use super::rule;
use super::table::{self, TableError};
use super::{ParamId, ParamKind, ParamRef};

#[test]
fn table_text_reads_tabs_semicolons_commas_and_quotes() {
    for text in [
        "Size\tBore (mm)\n\"A, small\"\t30\n",
        "Size;Bore (mm)\n\"A, small\";30\n",
        "\u{feff}Size,Bore (mm)\r\n\"A, small\",30\r\n\r\n",
    ] {
        let (columns, rows) = table::read_text(text).unwrap();
        assert_eq!(columns, ["Size", "Bore (mm)"], "{text:?}");
        assert_eq!(rows, [["A, small".to_owned(), "30".to_owned()]], "{text:?}");
        let again = table::write_text(&columns, &rows, ',');
        assert_eq!(table::read_text(&again).unwrap(), (columns, rows));
    }
}

#[test]
fn table_text_refusals() {
    assert_eq!(table::read_text("A,B\n"), Err(TableError::Empty));
    assert_eq!(
        table::read_text("A,B\n1,2,3\n"),
        Err(TableError::TooManyCells(1))
    );
    assert_eq!(
        table::read_text("A (mm),A\n1,2\n"),
        Err(TableError::Duplicate("A".into()))
    );
    assert_eq!(table::read_text("A,\n1,2\n"), Err(TableError::NoName(2)));
    assert_eq!(table::read_text("A\n\"1\n"), Err(TableError::Quote));
}

#[test]
fn cells_take_the_unit_of_the_header_or_their_own() {
    let value = |h, c, k| table::cell_value(h, c, k);
    assert_eq!(value("L (cm)", "3", ParamKind::Length), Ok(30.0));
    assert_eq!(value("L (cm)", "5mm", ParamKind::Length), Ok(5.0));
    assert_eq!(value("L", "-2", ParamKind::Length), Ok(-2.0));
    assert!(value("L (mm)", "3", ParamKind::Angle).is_err());
    assert!(value("L", "wide", ParamKind::Length).is_err());
    assert!(value("N", "2.5", ParamKind::Integer).is_err());
}

#[test]
fn conditions_and_rules_print_what_they_parse() {
    let names = |n: &str| match n {
        "A" => Some(ParamRef::User(ParamId(1))),
        "B" => Some(ParamRef::User(ParamId(2))),
        _ => None,
    };
    let show = |r: &ParamRef| match r {
        ParamRef::User(ParamId(1)) => "A".to_owned(),
        _ => "B".to_owned(),
    };
    for text in [
        "A > 3mm",
        "(A + B) * 2 <= 10 and not (A == B or B <> 1)",
        "A < 1 or B >= 2 and A == 3",
    ] {
        let cond = condition::parse(text, &names).unwrap();
        assert_eq!(cond.print(&show), text);
    }
    assert!(condition::parse("A + 1", &names).is_err());
    let text = "if A > 1 {\n  B = 2\n} else if A < 0 {\n  B = 3\n} else {\n  B = A * 2\n}";
    let statements = rule::parse(text, &names).unwrap();
    assert_eq!(rule::print(&statements, &show), text);
    // The stored form (references by id) reads back.
    let stored = rule::print(&statements, &super::expr::stored_ref);
    assert_eq!(rule::parse(&stored, &|_| None).unwrap(), statements);
    assert!(rule::parse("if A > 1 { B = 2", &names).is_err());
}
