// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal sheared far: its shear stress is that of its curve, `Y(p) / sqrt 3`.

use super::element::{at_once, Ask};
use super::plastic::Memory;
use super::renewed::{begin_anew, shear_of};
use super::tensor::{column, det, matrix, product, transposed, turned, M3, UNIT, V6};
use super::test_parts::*;
use super::{Beyond, Ending, Hardening, Law, Study};
use crate::Restraint;
use kangal_field::generate::Cell;

/// `250 + 2000 p`, for any strain here.
fn curve() -> Hardening {
    Hardening::table(vec![[0.0, 250.0], [10.0, 20_250.0]], Beyond::Hold)
}

/// Shear, plastic strain without the elastic part `g / sqrt 3`, and the shear
/// stress worked out in steps of 0.005.
const KNOWN: [[f64; 3]; 3] = [
    [1.0, 0.57735, 804.350],
    [2.0, 1.15470, 1465.479],
    [4.0, 2.30940, 2787.328],
];

/// A block of bricks, tetrahedra or both whose skin is sheared; the place in
/// its middle is free.
#[test]
fn a_block_sheared_far_keeps_its_strength() {
    for cell in [Cell::Brick, Cell::Tets] {
        for [shear, strain, stress] in KNOWN {
            let mesh = of_cells([1.0; 3], [2; 3], false, |_| cell, straight);
            let mut problem = empty();
            for (n, p) in mesh.nodes.iter().enumerate() {
                if p.iter().any(|x| *x < 1e-9 || *x > 1.0 - 1e-9) {
                    let move_by = [shear * p[1], 0.0, 0.0];
                    problem.restraints.extend((0..3u8).map(|dof| Restraint {
                        node: n as u32,
                        dof,
                        value: move_by[usize::from(dof)],
                    }));
                }
            }
            let model = one(mesh, problem);
            let mut study = Study {
                large: true,
                ..Study::new(&model, vec![metal(curve())])
            };
            study.control.strain = 0.02;
            let out = compute(&study);
            assert_eq!(out.ending, Ending::Complete);
            let last = &out.kept.last().unwrap().bodies[0];
            for (s, p) in last.stress.iter().zip(&last.plastic_strain) {
                close(s[5], stress, 0.003, "the shear stress");
                close(*p, strain, 0.012, "the plastic strain");
                close(s[5], (250.0 + 2000.0 * p) / 3f64.sqrt(), 0.002, "its curve");
            }
        }
    }
}

/// The true stress after the way `at`, and what the point remembers.
fn along(law: &Law, steps: usize, at: impl Fn(f64) -> M3) -> (V6, Memory) {
    let ask = Ask {
        large: true,
        stiffness: false,
        stressed: false,
        hours: 0.0,
    };
    let mut memory = Memory::NEW;
    let mut stress = [0.0; 6];
    for step in 1..=steps {
        let f = at(step as f64 / steps as f64);
        let (own, after) = at_once(law, &f, &product(&transposed(&f), &f), &memory, ask);
        stress = column(&turned(&f, &matrix(&own.stress))).map(|s| s / det(&f));
        memory = after;
        begin_anew(&mut memory, &f, law.shear());
    }
    (stress, memory)
}

fn sheared(g: f64) -> M3 {
    [[1.0, g, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

/// Sheared to 2 and back while the body turns, with a yield surface that
/// moves: the stress turns with it.
#[test]
fn a_moving_yield_surface_turns_with_the_body() {
    let law = metal(curve().moving(1.0));
    let there_and_back = |t: f64| sheared(if t < 0.5 { 4.0 * t } else { 4.0 - 4.0 * t });
    let turn = |t: f64| {
        let (s, c) = (4.0 * t).sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    };
    let (still, a) = along(&law, 400, there_and_back);
    let (moving, b) = along(&law, 400, |t| product(&turn(t), &there_and_back(t)));
    let want = column(&turned(&turn(1.0), &matrix(&still)));
    let size = want.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    assert!(size > 50.0, "{want:?}");
    assert!((0..6).all(|k| (moving[k] - want[k]).abs() < 1e-7 * size));
    close(a.gathered, b.gathered, 1e-9, "the plastic strain");
}

/// Pressed along axes that stay it needs no new start, and has the same
/// answer with one: closed.
#[test]
fn axes_that_stay_lose_nothing() {
    let (end, law) = (-0.7f64, metal(curve()));
    let pressed = |t: f64| {
        let [thick, wide] = [(end * t).exp(), (-0.5 * end * t).exp()];
        [[wide, 0.0, 0.0], [0.0, wide, 0.0], [0.0, 0.0, thick]]
    };
    let (stress, memory) = along(&law, 200, pressed);
    // Pulled and squeezed without a change of volume: 2 G e = 2/3 sigma.
    let three = 3.0 * law.shear();
    let gathered = (-end * three - 250.0) / (three + 2000.0);
    close(memory.gathered, gathered, 1e-9, "the plastic strain");
    let size = stress[0] - stress[2];
    close(size, 250.0 + 2000.0 * gathered, 1e-9, "the stress");
}

/// At one place the new start is the same every time.
#[test]
fn beginning_twice_is_beginning_once() {
    let law = metal(curve().moving(0.5));
    let (_, once) = along(&law, 20, |t| sheared(0.6 * t));
    assert!(once.start != UNIT && once.strain == [0.0; 6]);
    let mut twice = once;
    begin_anew(&mut twice, &sheared(0.6), law.shear());
    assert_eq!(once, twice);
}

#[test]
fn a_shear_is_told_by_its_stretches() {
    for g in [0.0, 0.5, 2.0] {
        assert!((shear_of(&sheared(g)) - g).abs() < 1e-9);
    }
}
