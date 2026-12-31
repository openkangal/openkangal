// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stages in which every load, bolt and support goes its own way, weak
//! damping over a jump, and going on from a kept state.

use super::joint_tests::{stack, AREA};
use super::path_tests::{roof, LENGTH, RISE};
use super::test_parts::*;
use super::{run_on, Beyond, Ending, Hardening, Law, Outcome, Paused, Stage, Study, Watch};
use crate::coupling::{Bolt, ContactLaw, Model, Point, PointSpring, Section};
use crate::Material;

/// Two bolts of 4e5 N/mm, tightened one after the other. The parts close by
/// 1e-6 mm/N under the bolt itself and by 3e-7 mm/N under the other one, so
/// the first loses `T2 c12 / (1/k + c11)` when the second is tightened.
#[test]
fn bolts_are_tightened_in_turn() {
    let (stiff, own, other, wanted): (f64, f64, f64, f64) = (4e5, 1e-6, 3e-7, 20_000.0);
    let long = 100.0;
    let mesh = block([1.0; 3], [1, 1, 1], false, straight);
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    let mut model = one(mesh, problem);
    let mut heads = Vec::new();
    for y in [0.0, 10.0] {
        let mut root = Point::new("Root", [0.0, y, 0.0]);
        root.held = [Some(0.0); 6];
        let mut head = Point::new("Head", [long, y, 0.0]);
        head.held = [Some(0.0); 6];
        head.held[0] = None;
        let ends = [model.point(root), model.point(head)];
        heads.push(ends[1]);
        let area = stiff * long / YOUNG;
        model.bolts.push(Bolt {
            name: "Bolt".into(),
            ends,
            section: Section::round((4.0 * area / std::f64::consts::PI).sqrt()),
            material: Material {
                e: YOUNG,
                nu: POISSON,
            },
            preload: None,
        });
    }
    // The parts as springs: the inverse of what they give.
    let along = |k: f64| [k, 0.0, 0.0, 0.0, 0.0, 0.0];
    let spring = |from: usize, to: Option<usize>, k: f64| PointSpring {
        name: "Parts".into(),
        from,
        to,
        stiffness: along(k),
    };
    let ground = 1.0 / (own + other);
    model.springs = vec![
        spring(heads[0], None, ground),
        spring(heads[1], None, ground),
        spring(
            heads[0],
            Some(heads[1]),
            other / (own * own - other * other),
        ),
    ];
    let mut study = Study::new(&model, vec![steel()]);
    let turn = |pulls: [Option<f64>; 2]| Stage::all("Turn", 1, 0.0).pulling(pulls.to_vec());
    study.stages = vec![
        turn([Some(wanted), Some(0.0)]),
        turn([None, Some(wanted)]),
        turn([Some(wanted), None]),
        turn([None, Some(wanted)]),
    ];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let tensions = |k: usize| &out.history[out.kept[k].history].tensions;
    close(tensions(0)[0], wanted, 1e-9, "the first alone");
    assert!(tensions(0)[1].abs() < 1e-6 * wanted, "the second is loose");
    close(
        tensions(1)[0],
        18_285.714,
        1e-6,
        "the first after the second",
    );
    close(
        tensions(2)[1],
        19_853.061,
        1e-6,
        "the second after the first again",
    );
    close(tensions(3)[0], 19_987.405, 1e-6, "the first in the end");
}

const PULLED: f64 = 0.004;

/// A bar of E 200 000, yield stress 400 and the slope 10 000 over the plastic
/// strain, that is pulled and pressed by its end.
fn bar() -> Model {
    let mesh = block([10.0, 4.0, 4.0], [1, 1, 1], false, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "x1", 0, 10.0 * PULLED);
    one(mesh, problem)
}

fn to_and_fro(model: &Model, kinematic: f64) -> Study<'_> {
    let curve = Hardening::table(vec![[0.0, 400.0], [1.0, 10_400.0]], Beyond::Hold);
    let law = Law::Plastic {
        young: 200_000.0,
        poisson: POISSON,
        hardening: curve.moving(kinematic),
    };
    let mut study = Study::new(model, vec![law]);
    for _ in 0..10 {
        study = study.then("Fro", -1.0).then("To", 1.0);
    }
    study
}

fn stress(out: &Outcome, k: usize) -> f64 {
    out.kept[k].bodies[0].stress[0][0]
}

#[test]
fn ten_cycles_of_a_bar() {
    let model = bar();
    let volume = 160.0;
    for (kinematic, peaks, gathered, heat) in [
        // The work of the flow: 400 times the strain, and what the hardening takes,
        // 5000 times the square of the strain that stays or, when nothing moves
        // back, of all of it.
        (1.0, [419.0476, -419.0476, 419.0476], 0.078_095_2, 31.256_22),
        (0.0, [419.0476, -455.3288, 748.5297], 0.034_853_0, 20.014_86),
    ] {
        let out = compute(&to_and_fro(&model, kinematic));
        assert_eq!(out.ending, Ending::Complete);
        let found = [stress(&out, 0), stress(&out, 1), stress(&out, 20)];
        for (got, want) in found.iter().zip(peaks) {
            close(*got, want, 1e-6, "peak");
        }
        let last = out.history.last().unwrap();
        close(last.spread.strain.value, gathered, 1e-5, "plastic strain");
        close(last.plastic_work / volume, heat, 1e-5, "heat");
    }
}

fn go_on(study: &Study, from: &Paused) -> Outcome {
    // By way of the bytes of a file.
    let from = Paused::from_bytes(&from.to_bytes()).unwrap();
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    run_on(study, Some(&from), &mut watch).unwrap()
}

#[test]
fn two_halves_are_the_whole() {
    let model = bar();
    for kinematic in [1.0, 0.0] {
        let mut study = to_and_fro(&model, kinematic);
        study.stages[10].pause = true;
        let whole = compute(&study);
        let half = whole.paused.as_ref().unwrap();
        assert_eq!(half.stages, 11);
        let rest = go_on(&study, half);
        assert_eq!(rest.ending, Ending::Complete);
        assert_eq!(rest.kept.len(), 10);
        for k in 0..10 {
            close(stress(&rest, k), stress(&whole, k + 11), 1e-12, "stress");
        }
        let work = |out: &Outcome| out.history.last().unwrap().plastic_work;
        close(work(&rest), work(&whole), 1e-12, "heat");
    }
    // The state of another part is refused.
    let study = to_and_fro(&model, 1.0);
    let other = stack(ContactLaw::Smooth, |_, _| {});
    let mut unlike = Study::new(&other, vec![steel(), steel()]);
    unlike.stages[0].pause = true;
    let state = compute(&unlike).paused.unwrap();
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    assert!(run_on(&study, Some(&state), &mut watch).is_err());
    assert!(Paused::from_bytes(&state.to_bytes()[..40]).is_err());
}

/// Faces that press, stick and were met on the moved bodies are known again.
#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, a study with friction ends before its first step"]
fn faces_go_on_as_they_stood() {
    let model = stack(ContactLaw::Friction(0.3), |p, m| {
        force_on(p, m, "z1", [2.0 * AREA, 0.0, -20.0 * AREA])
    });
    let mut study = Study {
        large: true,
        ..Study::new(&model, vec![steel(), metal(Hardening::ideal(YIELD))])
    }
    .then("More", 2.0);
    study.stages[0].pause = true;
    let whole = compute(&study);
    let rest = go_on(&study, whole.paused.as_ref().unwrap());
    let force = |out: &Outcome| out.kept.last().unwrap().contacts[0].force;
    for (a, b) in force(&rest).iter().zip(force(&whole)) {
        assert!((a - b).abs() < 1e-6 * 40.0 * AREA, "{a} is not {b}");
    }
}

/// A flat roof under more load than it carries: the weak damping leads it
/// through to where it hangs.
#[test]
fn a_roof_snaps_through_under_its_load() {
    snapped();
}

#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, the energy taken by weak damping"]
fn the_damping_takes_what_a_jump_sets_free() {
    let [took, free] = snapped();
    close(took, free, 0.15, "what the jump sets free");
}

/// What the damping took, and what the jump sets free.
fn snapped() -> [f64; 2] {
    let unit = 1_000.0;
    let (model, top) = roof(|p, n| {
        p.loads.push(crate::Load::Nodal {
            node: n,
            force: [0.0, -unit / 3.0, 0.0],
        })
    });
    // The bar alone, as in the way beyond the largest load (path_tests.rs).
    let small = model.solve().unwrap();
    let sinks = -small.bodies[0].solution.displacement[3 * top as usize + 1];
    let stiff = unit / sinks * (LENGTH / RISE).powi(2);
    let bar = |down: f64| {
        let base = LENGTH * LENGTH - RISE * RISE;
        let l = (base + (RISE - down).powi(2)).sqrt();
        stiff * LENGTH * (LENGTH / l).ln() * (RISE - down) / l * LENGTH / l
    };
    let step = 1e-3;
    let at = |i: usize| step * i as f64;
    let first = (1..10_000).find(|i| bar(at(i + 1)) < bar(at(*i))).unwrap();
    let peak = bar(at(first));
    let load = 1.15 * peak;
    let lands = |load: f64| (10_000..).find(|i| bar(at(*i)) > load).unwrap();
    let set_free: f64 = (first..lands(peak))
        .map(|i| step * (peak - bar(at(i))))
        .sum();

    let mut study = Study {
        large: true,
        drag: Some(super::PART_OF_DRAG),
        ..Study::new(&model, vec![steel()])
    };
    study.stages = vec![Stage::all("Snow", 1, load / unit)];
    study.watched.push(super::NodeRef { body: 0, node: top });
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let end = out.history.last().unwrap();
    println!(
        "{} steps, hangs at {:?}, bars at {}; drag took {}, free {set_free}",
        out.history.len(),
        end.watched[0],
        at(lands(load)),
        end.drag_work
    );
    close(-end.watched[0][1], at(lands(load)), 0.02, "where it hangs");
    assert!(end.quality.drag < 1e-3);
    // Without it the study ends at the peak, or one step finds the balance beyond: then
    // it is the same one, and nowhere between.
    study.drag = None;
    let bare = compute(&study);
    let down = -bare.history.last().unwrap().watched[0][1];
    println!("without drag {:?} at {down}", bare.ending);
    match bare.ending {
        Ending::Limit(_) => assert!(down < 1.05 * at(first), "{down}"),
        _ => close(down, at(lands(load)), 0.02, "where it hangs without drag"),
    }
    [end.drag_work, set_free]
}
