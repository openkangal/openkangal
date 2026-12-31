// SPDX-License-Identifier: AGPL-3.0-or-later
//! How currents spread in rings and bars.

mod common;

use common::{close, grid, side, steps};
use kangal_electro::magnetic::{between, ring, Flow, Terminal, Way};
use kangal_electro::{ElectroError, ElectroMesh, SolveOptions};

const AXIS: [f64; 3] = [0.0, 0.0, 1.0];

/// A square ring, 4 mm outside, 2 mm inside, 1 mm high, in a box.
fn square() -> ElectroMesh {
    let xs = steps(-3.0, 3.0, 12);
    grid(&xs, &xs, &[0.0, 1.0, 2.0, 3.0], |c| {
        let far = c[0].abs().max(c[1].abs());
        u32::from(far > 1.0 && far < 2.0 && c[2] > 1.0 && c[2] < 2.0)
    })
}

fn around(mesh: &ElectroMesh, point: [f64; 3], way: Way) -> Result<Flow, ElectroError> {
    let conductivity = [0.0, 5.8e4];
    ring(
        mesh,
        &[1],
        [point, AXIS],
        way,
        &conductivity,
        &SolveOptions::default(),
    )
}

/// The current through the arm at `x` between 1 and 2, against the clock.
fn through(mesh: &ElectroMesh, flow: &Flow) -> f64 {
    let own = flow.density.iter().filter(|(t, _)| {
        let c = mesh.centre(*t as usize);
        c[0] > 1.0 && c[1].abs() < 0.5
    });
    own.map(|(t, j)| mesh.volume(*t as usize) * j[1]).sum()
}

#[test]
fn a_ring_carries_the_same_current_everywhere() {
    let mesh = square();
    let [solid, wound] = [Way::Solid, Way::Wound].map(|w| around(&mesh, [0.0; 3], w).unwrap());
    for flow in [&solid, &wound] {
        close(through(&mesh, flow), 1.0, 1e-8);
    }
    // Nothing heats less than the way the current takes by itself; a ring of
    // four arms of 2 mm and corners has more than those arms alone.
    assert!(solid.resistance <= wound.resistance * (1.0 + 1e-12));
    assert!(solid.resistance > 8.0 / 5.8e4 && solid.resistance < 12.0 / 5.8e4);
}

#[test]
fn an_axis_has_to_go_through_the_hole() {
    let mesh = square();
    let inside = around(&mesh, [1.6, 0.1, 0.0], Way::Wound);
    assert!(matches!(inside, Err(ElectroError::NoWay(_))));
    let beside = around(&mesh, [2.8, 0.1, 0.0], Way::Wound);
    assert!(matches!(beside, Err(ElectroError::NoWay(_))));
}

#[test]
fn a_bar_has_the_resistance_of_its_length() {
    let mesh = grid(
        &steps(0.0, 2.0, 2),
        &steps(0.0, 3.0, 2),
        &steps(0.0, 10.0, 5),
        |c| u32::from(c[2] > 4.0),
    );
    let end = Terminal {
        name: "in".into(),
        faces: side(&mesh, 5),
    };
    let conductivity = [2.0e4, 5.0e4];
    let run = |terminals: &[Terminal]| {
        between(
            &mesh,
            &[0, 1],
            terminals,
            &side(&mesh, 4),
            &conductivity,
            &SolveOptions::default(),
        )
    };
    let flows = run(std::slice::from_ref(&end)).unwrap();
    close(
        flows[0].resistance,
        4.0 / 2.0e4 / 6.0 + 6.0 / 5.0e4 / 6.0,
        1e-9,
    );
    for (_, j) in &flows[0].density {
        close(j[2], -1.0 / 6.0, 1e-8);
    }
    // The same faces cannot take two currents.
    assert!(matches!(
        run(&[end.clone(), end]),
        Err(ElectroError::NoWay(_))
    ));
}
