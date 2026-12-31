// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep against closed forms.

use super::test_parts::*;
use super::{Creep, Ending, Hardening, Law, Stage, Study};
use crate::coupling::Model;

fn creeping(creep: Creep, hardening: Option<Hardening>) -> Law {
    Law::Creeping {
        young: YOUNG,
        poisson: POISSON,
        hardening,
        creep,
    }
}

/// A bar of length 10 and section 16, held at `x0`.
fn bar(pull: impl Fn(&mut crate::Problem, &kangal_field::Mesh)) -> Model {
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    pull(&mut problem, &mesh);
    one(mesh, problem)
}

/// Under an even stress the strain is the law itself, primary or steady, in
/// however many steps.
#[test]
fn an_even_stress_creeps_by_the_law() {
    let stress = 150.0;
    let model = bar(|p, m| force_on(p, m, "x1", [16.0 * stress, 0.0, 0.0]));
    for exponent in [0.3, 1.0] {
        let creep = Creep {
            log_factor: 1e-14f64.ln(),
            stress_exponent: 5.0,
            time_exponent: exponent,
        };
        let mut study = Study::new(&model, vec![creeping(creep, None)]);
        study
            .stages
            .push(Stage::all("Service", 1, 1.0).lasting(1000.0));
        watch_node(&mut study, [10.0, 0.0, 0.0]);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let last = out.history.last().unwrap();
        close(last.hours, 1000.0, 1e-12, "time");
        let gone = 1e-14 * stress.powi(5) * 1000f64.powf(exponent);
        let want = 10.0 * (stress / YOUNG + gone);
        close(last.watched[0][0], want, 1e-6, "length");
        close(last.spread.creep.value, gone, 1e-6, "creep strain");
        assert_eq!(last.spread.strain.value, 0.0);
        // Below 1/2 % of the stages the time passes in few steps.
        assert!(out.history.len() < 60, "{} steps", out.history.len());
    }
}

/// A bar kept stretched relaxes: `s^(1-n) = s0^(1-n) + (n-1) E A t`.
#[test]
fn a_stretched_bar_relaxes() {
    let (stress, factor, n) = (200.0f64, 1e-15, 5.0);
    let model = bar(|p, m| hold(p, m, "x1", 0, 10.0 * stress / YOUNG));
    let law = creeping(Creep::steady(factor, n), None);
    let mut study = Study::new(&model, vec![law]);
    study
        .stages
        .push(Stage::all("Service", 1, 1.0).lasting(10_000.0));
    study.keep = super::Keep::All;
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let mut most = 0.0f64;
    for kept in &out.kept {
        let hours = out.history[kept.history].hours;
        let rest = stress.powf(1.0 - n) + (n - 1.0) * YOUNG * factor * hours;
        let want = rest.powf(1.0 / (1.0 - n));
        let part = out.history[kept.history].loads[0];
        if part == 1.0 {
            most = most.max((kept.bodies[0].stress[0][0] / want - 1.0).abs());
        }
    }
    println!("relaxation off by {most:.4}, {} steps", out.history.len());
    assert!(most < 0.02, "{most}");
    let end = out.kept.last().unwrap().bodies[0].stress[0][0];
    assert!(end < 0.5 * stress, "it relaxed: {end}");
}

/// A long tube under pressure comes to the stress of steady creep.
#[test]
fn a_tube_creeps_to_its_steady_stress() {
    let (inner, outer, pressure, n) = (100.0, 200.0, 40.0, 4.0);
    let around = |p: [f64; 3]| {
        let r = inner + (outer - inner) * p[0];
        let turn = std::f64::consts::FRAC_PI_2 * p[1];
        [r * turn.cos(), r * turn.sin(), p[2]]
    };
    let mesh = block([1.0, 1.0, 20.0], [6, 8, 1], true, around);
    let mut problem = empty();
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "y1", 0, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "z1", 2, 0.0);
    pressure_on(&mut problem, &mesh, "x0", pressure);
    let model = one(mesh, problem);
    let law = creeping(Creep::steady(1e-12, n), None);
    let mut study = Study::new(&model, vec![law]);
    study
        .stages
        .push(Stage::all("Service", 1, 1.0).lasting(20_000.0));
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let mesh = &out.meshes[0];
    let hoop = |stage: usize, r: f64| {
        let node = nearest(mesh, [r, 0.0, 0.0]) as usize;
        let r = mesh.nodes[node][0];
        (r, out.kept[stage].bodies[0].stress[node][1])
    };
    let whole = (outer / inner).powf(2.0 / n) - 1.0;
    for r in [100.0, 150.0, 200.0] {
        let (r, got) = hoop(1, r);
        let at = (outer / r).powf(2.0 / n);
        let want = pressure * (1.0 - (1.0 - 2.0 / n) * at) / whole;
        println!(
            "hoop at {r}: {got:.3}, steady {want:.3}, at once {:.3}",
            hoop(0, r).1
        );
        assert!((got - want).abs() < 0.03 * pressure, "{got} is not {want}");
    }
}

/// The stiffness of a creeping, yielding point is the change of its stress.
#[test]
fn the_stiffness_of_a_creeping_point_is_right() {
    use super::plastic::Memory;
    let creep = Creep {
        log_factor: 1e-17f64.ln(),
        stress_exponent: 5.0,
        time_exponent: 0.4,
    };
    let curve = Hardening::bilinear(YIELD, 10_000.0, YOUNG);
    let shear = 80_000.0;
    let before = Memory {
        crept: 1e-4,
        ..Memory::default()
    };
    // Below the yield stress and above it.
    for size in [0.5e-3, 3e-3] {
        let strain = [size, -0.4 * size, -0.6 * size, 0.3 * size, 0.0, 0.7 * size];
        let of =
            |e: &[f64; 6]| super::creep::answer(e, &before, Some(&curve), &creep, shear, 100.0);
        let (own, after) = of(&strain);
        assert_eq!(after.gathered > 0.0, size > 1e-3);
        assert!(after.crept > before.crept);
        let k = own.stiffness();
        for c in 0..6 {
            let h = 1e-6 * size;
            let mut there = strain;
            there[c] += h;
            let mut back = strain;
            back[c] -= h;
            let (a, b) = (of(&there).0.stress, of(&back).0.stress);
            for r in 0..6 {
                let want = (a[r] - b[r]) / (2.0 * h);
                assert!(
                    (k[r][c] - want).abs() < 1e-4 * shear,
                    "{r} {c}: {} is not {want}",
                    k[r][c]
                );
            }
        }
    }
}
