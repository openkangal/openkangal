// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::import::idf::{Placed, Shape};
use glam::DVec2;

fn words() -> Words {
    Words {
        format: NumberFormat::metric(4),
        lang: Lang::En,
    }
}

const PASTED: &str = "Part\tX\tY\tTurned\tSide\tLength\tWidth\tHeight\tPower\n\
                      U1\t10\t20\t90\ttop\t5\t4\t1.5\t0.8\n\
                      U2\t30\t20\t\tbottom\t7\t7\t\t2\n";

#[test]
fn a_table_from_a_spreadsheet_is_taken() {
    let w = words();
    let rows = paste(&[], Shown::Heat, PASTED, &w).unwrap();
    assert_eq!(rows.len(), 2);
    let get = |r: &Row, id: &str| r.part.settings.get(id);
    assert_eq!(rows[0].name, "U1");
    assert!((get(&rows[0], "turned") - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!((get(&rows[1], "side"), get(&rows[1], "power")), (1.0, 2.0));
    // An empty cell leaves what is usual; the same names again change parts.
    assert_eq!(get(&rows[1], "height"), 1.5);
    let again = paste(&rows, Shown::Heat, "U2;31;20", &w).unwrap();
    assert_eq!(again.len(), 2);
    assert_eq!((get(&again[1], "x"), get(&again[1], "power")), (31.0, 2.0));
    // A line in the middle that is no part is told, and nothing is taken.
    let bad = format!("{PASTED}U3\there\t2\n");
    assert_eq!(
        paste(&rows, Shown::Heat, &bad, &w),
        Err("err_ana_board_line")
    );
}

#[test]
fn cells_are_typed_one_by_one() {
    let w = words();
    let mut rows = paste(&[], Shown::Heat, PASTED, &w).unwrap();
    let s = sheet(&rows, Shown::Joints, &w);
    assert_eq!(s.columns.len(), 7);
    assert_eq!(s.rows[0].cells[1].options.len(), 5);
    let leads = s.rows[0].cells[1].options[2].clone();
    assert_eq!(set(&mut rows, Shown::Joints, (0, 1), &leads, &w), Ok(()));
    assert_eq!(rows[0].part.settings.chosen("joined"), "leads");
    assert!(set(&mut rows, Shown::Heat, (0, 8), "-1", &w).is_err());
    assert!(set(&mut rows, Shown::Heat, (0, 0), "U2", &w).is_err());
    assert_eq!(set(&mut rows, Shown::Heat, (0, 0), "U7", &w), Ok(()));
    assert_eq!(free_name(&rows, "U2"), "U21");
}

#[test]
fn a_board_file_puts_its_parts_into_the_table() {
    let kind = ("so8".to_owned(), "amp".to_owned());
    let board = BoardFile {
        placed: vec![Placed {
            kind: kind.clone(),
            name: "U1".into(),
            at: DVec2::new(10.0, 5.0),
            lifted: 0.0,
            turned: 0.0,
            below: true,
        }],
        ..BoardFile::default()
    };
    let alone = of_file(&[], &board, &Library::new());
    assert_eq!(alone[0].part.settings.get("x"), 10.0);
    let shape = Shape {
        bounds: [DVec2::ZERO, DVec2::new(5.0, 4.0)],
        height: 1.75,
        power: Some(0.85),
        to_board: Some(38.5),
        ..Shape::default()
    };
    let library: Library = [(kind, shape)].into_iter().collect();
    // The library read afterwards fills in what it knows.
    let whole = of_file(&alone, &board, &library);
    assert_eq!(whole.len(), 1);
    let s = &whole[0].part.settings;
    assert_eq!((s.get("x"), s.get("y")), (7.5, 7.0));
    assert_eq!(
        (s.get("power"), s.get("to_board"), s.get("to_case")),
        (0.85, 38.5, 10.0)
    );
}
