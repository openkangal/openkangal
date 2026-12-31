// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that burns on its way through a straight duct, against balances done by hand. A
//! published flame is in `kangal-verify`.

use crate::{
    blocks, solve, Burning, Case, Condition, Entering, Flow, Fluid, Mesh, Options, Place, Velocity,
    Wall, WallHeat, Watch,
};
use glam::DVec3;
use kangal_burn::{flame_complete, Feed, Fuel, Steps};

const FROM: Place = Place::Side(0);
const TO: Place = Place::Side(1);
const WALL: Place = Place::Side(2);
const ATM: f64 = 101_325.0;
/// m/s, through 0.1 m².
const SPEED: f64 = 2.0;

/// A duct of 1 m; between walls when `walls`, else as if it went on beside itself.
fn duct(along: usize, walls: bool) -> Mesh {
    let across = if walls { 12 } else { 1 };
    blocks([along, across, 1], [false, !walls, true], |p| {
        DVec3::new(p.x, 0.1 * p.y, p.z)
    })
}

fn feed(air_ratio: f64) -> Feed {
    Feed::new(Fuel::Methane, air_ratio)
}

/// The part of the mixed gas that is fuel.
fn stream(f: &Feed) -> f64 {
    let fuel = f.fuel.gas().mass();
    fuel / (fuel + f.air_given().mass())
}

fn case(burning: Burning, stream: f64, speed: f64) -> Case {
    let enters = Entering {
        temperature: 298.15,
        substance: stream,
        ..Entering::default()
    };
    let mut case = Case::new(Fluid::AIR)
        .with(FROM, Condition::Velocity(Velocity::Normal(speed), enters))
        .with(TO, Condition::Pressure(0.0, enters));
    case.burning = Some(burning);
    case
}

fn run(mesh: &Mesh, case: &Case) -> Flow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |r| {
            if r.round % 100 == 0 {
                println!("{r:?}");
            }
        },
    };
    let f = solve(mesh, case, &Options::default(), &mut watch).unwrap_or_else(|e| panic!("{e}"));
    println!("{} rounds, {:?}", f.rounds.len(), f.rounds.last());
    f
}

#[test]
fn a_mixed_gas_gets_as_hot_as_by_hand() {
    let f = feed(1.5);
    let case = case(Burning::new(Fuel::Methane), stream(&f), SPEED);
    let flow = run(&duct(20, false), &case);
    assert!(flow.converged);
    let hot = flame_complete(&f, ATM).unwrap();
    let out = flow.opening(TO).unwrap();
    assert!((out.temperature / hot.temperature - 1.0).abs() < 1e-3);
    // What enters cold leaves faster by how much it has swollen.
    let cold = f.mixture().density(298.15, ATM);
    let swells = cold / hot.mixture.density(hot.temperature, ATM);
    let ratio = -out.volume_flow / flow.opening(FROM).unwrap().volume_flow;
    assert!((ratio / swells - 1.0).abs() < 2e-3, "{ratio} {swells}");
    assert!(flow.mass_error.abs() < 1e-6);
    let burnt = flow.burnt.unwrap();
    assert!((burnt.power / burnt.fed - 1.0).abs() < 1e-3);
    assert!((burnt.fed / (0.1 * SPEED * cold * stream(&f) * 50.03e6) - 1.0).abs() < 1e-3);
}

#[test]
fn too_much_fuel_leaves_unburnt() {
    let share = 0.12;
    let case = case(Burning::new(Fuel::Methane), share, SPEED);
    let flow = run(&duct(20, false), &case);
    let burnt = flow.burnt.unwrap();
    let out = burnt.openings.iter().find(|o| o.place == TO).unwrap();
    // 0.88 of air with 0.2319 of oxygen, and 3.989 of it for each of fuel.
    let left = share - 0.88 * 0.2319 / 3.989;
    assert!(
        (out.unburnt / left - 1.0).abs() < 5e-3,
        "{} {left}",
        out.unburnt
    );
    assert!(burnt.oxygen.last().unwrap() < &1e-6);
}

/// Cold walls take heat, by touch and by light; what is left leaves.
#[test]
fn heat_goes_to_the_walls_or_out() {
    let f = feed(1.5);
    let wall = Wall {
        heat: WallHeat::Temperature(400.0),
        ..Wall::default()
    };
    let taken = |shine| {
        let burning = Burning {
            shine,
            ..Burning::new(Fuel::Methane)
        };
        let case = case(burning, stream(&f), SPEED).with(WALL, Condition::Wall(wall.clone()));
        let flow = run(&duct(30, true), &case);
        let fed = flow.burnt.as_ref().unwrap().fed;
        assert!((flow.heat_error / fed).abs() < 2e-3, "{}", flow.heat_error);
        -flow.wall_heat(|p| p == WALL) / fed
    };
    let (dark, bright) = (taken(None), taken(Some(0.8)));
    assert!(
        dark > 0.005 && bright > 1.3 * dark && bright < 0.9,
        "{dark} {bright}"
    );
}

/// The rate of one step lets a flame of a small duct stay when the gas is slow to pass,
/// and blows it out when it is fast.
#[test]
fn a_flame_is_blown_out() {
    let f = feed(1.2);
    let burning = Burning {
        steps: Some(Steps::One),
        ..Burning::new(Fuel::Methane)
    };
    let left = |speed: f64| {
        let flow = run(&duct(40, false), &case(burning, stream(&f), speed));
        let burnt = flow.burnt.unwrap();
        let out = burnt.openings.iter().find(|o| o.place == TO).unwrap();
        out.unburnt / stream(&f)
    };
    assert!(left(0.05) < 0.02);
    assert!(left(2000.0) > 0.9);
}

#[test]
fn what_cannot_be_is_named() {
    let mesh = duct(4, false);
    let refused = |case: &Case| {
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        solve(&mesh, case, &Options::default(), &mut watch).is_err()
    };
    let kerosene = Burning {
        steps: Some(Steps::One),
        ..Burning::new(Fuel::Kerosene)
    };
    assert!(refused(&case(kerosene, 0.05, 1.0)));
    let mut warm = case(Burning::new(Fuel::Methane), 0.05, 1.0);
    warm.substance = Some(1e-5);
    assert!(refused(&warm));
    // 20 °C, but told in K.
    let mut cold = case(Burning::new(Fuel::Methane), 0.05, 1.0);
    let enters = Entering {
        temperature: 20.0,
        ..Entering::default()
    };
    cold.conditions[1] = (TO, Condition::Pressure(0.0, enters));
    assert!(refused(&cold));
}
