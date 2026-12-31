// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow through one passage of a wheel (docs/design/blade-passage.md), from solids
//! to head and power.

mod paddles;

use glam::DVec3;
use kangal_analysis::flow::{
    compute_ring, rows_in_turns, Blown, Cells, Fluid, Gas, Holes, Leaves, OfWalls, Pressed,
    RingBlow, RingCase, RingOutcome, Stirred, WallState,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_geom::boolean::subtract;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;
use paddles::{paddles, whole, BLADES, HUB, LONG, TIP};
use std::f64::consts::PI;

fn case(wheel: &Solid) -> RingCase<'_> {
    RingCase {
        bodies: vec![wheel],
        still: vec![false],
        fluid: Fluid::WATER,
        through: DVec3::ZERO,
        axis: DVec3::Z,
        speed: 1.0 / (1e-3 * TIP),
        blades: BLADES,
        along: true,
        leaves: Leaves::Along,
        before: 0.4,
        behind: 0.8,
        cut: [None; 2],
        gap: 0.3,
        gap_cells: 4,
        hub_goes_on: true,
        flows: Vec::new(),
        pressed: None,
        swirl: 0.0,
        turbulence: Stirred::Told,
        cells: Cells {
            size: Some(1.5),
            ..Cells::default()
        },
        rounds: 800,
    }
}

fn computed(case: &RingCase) -> Result<RingOutcome, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let out = compute_ring(case, &mut watch);
    if let Ok(o) = &out {
        println!("{} cells, areas {:?}, {:?}", o.cells, o.areas, o.notes);
        for p in &o.points {
            println!(
                "{} m³/s: rise {} Pa, {} W, efficiency {:?}, swirl {:?}, {:?}",
                p.flow, p.rise, p.power, p.efficiency, p.found_again, p.quality
            );
        }
    }
    out
}

/// Long blades close to each other make the fluid turn as the wheel does: at the
/// radius r with ω r. That takes the power ρ Q ω² (r² in the mean), whatever is lost
/// at their edges.
#[test]
fn long_straight_blades_make_the_fluid_turn_with_them() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    let open = PI * (TIP * TIP - HUB * HUB) * 1e-6;
    let through = 2.0 * open;
    c.flows = vec![through];
    let out = computed(&c).unwrap();
    assert!((out.radius / TIP - 1.0).abs() < 1e-3);
    // The pipe is a gap wider than the wheel.
    assert!((out.areas[0] / open - 1.0).abs() < 0.04, "{:?}", out.areas);
    let p = &out.points[0];
    let mean = 0.5 * (TIP * TIP + HUB * HUB) * 1e-6;
    let power = c.fluid.density * through * c.speed * c.speed * mean;
    assert!((p.power / power - 1.0).abs() < 0.12, "{} {power}", p.power);
    let found = p.found_again.unwrap();
    assert!((found - 1.0).abs() < 0.08, "{found}");
    // Edges that stand across the way take more than the turning gives.
    assert!(p.rise < p.power / through);
    assert!(p.leaves_at > 0.2 && p.leaves_at < 0.5, "{}", p.leaves_at);
}

/// The other way round about the axis nothing changes but signs.
#[test]
fn a_wheel_turns_either_way() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.flows = vec![4e-3];
    let one = computed(&c).unwrap();
    c.speed = -c.speed;
    let other = computed(&c).unwrap();
    let (a, b) = (&one.points[0], &other.points[0]);
    assert!((a.power / b.power - 1.0).abs() < 0.03);
    assert!((a.torque / b.torque + 1.0).abs() < 0.03);
    assert!((a.leaves_at - b.leaves_at).abs() < 0.02);
}

#[test]
fn what_cannot_be_is_refused_by_name() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    let why = |c: &RingCase| match computed(c) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{:?}", other.err()),
    };
    assert!(why(&c).contains("how much passes"));
    c.flows = vec![1e-3];
    c.leaves = Leaves::Outwards;
    assert!(why(&c).contains("housing"));
    c.leaves = Leaves::Along;
    c.still = vec![true];
    assert!(why(&c).contains("no body turns"));
}

/// A plain housing around the same wheel stands for the pipe.
#[test]
fn a_housing_takes_the_place_of_the_pipe() {
    let wheel = paddles(0.0, LONG);
    let base = Frame::new(DVec3::Z * -5.0, DVec3::Z, DVec3::X).unwrap();
    let tube = make_cylinder(&base, TIP + 4.0, LONG + 10.0).unwrap();
    let longer = Frame::new(DVec3::Z * -6.0, DVec3::Z, DVec3::X).unwrap();
    let hole = make_cylinder(&longer, TIP + 0.3, LONG + 12.0).unwrap();
    let housing = whole(subtract(&tube, &hole));
    let mut c = case(&wheel);
    // Beside the housing the lines of the cells lie otherwise, and with 3 mm the blades
    // are thinner than the cells at the hub and let fluid through.
    c.cells.size = Some(2.2);
    c.flows = vec![4e-3];
    let alone = computed(&c).unwrap();
    c.bodies.push(&housing);
    c.still.push(true);
    let housed = computed(&c).unwrap();
    assert!(housed.notes.is_empty(), "{:?}", housed.notes);
    let ratio = housed.points[0].power / alone.points[0].power;
    assert!((ratio - 1.0).abs() < 0.05, "{ratio}");
    assert!((housed.areas[0] / alone.areas[0] - 1.0).abs() < 0.02);
}

/// Slow beside sound, air that is pressed together does in the wheel what air of an
/// even density does. The pressure behind is that found for the even one.
#[test]
#[ignore = "known fault: a blower passes about 10 % less against a given pressure"]
fn a_slow_gas_does_as_a_liquid() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.speed = 60.0 / (1e-3 * TIP);
    let gas = Pressed {
        gas: Gas::AIR,
        pressure: 1e5,
        temperature: 293.15,
        behind: Vec::new(),
        walls: None,
        blows: Vec::new(),
    };
    c.fluid = Fluid {
        density: gas.pressure / (gas.gas.gas_constant * gas.temperature),
        ..Fluid::AIR
    };
    c.flows = vec![0.15];
    let even = computed(&c).unwrap();
    let behind = gas.pressure + even.points[0].rise_static;
    c.pressed = Some(Pressed {
        behind: vec![behind],
        ..gas
    });
    let out = computed(&c).unwrap();
    let (a, b) = (&even.points[0], &out.points[0]);
    let pressed = b.pressed.unwrap();
    println!("{pressed:?}");
    assert!((b.flow / a.flow - 1.0).abs() < 0.1, "{} {}", b.flow, a.flow);
    assert!((b.power / b.flow / (a.power / a.flow) - 1.0).abs() < 0.08);
    assert!((b.found_again.unwrap() - 1.0).abs() < 0.08);
}

/// Air that is pressed together may come turning as well: with the speed of the wheel
/// in the mean it takes little work any more. Blades that make it turn as they do give each
/// kilogram ω² r² - ω r v in the mean (Euler), v being how fast it comes round.
#[test]
fn a_gas_that_turns_already_takes_less_work() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.speed = 60.0 / (1e-3 * TIP);
    c.fluid = Fluid {
        density: 1e5 / (Gas::AIR.gas_constant * 293.15),
        ..Fluid::AIR
    };
    c.pressed = Some(Pressed {
        gas: Gas::AIR,
        pressure: 1e5,
        temperature: 293.15,
        // So much passes that the air comes round with 0.8 of the wheel's mean speed.
        behind: vec![9.5e4],
        walls: None,
        blows: Vec::new(),
    });
    let work = |c: &RingCase| {
        let out = computed(c).unwrap();
        let p = &out.points[0];
        let work = p.power / p.pressed.as_ref().unwrap().mass;
        let along = p.flow / out.areas[0];
        // Over the ring: the mean of r² and that of r.
        let (tip, hub) = (1e-3 * TIP, 1e-3 * HUB);
        let square = 0.5 * (tip * tip + hub * hub);
        let mean = 2.0 / 3.0 * (tip.powi(3) - hub.powi(3)) / (tip * tip - hub * hub);
        let euler = c.speed * (c.speed * square - mean * along * c.swirl.tan());
        println!("{work} J/kg, Euler {euler}, {along} m/s");
        // Edges that stand across the way add to it.
        assert!((work / euler - 1.0).abs() < 0.15, "{work} {euler}");
        work
    };
    let straight = work(&c);
    c.swirl = 0.5;
    let turning = work(&c);
    assert!(
        straight > 0.0 && turning < 0.6 * straight,
        "{turning} {straight}"
    );
}

fn warm_air(walls: f64, blows: Vec<RingBlow>) -> Pressed {
    Pressed {
        gas: Gas::AIR,
        pressure: 1e5,
        temperature: 500.0,
        behind: vec![9.8e4],
        walls: Some(walls),
        blows,
    }
}

/// Warm air loses heat to cooler walls. What the walls of the whole wheel tell for the
/// heat of the part adds up to what the air lost.
#[test]
fn a_gas_warms_the_walls() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.speed = 20.0 / (1e-3 * TIP);
    c.pressed = Some(warm_air(300.0, Vec::new()));
    let p = computed(&c).unwrap().points.remove(0);
    let walls = p.walls.unwrap();
    assert!(walls.is_sound());
    let area = |i: usize| DVec3::from_array(walls.pieces[i].area).length();
    // mW to W.
    let taken: f64 = (0..walls.pieces.len())
        .map(|i| 1e-3 * walls.flux[i] * area(i))
        .sum();
    let lost = -p.pressed.unwrap().heat;
    println!("the walls take {taken} W of {lost} W");
    assert!(
        lost > 0.0 && (taken / lost - 1.0).abs() < 0.1,
        "{taken} {lost}"
    );
    assert!((p.found_again.unwrap() - 1.0).abs() < 0.1);
    let film = walls.film.iter().zip(&walls.around).zip(&walls.temperature);
    for (((h, around), at), q) in film.zip(&walls.flux) {
        assert!((h * (around - at) - q).abs() < 1e-6 * q.abs().max(1e-6));
    }
}

/// Cool air blown out of the hub keeps heat from the wheel; what is blown in is found
/// again behind.
#[test]
fn air_out_of_a_wall_keeps_it_cool() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.speed = 20.0 / (1e-3 * TIP);
    c.pressed = Some(warm_air(300.0, Vec::new()));
    let out = computed(&c).unwrap();
    let plain = out.points[0].pressed.unwrap();
    // The hub: the faces round about the axis.
    let round = |f: &usize| {
        let own =
            (out.skins.triangles.iter().zip(&out.skins.faces)).filter(|t| *t.1 as usize == *f);
        let points: Vec<DVec3> = (own.flat_map(|t| t.0))
            .map(|n| out.skins.nodes[*n as usize])
            .collect();
        points.iter().all(|p| p.truncate().length() < HUB + 0.05)
            && points.iter().any(|p| (p.z - points[0].z).abs() > 1.0)
    };
    let hub = (0..wheel.faces.len()).filter(round);
    let faces: Vec<BodyFace> = hub.map(|face| BodyFace { body: 0, face }).collect();
    assert!(!faces.is_empty());
    let mass = 0.05 * plain.mass;
    let blow = RingBlow {
        faces,
        amount: Blown::Mass(mass),
        temperature: 300.0,
        holes: None,
    };
    c.pressed = Some(warm_air(300.0, vec![blow]));
    let cooled = computed(&c).unwrap().points[0].clone();
    let found = cooled.pressed.unwrap();
    assert!((found.blown / mass - 1.0).abs() < 1e-3, "{}", found.blown);
    assert!(found.heat.abs() < 0.95 * plain.heat.abs());
    assert!((cooled.found_again.unwrap() - 1.0).abs() < 0.1);
}

/// A row of holes in one side of every paddle: all of its mass comes out, and the energy it
/// brings is found again behind the wheel. The ratios are those of the numbers beside them.
#[test]
fn holes_in_the_paddles_blow() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.speed = 20.0 / (1e-3 * TIP);
    c.pressed = Some(warm_air(300.0, Vec::new()));
    let out = computed(&c).unwrap();
    // The flat side of each paddle that looks the way it turns: 0.75 mm beside its middle, and
    // on that side of the axis, for the back of the paddle opposite lies in the same plane.
    let ahead = |f: &usize| {
        let own =
            (out.skins.triangles.iter().zip(&out.skins.faces)).filter(|t| *t.1 as usize == *f);
        let points: Vec<DVec3> = (own.flat_map(|t| t.0))
            .map(|n| out.skins.nodes[*n as usize])
            .collect();
        (0..BLADES).any(|k| {
            let (sin, cos) = (2.0 * PI * f64::from(k) / f64::from(BLADES)).sin_cos();
            let (out, side) = (DVec3::new(cos, sin, 0.0), DVec3::new(-sin, cos, 0.0));
            (points.iter()).all(|p| p.dot(out) > 0.0 && (p.dot(side) - 0.75).abs() < 1e-3)
        })
    };
    let faces = (0..wheel.faces.len()).filter(ahead);
    let faces: Vec<BodyFace> = faces.map(|face| BodyFace { body: 0, face }).collect();
    assert_eq!(faces.len(), BLADES as usize);
    let mass = 0.02 * out.points[0].pressed.unwrap().mass;
    let row = Holes {
        name: "Row".into(),
        first: [0.3, 0.3],
        last: [0.3, 0.7],
        count: 4,
        diameter: 1.0,
        angle: 35f64.to_radians(),
        turn: 0.0,
    };
    let blow = RingBlow {
        faces,
        amount: Blown::Mass(mass),
        temperature: 350.0,
        holes: Some(row),
    };
    c.pressed = Some(warm_air(300.0, vec![blow]));
    let found = computed(&c).unwrap().points[0].clone();
    let own = &found.holes[0];
    assert_eq!((own.count, own.shut), (4 * BLADES, 0));
    assert!((own.mass / mass - 1.0).abs() < 1e-9);
    assert!((found.pressed.unwrap().blown / mass - 1.0).abs() < 1e-9);
    assert!(own.blowing > 0.0 && own.push > 0.0 && own.slot > 0.0);
    assert!((found.found_again.unwrap() - 1.0).abs() < 0.1);
}

/// What a builder reads: long paddles turn all of the fluid with them, at every radius.
#[test]
fn shares_of_the_flow_leave_as_the_paddles_turn() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.flows = vec![2.0 * PI * (TIP * TIP - HUB * HUB) * 1e-6];
    let p = computed(&c).unwrap().points.remove(0);
    assert_eq!(p.shares.len(), 15);
    for s in &p.shares[3..12] {
        let turned = c.speed * s.behind.radius * s.behind.radius;
        assert!((s.behind.turned() / turned - 1.0).abs() < 0.15, "{s:?}");
        assert!(s.before.turned().abs() < 0.05 * turned);
        assert!(s.behind.radius > s.before.radius - 0.1e-3 * TIP);
    }
    assert_eq!(p.loading.len(), 3);
    // The side that pushes has more pressure than the other.
    let mean = |side: &[[f64; 2]]| side.iter().map(|q| q[1]).sum::<f64>() / side.len() as f64;
    for l in &p.loading {
        assert!(mean(&l.sides[0]) > mean(&l.sides[1]), "{l:?}");
    }
}

/// The part tells the flow how warm its walls are. Told what the case has anyway the
/// flow gives the same heat; with warmer walls it gives less.
#[test]
fn the_part_tells_the_temperature_of_the_walls() {
    let wheel = paddles(0.0, LONG);
    let mut c = case(&wheel);
    c.cells.size = Some(3.0);
    c.speed = 20.0 / (1e-3 * TIP);
    c.pressed = Some(warm_air(300.0, Vec::new()));
    let own = computed(&c).unwrap().points.remove(0).walls.unwrap();
    let warmer = |kelvin: f64| WallState {
        temperature: vec![kelvin; own.pieces.len()],
        ..own.clone()
    };
    let mut run = |flow: &mut OfWalls| Ok([flow(&warmer(300.0))?, flow(&warmer(450.0))?]);
    let [same, less] = rows_in_turns(&[c], &[&wheel], &[], || false, &mut run).unwrap();
    println!("{} {} {}", own.heat(), same.heat(), less.heat());
    assert!((same.heat() / own.heat() - 1.0).abs() < 0.02);
    assert!((less.heat() / own.heat() - 0.25).abs() < 0.1);
}
