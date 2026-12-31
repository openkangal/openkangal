// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas and tables of places against numbers by hand.

use super::*;
use glam::DVec3;

fn formula(text: &str) -> Varies {
    Varies::new(VariesBy::Formula(text.into()))
}

fn points(rows: &[[f64; 4]], between: Spreading, beyond: OffPoints) -> Varies {
    Varies::new(VariesBy::Points {
        rows: rows.to_vec(),
        between,
        beyond,
    })
}

const AXES: [DVec3; 3] = DVec3::AXES;

#[test]
fn a_formula_of_the_place_gives_a_pressure() {
    let pin = formula("5 MPa * (1 + z / 60 mm) * max(cos(angle - 0.3 rad), 0)");
    let ready = pin.ready(AXES, Quantity::Pressure).unwrap();
    let at = |angle: f64, z: f64| ready.at(DVec3::new(20.0 * angle.cos(), 20.0 * angle.sin(), z));
    assert!((at(0.3, 0.0).unwrap() - 5.0).abs() < 1e-12);
    assert!((at(1.0, 30.0).unwrap() - 7.5 * 0.7f64.cos()).abs() < 1e-12);
    assert_eq!(at(3.0, 30.0), Ok(0.0));
    // Another unit is turned into MPa, a bare number is one.
    let own = formula("300 kPa").ready(AXES, Quantity::Pressure).unwrap();
    assert!((own.at(DVec3::ONE).unwrap() - 0.3).abs() < 1e-12);
    let own = formula("2").ready(AXES, Quantity::Pressure).unwrap();
    assert!((own.at(DVec3::ONE).unwrap() - 2.0).abs() < 1e-12);
    let own = formula("1 + x / 100 mm")
        .ready(AXES, Quantity::Real)
        .unwrap();
    assert!((own.at(50.0 * DVec3::X).unwrap() - 1.5).abs() < 1e-12);
}

#[test]
fn a_formula_that_gives_something_else_is_named() {
    for bad in ["5 mm", "5 MPa * (1 + z / 60)", "5 MPa * width", "", "{u:0}"] {
        assert!(formula(bad).fault(Quantity::Pressure).is_some(), "{bad}");
        assert!(!formula(bad).is_usable(Quantity::Pressure), "{bad}");
    }
    // Only one place has none.
    let root = "1 MPa * sqrt((x - 5 mm) / 1 mm)";
    let own = formula(root);
    assert_eq!(own.fault(Quantity::Pressure), None);
    let ready = own.ready(AXES, Quantity::Pressure).unwrap();
    // The words of the error are of the installed commands: without them here.
    let there = value(&read(root).unwrap(), DVec3::ZERO, Quantity::Pressure);
    assert!(matches!(there, Err(FormulaError::Domain(_))), "{there:?}");
    assert!((ready.at(9.0 * DVec3::X).unwrap() - 2.0).abs() < 1e-12);
}

#[test]
fn a_place_is_told_from_its_own_point_and_directions() {
    let mut own = formula("x / 1 mm + 10 * y / 1 mm");
    own.at = Some([1.0, 2.0, 0.0]);
    let axes = [DVec3::Y, -DVec3::X, DVec3::Z];
    let ready = own.ready(axes, Quantity::Real).unwrap();
    // 3 along Y, and 4 against X.
    let v = ready.at(DVec3::new(-3.0, 5.0, 9.0)).unwrap();
    assert!((v - 43.0).abs() < 1e-12, "{v}");
}

#[test]
fn a_table_says_what_holds_beyond_it() {
    let rows: Vec<[f64; 4]> = (0..11)
        .flat_map(|i| (0..11).map(move |j| (10.0 * f64::from(i), 10.0 * f64::from(j))))
        .map(|(x, y)| [x, y, 0.0, 1.0 + 0.02 * x - 0.01 * y])
        .collect();
    let of = |between, beyond, p: DVec3| {
        let own = points(&rows, between, beyond);
        own.ready(AXES, Quantity::Pressure).unwrap().at(p)
    };
    let (inside, outside) = (DVec3::new(33.0, 47.0, 0.0), DVec3::new(300.0, 0.0, 0.0));
    for between in [Spreading::Linear, Spreading::Smooth] {
        let v = of(between, OffPoints::Refused, inside).unwrap();
        assert!((v - 1.19).abs() < 1e-9, "{between:?} {v}");
    }
    assert!(of(Spreading::Distance, OffPoints::Refused, outside).is_err());
    assert_eq!(
        of(Spreading::Distance, OffPoints::Nothing, outside),
        Ok(0.0)
    );
    let nearest = of(Spreading::Smooth, OffPoints::Nearest, outside).unwrap();
    assert!((nearest - 3.0).abs() < 1e-12);
    // The same places in m.
    let small: Vec<[f64; 4]> = (rows.iter())
        .map(|r| [r[0] / 1000.0, r[1] / 1000.0, 0.0, r[3]])
        .collect();
    let faces = [DVec3::ZERO, DVec3::new(100.0, 100.0, 0.0)];
    let unit = |rows: &[[f64; 4]]| {
        let own = points(rows, Spreading::Nearest, OffPoints::Nearest);
        own.ready(AXES, Quantity::Pressure)
            .unwrap()
            .other_unit(&faces)
    };
    assert_eq!((unit(&small), unit(&rows)), (Some("m"), None));
}

#[test]
fn a_file_keeps_only_what_is_said() {
    let own = formula("2 MPa");
    let text = serde_json::to_string(&own).unwrap();
    assert_eq!(text, r#"{"by":{"Formula":"2 MPa"}}"#);
    assert_eq!(serde_json::from_str::<Varies>(&text).unwrap(), own);
    let table = r#"{"by":{"Points":{"rows":[[0,0,0,1]]}}}"#;
    let table: Varies = serde_json::from_str(table).unwrap();
    assert!(table.is_usable(Quantity::Pressure));
    let empty = points(&[], Spreading::Linear, OffPoints::Refused);
    assert!(!empty.is_usable(Quantity::Pressure));
}
