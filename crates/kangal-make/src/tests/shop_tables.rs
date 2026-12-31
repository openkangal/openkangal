// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of a shop: kept in its file, read out of a spreadsheet, and
//! asked by the checks.

use super::{block, cut, of, Made};
use crate::finding::{Rule, Weight};
use crate::machining::{check, Machine};
use crate::shop::{
    Cutter, Datum, Die, RowFlaw, Shop, ShopError, Stuff, TableKind, Tables, TubeDie, WhyBad,
};
use kangal_base::workshop::{BendRow, Way};

/// Cutting part 20 long and 8 thick, a neck of 7.5, a holder of 40.
fn mill() -> Cutter {
    Cutter {
        id: "8 mm".into(),
        steps: vec![[20.0, 8.0], [25.0, 7.5], [35.0, 40.0]],
    }
}

fn bend(id: &str, k: f64) -> BendRow {
    BendRow {
        id: id.into(),
        material: "S235".into(),
        thickness: 2.0,
        radius: 4.0,
        angle: 90.0,
        way: Way::Factor,
        value: k,
        ..BendRow::default()
    }
}

#[test]
fn a_shop_without_tables_writes_none_and_one_with_them_keeps_them() {
    let mut shop = Shop::default();
    assert!(!shop.to_text().contains("tables"));
    let old = r#"{"kshop":1,"name":"","values":{}}"#;
    assert!(Shop::from_text(old).unwrap().tables.is_empty());
    shop.tables.bends.push(bend("a", 0.42));
    shop.tables.cutters.push(mill());
    let text = shop.to_text();
    assert!(text.contains("\"kshop\":1"));
    assert_eq!(Shop::from_text(&text), Ok(shop.clone()));
    // A table of a later version stays; a row that cannot be is refused.
    let later = text.replace("\"cutters\"", "\"saws\":[1],\"cutters\"");
    let read = Shop::from_text(&later).unwrap();
    assert!(read.to_text().contains("saws"));
    let wrong = text.replace("0.42", "0.7");
    assert_eq!(Shop::from_text(&wrong), Err(ShopError::Range("tables")));
}

#[test]
fn a_cutter_goes_as_deep_as_its_holder_lets_it() {
    let mill = mill();
    assert_eq!(mill.radius(), 4.0);
    assert_eq!(mill.deepest(5.0), Some(45.0));
    assert_eq!(mill.deepest(3.9), None);
    assert_eq!(mill.along_wall(), 45.0);
    assert_eq!(mill.deepest(25.0), Some(80.0));
    assert_eq!(Cutter::plain(8.0).deepest(5.0), Some(f64::INFINITY));
}

#[test]
fn a_slot_deeper_than_the_cutter_reaches_is_found() {
    // A slot 10 wide and 48 deep: 4.8 times its width, less than the usual
    // limit forbids, but the holder stands on the part at 45.
    let slot = |deep: f64| {
        let body = block([0.0, 0.0, 0.0], [120.0, 60.0, 60.0]);
        let tool = block([55.0, -5.0, 60.0 - deep], [65.0, 65.0, 70.0]);
        Made::new(cut(body, &[tool]))
    };
    let mut shop = Shop::default();
    let cannot = |shop: &Shop, deep: f64| {
        let made = slot(deep);
        let m = check(&made.part(), shop, Machine::ThreeAxes, Stuff::LightMetal);
        let gaps = of(&m.findings, Rule::NarrowGap);
        gaps.iter().any(|g| g.weight == Weight::Cannot)
    };
    assert!(!cannot(&shop, 48.0));
    shop.tables.cutters.push(mill());
    assert!(cannot(&shop, 48.0));
    assert!(!cannot(&shop, 44.0));
}

#[test]
fn a_die_of_the_table_goes_before_the_ratio() {
    let mut shop = Shop::default();
    let usual = shop.die_for(2.0);
    let die = |id: &str, width: f64, from: f64, to: f64| Die {
        id: id.into(),
        width,
        from,
        to,
    };
    shop.tables.dies = vec![die("v16", 16.0, 1.5, 2.5), die("v12", 12.0, 1.0, 2.0)];
    assert_eq!(shop.die_for(2.0), 12.0);
    assert_eq!(shop.die_for(2.5), 16.0);
    assert_eq!(shop.die_for(4.0), 2.0 * usual);
    assert!(shop.tube_dies(20.0, None).is_none(), "no table");
    shop.tables.tube_dies.push(TubeDie {
        id: "a".into(),
        diameter: 20.0,
        from: 1.0,
        to: 2.0,
        radius: 40.0,
        straight: 30.0,
    });
    assert_eq!(shop.tube_dies(20.0, Some(2.0)).unwrap().len(), 1);
    assert!(shop.tube_dies(20.0, Some(3.0)).unwrap().is_empty());
    assert!(shop.tube_dies(22.0, None).unwrap().is_empty());
}

#[test]
fn rows_of_a_spreadsheet_come_in_and_the_others_are_named() {
    let text = "Material;Thickness (mm);Radius [in];Angle;Deduction;Colour\n\
                S235;2;0,15748031496;90;4,458559718;red\n\
                S235;2;4;ninety;4,4;\n\
                S235;2;0,15748031496;90;4,4;\n\
                S235;2;0,15748031496;60;-50;\n";
    let mut tables = Tables::default();
    let read = tables.read_csv(TableKind::Bends, text);
    assert_eq!(read.added, 1);
    assert_eq!(read.unknown, ["Colour"]);
    let bad: Vec<_> = read.bad.iter().map(|b| (b.line, b.why.clone())).collect();
    assert_eq!(bad[0], (3, WhyBad::Cell("Angle".into())));
    assert_eq!(bad[1], (4, WhyBad::Flaw(RowFlaw::Twice)));
    assert!(matches!(bad[2], (5, WhyBad::Flaw(RowFlaw::Bend(_)))));
    let row = &tables.bends[0];
    assert_eq!((row.way, row.material.as_str()), (Way::Deduction, "S235"));
    assert!((row.factor().unwrap() - 0.400_515).abs() < 1e-6);

    let text = "name,steps\n\"8 mm\",20 x 8; 25 x 7.5; 35 x 40\n";
    // A semicolon in the text does not make it the separator of the first line.
    let read = tables.read_csv(TableKind::Cutters, text);
    assert_eq!((read.added, read.bad.len()), (1, 0));
    assert_eq!(tables.cutters, [mill()]);
}

#[test]
fn a_new_row_has_a_name_of_its_own_and_is_unfinished() {
    let mut tables = Tables::default();
    assert_eq!(tables.add(TableKind::Gauges), 0);
    assert_eq!(tables.add(TableKind::Gauges), 1);
    assert_eq!(tables.flaw(TableKind::Gauges, 0), Some(RowFlaw::Size));
    assert!(!tables.is_sound());
    let name = |t: &str| Datum::Text(t.into());
    assert!(!tables.set(TableKind::Gauges, 1, 0, name("1")), "taken");
    assert!(tables.set(TableKind::Gauges, 1, 0, name("thick")));
    for row in 0..2 {
        assert!(tables.set(TableKind::Gauges, row, 2, Datum::Number(Some(2.0))));
    }
    assert!(tables.is_sound());
    tables.remove(TableKind::Gauges, 0);
    assert_eq!(tables.gauges[0].id, "thick");
}
