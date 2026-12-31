// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of materials and curves as rows of text.

use crate::csv::{read_materials, read_points, write_materials, write_points};
use crate::*;

#[test]
fn basic_values_go_out_and_come_back() {
    let steel = builtin::find("Steel C45").unwrap();
    let back = read_materials(&write_materials(std::slice::from_ref(&steel)), "Sheet").unwrap();
    assert_eq!(back.refused, []);
    let [m] = &back.materials[..] else {
        panic!("{back:?}")
    };
    assert_eq!(
        (&m.name, m.family, &m.group),
        (&steel.name, steel.family, &steel.group)
    );
    assert_eq!(m.description, steel.description);
    let near = |a: f64, b: f64| assert!((a - b).abs() <= 1e-12 * b.abs(), "{a} {b}");
    let (a, b) = (
        m.basic_at(ROOM_TEMPERATURE),
        steel.basic_at(ROOM_TEMPERATURE),
    );
    near(a.expansion, b.expansion);
    assert_eq!(
        (a.density, a.young, a.yield_strength),
        (7850.0, 210_000.0, b.yield_strength)
    );
    assert_eq!(m.quality(Property::Density), Some(Quality::User));
}

#[test]
fn a_spreadsheet_with_decimal_commas_and_other_units_is_read() {
    let text = "Name;Density [g/cm3];Young's modulus [GPa];Poisson;Colour\n\
                Our alloy;2,71;69,5;0,33;blue\n\
                \n\
                Broken;-1;70;0,3;\n\
                Typo;2,7;7O;0,3;\n";
    let rows = read_materials(text, "Sheet").unwrap();
    assert_eq!(rows.materials.len(), 1);
    let b = rows.materials[0].basic_at(ROOM_TEMPERATURE);
    assert!((b.density - 2710.0).abs() < 1e-9 && (b.young - 69_500.0).abs() < 1e-9);
    assert_eq!(b.poisson, 0.33);
    let lines: Vec<usize> = rows.refused.iter().map(|r| r.0).collect();
    assert_eq!(lines, [4, 5]);
    assert_eq!(read_materials("a,b\n1,2\n", ""), None);
}

#[test]
fn points_are_read_from_every_usual_shape() {
    let points = [[20.0, 210_000.0], [100.0, 205_500.5]];
    let text = write_points(["Temperature", "Young's modulus, MPa"], &points);
    assert_eq!(read_points(&text), Ok(points.to_vec()));
    assert_eq!(read_points("20 210000\n100 205500.5"), Ok(points.to_vec()));
    assert_eq!(
        read_points("20\t210000\r\n100\t205500,5\r\n"),
        Ok(points.to_vec())
    );
    assert_eq!(read_points("20,1\nx,2"), Err(2));
    assert_eq!(read_points(""), Ok(vec![]));
}

#[test]
fn a_text_that_a_spreadsheet_would_run_is_marked_and_read_back() {
    let mut m = Material::new("=HYPERLINK(\"x\")", Family::Other);
    m.description = "- soft, as rolled".into();
    let text = write_materials(std::slice::from_ref(&m));
    let line = text.lines().nth(1).unwrap();
    assert!(line.starts_with("\"'=HYPERLINK"), "{line}");
    let back = &read_materials(&text, "").unwrap().materials[0];
    assert_eq!((&back.name, &back.description), (&m.name, &m.description));
}
