// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids solved on the card of this computer against the factorisation and
//! the iteration of the processor. One test, since the place is set for the
//! whole program. Without a card it says so and passes.
//! Design: `docs/design/card.md`.

mod common;

use common::{bar, difference, iterate};
use kangal_fe::directions::Placed;
use kangal_fe::{Material, Problem};
use kangal_field::Mesh;
use kangal_limits::{set_place, Place};
use kangal_linsolve::place::{log, Declined, Solved};
use std::sync::Arc;

fn solved(mesh: &Mesh, p: &Problem, place: Place) -> (Vec<f64>, Vec<Solved>) {
    set_place(place);
    log::take();
    let found = kangal_fe::solve_with(mesh, p, &iterate()).unwrap();
    (found.displacement, log::take())
}

/// Two materials 3,000 times apart, side by side along the bar.
fn of_two(size: [f64; 3], cells: [usize; 3]) -> (Mesh, Problem) {
    let (mesh, mut p) = bar(size, cells, 0.3);
    let soft = Material { e: 70.0, nu: 0.45 };
    let (stiff, block) = (p.material.d_matrix(), &mesh.blocks[0]);
    let laws = (0..block.len()).map(|e| {
        let middle: f64 = (block.element(e)[..4].iter())
            .map(|&n| mesh.nodes[n as usize][0] / 4.0)
            .sum();
        match middle > size[0] / 3.0 && middle < 2.0 * size[0] / 3.0 {
            true => soft.d_matrix(),
            false => stiff,
        }
    });
    let laws: Vec<_> = laws.collect();
    p.placed = Some(Arc::new(Placed::new(&mesh, &laws, None).unwrap()));
    (mesh, p)
}

#[test]
fn the_card_gives_the_results_of_the_processor() {
    kangal_card::install();
    let one = |size, cells, nu| bar(size, cells, nu);
    let cases = [
        ("compact", one([60.0, 30.0, 30.0], [16, 8, 8], 0.3)),
        ("thin", one([100.0, 20.0, 1.0], [30, 6, 1], 0.3)),
        ("very thin", one([200.0, 20.0, 1.0], [60, 6, 1], 0.3)),
        (
            "nearly incompressible",
            one([60.0, 30.0, 30.0], [12, 6, 6], 0.49),
        ),
        ("two materials", of_two([60.0, 30.0, 30.0], [12, 6, 6])),
    ];
    for (name, (mesh, p)) in cases {
        let direct = kangal_fe::solve(&mesh, &p).unwrap().displacement;
        let (there, told) = solved(&mesh, &p, Place::Card);
        if told[0].declined == Some(Declined::NoCard) {
            println!("not tested: there is no card");
            return;
        }
        let (here, _) = solved(&mesh, &p, Place::Processor);
        let off = [&there, &here].map(|x| difference(x, &direct));
        println!(
            "{name}: card {:.1e}, processor {:.1e}; {told:?}",
            off[0], off[1]
        );
        assert!(off[0] < 1e-6, "{name}: {off:?}");
        assert!(told[0].card.is_some(), "{name}: {told:?}");
    }
    // A part nobody holds is refused in the same words as by the processor.
    let (mesh, mut p) = one([60.0, 30.0, 30.0], [8, 4, 4], 0.3);
    p.restraints.clear();
    let loose = [Place::Card, Place::Processor].map(|place| {
        set_place(place);
        kangal_fe::solve_with(&mesh, &p, &iterate()).is_err()
    });
    assert_eq!(loose, [true, true]);
}
