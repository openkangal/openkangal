// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bricks, wedges and pyramids beside tetrahedra: whatever the shape, the
//! answer is the known one.

use super::law_tests::check_on;
use super::plastic_tests::{tube_of, INNER, OUTER};
use super::test_parts::*;
use super::{hand, Ending, Hardening, Law, LoadSet, Study};
use kangal_field::generate::Cell;
use kangal_field::Mesh;

const ROW: [Cell; 4] = [Cell::Wedges, Cell::Brick, Cell::Joint, Cell::Tets];

/// A bar of all shapes along x, its inner nodes pushed out of line; the edges
/// stay straight.
fn row(parabolic: bool) -> Mesh {
    let mut mesh = of_cells(
        [8.0, 4.0, 4.0],
        [4, 2, 2],
        false,
        |[i, _, _]| ROW[i],
        straight,
    );
    mesh.map_nodes(|[x, y, z]| {
        // 0 on every side of the bar.
        let inside = x * (8.0 - x) * y * (4.0 - y) * z * (4.0 - z) / 256.0;
        [x + 0.2 * inside, y - 0.3 * inside, z + 0.25 * inside]
    });
    match parabolic {
        true => mesh.to_parabolic(),
        false => mesh,
    }
}

/// An even strain in all elements, and with it the stress of the curve.
#[test]
fn a_bar_of_all_shapes_yields_evenly() {
    let (tangent, strain) = (10_000.0, 0.01);
    for parabolic in [false, true] {
        let mesh = row(parabolic);
        let mut problem = empty();
        for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
            hold(&mut problem, &mesh, set, dof, 0.0);
        }
        hold(&mut problem, &mesh, "x1", 0, 8.0 * strain);
        let model = one(mesh, problem);
        let law = metal(Hardening::bilinear(YIELD, tangent, YOUNG));
        let study = Study::new(&model, vec![law]).then("Back", -1.0);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let first = YIELD + tangent * (strain - YIELD / YOUNG);
        let second = first + tangent * (2.0 * strain - 2.0 * first / YOUNG);
        for (kept, want) in out.kept.iter().zip([first, -second]) {
            let state = &kept.bodies[0];
            assert!(state.yielded.iter().all(|y| *y));
            for s in &state.stress {
                close(s[0], want, 1e-5, "along the bar");
                assert!(s[1..].iter().all(|v| v.abs() < 1e-4 * first), "{s:?}");
            }
        }
        let quality = out.history.last().unwrap().quality;
        assert!(
            quality.volume < 1e-6 && quality.balance < 1e-6,
            "{quality:?}"
        );
    }
}

/// The stiffness is the slope of the forces in every shape, for metal that
/// flows and rubber, with small and large displacements.
#[test]
fn the_stiffness_of_every_shape_is_the_slope_of_its_forces() {
    let curve = || Hardening::bilinear(YIELD, 2_000.0, YOUNG).moving(0.4);
    for parabolic in [false, true] {
        for large in [false, true] {
            check_on(row(parabolic), steel(), large, 0.01);
            check_on(row(parabolic), metal(curve()), large, 0.01);
        }
        check_on(row(parabolic), Law::neo_hooke(1.0, 500.0), true, 0.05);
    }
}

/// The growth of a tube that hardly changes its volume, against Lamé. The
/// linear brick was worked out apart from this code: 0.9926 of it. Linear wedges
/// are left out: their triangles lie in the plane of the strain and do lock.
#[test]
fn bricks_and_wedges_do_not_lock() {
    let poisson = 0.4999;
    let k = INNER * INNER / (OUTER * OUTER - INNER * INNER);
    let around = (1.0 - 2.0 * poisson) * INNER + OUTER * OUTER / INNER;
    let want = (1.0 + poisson) * k / YOUNG * around;
    for (cell, parabolic, part) in [
        (Cell::Brick, false, 0.015),
        (Cell::Brick, true, 0.003),
        (Cell::Wedges, true, 0.01),
    ] {
        let model = tube_of(1.0, 4, |size, cells, map| {
            of_cells(size, cells, parabolic, |_| cell, map)
        });
        // Never yields, but shares its volume as a metal does.
        let law = Law::Plastic {
            young: YOUNG,
            poisson,
            hardening: Hardening::ideal(1e6),
        };
        let mut study = Study::new(&model, vec![law]);
        watch_node(&mut study, [INNER, 0.0, 0.0]);
        let growth = compute(&study).history.last().unwrap().watched[0][0];
        println!("{cell:?} parabolic {parabolic}: {:.4}", growth / want);
        close(growth, want, part, "the bore");
    }
}

/// Hill's limit pressure with bricks.
#[test]
fn a_tube_of_bricks_collapses_at_its_limit_pressure() {
    let asked = 1.25;
    let pressure = asked * hand::tube_limit_pressure(INNER, OUTER, YIELD);
    for (cells, parabolic, part) in [(4, true, 0.015), (8, false, 0.03)] {
        let model = tube_of(pressure, cells, |size, cells, map| {
            of_cells(size, cells, parabolic, |_| Cell::Brick, map)
        });
        let out = compute(&Study::new(&model, vec![metal(Hardening::ideal(YIELD))]));
        let Ending::Limit(limit) = &out.ending else {
            panic!("{:?}", out.ending);
        };
        close(asked * limit.at.part, 1.0, part, "limit pressure");
    }
}

/// Free to bend, a bar whose warmth grows along it has no stress.
#[test]
fn a_free_bar_of_all_shapes_warms_without_stress() {
    let slope = 2e-4;
    // Not pushed: a skew element does not hold every function of the second
    // degree.
    let mesh = of_cells(
        [8.0, 4.0, 4.0],
        [4, 2, 2],
        true,
        |[i, _, _]| ROW[i],
        straight,
    );
    let mut problem = empty();
    for (place, dofs) in [
        ([0.0; 3], &[0, 1, 2][..]),
        ([8.0, 0.0, 0.0], &[1, 2]),
        ([0.0, 4.0, 0.0], &[2]),
    ] {
        let node = nearest(&mesh, place);
        dofs.iter().for_each(|d| pin(&mut problem, node, *d));
    }
    let warm = mesh.nodes.iter().map(|p| slope * p[0]).collect();
    let model = one(mesh, problem);
    for law in [steel(), metal(Hardening::ideal(YIELD))] {
        let mut study = Study::new(&model, vec![law]);
        study.loads = vec![LoadSet {
            warmed: vec![Vec::clone(&warm)],
            ..LoadSet::default()
        }];
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let stress = out.kept[0].bodies[0].stress.iter().flatten();
        let most = kangal_field::largest(stress.map(|s| s.abs()));
        println!("largest stress {most:.2e} MPa");
        assert!(most < 1e-2 * YOUNG * slope * 8.0, "{most}");
    }
}
