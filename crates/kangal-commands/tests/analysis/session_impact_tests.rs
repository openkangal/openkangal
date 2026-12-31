// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drop Test and Impact study (docs/design/impact-cases.md) in the window, on
//! a steel bar of 120 by 20 by 10 that hits with its end.

use crate::analysis::{ImpactValues, Toward};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const AREA: f64 = 200.0;

/// The case of command `id` that goes against X; Compute.
fn solved(ws: &mut Workspace, id: &str, set: impl Fn(&mut Workspace)) -> ImpactValues {
    assert!(begin_study(ws, id));
    let options = Toward::KEYS;
    let selected = Toward::NegX.index();
    ws.set_field("f_ana_toward", FieldValue::Choice { options, selected });
    set(ws);
    ws.ok();
    accepted(ws);
    let study = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(study)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let v = a.study(study).unwrap().solution.as_ref().unwrap();
    let v = v.as_impact().unwrap().clone();
    eprintln!(
        "{id}: {} m/s, force {:?}, stress {:?} at {} ms, touches {:?}, rebound {}, taken {}",
        v.speed,
        v.hardest(),
        v.von_mises,
        v.stressed_at,
        v.contact,
        v.rebound,
        v.taken()
    );
    v
}

/// `m v² / 2` of the bar in J.
fn energy(ws: &Workspace, speed: f64) -> f64 {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
    0.5 * 1e-9 * m.density * AREA * LENGTH * speed * speed
}

/// Force of the front (N) at 1 m/s, and the time (ms) the bar stands on the
/// floor: density times speed of sound times area, and twice its length over
/// that speed.
fn by_hand(ws: &Workspace) -> [f64; 2] {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
    let density = 1e-12 * m.density;
    let sound = (m.young_modulus / density).sqrt();
    [density * sound * 1e3 * AREA, 2e3 * LENGTH / sound]
}

#[test]
fn a_bar_falls_on_its_end() {
    let mut ws = analysis_of(Made::OneBody);
    let [front, stands] = by_hand(&ws);
    let v = solved(&mut ws, "ana_case_drop", |ws| {
        ws.set_field("f_ana_fall_height", FieldValue::Length(500.0));
    });
    // sqrt(2 g h).
    assert!((v.speed - 3.132).abs() < 0.001, "{}", v.speed);
    let force = v.hardest().force;
    assert!((force / (front * v.speed) - 1.0).abs() < 0.25, "{force}");
    let [from, to] = v.contact.unwrap();
    assert!(
        ((to - from) / stands - 1.0).abs() < 0.25,
        "{from} to {to} for {stands}"
    );
    let brought = v.energy() / energy(&ws, v.speed);
    assert!((brought - 1.0).abs() < 0.01, "{} J", v.energy());
    assert!(v.rebound > 0.8 && v.rebound <= 1.0, "{}", v.rebound);
    assert!(v.taken() < 0.02 && v.broken == 0.0 && v.ended.is_none());
    // Results opens on the worst moment.
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Drop Test.1");
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_blow_moments").len(), v.moments.len());
    // How good it is: the energy as an amount and as a part.
    let q = v.quality.as_ref().unwrap();
    assert!(q.off.is_some() && q.share.unwrap() < 0.05, "{q:?}");
    let said = ws.field_text("f_ana_blow_balance");
    assert!(said.contains('J') && said.contains('%'), "{said}");
    ws.cancel();
}

/// Against a wall it is the same as a fall with the same speed. Faster than
/// steel can carry, some of the energy stays in lasting strain.
#[test]
fn a_bar_is_shot_at_a_wall() {
    let mut ws = analysis_of(Made::OneBody);
    let [front, _] = by_hand(&ws);
    let speed =
        |v| move |ws: &mut Workspace| ws.set_field("f_ana_hit_speed", FieldValue::Number(v));
    let slow = solved(&mut ws, "ana_case_impact", speed(3.0));
    let force = slow.hardest().force;
    assert!((force / (3.0 * front) - 1.0).abs() < 0.25, "{force}");
    assert!(slow.taken() < 0.02);
    let fast = solved(&mut ws, "ana_case_impact", speed(50.0));
    assert!(
        fast.plastic_strain().value > 0.01,
        "{:?}",
        fast.plastic_strain()
    );
    assert!(fast.taken() > 0.5 && fast.rebound < 0.5, "{}", fast.taken());
}

/// It lands on a corner and turns with 600 turns per minute about Z while it
/// does: `m v² / 2 + J w² / 2` are there at the start.
#[test]
fn a_bar_falls_on_its_corner_while_it_turns() {
    let mut ws = analysis_of(Made::OneBody);
    let v = solved(&mut ws, "ana_case_drop", |ws| {
        ws.set_field("f_ana_fall_height", FieldValue::Length(500.0));
        // The way of its own comes after the axes.
        let options: &'static [&'static str] = &[""; 7];
        let own = |selected| FieldValue::Choice { options, selected };
        ws.set_field("f_ana_toward", own(6));
        for (key, along) in [
            ("f_ana_along_x", 1.0),
            ("f_ana_along_y", 1.0),
            ("f_ana_along_z", -1.0),
        ] {
            ws.set_field(key, FieldValue::Number(along));
        }
        ws.set_field("f_ana_blow_turns", FieldValue::Number(600.0));
        ws.set_field("f_ana_blow_about", own(Toward::Z.index()));
    });
    assert!((v.speed - 3.132).abs() < 0.001, "{}", v.speed);
    // As m v² / 2 with the speed of the radius of inertia.
    let radius = ((LENGTH * LENGTH + 400.0) / 12.0).sqrt() / 1e3;
    let turning = energy(&ws, radius * 600.0 * std::f64::consts::PI / 30.0);
    let brought = v.energy() / (energy(&ws, v.speed) + turning);
    assert!((brought - 1.0).abs() < 0.03, "{} J", v.energy());
    // A corner is softer than a face.
    let [front, _] = by_hand(&ws);
    assert!(v.hardest().force < 0.5 * front * v.speed);
}

/// A force that pulls it off the wall all the time adds force times time to
/// what it leaves with.
#[test]
fn a_load_acts_during_the_impact() {
    const FORCE: f64 = 200.0;
    // ms.
    const TIME: f64 = 0.2;
    let mut ws = analysis_of(Made::OneBody);
    let set = |ws: &mut Workspace| {
        ws.set_field("f_ana_hit_speed", FieldValue::Number(1.0));
        ws.set_field("f_ana_follow", FieldValue::Number(TIME));
    };
    let alone = solved(&mut ws, "ana_case_impact", set);
    let id = ws.current_study().unwrap();
    crate::bars::press(&mut ws, -FORCE);
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let crate::analysis::Values::Impact(pulled) = &solution.values else {
        panic!("no impact");
    };
    // N s over the momentum of the bar at 1 m/s, which is twice its energy.
    let more = FORCE * TIME / 1e3 / (2.0 * energy(&ws, 1.0));
    let found = pulled.rebound - alone.rebound;
    eprintln!(
        "rebound {} and {}, {more} more",
        alone.rebound, pulled.rebound
    );
    assert!((found / more - 1.0).abs() < 0.3, "{found} for {more}");
}

/// A force with a table of factors pushes for as long as the table says. The bar has long
/// left the wall when it ends, so what is missing is force times the time left out. All
/// of it is not twice the half: while the bar stands on the wall the pull also takes
/// `2 F` from the push of the wall, for `L / c`. The filtered force is told beside the
/// plain one.
#[test]
fn a_load_acts_by_its_table() {
    const FORCE: f64 = 200.0;
    let mut ws = analysis_of(Made::OneBody);
    let [_, stands] = by_hand(&ws);
    // What a force adds in a millisecond, over the momentum at 1 m/s.
    let in_a_ms = FORCE / 1e3 / (2.0 * energy(&ws, 1.0));
    let alone = solved(&mut ws, "ana_case_impact", |ws| {
        ws.set_field("f_ana_hit_speed", FieldValue::Number(1.0));
        ws.set_field("f_ana_follow", FieldValue::Number(0.2));
        // Class 1000.
        let filter = FieldValue::Choice {
            options: &[""; 5],
            selected: 4,
        };
        ws.set_field("f_ana_blow_filter", filter);
    });
    let [filtered, _] = alone.hardest_filtered().expect("it was asked for");
    let raw = alone.hardest().force;
    assert!(filtered > 0.0 && filtered < 1.2 * raw, "{filtered} {raw}");
    let id = ws.current_study().unwrap();
    crate::bars::press(&mut ws, -FORCE);
    let mut pulled = |table: Vec<[f64; 2]>| {
        let a = ws.cx.doc.analysis_mut().unwrap();
        let study = a.study_mut(id).unwrap();
        study.loads.last_mut().unwrap().over_time = table;
        assert!(ws.compute_studies(Some(id)));
        ws.ok();
        assert_eq!(ws.error, None);
        let a = ws.cx.doc.analysis().unwrap();
        let solution = a.study(id).unwrap().solution.as_ref().unwrap();
        solution.as_impact().unwrap().rebound - alone.rebound
    };
    let whole = pulled(Vec::new());
    let half = pulled(vec![[0.0, 1.0], [1e-4, 1.0], [1e-4, 0.0]]);
    let left_out = (whole - half) / (0.1 * in_a_ms);
    assert!((left_out - 1.0).abs() < 0.05, "{half} of {whole}");
    let added = half / ((0.1 - stands) * in_a_ms);
    assert!((added - 1.0).abs() < 0.3, "{half} of {whole}");
}

/// What broke is not in the picture any more, and what comes up inside is.
#[test]
fn broken_elements_leave_the_picture() {
    let mut ws = analysis_of(Made::OneBody);
    let v = solved(&mut ws, "ana_case_impact", |ws| {
        ws.set_field("f_ana_hit_speed", FieldValue::Number(80.0));
        ws.set_field("f_ana_breaks_at", FieldValue::Number(5.0));
    });
    assert!(v.broken > 0.0, "{v:?}");
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    let (first, last) = (&fields.steps[0], fields.steps.last().unwrap());
    let whole = fields.skin.triangles.len();
    let start = fields.skin_at(first).triangles.len();
    let end = fields.skin_at(last).triangles.len();
    eprintln!("{start} triangles at first, {end} in the end, {whole} in all");
    assert!(start < whole && end < whole);
    // At the start it is the part as designed.
    let known = |t: &usize| !first.hides(*t);
    assert!((0..whole)
        .filter(known)
        .all(|t| fields.skin.faces[t] != u32::MAX));
    assert!((0..whole).any(|t| fields.skin.faces[t] == u32::MAX));
    // Drawn as far as it moved.
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Impact.1");
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// Steel is stronger the faster it is strained: with its constants the bar
/// yields less and pushes harder.
#[test]
fn a_material_with_a_strength_at_speed_yields_less() {
    let hit = |fast: bool| {
        let mut ws = analysis_of(Made::OneBody);
        if fast {
            crate::bars::change_material(&mut ws, |m| {
                use kangal_matdata::{Unit, Value};
                m.fast_flow.reference = Some(Value::constant(40.4, Unit::PerSecond));
                m.fast_flow.exponent = Some(Value::constant(5.0, Unit::One));
            });
        }
        solved(&mut ws, "ana_case_impact", |ws| {
            ws.set_field("f_ana_hit_speed", FieldValue::Number(50.0));
        })
    };
    let [slow, fast] = [hit(false), hit(true)];
    let strain = |v: &ImpactValues| v.plastic_strain().value;
    assert!(
        strain(&fast) < 0.8 * strain(&slow),
        "{} {}",
        strain(&fast),
        strain(&slow)
    );
    assert!(fast.hardest().force > 1.1 * slow.hardest().force);
}

/// It breaks by the state of stress the material tells, and by a pull that is
/// typed; the first goes before the strain typed for all.
#[test]
fn a_material_breaks_by_the_state_of_stress() {
    use kangal_matdata::{LawKind, SpecialLaw};
    let hit = |rule: Option<f64>, row: Option<(&'static str, f64)>| {
        let mut ws = analysis_of(Made::OneBody);
        if let Some(strain) = rule {
            crate::bars::change_material(&mut ws, |m| {
                let mut rule = SpecialLaw::new(LawKind::BreaksByPoints);
                let points = vec![[0.0, strain], [1.0, 0.5 * strain]];
                rule.curves.insert("pulled".to_owned(), points);
                m.breaking_by_state = Some(rule);
            });
        }
        solved(&mut ws, "ana_case_impact", |ws| {
            ws.set_field("f_ana_hit_speed", FieldValue::Number(80.0));
            if let Some((key, v)) = row {
                ws.set_field(key, FieldValue::Number(v));
            }
        })
        .broken
    };
    assert_eq!(hit(None, None), 0.0);
    assert!(hit(Some(0.05), None) > 0.0);
    // Its own rule never comes so far, whatever is typed.
    assert_eq!(hit(Some(50.0), Some(("f_ana_breaks_at", 5.0))), 0.0);
    assert!(hit(None, Some(("f_ana_breaks_pull", 100.0))) > 0.0);
}
