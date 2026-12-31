// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads of 0 with and without a table over time.

use super::*;
use crate::analysis::{Analysis, Fall, OverTime, StudyKind};

fn load(what: Load, table: &[[f64; 2]]) -> Item<Load> {
    Item {
        id: 900,
        name: "Load.1".into(),
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: table.to_vec(),
        rows: Vec::new(),
        varies: None,
    }
}

fn study(kind: StudyKind) -> Study {
    let mut study = Analysis::with_static_case().studies[0].clone();
    study.kind = kind;
    study
}

const RISES: &[[f64; 2]] = &[[0.0, 0.0], [10.0, 40.0]];
const NOTHING: &[[f64; 2]] = &[[0.0, 0.0], [10.0, 0.0]];

#[test]
fn a_table_of_heat_counts_by_its_largest_value() {
    let heat = study(StudyKind::HeatOverTime(OverTime::USUAL));
    assert!(heat.is_idle_load(&load(Load::HeatFlow(0.0), &[])));
    assert!(!heat.is_idle_load(&load(Load::HeatFlow(0.0), RISES)));
    // The table stands in the place of the 5 W.
    assert!(heat.is_idle_load(&load(Load::HeatFlow(5.0), NOTHING)));
    // A temperature of 0 is one as any other.
    assert!(!heat.is_idle_load(&load(Load::FixedTemperature(5.0), NOTHING)));
    // A steady study does not read the table.
    let steady = study(StudyKind::HeatSteady);
    assert!(steady.is_idle_load(&load(Load::HeatFlow(0.0), RISES)));
    assert!(!steady.is_idle_load(&load(Load::HeatFlow(5.0), NOTHING)));
}

#[test]
fn a_table_of_a_blow_multiplies_the_load() {
    let blow = study(StudyKind::Drop(Fall::USUAL));
    assert!(blow.is_idle_load(&load(Load::Pressure(0.0), RISES)));
    assert!(blow.is_idle_load(&load(Load::Pressure(2.0), NOTHING)));
    assert!(!blow.is_idle_load(&load(Load::Pressure(2.0), RISES)));
}
