// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure equation of flows on the card of this computer against the
//! processor. One test, since the place is set for the whole program; without
//! a card it says so and passes. Design: `docs/design/card.md`, "Pressure of
//! flows".

use glam::DVec3;
use kangal_flow::{
    blocks, solve, Case, Condition, Entering, Flow, Fluid, Motion, Options, Place as Side,
    Velocity, Wall, Watch,
};
use kangal_limits::{set_place, Place};
use kangal_linsolve::place::log;
use std::time::Instant;

const FLUID: Fluid = Fluid {
    density: 1.0,
    viscosity: 0.01,
    conductivity: 0.01,
    heat_capacity: 1.0,
    expansion: 0.0,
};

/// A square duct twice as long as high, `rows` cells high: with an
/// inlet and an outlet, or closed, with a lid that moves, where no face gives
/// a pressure.
fn duct(rows: usize, closed: bool, rounds: usize, place: Place) -> (Flow, Vec<log::Solved>) {
    let mesh = blocks([2 * rows, rows, rows], [false; 3], |p| {
        DVec3::new(2.0 * p.x, p.y, p.z)
    });
    let still = || Condition::Wall(Wall::default());
    let mut case = Case::new(FLUID);
    for side in 0..6 {
        case = case.with(Side::Side(side), still());
    }
    let entering = Velocity::Vector(DVec3::X);
    let case = match closed {
        true => case.with(
            Side::Side(3),
            Condition::Wall(Wall {
                motion: Motion::Sliding(DVec3::X),
                ..Wall::default()
            }),
        ),
        false => case
            .with(
                Side::Side(0),
                Condition::Velocity(entering, Entering::default()),
            )
            .with(Side::Side(1), Condition::Pressure(0.0, Entering::default())),
    };
    let options = Options {
        rounds,
        tolerance: 1e-6,
        ..Options::default()
    };
    set_place(place);
    log::take();
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let start = Instant::now();
    let flow = solve(&mesh, &case, &options, &mut watch).unwrap_or_else(|e| panic!("{e}"));
    println!(
        "{place:?}: {} cells, {} rounds in {:.2} s, converged {}",
        mesh.cells(),
        flow.rounds.len(),
        start.elapsed().as_secs_f64(),
        flow.converged
    );
    let told = log::take();
    log::told(&told).iter().for_each(|l| println!("  {l}"));
    (flow, told)
}

#[test]
fn the_card_gives_the_flow_of_the_processor() {
    kangal_card::install();
    for closed in [false, true] {
        let (there, told) = duct(12, closed, 2000, Place::Card);
        if told.is_empty() {
            println!("not tested: there is no card");
            return;
        }
        let (here, none) = duct(12, closed, 2000, Place::Processor);
        assert!(none.is_empty() && there.converged && here.converged);
        assert!(told.iter().all(|s| s.card.is_some()), "{:?}", told.last());
        let off = there.velocity.iter().zip(&here.velocity);
        let off = off.map(|(a, b)| (*a - *b).length()).fold(0.0, f64::max);
        println!("velocities apart by {off:.1e}");
        assert!(off < 1e-4, "{off}");
        assert!(there.mass_error.abs() < 1e-6, "{}", there.mass_error);
    }
}

/// `CELLS=80` gives the cells along the height, `ROUNDS=20` the rounds.
#[test]
#[ignore = "measures time"]
fn the_times_of_both_places() {
    kangal_card::install();
    let number = |name, default| std::env::var(name).map_or(default, |c| c.parse().unwrap());
    let (cells, rounds) = (number("CELLS", 40), number("ROUNDS", 20));
    for place in [Place::Card, Place::Processor] {
        duct(cells, false, rounds, place);
    }
}
