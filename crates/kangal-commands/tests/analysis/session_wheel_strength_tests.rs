// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Strength study in the window (docs/design/wheel-strength.md): the
//! square plate with a square hole of the Wheel Vibration tests, computed on a
//! quarter.

use crate::analysis::{FormCell, FormValues};
use crate::bars::analyse;
use crate::bladed_wheel_tests::{cut, quarter, solved, HOLE, THICK};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::pad;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec3;

/// Half the side of the plate, mm.
const PLATE: f64 = 40.0;

fn whole(value: i64, min: i64, max: i64) -> FieldValue {
    FieldValue::Integer { value, min, max }
}

/// The plate held in its hole and pressed on its outer side with `pressure`
/// MPa on the sectors of `acts`, a choice of the dialog.
fn pressed(pressure: f64, acts: &str, factors: i64) -> FormValues {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, quarter, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_wheel_strength"));
    ws.set_field("f_ana_whs_sectors", whole(4, 3, 1000));
    let fields = ws.dialog().unwrap();
    let row = fields.iter().find(|f| f.key == "f_ana_whs_acts").unwrap();
    let FieldValue::Choice { options, .. } = row.value else {
        panic!("no choice of sectors");
    };
    let selected = options.iter().position(|o| *o == acts).unwrap();
    ws.set_field("f_ana_whs_acts", FieldValue::Choice { options, selected });
    if factors > 0 {
        ws.set_field("f_ana_whs_factors", whole(factors, 0, 10));
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sector_cuts"));
    for (at, normal) in [cut(1.0), cut(-1.0)] {
        click_at(&mut ws, at, normal);
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(HOLE, 0.0, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(PLATE, 0.0, 0.5 * THICK), DVec3::X);
    ws.set_field("f_ana_pressure", FieldValue::Number(pressure));
    ws.ok();
    accepted(&ws);
    solved(&mut ws)
}

/// The largest stress of each sector, by its number.
fn around(v: &FormValues) -> Vec<f64> {
    v.charts["around"][0].1.iter().map(|p| p[1]).collect()
}

/// Pushed on one side the plate has its largest stress there, the two sides
/// beside have the same, and each sector is a picture.
#[test]
fn a_push_on_one_sector_is_felt_around_the_wheel() {
    let v = pressed(10.0, "ana_whs_one", 0);
    let stress = around(&v);
    assert_eq!(stress.len(), 4);
    assert_eq!(v.tables["shown"].len(), 4);
    // The corners of the hole lie on the cuts, so the sectors beside may have the same.
    let highest = stress.iter().copied().fold(0.0, f64::max);
    assert!(stress[0] > highest * (1.0 - 1e-9), "{stress:?}");
    assert!(stress[0] > stress[2], "{stress:?}");
    assert_eq!(v.numbers["worst_sector"][0], 1.0);
    assert!((stress[1] / stress[3] - 1.0).abs() < 0.2, "{stress:?}");
    // On two sides, one opposite the other: they do the same.
    let two = around(&pressed(10.0, "ana_whs_each", 0));
    assert!((two[0] / two[2] - 1.0).abs() < 1e-6, "{two:?}");
    assert!((two[1] / two[3] - 1.0).abs() < 1e-6, "{two:?}");
}

/// A thick plate buckles far beyond its strength, if at all; pulled on all
/// sides it does not.
#[test]
fn a_plate_that_is_pulled_does_not_buckle() {
    let v = pressed(-10.0, "ana_whs_all", 1);
    let factor = v.numbers.get("factor");
    assert!(
        factor.is_none(),
        "{factor:?}: {:?}, {:?}",
        v.numbers,
        v.said
    );
    assert!(v.said.iter().any(|s| s.text.contains("do not make")));
    let v = pressed(10.0, "ana_whs_all", 1);
    let rows = &v.tables["shown"];
    assert!(matches!(&rows[0][0], FormCell::Text(t) if t == "under load"));
    if let Some(factor) = v.numbers.get("factor") {
        assert!(factor[0] > 100.0, "{factor:?}");
    }
}
