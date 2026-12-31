// SPDX-License-Identifier: AGPL-3.0-or-later
//! What grains and drops do to the gas, against balances that must close.

use super::*;
use crate::{
    blocks, solve, Case, Condition, Entering, Flight, Flow, Fluid, Heat, Mesh, Options, Particle,
    Place, Strike, TrackEnd, Tracks, Velocity, Watch,
};
use glam::DVec3;

const COLUMNS: usize = 40;

/// A duct one metre long whose gas moves at these speeds, column by column.
fn duct(speeds: &[f64]) -> (Mesh, Flow) {
    let mut mesh = blocks([COLUMNS, 1, 1], [false; 3], |p| {
        DVec3::new(p.x, 0.05 * p.y, 0.05 * p.z)
    });
    // Grains bounce off walls; the sides of a room are none.
    for b in &mut mesh.bounds {
        if let Place::Side(side @ 2..) = b.place {
            b.place = Place::Wall(u32::from(side));
        }
    }
    let of = |p: &DVec3| speeds[((p.x * COLUMNS as f64) as usize).min(COLUMNS - 1)];
    let flow = Flow {
        velocity: mesh.centre.iter().map(|p| DVec3::X * of(p)).collect(),
        ..Flow::default()
    };
    (mesh, flow)
}

fn flight() -> Flight<'static> {
    Flight {
        fluid: Fluid::AIR,
        eddies: None,
        strike: &|_| Strike::Sticks,
        seed: 7,
    }
}

/// 2 kg/s in `count` lots that enter at rest.
fn lots(count: usize, diameter: f64, density: f64) -> Vec<Parcel> {
    let one = |k: usize| Parcel {
        start: DVec3::new(1e-3, 0.02 + 0.01 * k as f64 / count as f64, 0.025),
        velocity: Some(DVec3::ZERO),
        particle: Particle {
            diameter,
            density,
            gravity: DVec3::ZERO,
        },
        temperature: 300.0,
        rate: 2.0 / count as f64,
        generation: 0,
    };
    (0..count).map(one).collect()
}

/// 1 kg/s of gas at 20 m/s meets 2 kg/s of grains at rest: both end at 6.6667 m/s, and what
/// one loses the other has, to the last digits.
#[test]
fn grains_slow_the_gas_and_nothing_is_lost() {
    let mut speeds = vec![20.0; COLUMNS];
    let mut fed = Fed::default();
    let mut last = 1.0;
    for _ in 0..80 {
        let (mesh, flow) = duct(&speeds);
        let tracks = Tracks::new(&mesh, &flow);
        let spray = tracks.spray(
            lots(10, 10e-6, 2650.0),
            &flight(),
            &Manner::default(),
            &Crowd::default(),
        );
        let won: f64 = (spray.ways.iter())
            .map(|w| w.left * w.track.speed.last().unwrap())
            .sum();
        assert!(
            // The gas is stopped at first, for each round takes too much; then neither has any.
            (spray.push.x + won).abs() < 1e-10 * won.max(1.0),
            "{} {won}",
            spray.push.x
        );
        assert!(spray.ways.iter().all(|w| w.left == w.began));
        last = fed.eased(&spray.fed, 0.5);
        // 1 kg/s of gas takes the push of each column.
        let mut speed = 20.0;
        for (i, now) in speeds.iter_mut().enumerate() {
            speed += fed.force[i].x * mesh.volume[i];
            *now = speed;
        }
    }
    assert!(last < 1e-3, "{last}");
    let end = speeds[COLUMNS - 1];
    assert!((end / (20.0 / 3.0) - 1.0).abs() < 0.01, "{end}");
}

/// Grains take the heat of the gas, and drops that dry take it as vapour.
#[test]
fn heat_and_vapour_balance() {
    let (mesh, flow) = duct(&[1.0; COLUMNS]);
    let tracks = Tracks::new(&mesh, &flow);
    let warmth = |share| Warmth {
        gas: Gaseous {
            density: 1.1,
            viscosity: 1.9e-5,
            conductivity: 0.0271,
            heat_capacity: 1010.0,
            molar_mass: 28.96e-3,
            pressure: 101_325.0,
        },
        temperature: share,
        zero: 0.0,
        share: &[],
        capacity: 800.0,
    };
    let warm = [500.0; COLUMNS];
    let grains = Manner {
        warm: Some(warmth(&warm)),
        ..Manner::default()
    };
    let fly = |diameter, manner: &Manner| {
        tracks.spray(
            lots(4, diameter, 1000.0),
            &flight(),
            manner,
            &Crowd::default(),
        )
    };
    let s = fly(20e-6, &grains);
    let won: f64 = (s.ways.iter())
        .map(|w| w.left * 800.0 * (w.temperature - 300.0))
        .sum();
    assert!(
        won > 0.0 && (s.heat + won).abs() < 1e-9 * won,
        "{} {won}",
        s.heat
    );
    assert!(s.ways.iter().all(|w| (w.temperature - 500.0).abs() < 0.1));

    let drops = Manner {
        liquid: Some(Liquid::WATER),
        dries: true,
        ..grains
    };
    let s = fly(200e-6, &drops);
    let dried: f64 = s.ways.iter().map(|w| w.dried).sum();
    let left: f64 = s.ways.iter().map(|w| w.left).sum();
    assert!(dried > 0.05 && left > 0.0, "{dried} {left}");
    assert!((dried + left - 2.0).abs() < 1e-9 && (s.vapour - dried).abs() < 1e-9);
    // Drops this small are gone before the end.
    let s = fly(10e-6, &drops);
    assert!(s.ways.iter().all(|w| w.track.end == TrackEnd::Gone));
    assert!((s.vapour - 2.0).abs() < 1e-9 && s.heat < -2.0 * 2.4e6);
}

/// Fast air strips a drop, and all that comes off goes on by itself.
#[test]
fn a_drop_breaks_and_keeps_its_mass() {
    let (mesh, flow) = duct(&[150.0; COLUMNS]);
    let tracks = Tracks::new(&mesh, &flow);
    let manner = Manner {
        liquid: Some(Liquid::WATER),
        breaks: true,
        ..Manner::default()
    };
    let s = tracks.spray(lots(4, 1e-3, 997.0), &flight(), &manner, &Crowd::default());
    let own = s.ways.iter().filter(|w| !w.is_child);
    assert!(own.clone().count() == 4 && own.clone().all(|w| w.diameter < 0.9e-3));
    assert!(s.ways.len() > 4);
    let left: f64 = s.ways.iter().map(|w| w.left).sum();
    assert!((left - 2.0).abs() < 1e-9, "{left}");
}

/// A wall that is wetted keeps what is not thrown back, and the hard grain eats it.
#[test]
fn a_wall_is_wetted_and_worn() {
    let (mesh, flow) = duct(&[0.0; COLUMNS]);
    let tracks = Tracks::new(&mesh, &flow);
    let does = Strike::Wets {
        splashes: 100.0,
        thrown: 0.25,
    };
    let own = Flight {
        strike: &|_| does,
        ..flight()
    };
    let wear = Wear {
        hardness: 1.53,
        constant: 65.0,
    };
    let manner = Manner {
        liquid: Some(Liquid::WATER),
        wear: Some(wear),
        ..Manner::default()
    };
    let mut fast = lots(1, 200e-6, 997.0);
    fast[0].start.y = 0.005;
    fast[0].velocity = Some(DVec3::NEG_Y * 30.0);
    let s = tracks.spray(fast, &own, &manner, &Crowd::default());
    let way = &s.ways[0];
    assert!(way.track.bounces >= 1 && way.splashed >= 1.5);
    let wet: f64 = s.wet.iter().sum();
    assert!((wet - 2.0).abs() < 1e-9 || way.track.end == TrackEnd::Lingers);
    // Nearly 2 kg/s at nearly 30 m/s, square on, and little from what came back.
    let worn: f64 = s.worn.iter().sum();
    let whole = 2.0 * wear.head_on(30.0, 200e-6);
    assert!(worn > 0.9 * whole && worn < 1.05 * whole, "{worn} {whole}");
}

/// Two lots of drops at different speeds meet; the lots stay as heavy and the drops grow.
#[test]
fn slow_drops_join() {
    let (mesh, flow) = duct(&[1.0; COLUMNS]);
    let tracks = Tracks::new(&mesh, &flow);
    let manner = Manner {
        liquid: Some(Liquid::WATER),
        joins: Some(12.0),
        ..Manner::default()
    };
    let mixed = || {
        let mut all = lots(40, 50e-6, 997.0);
        for p in all.iter_mut().step_by(2) {
            p.particle.diameter = 150e-6;
        }
        all
    };
    let first = tracks.spray(mixed(), &flight(), &manner, &Crowd::default());
    let s = tracks.spray(mixed(), &flight(), &manner, &first.crowd);
    let grown = s.ways.iter().filter(|w| w.diameter > 151e-6).count();
    assert!(grown > 0);
    assert!((s.ways.iter().map(|w| w.left).sum::<f64>() - 2.0).abs() < 1e-9);
}

/// What a flow is fed with comes out at its end: 5 N/m³, 1000 W/m³ and vapour along one metre.
#[test]
fn a_fed_flow_carries_it_out() {
    let mesh = blocks([20, 2, 2], [false; 3], |p| p * DVec3::new(1.0, 0.1, 0.1));
    let fluid = Fluid {
        density: 1.2,
        viscosity: 1.8e-5,
        conductivity: 0.026,
        heat_capacity: 1000.0,
        expansion: 0.0,
    };
    let enters = Entering::default();
    let mut case = Case::new(fluid)
        .with(
            Place::Side(0),
            Condition::Velocity(Velocity::Normal(2.0), enters),
        )
        .with(Place::Side(1), Condition::Pressure(0.0, enters));
    for side in 2..6 {
        case = case.with(Place::Side(side), Condition::Symmetry);
    }
    case.heat = Heat::Carried;
    case.substance = Some(1e-5);
    case.fed = Some(Fed {
        force: vec![DVec3::X * -5.0; mesh.fluid],
        heat: vec![1000.0; mesh.fluid],
        vapour: vec![0.024; mesh.fluid],
    });
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let f = solve(&mesh, &case, &Options::default(), &mut watch).unwrap();
    let [a, b] = [0, 1].map(|s| *f.opening(Place::Side(s)).unwrap());
    assert!((a.pressure - b.pressure - 5.0).abs() < 0.05, "{a:?} {b:?}");
    // 1000 W/m³ over 2 m/s of 1200 J/(m³ K); 0.024 kg/(m³ s) over 2.4 kg/(m² s).
    assert!((b.temperature - a.temperature - 0.41667).abs() < 0.005);
    assert!((b.substance[0] - 0.01).abs() < 1e-4);
    // Lists that do not fit the mesh are refused.
    case.fed = Some(Fed {
        heat: vec![0.0; 3],
        ..Fed::default()
    });
    assert!(solve(&mesh, &case, &Options::default(), &mut watch).is_err());
}
