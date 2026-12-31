// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes made finer by the error in studies beside the static one
//! (docs/design/analysis-options.md, "Refinement"): what each mesh gave is
//! kept and shown, of one body and of two, and what a refined study gives
//! goes on into another one.

use crate::analysis::{RoundValue, Solution};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, clamp, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::heat_tests::{compute, put};
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec3;

/// Begins a study with finer meshes until `target` percent, three at most.
fn refined(ws: &mut Workspace, command: &str, target: f64) {
    assert!(begin_study(ws, command), "{command}");
    ws.set_field("f_ana_refine", FieldValue::Bool(true));
    ws.set_field("f_ana_refine_target", FieldValue::Number(target));
    let passes = FieldValue::Integer {
        value: 3,
        min: 2,
        max: 8,
    };
    ws.set_field("f_ana_refine_passes", passes);
    ws.set_field("f_ana_refine_settles", FieldValue::Number(0.5));
    // Only finer, so that the counts below rise.
    ws.set_field("f_ana_refine_coarser", FieldValue::Number(1.0));
    ws.ok();
    accepted(ws);
}

fn solution(ws: &Workspace, study: usize) -> Solution {
    let a = ws.cx.doc.analysis().unwrap();
    a.studies[study].solution.clone().expect("computed")
}

fn gets_better(rounds: &[RoundValue]) {
    assert!((2..=3).contains(&rounds.len()), "{rounds:?}");
    assert_eq!(rounds[0].change, None);
    for w in rounds.windows(2) {
        assert!(w[1].elements > w[0].elements, "{rounds:?}");
        assert!(w[1].error < w[0].error && w[1].change.is_some());
    }
}

#[test]
fn frequencies_are_computed_on_finer_meshes() {
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = analysis_of(made);
        refined(&mut ws, "ana_case_frequency", 1.0);
        clamp(&mut ws);
        assert!(ws.run("ana_compute"));
        ws.ok();
        assert_eq!(ws.error, None);
        ws.cancel();
        let s = solution(&ws, 1);
        gets_better(&s.rounds);
        let last = s.rounds.last().unwrap();
        assert_eq!((last.nodes, last.elements), (s.nodes, s.elements));
        let lowest = s.as_frequency().unwrap().modes[0].frequency;
        assert_eq!(last.value, Some(lowest));
        // A finer mesh is softer.
        assert!(last.value < s.rounds[0].value);
        assert!(ws.run("ana_results"));
        assert_eq!(ws.list_rows("f_ana_passes").len(), s.rounds.len());
        ws.cancel();
    }
}

/// Warm at one end and cooled from above; what it does to a clamped bar is
/// the same whether the temperatures come from the first mesh or a finer one.
#[test]
fn the_temperatures_of_a_finer_mesh_go_on() {
    let grown = |fine: bool| {
        let mut ws = analysis_of(Made::OneBody);
        match fine {
            true => refined(&mut ws, "ana_case_heat", 0.5),
            false => {
                assert!(begin_study(&mut ws, "ana_case_heat"));
                ws.ok();
                accepted(&ws);
            }
        }
        let hot = [("f_ana_degrees", 90.0 + ZERO_CELSIUS)];
        put(&mut ws, "ana_fixed_temperature", 0, &hot);
        assert!(ws.run("ana_convection"));
        click_at(&mut ws, DVec3::new(0.5 * LENGTH, 10.0, 10.0), DVec3::Z);
        ws.set_field("f_ana_film", FieldValue::Number(2000.0));
        ws.set_field("f_ana_around", FieldValue::Number(20.0 + ZERO_CELSIUS));
        ws.ok();
        accepted(&ws);
        let v = compute(&mut ws);
        assert!((v.highest - 90.0).abs() < 0.5);
        if fine {
            let rounds = solution(&ws, 1).rounds;
            gets_better(&rounds);
            assert_eq!(rounds.last().unwrap().value, Some(v.highest));
        }
        assert!(ws.run("ana_study_from"));
        choose(&mut ws, "f_ana_study_from", "Static");
        ws.ok();
        ws.ok();
        accepted(&ws);
        clamp(&mut ws);
        solve(&mut ws).max_displacement
    };
    let (coarse, fine) = (grown(false), grown(true));
    assert!(coarse > 0.0);
    assert!((fine / coarse - 1.0).abs() < 0.01, "{fine} for {coarse}");
}
