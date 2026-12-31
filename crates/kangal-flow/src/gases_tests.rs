// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases that mix, their weight, dew and the age of the air, on meshes of their own against
//! what can be worked out by hand.

use super::*;
use crate::{
    blocks, solve, Condition, Flow, Fluid, Mesh, Motion, Options, Velocity, Wall, WallHeat, Watch,
};

const LENGTH: f64 = 2.0;
const SPEED: f64 = 0.1;

fn run(mesh: &Mesh, case: &Case) -> Flow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    solve(mesh, case, &Options::default(), &mut watch).unwrap_or_else(|e| panic!("{e}"))
}

/// A channel of `LENGTH` m between two plates 0.1 m apart that let the air slide by; it enters
/// at low x and leaves at high x.
fn channel(cells: usize, brings: Entering, plates: WallHeat) -> (Mesh, Case) {
    let mesh = blocks([cells, 8, 1], [false; 3], |p| {
        DVec3::new(LENGTH * p.x, 0.1 * p.y, 0.1 * p.z)
    });
    let plate = || {
        Condition::Wall(Wall {
            motion: Motion::Sliding(DVec3::X * SPEED),
            heat: plates.clone(),
            ..Wall::default()
        })
    };
    let enters = Condition::Velocity(Velocity::Normal(SPEED), brings);
    let case = Case::new(Fluid::AIR)
        .with(Place::Side(0), enters)
        .with(Place::Side(1), Condition::Pressure(0.0, brings))
        .with(Place::Side(2), plate())
        .with(Place::Side(3), plate());
    (mesh, case)
}

const VAPOUR: Mixed = Mixed {
    spreads: 25e-6,
    molar: 18.015,
};
const HELIUM: Mixed = Mixed {
    spreads: 66e-6,
    molar: 4.0026,
};

fn gases(kinds: Vec<Mixed>, weighs: Option<DVec3>) -> Gases {
    Gases {
        kinds,
        medium: 28.964,
        weighs,
        dew: None,
    }
}

/// A tenth of helium by mass: 1 / (28.964 (0.1/4.0026 + 0.9/28.964)) of the weight of air.
#[test]
fn helium_makes_air_light() {
    let g = gases(vec![HELIUM], Some(DVec3::ZERO));
    assert!(
        (g.lighter(|_| 0.1) - 0.61592).abs() < 1e-4,
        "{}",
        g.lighter(|_| 0.1)
    );
    assert_eq!(g.lighter(|_| 0.0), 1.0);
    let brings = Entering {
        gases: [0.1, 0.0, 0.0],
        ..Entering::default()
    };
    let (mesh, mut case) = channel(20, brings, WallHeat::Insulated);
    case.gases = Some(g);
    let f = run(&mesh, &case);
    let own = &f.openings;
    // As much volume enters as of air, and the mass is that of the mixture.
    let mass = Fluid::AIR.density * 0.61592 * SPEED * 0.01;
    assert!((own[0].mass_flow / mass - 1.0).abs() < 1e-3, "{own:?}");
    assert!(f.converged && f.mass_error.abs() < 1e-6);
    assert!(f.gases[0].iter().all(|y| (y - 0.1).abs() < 1e-5));
    assert!((own[1].gases[0] - 0.1).abs() < 1e-5 && f.clipped.is_none());
}

/// In even flow the air is as old as its way is long.
#[test]
fn air_grows_older_on_its_way() {
    let (mesh, mut case) = channel(40, Entering::default(), WallHeat::Insulated);
    case.age = true;
    let f = run(&mesh, &case);
    let volume: f64 = mesh.volume.iter().sum();
    let mean = f
        .age
        .iter()
        .zip(&mesh.volume)
        .map(|(a, v)| a * v)
        .sum::<f64>()
        / volume;
    assert!((mean * SPEED / (0.5 * LENGTH) - 1.0).abs() < 0.02, "{mean}");
    // That of the last cells, half a cell before the end.
    let leaves = f.openings[1].age;
    assert!((leaves * SPEED / LENGTH - 1.0).abs() < 0.03, "{leaves}");
}

/// Moist air between cold plates: what settles is what the air that leaves lacks, and none
/// settles on plates above the dew point.
#[test]
fn vapour_settles_on_cold_walls() {
    let share = share_of(0.6 * saturated(35.0), 101_325.0);
    let brings = Entering {
        temperature: 35.0,
        gases: [share, 0.0, 0.0],
        ..Entering::default()
    };
    let settled = |plates: f64| {
        let (mesh, mut case) = channel(40, brings, WallHeat::Temperature(plates));
        case.heat = Heat::Carried;
        case.gases = Some(Gases {
            dew: Some(Dew {
                which: 0,
                pressure: 101_325.0,
                zero: 0.0,
            }),
            ..gases(vec![VAPOUR], None)
        });
        let f = run(&mesh, &case);
        let lacks: f64 = f.openings.iter().map(|o| o.mass_flow * o.gases[0]).sum();
        (f.dew.iter().map(|d| d.1).sum::<f64>(), lacks)
    };
    let (dew, lacks) = settled(10.0);
    assert!(
        dew > 0.0 && (dew / lacks - 1.0).abs() < 0.01,
        "{dew} {lacks}"
    );
    // The dew point is 26.07 °C.
    let (none, _) = settled(26.5);
    assert_eq!(none, 0.0);
}

/// The gases that enter are together no more than all of it.
#[test]
fn more_than_all_is_refused() {
    let brings = Entering {
        gases: [0.7, 0.4, 0.0],
        ..Entering::default()
    };
    let (mesh, mut case) = channel(4, brings, WallHeat::Insulated);
    case.gases = Some(gases(vec![HELIUM, VAPOUR], None));
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    assert!(solve(&mesh, &case, &Options::default(), &mut watch).is_err());
}
