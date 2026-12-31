// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of every law against differences of its forces, on whole
//! elements at a random state, and the laws alone.

use super::element::Ask;
use super::forces::Memories;
use super::plastic::{answer, Memory};
use super::setup::Ready;
use super::test_parts::*;
use super::{forces::Factors, tensor};
use super::{Hardening, Law, Relaxation, Rubber, Study, Uneven};
use kangal_field::Mesh;

/// Numbers between -1 and 1, always the same ones.
fn random(count: usize, mut seed: u64) -> Vec<f64> {
    (0..count)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / f64::from(1u32 << 30) - 1.0
        })
        .collect()
}

/// Checks `K v` against the difference of the forces at a state strained by
/// about `size`.
fn check(law: Law, parabolic: bool, large: bool, size: f64) {
    check_with(law, Vec::new(), parabolic, large, size);
}

/// The same for a body whose elements differ.
fn check_with(law: Law, uneven: Vec<Uneven>, parabolic: bool, large: bool, size: f64) {
    let mesh = block([2.0, 1.0, 1.0], [2, 1, 1], parabolic, |p| {
        [p[0] + 0.1 * p[1] * p[2], p[1] + 0.1 * p[0], p[2]]
    });
    check_all(mesh, law, uneven, large, size);
}

/// The same on a mesh with the side sets of its six sides.
pub(super) fn check_on(mesh: Mesh, law: Law, large: bool, size: f64) {
    check_all(mesh, law, Vec::new(), large, size);
}

fn check_all(mesh: Mesh, law: Law, uneven: Vec<Uneven>, large: bool, size: f64) {
    let mut problem = empty();
    // All round: only then has a pressure that follows a symmetric change.
    for set in ["x0", "x1", "y0", "y1", "z0", "z1"] {
        pressure_on(&mut problem, &mesh, set, 0.1 * law.shear());
    }
    let count = 3 * mesh.nodes.len();
    let model = one(mesh, problem);
    let study = Study {
        large,
        uneven,
        ..Study::new(&model, vec![law.clone()])
    };
    let ready = Ready::new(&study, usize::MAX, &|| false).unwrap();
    let factors = Factors {
        loads: vec![1.0],
        moved: 1.0,
        ..Factors::default()
    };
    let ask = Ask {
        large,
        stiffness: true,
        stressed: true,
        hours: 0.0,
    };
    let fresh: Memories = vec![vec![Memory::default(); ready.solids[0].count()]];
    let scaled = |v: Vec<f64>, s: f64| -> Vec<f64> { v.iter().map(|x| s * x).collect() };
    // A first state that leaves plastic strain, then on from there.
    let first = scaled(random(count, 7), size);
    let mut before = (ready
        .forces(
            &first,
            &factors,
            &fresh,
            &ready.untouched_joints(),
            ask,
            None,
        )
        .unwrap())
    .memories;
    // The next step counts from the shape this one left.
    if large {
        ready.solids[0].begin_anew(&first, &mut before[0]);
    }
    let u: Vec<f64> = (first.iter().zip(random(count, 8)))
        .map(|(a, b)| a + size * b)
        .collect();
    let along = random(count, 9);
    let forces = ready
        .forces(
            &u,
            &factors,
            &before,
            &ready.untouched_joints(),
            ask,
            Some(&along),
        )
        .unwrap();
    let step = 1e-6 * size;
    let at = |s: f64| {
        let u: Vec<f64> = u.iter().zip(&along).map(|(u, d)| u + s * d).collect();
        ready
            .forces(&u, &factors, &before, &ready.untouched_joints(), ask, None)
            .unwrap()
            .left()
    };
    let (ahead, behind) = (at(step), at(-step));
    let most = forces.drag.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    for ((a, b), k) in ahead.iter().zip(&behind).zip(&forces.drag) {
        let slope = (b - a) / (2.0 * step);
        assert!(
            (slope - k).abs() < 1e-5 * most,
            "{law:?} large {large}: {slope} is not {k}"
        );
    }
    // The matrix does the same as the elements one by one.
    let k = forces.matrix.unwrap();
    let mut product = vec![0.0; count];
    for r in 0..count {
        for p in k.indptr[r]..k.indptr[r + 1] {
            let c = k.indices[p] as usize;
            product[r] += k.vals[p] * along[c];
            if c != r {
                product[c] += k.vals[p] * along[r];
            }
        }
    }
    for (a, b) in product.iter().zip(&forces.drag) {
        assert!((a - b).abs() < 1e-9 * most);
    }
}

fn hardening() -> Hardening {
    let points = vec![[0.0, 240.0], [0.01, 300.0], [0.1, 400.0]];
    Hardening::table(points, super::Beyond::Hold).moving(0.4)
}

fn rubbers() -> [Rubber; 3] {
    let yeoh = Rubber {
        c10: 0.4,
        c20: -0.02,
        c30: 0.01,
        ..Rubber::default()
    };
    let ogden = Rubber {
        ogden: vec![[0.6, 1.3], [0.01, 5.0], [-0.02, -2.0]],
        ..Rubber::default()
    };
    [Rubber::mooney(0.4, 0.1), yeoh, ogden]
}

/// Without time a relaxing law answers as at once.
fn relaxing(at_once: Law) -> Law {
    Law::Relaxing {
        at_once: Box::new(at_once),
        relaxation: Relaxation {
            branches: vec![[0.3, 0.01], [0.2, 1.0]],
        },
    }
}

#[test]
fn the_stiffness_is_the_change_of_the_forces() {
    for parabolic in [false, true] {
        check(steel(), parabolic, false, 1e-3);
        check(steel(), parabolic, true, 0.03);
        check(metal(hardening()), parabolic, false, 1e-3);
        check(metal(hardening()), parabolic, true, 0.03);
        for energy in rubbers() {
            let law = Law::Rubber {
                energy,
                bulk: 100.0,
            };
            check(law.clone(), parabolic, true, 0.03);
            check(relaxing(law), parabolic, true, 0.03);
        }
        check(relaxing(steel()), parabolic, false, 1e-3);
    }
}

/// The 12 elements of the block, no two alike, with stress in them.
#[test]
fn elements_that_differ_have_the_stiffness_of_their_forces() {
    let by = |stress: f64| {
        let own = |e: usize| {
            let part = e as f64 / 12.0;
            [
                stress,
                -stress * part,
                0.5 * stress,
                stress * part,
                0.0,
                0.1 * stress,
            ]
        };
        Uneven {
            times: (0..12).map(|e| 0.5 + 0.2 * e as f64).collect(),
            // One that relaxes takes none before the loads.
            stress: match stress {
                0.0 => Vec::new(),
                _ => (0..12).map(own).collect(),
            },
        }
    };
    for parabolic in [false, true] {
        for (large, size) in [(false, 1e-3), (true, 0.03)] {
            check_with(steel(), vec![by(80.0)], parabolic, large, size);
            check_with(metal(hardening()), vec![by(80.0)], parabolic, large, size);
        }
        check_with(relaxing(steel()), vec![by(0.0)], parabolic, false, 1e-3);
    }
}

/// Pulled freely along one axis past two corners of the curve, the stress is
/// that of the curve and the strain that of the bar.
#[test]
fn a_point_follows_its_curve() {
    let curve = hardening();
    let shear = YOUNG / 2.6;
    let mut memory = Memory::default();
    // Plastic flow along x: e = 3/2 of the deviator, engineering shear zero.
    for more in [0.005, 0.02, 0.05] {
        let elastic = 1.5 * more;
        let strain = [elastic, -0.5 * elastic, -0.5 * elastic, 0.0, 0.0, 0.0];
        let strain = std::array::from_fn(|k| memory.strain[k] + strain[k]);
        let (own, after) = answer(&strain, &memory, &curve, shear);
        let size = tensor::double(&own.stress, &own.stress) * 1.5;
        let carried = after.gathered;
        close(
            size.sqrt(),
            super::plastic::at(&curve, carried).0,
            1e-9,
            "the curve",
        );
        assert!(carried > memory.gathered);
        assert!((after.strain[0] + after.strain[1] + after.strain[2]).abs() < 1e-15);
        memory = after;
    }
}

#[test]
fn unusable_laws_are_refused() {
    let falls = Hardening::table(vec![[0.0, 300.0], [0.1, 200.0]], super::Beyond::Hold);
    assert!(metal(falls).check("Part", false).is_err());
    let late = Hardening::table(vec![[0.1, 300.0], [0.2, 400.0]], super::Beyond::Hold);
    assert!(metal(late).check("Part", false).is_err());
    assert!(Law::neo_hooke(1.0, 100.0).check("Part", false).is_err());
    assert!(Law::neo_hooke(1.0, 100.0).check("Part", true).is_ok());
}
