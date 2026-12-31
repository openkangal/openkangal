// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is said to be too stiff is as stiff as it is said to be.

use super::super::point::{BuiltIn, OwnLaw};
use super::super::test_parts::*;
use super::super::{Hardening, Law, Study};
use super::*;
use kangal_field::generate::Cell;

const SIZE: [f64; 3] = [100.0, 10.0, 2.0];

/// A plate of 10 x 10 x 2 mm with elements of 1 mm.
fn plate(layers: usize, cell: Cell, parabolic: bool) -> Mesh {
    of_cells(
        [10.0, 10.0, 2.0],
        [10, 10, layers],
        parabolic,
        |_| cell,
        straight,
    )
}

fn found(mesh: &Mesh, law: &Law) -> Option<(usize, f64)> {
    too_stiff(mesh, law).into_iter().find_map(|s| match s {
        TooStiff::Bending { layers, times } => Some((layers, times)),
        _ => None,
    })
}

/// A cantilever of 100 x 10 x 2 mm under 1 N at its end bends 0.238168 mm by
/// Timoshenko's beam. How many times less it does with linear bricks of a
/// shared change of volume was worked out apart from this program; the
/// estimate is within 5 % of it.
#[test]
fn a_strip_is_as_stiff_as_it_is_told() {
    // Bricks along, across and in layers; times too stiff.
    for (cells, times) in [
        ([20, 2, 1], 2.8959),
        ([20, 2, 2], 3.3514),
        ([50, 5, 2], 1.3156),
    ] {
        let mesh = of_cells(SIZE, cells, false, |_| Cell::Brick, straight);
        let mut problem = empty();
        hold(&mut problem, &mesh, "x0", 0, 0.0);
        hold(&mut problem, &mesh, "x0", 2, 0.0);
        pin(&mut problem, nearest(&mesh, [0.0; 3]), 1);
        force_on(&mut problem, &mesh, "x1", [0.0, 0.0, 1.0]);
        let (count, told) = found(&mesh, &steel()).expect("it is too stiff");
        assert_eq!(count, cells[2]);
        close(told, times, 0.05, "what is told");
        let model = one(mesh, problem);
        let mut study = Study::new(&model, vec![steel()]);
        watch_node(&mut study, SIZE);
        let out = compute(&study);
        let end = out.history.last().unwrap().watched[0][2];
        close(end, 0.238168 / times, 0.003, "the end");
    }
}

#[test]
fn one_layer_is_told_however_short_its_elements_are() {
    let mesh = plate(1, Cell::Brick, false);
    let (layers, times) = found(&mesh, &steel()).expect("one layer");
    assert!(layers == 1 && !is_too_stiff(times), "{times}");
}

#[test]
fn enough_layers_and_middle_nodes_are_not_told() {
    assert_eq!(too_stiff(&plate(4, Cell::Brick, false), &steel()), []);
    assert_eq!(too_stiff(&plate(1, Cell::Brick, true), &steel()), []);
    assert_eq!(too_stiff(&plate(1, Cell::Tets, false), &steel()), []);
}

#[test]
fn wedges_and_laws_that_keep_the_volume_are_told() {
    let curve = Hardening::bilinear(YIELD, 2_000.0, YOUNG);
    let wedges = plate(4, Cell::Wedges, false);
    let said = |mesh: &Mesh, law: &Law| too_stiff(mesh, law);
    assert!(said(&wedges, &metal(curve.clone())).contains(&TooStiff::Wedges(1.0)));
    assert!(!said(&wedges, &steel()).contains(&TooStiff::Wedges(1.0)));
    // Of the laws of the program as laws of their own only the elastic one
    // answers to the volume itself.
    let own = |law: Law| Law::Own(OwnLaw::new(BuiltIn::new(law).unwrap()));
    let bricks = plate(4, Cell::Brick, false);
    assert_eq!(said(&bricks, &own(metal(curve))), []);
    let rubbery = Law::Elastic {
        young: 10.0,
        poisson: 0.49,
    };
    assert_eq!(said(&bricks, &own(rubbery)), [TooStiff::OwnLaw]);
}
