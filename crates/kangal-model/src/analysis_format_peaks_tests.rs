// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest stresses of a solution in the file: every form of them fits
//! the description and comes back as it was.

use super::tests::check;
use crate::analysis::*;
use crate::doc::Document;

fn place(false_by: Option<FalseBy>, found: Option<Tried>) -> HighPlace {
    HighPlace {
        von_mises: 45.5,
        at: [8.0, 25.0, 14.0],
        step: 0,
        body: false_by.map(|_| 7),
        false_by,
        trial: found.map(|found| PeakTrial {
            meshes: vec![[4.0, 45.5], [2.0, 52.0], [1.0, 59.5]],
            found,
        }),
    }
}

#[test]
fn the_highest_stresses_fit_the_schema_and_read_back() {
    let mut a = Analysis::with_static_case();
    let kinds = [SensorKind::VonMisesAway, SensorKind::SafetyAway];
    let sensors = kinds.map(|k| a.new_sensor(k));
    let settled = Tried::Settled {
        value: 60.5,
        band: 1.5,
    };
    let corner = Some(FalseBy::InnerCorner(270.0));
    let study = &mut a.studies[0];
    study.sensors.extend(sensors);
    let values = Values::Static(StaticValues::default());
    let mut solution = Solution::new("0123456789abcdef".into(), 5310, 2874, values);
    solution.peaks = Some(StressPeaks {
        highest: vec![
            place(corner, Some(Tried::Endless)),
            place(Some(FalseBy::SupportBorder), Some(settled)),
            place(None, Some(Tried::Changing)),
            place(None, Some(Tried::Unknown)),
            place(None, None),
        ],
        away: vec![AwayValue {
            body: Some(7),
            von_mises: 31.0,
            at: [1.0, 2.0, 3.0],
            left_out: 1.75,
            settled: true,
        }],
    });
    study.solution = Some(solution);
    let mut doc = Document::new_analysis("Bracket".into());
    doc.state.analysis = Some(a.clone().into());
    let text = doc.to_json_at(None);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
}
