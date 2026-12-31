// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whole way of a flow case (docs/design/flow-case.md): from solids and
//! picked faces to numbers, values on the skin and the room for pictures.

use glam::DVec3;
use kangal_analysis::flow::{
    compute_flow, flow_sensitivity, passage, Acts, AtWall, Begins, Blows, BodyMatter, ByError,
    Cells, Changes, Closes, Conducts, Does, Eddies, End, FastGas, Fire, FlatCells, FlowCase,
    FlowOutcome, FlowSought, FlowTime, Fluid, FluidPlace, Follows, Fuel, Gas, Grains, Heating,
    InBodies, InZone, Jet, LayersTurn, Matter, NozzleShape, OverTemperature, Passes, RoomError,
    Runs, Section, Spread, Stirred, Stream, StreamStir, Strike, Swells, Turbulence, Until, Warmth,
    ZoneDoes,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_geom::boolean::{subtract, unite, BooleanResult};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use std::f64::consts::PI;
use std::sync::Arc;

const OIL: Fluid = Fluid {
    density: 870.0,
    viscosity: 0.05,
    ..Fluid::WATER
};

fn block(at: DVec3, size: DVec3) -> Solid {
    let frame = Frame::new(at, DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, size.x, size.y, size.z).unwrap()
}

fn cylinder(at: DVec3, along: DVec3, radius: f64, length: f64) -> Solid {
    let frame = Frame::new(at, along, along.any_orthonormal_vector()).unwrap();
    make_cylinder(&frame, radius, length).unwrap()
}

/// A block of 60 x 20 x 20 mm with a bore of 10 mm along x.
fn pipe() -> Solid {
    let bore = cylinder(DVec3::new(-1.0, 10.0, 10.0), DVec3::X, 5.0, 62.0);
    match subtract(&block(DVec3::ZERO, DVec3::new(60.0, 20.0, 20.0)), &bore).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    }
}

/// The flat face that looks along `look`.
fn flat(s: &Solid, look: DVec3) -> FaceId {
    let along = |f: &FaceId| {
        let plane = s.faces[*f].plane();
        plane.is_some_and(|p| p.x.cross(p.y).normalize().dot(look) > 0.999)
    };
    (0..s.faces.len()).find(along).unwrap()
}

fn on(face: FaceId) -> Vec<BodyFace> {
    vec![BodyFace { body: 0, face }]
}

fn end(face: FaceId, passes: Passes) -> End {
    End {
        faces: on(face),
        passes,
        temperature: 20.0,
        share: 0.0,
        gases: [0.0; 3],
        more: Default::default(),
    }
}

fn case(solid: &Solid, place: FluidPlace) -> FlowCase<'_> {
    FlowCase {
        bodies: vec![solid],
        fluid: OIL,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place,
        ends: Vec::new(),
        walls: Vec::new(),
        turbulence: Stirred::Told,
        warmth: Warmth::None,
        cells: Cells::default(),
        rounds: 1500,
        runs: Runs::default(),
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    }
}

fn computed(case: &FlowCase) -> Result<FlowOutcome, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let out = compute_flow(case, &mut watch);
    if let Ok(o) = &out {
        println!("{} cells, {:?}", o.cells, o.quality);
        println!("{:?}, force {}", o.ends, o.force);
        println!("{:?}", o.notes);
    }
    out
}

/// Oil that is slow and thick: the loss of a round pipe is known.
#[test]
fn oil_through_a_bore_loses_what_the_formula_says() {
    let part = pipe();
    let (inlet, outlet) = (flat(&part, -DVec3::X), flat(&part, DVec3::X));
    let speed = 0.2;
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(inlet, Passes::Volume(speed * PI * 25e-6)),
        end(outlet, Passes::Open(0.0)),
    ];
    let bore = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    c.warmth = Warmth::Carried(Heating::default());
    c.walls = vec![AtWall {
        faces: on(bore.unwrap()),
        does: Does::Heat(50.0),
    }];
    let out = computed(&c).unwrap();
    assert!(!out.stirred && out.quality.settled, "{:?}", out.quality);
    assert!((out.reynolds / 34.8 - 1.0).abs() < 0.01, "{}", out.reynolds);
    let [enters, leaves] = out.ends[..] else {
        panic!("{:?}", out.ends)
    };
    assert!((enters.volume + leaves.volume).abs() < 1e-6 * enters.volume);
    // Friction of the full flow, and at the start it takes 1.33 of the pressure of
    // the motion (17.4 Pa) to form the parabola from an even speed.
    let friction = 32.0 * OIL.viscosity * speed * 0.06 / 1e-4;
    let loss = enters.pressure - leaves.pressure;
    assert!(
        loss > friction && loss < friction + 2.0 * 17.4,
        "{loss} {friction}"
    );
    // 50 W warm the oil.
    let warmer = 50.0 / (OIL.density * OIL.heat_capacity * enters.volume);
    let found = leaves.temperature.unwrap() - enters.temperature.unwrap();
    assert!((found / warmer - 1.0).abs() < 0.02, "{found} {warmer}");
    assert!((out.heat.unwrap() / 50.0 - 1.0).abs() < 0.01);
    // The room: on the axis twice the mean speed, nothing in the material.
    let middle = out.room.at([40.0, 10.0, 10.0]).unwrap();
    assert!(
        (middle.speed() / (2.0 * speed) - 1.0).abs() < 0.08,
        "{middle:?}"
    );
    assert!(middle.temperature > 293.0);
    assert!(out.room.at([40.0, 2.0, 2.0]).unwrap().depth < 0.0);
    let line = out.room.line([30.0, 10.0, 11.0]);
    let span = line.points[line.points.len() - 1][0] - line.points[0][0];
    assert!(span > 55.0, "{span}");
    // The skin has values where the picture needs them.
    let skins = &out.skins;
    assert_eq!(out.on_skin.pressure.len(), skins.nodes.len());
    assert_eq!(
        skins.of_bodies,
        vec![[[0, skins.nodes.len()], [0, skins.triangles.len()]]]
    );
    assert!(out.walls.is_sound());
}

#[test]
fn a_wall_of_a_through_bore_has_two_ends() {
    let part = pipe();
    let bore = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    let bore = bore.unwrap();
    assert_eq!(
        passage(&part, bore, 0, 48).err(),
        Some(RoomError::TwoEnds(bore))
    );
    let blank = flat(&part, DVec3::Z);
    assert_eq!(
        passage(&part, blank, 0, 48).err(),
        Some(RoomError::NoOpening(blank))
    );
    // An end without an opening: the fluid would run out.
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![end(flat(&part, DVec3::X), Passes::Open(0.0))];
    match computed(&c) {
        Err(AnalysisError::Condition(why)) => assert!(why.contains("near"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// The flat ends of a pipe with flanges are the inlet and the outlet; the holes for the bolts
/// in them are not.
#[test]
fn bolt_holes_are_no_inlets() {
    let whole = |r: BooleanResult| match r {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    };
    let along = |x: f64, y: f64, radius: f64, long: f64| {
        cylinder(DVec3::new(x, y, 0.0), DVec3::X, radius, long)
    };
    let mut part = along(0.0, 0.0, 8.0, 60.0);
    for x in [0.0, 54.0] {
        part = whole(unite(&part, &along(x, 0.0, 22.0, 6.0)).unwrap());
    }
    part = whole(subtract(&part, &along(-1.0, 0.0, 5.0, 62.0)).unwrap());
    let plain = part.clone();
    for x in [-1.0, 53.0] {
        for y in [-15.0, 15.0] {
            part = whole(subtract(&part, &along(x, y, 3.2, 8.0)).unwrap());
        }
    }
    let run = |part: &Solid| {
        let mut c = case(part, FluidPlace::Inside);
        c.ends = vec![
            end(flat(part, -DVec3::X), Passes::Speed(0.2)),
            end(flat(part, DVec3::X), Passes::Open(0.0)),
        ];
        computed(&c).unwrap()
    };
    let (alone, bolted) = (run(&plain), run(&part));
    let loss = |o: &FlowOutcome| o.ends[0].pressure - o.ends[1].pressure;
    assert!((bolted.ends[0].area / (PI * 25e-6) - 1.0).abs() < 0.01);
    assert!((loss(&bolted) / loss(&alone) - 1.0).abs() < 1e-3);
    let told = |o: &FlowOutcome| o.notes.iter().any(|n| n.starts_with("4 holes"));
    assert!(told(&bolted) && !told(&alone), "{:?}", bolted.notes);
}

/// The same flow when the solid is the oil itself.
#[test]
fn a_solid_can_be_the_fluid() {
    let oil = cylinder(DVec3::ZERO, DVec3::X, 5.0, 60.0);
    let mut c = case(&oil, FluidPlace::Body);
    c.ends = vec![
        end(flat(&oil, -DVec3::X), Passes::Speed(0.2)),
        end(flat(&oil, DVec3::X), Passes::Open(0.0)),
    ];
    let out = computed(&c).unwrap();
    assert!((out.ends[0].area / (PI * 25e-6) - 1.0).abs() < 0.01);
    let friction = 32.0 * OIL.viscosity * 0.2 * 0.06 / 1e-4;
    let loss = out.ends[0].pressure - out.ends[1].pressure;
    assert!(loss > friction && loss < friction + 35.0, "{loss}");
}

/// Air creeps past a cube. A ball of the same front area has a drag number of 1.7 at
/// this Reynolds number; a cube a little more.
#[test]
fn a_cube_in_a_stream_is_pushed_along() {
    let cube = block(DVec3::splat(-10.0), DVec3::splat(20.0));
    let speed = 0.03;
    let mut c = case(
        &cube,
        FluidPlace::Around(Stream {
            velocity: DVec3::X * speed,
            temperature: 20.0,
            ground: None,
            mirror: None,
        }),
    );
    c.fluid = Fluid::AIR;
    c.cells.finer = 0.6;
    let out = computed(&c).unwrap();
    let seen = out.seen.unwrap();
    assert!((seen / 4e-4 - 1.0).abs() < 0.02, "{seen}");
    assert!((out.reynolds - 44.8).abs() < 1.0, "{}", out.reynolds);
    let push = 0.5 * Fluid::AIR.density * speed * speed * seen;
    let drag = out.force.x / push;
    assert!(drag > 1.4 && drag < 2.4, "{drag}");
    assert!(out.force.y.abs() < 0.05 * out.force.x);
    // Before it the stream comes to rest, far beside it goes on.
    let far = out.room.at([0.0, 28.0, 0.0]).unwrap();
    assert!((far.speed() / speed - 1.0).abs() < 0.2, "{far:?}");
}

/// Half a cube before a mirror is pushed half as hard as the whole one, also by a stream that
/// is turned within the plane of the mirror; and the stream pushes it the way it goes.
#[test]
fn half_a_body_before_a_mirror_stands_for_the_whole() {
    let speed = 0.03;
    let (s, c) = 25f64.to_radians().sin_cos();
    let push = |body: &Solid, mirror| {
        let stream = Stream {
            velocity: DVec3::new(c, 0.0, s) * speed,
            temperature: 20.0,
            ground: None,
            mirror,
        };
        let mut own = case(body, FluidPlace::Around(stream));
        own.fluid = Fluid::AIR;
        // The room is 40 of these cells wide, so the plane of the mirror lies between two and
        // both halves have the cells of the whole.
        own.cells.size = Some(3.5);
        computed(&own).unwrap()
    };
    let whole = push(&block(DVec3::splat(-10.0), DVec3::splat(20.0)), None);
    let low = DVec3::new(-10.0, 0.0, -10.0);
    let half = push(&block(low, DVec3::new(20.0, 10.0, 20.0)), Some(2));
    let (a, b) = (whole.force, 2.0 * half.force);
    assert!(
        (a.x / b.x - 1.0).abs() < 5e-3 && (a.z / b.z - 1.0).abs() < 5e-3,
        "{a} {b}"
    );
    assert!((a.z / a.x - s / c).abs() < 0.15, "{a}");
    assert!((whole.reynolds / half.reynolds - 1.0).abs() < 0.02);
    let seen = [&whole, &half].map(|o| o.seen.unwrap());
    assert!((seen[0] / seen[1] - 2.0).abs() < 0.02, "{seen:?}");
}

/// A filter across the bore takes the pressure its data sheet says for the speed in its
/// middle. The oil sticks to the bore there too, in a layer of the root of viscosity over
/// resistance, 0.3 mm: past it the rest has to go 14 % faster than the mean.
#[test]
fn a_filter_in_the_bore_takes_pressure() {
    let part = pipe();
    // Its rim lies in the wall of the bore.
    let filter = cylinder(DVec3::new(25.0, 10.0, 10.0), DVec3::X, 6.0, 10.0);
    let speed = 0.2;
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Speed(speed)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    let free = computed(&c).unwrap();
    c.zones = vec![InZone {
        solid: &filter,
        does: ZoneDoes::Holds {
            linear: 5e5,
            square: 1e5,
        },
    }];
    let held = computed(&c).unwrap();
    let loss = |o: &FlowOutcome| o.ends[0].pressure - o.ends[1].pressure;
    let more = loss(&held) - loss(&free);
    // Of a full flow in a round filter (Brinkman) the mean is 1 - 2 I1(a) / (a I0(a)) of
    // the speed in the middle, a: radius over layer; the ratio of the Bessel functions
    // as its series for large a.
    let mut middle = speed;
    for _ in 0..20 {
        let a = 0.005 * ((5e5 + 1e5 * middle) / OIL.viscosity).sqrt();
        let ratio = 1.0 - 1.0 / (2.0 * a) - 1.0 / (8.0 * a * a);
        middle = speed / (1.0 - 2.0 * ratio / a);
    }
    let sheet = (5e5 * middle + 1e5 * middle * middle) * 0.010;
    // The friction of the bore, which the flow without the filter has there.
    let friction = 32.0 * OIL.viscosity * speed * 0.010 / 1e-4;
    let known = sheet - friction;
    assert!((more / known - 1.0).abs() < 0.03, "{more} {known}");
}

/// A substance in one of two halves of what enters is spread evenly by the end when
/// it spreads fast, and what enters leaves.
#[test]
fn a_substance_leaves_as_it_entered() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Speed(0.2)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.ends[0].share = 0.3;
    c.carried = Some(1e-9);
    let bore = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    let bore = bore.unwrap();
    let throws = Strike::Bounces {
        square: 1.0,
        along: 1.0,
    };
    c.grains = Some(Grains {
        diameter: 10.0,
        density: 2000.0,
        count: 60,
        spread: Some(Spread {
            evenness: 2.0,
            least: 1.0,
            most: 40.0,
        }),
        at_faces: vec![(on(bore), throws)],
        ..Grains::default()
    });
    let out = computed(&c).unwrap();
    let [mean, off] = out.ends[1].share.unwrap();
    assert!((mean - 0.3).abs() < 1e-3 && off < 0.02, "{mean} {off}");
    let middle = out.room.at([30.0, 10.0, 10.0]).unwrap();
    assert!((middle.share - 0.3).abs() < 0.01, "{middle:?}");
    // Fine grains in thick oil go with it.
    let swarm = out.grains.unwrap();
    assert!(swarm.left > 0.8, "{swarm:?}");
    let whole = swarm.left + swarm.caught + swarm.lingers;
    assert!((whole - 1.0).abs() < 1e-9 && swarm.hits.is_none());
    // The bore keeps none, though all other walls would.
    assert!(swarm.caught == 0.0 && swarm.bounces.is_some());
    let groups = &swarm.by_size;
    assert!((4..=6).contains(&groups.len()), "{groups:?}");
    assert!(groups.windows(2).all(|g| g[0].sizes[1] <= g[1].sizes[0]));
    assert!(groups[0].sizes[0] >= 1.0 && groups[groups.len() - 1].sizes[1] <= 40.0);
}

/// Slow heavy grains from a nozzle in the shoulder of a stepped bore are carried off by the
/// oil: it loses more pressure than without them, by what they take.
#[test]
fn a_flow_feels_the_grains_it_carries() {
    let wide = cylinder(DVec3::new(-1.0, 10.0, 10.0), DVec3::X, 8.0, 21.0);
    let BooleanResult::Solid { solid: part, .. } = subtract(&pipe(), &wide).unwrap() else {
        panic!("nothing is left");
    };
    let mut c = case(&part, FluidPlace::Inside);
    let at_end = |x: f64| {
        let own = (0..part.faces.len()).find(|f| {
            let face = part.faces[*f].plane();
            face.is_some_and(|p| p.x.cross(p.y).x.abs() > 0.99 && (p.origin.x - x).abs() < 1e-6)
        });
        own.unwrap()
    };
    let shoulder = at_end(20.0);
    c.ends = vec![
        end(at_end(60.0), Passes::Speed(0.2)),
        end(at_end(0.0), Passes::Open(0.0)),
    ];
    let grains = |pushes| Grains {
        diameter: 100.0,
        density: 7800.0,
        count: 60,
        acts: Some(Acts {
            amount: 0.1,
            pushes,
            capacity: 460.0,
            wear: None,
            drops: None,
        }),
        nozzles: vec![Jet {
            faces: on(shoulder),
            shape: NozzleShape::Full,
            opening: 0.2,
            turned: 0.0,
            hole: 1.0,
            speed: 0.02,
            rate: 0.004,
            temperature: 20.0,
        }],
        ..Grains::default()
    };
    c.grains = Some(grains(false));
    let alone = computed(&c).unwrap();
    c.grains = Some(grains(true));
    let felt = computed(&c).unwrap();
    let loss = |o: &FlowOutcome| o.ends[0].total_pressure - o.ends[1].total_pressure;
    println!("{} Pa, felt {} Pa", loss(&alone), loss(&felt));
    let done = felt.grains.as_ref().unwrap().done.as_ref().unwrap();
    assert!((done.amount - 0.004).abs() < 1e-12);
    assert!(felt.notes.iter().any(|n| n.contains("feels its grains")));
    assert!(loss(&felt) != loss(&alone));
    // Its walls touch no fluid: such a nozzle is refused before anything is computed.
    let mut wrong = grains(true);
    wrong.nozzles[0].faces = on(flat(&part, DVec3::Z));
    c.grains = Some(wrong);
    assert!(computed(&c).is_err());
}

/// From rest the flow in a pipe comes up in a time told by its viscosity; at the end
/// it is the steady one.
#[test]
fn a_flow_comes_up_over_time() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Open(100.0)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    // Held against the steady flow in the same cells: coarse ones do.
    c.cells.finer = 0.6;
    let steady = computed(&c).unwrap();
    // The slowest part dies as exp(-5.78 nu t / r²): 13.3 per second.
    c.time = Some(FlowTime {
        runs: 0.6,
        steps: 60,
        kept: 10,
        from_rest: true,
        ..FlowTime::USUAL
    });
    let out = computed(&c).unwrap();
    let course = out.course.unwrap();
    assert_eq!((course.points.len(), course.moments.len()), (60, 10));
    assert!((course.moments[9].at - 0.6).abs() < 1e-9);
    let ratio = out.ends[0].volume / steady.ends[0].volume;
    assert!((ratio - 1.0).abs() < 0.01, "{ratio}");
    // The friction on the wall along x grows without swinging.
    let pull: Vec<f64> = course.points.iter().map(|p| p.force.x).collect();
    assert!(
        pull[5] < pull[30] && pull[30] <= 1.01 * pull[59],
        "{pull:?}"
    );
    let speed = |k: usize| {
        course.moments[k]
            .room
            .at([30.0, 10.0, 10.0])
            .unwrap()
            .speed()
    };
    assert!(speed(0) < speed(9));
    // The same with steps that are found, followed in the middle: from 0.4 s on it stands.
    c.time = Some(FlowTime {
        by_error: Some(ByError {
            tolerance: 3e-4,
            crossed: 5.0,
        }),
        means_from: Some(0.4),
        place: Some(DVec3::new(30.0, 10.0, 10.0)),
        ..c.time.unwrap()
    });
    let found = computed(&c).unwrap();
    let ratio = found.ends[0].volume / steady.ends[0].volume;
    assert!((ratio - 1.0).abs() < 0.01, "{ratio}");
    let course = found.course.unwrap();
    println!("{:?}", course.paced);
    assert_eq!((course.averages.len(), course.moments.len()), (2, 10));
    let there = course.swing(|p| p.there[1]);
    let mean = course.averages[0].room.at([30.0, 10.0, 10.0]).unwrap();
    assert!((mean.speed() / there.mean - 1.0).abs() < 0.1, "{there:?}");
    assert!(there.half < 0.01 * there.mean, "{there:?}");
    // A place in the metal, and means that begin after the end.
    let usual = c.time.unwrap();
    for wrong in [
        FlowTime {
            place: Some(DVec3::new(30.0, 1.0, 1.0)),
            ..usual
        },
        FlowTime {
            means_from: Some(0.6),
            ..usual
        },
        // Faster than the steps can follow.
        FlowTime {
            tone: Some(1e6),
            ..usual
        },
    ] {
        c.time = Some(wrong);
        assert!(computed(&c).is_err(), "{wrong:?}");
    }
}

/// Air from a reservoir through a bore into the open is as fast as sound at its end,
/// and no more passes than its friction leaves of what the bore could take.
#[test]
fn air_out_of_a_reservoir_chokes() {
    let part = pipe();
    let around = 101_325.0;
    let mut c = case(&part, FluidPlace::Inside);
    c.fluid = Fluid::AIR;
    c.gas = Some(FastGas {
        gas: Gas::AIR,
        around,
        quiet: None,
    });
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Open(3e5)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.cells.finer = 0.6;
    c.rounds = 4000;
    let out = computed(&c).unwrap();
    let mass = out.ends[0].volume * c.fluid.density;
    // p0 A (k / (R T0))^0.5 (2 / (k + 1))^((k + 1) / (2 (k - 1))), k = 1.4.
    let area = PI * 25e-6;
    let most = (3e5 + around) * area * (1.4 / (287.05 * 293.15_f64)).sqrt() / 1.2_f64.powi(3);
    // Six bores of friction take 2 to 10 %.
    let part_of = mass / most;
    assert!((0.88..1.0).contains(&part_of), "{part_of}");
    assert!((out.ends[1].volume + out.ends[0].volume).abs() < 1e-3 * out.ends[0].volume);
    let mach = out.mach.unwrap();
    assert!((0.9..1.3).contains(&mach), "{mach}");
    assert!(out.room.mach.iter().all(|m| m.is_finite()));
}

/// The same over time, from a pressure in front that chokes nothing: waves run through the bore
/// and leave by quiet ends, and what passes stays that of the steady flow.
#[test]
fn air_is_followed_over_time() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.fluid = Fluid::AIR;
    c.gas = Some(FastGas {
        gas: Gas::AIR,
        around: 101_325.0,
        quiet: Some(0.25),
    });
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Open(2e4)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.cells.finer = 0.6;
    c.rounds = 4000;
    let steady = computed(&c).unwrap();
    c.time = Some(FlowTime {
        runs: 1e-3,
        steps: 50,
        kept: 5,
        from_rest: false,
        ..FlowTime::USUAL
    });
    let out = computed(&c).unwrap();
    let ratio = out.ends[0].mass / steady.ends[0].mass;
    assert!((ratio - 1.0).abs() < 0.03, "{ratio}");
    let course = out.course.unwrap();
    assert_eq!((course.points.len(), course.moments.len()), (50, 5));
    assert!(out.notes.iter().any(|n| n.contains("Sound crosses")));
    c.time = Some(FlowTime {
        by_error: Some(ByError {
            tolerance: 3e-4,
            crossed: 5.0,
        }),
        ..c.time.unwrap()
    });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("all alike"), "{why}");
}

/// Carbon dioxide from 60 to 50 bar: its density is not that of a thin gas, and the result says
/// how good its law is.
#[test]
fn a_gas_under_pressure_says_how_good_its_law_is() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    let [t, p, w, r] = kangal_burn::CARBON_DIOXIDE;
    let gas = Gas {
        gas_constant: r,
        heat_capacity: 850.0,
        dense: kangal_burn::Cubic::new(r, t, p, w),
        ..Gas::AIR
    };
    c.fluid = Fluid {
        density: gas.density_at(5e6, 350.0),
        ..Fluid::AIR
    };
    c.gas = Some(FastGas {
        gas,
        around: 5e6,
        quiet: None,
    });
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Open(1e6)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.ends.iter_mut().for_each(|e| e.temperature = 76.85);
    c.rounds = 4000;
    let out = computed(&c).unwrap();
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    assert!(told("measured of carbon dioxide") && !told("turn to liquid"));
    assert!((out.ends[1].mass + out.ends[0].mass).abs() < 1e-2 * out.ends[0].mass);
}

#[test]
fn what_a_gas_cannot_do_yet_is_said() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.gas = Some(FastGas {
        gas: Gas::AIR,
        around: 101_325.0,
        quiet: None,
    });
    c.carried = Some(1e-5);
    match computed(&c) {
        Err(AnalysisError::Condition(why)) => assert!(why.contains("substance"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// Methane mixed with 1.4 times the air it needs burns in a bore whose walls take no
/// heat: all of its heat leaves with the smoke, which is some 1570 °C hot.
#[test]
fn a_mixed_gas_burns_in_a_bore() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.fluid = Fluid::AIR;
    c.warmth = Warmth::Carried(Heating::default());
    c.fire = Some(Fire {
        fuel: Fuel::Methane,
        idle: 0.0,
        oxygen: 0.21,
        around: 101_325.0,
        steps: None,
        shine: None,
    });
    let enters = 8e-5;
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Mass(enters)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    let refused = computed(&c).err();
    assert!(
        matches!(&refused, Some(AnalysisError::Condition(why)) if why.contains("no fuel")),
        "{refused:?}"
    );
    c.ends[0].share = 0.04;
    let out = computed(&c).unwrap();
    let burnt = out.burnt.unwrap();
    // 50.0 MJ/kg.
    let fed = enters * 0.04 * 50.0e6;
    assert!((burnt.fed / fed - 1.0).abs() < 0.01, "{burnt:?}");
    assert!((burnt.power / burnt.fed - 1.0).abs() < 0.01, "{burnt:?}");
    assert!(burnt.unburnt < 1e-3 && burnt.monoxide < 1e-6);
    assert!((burnt.hottest_out - 1570.0).abs() < 60.0, "{burnt:?}");
    assert!((out.ends[0].mass / enters - 1.0).abs() < 0.01);
    assert!((out.ends[1].mass / enters + 1.0).abs() < 0.01);
    // It leaves faster by how much it has swollen.
    let swells = -out.ends[1].volume / out.ends[0].volume;
    assert!((5.8..6.8).contains(&swells), "{swells}");
    assert_eq!(out.room.unburnt.len(), out.room.depth.len());
}

/// Warm fluid through the wall of the bore mixes with what flows in it: what leaves
/// is the sum of both, as warm as their mean.
#[test]
fn a_wall_blows_into_a_bore() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.warmth = Warmth::Carried(Heating::default());
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Speed(0.2)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    let round = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    let own = c.fluid.density * 0.2 * PI * 25e-6;
    let blows = |m| AtWall {
        faces: on(round.unwrap()),
        does: Does::Blows(Blows {
            passes: Passes::Mass(m),
            temperature: 50.0,
            share: 0.0,
            gases: [0.0; 3],
        }),
    };
    c.walls = vec![blows(own)];
    let out = computed(&c).unwrap();
    let leaves = &out.ends[1];
    assert!((leaves.mass / own + 2.0).abs() < 0.03, "{leaves:?}");
    // 20 °C and 50 °C, as much of both.
    let mean = leaves.temperature.unwrap();
    assert!((mean - 35.0).abs() < 0.5, "{mean}");
    c.walls = vec![blows(-own)];
    assert!(matches!(computed(&c), Err(AnalysisError::Condition(_))));
}

/// Air that is warmed on its way leaves as much faster as it has swollen, and with the
/// mass that came.
#[test]
fn slow_air_swells_as_it_warms() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.fluid = Fluid::AIR;
    let air = |t: f64| Fluid {
        density: 101_325.0 / (287.05 * (t + 273.15)),
        ..Fluid::AIR
    };
    c.matter.changes = Changes {
        warmth: OverTemperature::new([-20.0, 800.0], 100, air).map(Arc::new),
        swells: Swells::Gas,
        ..Changes::default()
    };
    c.warmth = Warmth::Carried(Heating::default());
    c.cells.finer = 0.6;
    let enters = 7e-5;
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Mass(enters)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    let round = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    c.walls = vec![AtWall {
        faces: on(round.unwrap()),
        does: Does::Heat(5.0),
    }];
    let out = computed(&c).unwrap();
    assert!((out.ends[1].mass / enters + 1.0).abs() < 1e-3);
    let warm = out.ends[1].temperature.unwrap();
    let rise = 5.0 / (enters * Fluid::AIR.heat_capacity);
    assert!(((warm - 20.0) / rise - 1.0).abs() < 0.03, "{warm} {rise}");
    let swells = -out.ends[1].volume / out.ends[0].volume;
    let exact = (warm + 273.15) / 293.15;
    assert!((swells / exact - 1.0).abs() < 0.02, "{swells} {exact}");
}

/// Half a second of 50 W warms a block of steel by a third of a degree, however soon the
/// oil in it is at rest: it has a weight and a capacity.
#[test]
fn a_body_beside_a_flow_takes_its_time_to_warm() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Speed(0.02)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.cells.finer = 0.6;
    let steel = Conducts {
        density: 7850.0,
        heat_capacity: 470.0,
        conductivity: 50.0,
        source: 0.0,
    };
    c.warmth = Warmth::Carried(Heating {
        solid: Some(InBodies {
            bodies: vec![BodyMatter {
                solid: steel,
                warms: None,
            }],
            made: vec![(Vec::new(), 50.0)],
            begins: Some(20.0),
            ..InBodies::default()
        }),
        walls: None,
        shines: None,
    });
    c.time = Some(FlowTime {
        runs: 0.5,
        steps: 10,
        kept: 1,
        from_rest: true,
        ..FlowTime::USUAL
    });
    let out = computed(&c).unwrap();
    let volume = 24e-6 - PI * 25e-6 * 0.06;
    let alone = 25.0 / (volume * steel.density * steel.heat_capacity);
    let walls = &out.walls.temperature;
    let mean = walls.iter().sum::<f64>() / walls.len() as f64 - 293.15;
    assert!(
        (0.4 * alone..1.02 * alone).contains(&mean),
        "{mean} {alone}"
    );
}

/// Warm air through a cold bore: every face of the part has the temperature of the metal at
/// it, also those no air touches; and up to the wall the air in the room keeps its speed.
#[test]
fn faces_no_fluid_touches_are_as_warm_as_the_body() {
    let part = pipe();
    let mut c = case(&part, FluidPlace::Inside);
    c.fluid = Fluid::AIR;
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Speed(1.0)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.ends[0].temperature = 100.0;
    c.cells.finer = 0.6;
    c.rounds = 200;
    let steel = BodyMatter {
        solid: Conducts {
            density: 7850.0,
            heat_capacity: 470.0,
            conductivity: 50.0,
            source: 0.0,
        },
        warms: None,
    };
    c.warmth = Warmth::Carried(Heating {
        solid: Some(InBodies {
            bodies: vec![steel],
            ..InBodies::default()
        }),
        walls: None,
        shines: None,
    });
    let out = computed(&c).unwrap();
    let all = || out.on_skin.temperature.iter().map(|t| t - 273.15);
    assert_eq!(all().count(), out.skins.nodes.len());
    let (low, high) = (
        all().fold(f64::MAX, f64::min),
        all().fold(f64::MIN, f64::max),
    );
    // Nothing takes the heat away again, so the metal becomes as warm as the air.
    assert!(low > 97.0 && high < 100.1, "{low} {high}");
    // On the grid a point on the wall itself is material on every side of the bore.
    let speed = |angle: f64, r: f64| {
        let p = [30.0, 10.0 + r * angle.cos(), 10.0 + r * angle.sin()];
        out.room.at(p).unwrap()
    };
    for i in 0..16 {
        let angle = 2.0 * PI * f64::from(i) / 16.0;
        let near = speed(angle, 4.9);
        assert!(near.depth > 0.0 && near.speed() > 0.1, "{i}: {near:?}");
        assert!(speed(angle, 5.2).depth <= 0.0, "{i}");
    }
}

/// A bore with thick oil, short enough to be computed several times.
fn oiled(part: &Solid) -> FlowCase<'_> {
    let mut c = case(part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(part, -DVec3::X), Passes::Speed(0.2)),
        end(flat(part, DVec3::X), Passes::Open(0.0)),
    ];
    c
}

fn loss(o: &FlowOutcome) -> f64 {
    o.ends[0].pressure - o.ends[1].pressure
}

/// However a flow begins and whenever it may end, it is the same one; from larger cells it
/// also tells what their size does.
#[test]
fn a_flow_does_not_remember_what_it_began_from() {
    let part = pipe();
    let plain = computed(&oiled(&part)).unwrap();
    let with = |runs: Runs| {
        let mut c = oiled(&part);
        c.runs = runs;
        computed(&c).unwrap()
    };
    let coarse = with(Runs {
        begins: Begins::Coarse,
        until: Until::Known(1e-3),
        ..Runs::default()
    });
    assert!((loss(&coarse) / loss(&plain) - 1.0).abs() < 3e-3);
    let told = |o: &FlowOutcome, what: &str| o.notes.iter().any(|n| n.contains(what));
    assert!(told(&coarse, "half as large the pressure loss"));
    let again = with(Runs {
        begins: Begins::Known(Arc::new(plain.room.clone())),
        until: Until::Settled,
        careful: true,
        ..Runs::default()
    });
    assert!((loss(&again) / loss(&plain) - 1.0).abs() < 2e-3);
    assert!(told(&again, "computed before") && again.quality.settled);
}

/// Nothing rubs, so an even stream passes a straight bore for nothing.
#[test]
fn a_bore_without_friction_costs_nothing() {
    let part = pipe();
    let mut c = oiled(&part);
    c.turbulence = Stirred::Frictionless;
    let out = computed(&c).unwrap();
    // Half the density times the square of the speed.
    let motion = 0.5 * OIL.density * 0.04;
    assert!(loss(&out).abs() < 0.05 * motion, "{}", loss(&out));
    assert!(out.friction.length() < 1e-4 * loss(&computed(&oiled(&part)).unwrap()));
    c.warmth = Warmth::Carried(Heating::default());
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("without friction"), "{why}");
}

/// Water, fast enough to be turbulent: other equations are asked, and the remarks tell the
/// loss by each. What does not go together is refused in words.
#[test]
fn other_equations_of_the_turbulence_are_compared() {
    let part = pipe();
    let mut c = oiled(&part);
    c.fluid = Fluid::WATER;
    c.ends[0].passes = Passes::Speed(5.0);
    c.runs.eddies = Eddies {
        compared: true,
        ..Eddies::default()
    };
    let out = computed(&c).unwrap();
    assert!(out.stirred);
    let told = |what: &str| out.notes.iter().find(|n| n.contains(what));
    let loss = told("The pressure loss is").unwrap();
    assert!(loss.contains("quick equation") && loss.contains("tunable equations"));
    assert!(loss.contains("% apart"), "{loss}");
    c.runs.eddies = Eddies {
        by: Turbulence::Stresses,
        ..Eddies::default()
    };
    c.gas = Some(FastGas {
        gas: Gas::AIR,
        around: 101_325.0,
        quiet: None,
    });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("each stress"), "{why}");
}

/// Flat cells on the wall of the bore: the loss is that of the cubes, and what became of them
/// is told. Asked for by wall units their heights are found.
#[test]
#[ignore = "a hollow room in space has no thin layers yet: the flow did not come to rest with \
            them, -326 Pa for 226 (docs/KNOWN-FAULTS.md, layers.rs::why_none)"]
fn layers_in_a_bore_keep_the_loss_and_are_told() {
    let part = pipe();
    let plain = computed(&oiled(&part)).unwrap();
    let mut c = oiled(&part);
    let round = (0..part.faces.len()).find(|f| part.faces[*f].plane().is_none());
    c.cells.flat = Some(FlatCells::On {
        faces: on(round.unwrap()),
        first: 0.1,
        growth: 1.2,
        count: 5,
    });
    let out = computed(&c).unwrap();
    let told = |o: &FlowOutcome, what: &str| o.notes.iter().any(|n| n.contains(what));
    assert!(told(&out, "Thin layers along the walls: 5 of them"));
    assert!(told(&out, "inlets and openings end the wall"));
    assert!((loss(&out) / loss(&plain) - 1.0).abs() < 0.03);
    // The first a tenth of a millimetre high, as the friction of 64 over 35 has it.
    c.cells.flat = Some(FlatCells::Found(0.1));
    let out = computed(&c).unwrap();
    assert!(told(&out, "Thin layers along the walls"));
    assert!((loss(&out) / loss(&plain) - 1.0).abs() < 0.03);
}

/// Until then the bore is computed with cubes and says so; without friction there are none.
#[test]
fn a_bore_says_that_it_has_no_layers() {
    let part = pipe();
    let mut c = oiled(&part);
    c.cells.finer = 0.5;
    c.cells.flat = Some(FlatCells::Found(0.1));
    let told = |o: &FlowOutcome, what: &str| o.notes.iter().any(|n| n.contains(what));
    let out = computed(&c).unwrap();
    assert!(told(&out, "in a hollow room") && loss(&out) > 0.0);
    c.turbulence = Stirred::Frictionless;
    assert!(told(
        &computed(&c).unwrap(),
        "without friction, which is all"
    ));
}

/// The bore on a slice: its loss is that in space, what passes is all of it, and the walls all
/// around know their pressure. The block around it does not have to be round.
#[test]
fn a_bore_on_a_round_section_loses_as_much() {
    let part = pipe();
    let space = computed(&oiled(&part)).unwrap();
    let mut c = oiled(&part);
    c.cells.section = Some(Section::Round {
        through: DVec3::new(0.0, 10.0, 10.0),
        axis: DVec3::X,
    });
    let out = computed(&c).unwrap();
    assert!(out.cells < space.cells / 4, "{} {}", out.cells, space.cells);
    let ratio = loss(&out) / loss(&space);
    assert!((ratio - 1.0).abs() < 0.04, "{ratio}");
    let ratio = out.ends[0].volume / space.ends[0].volume;
    assert!((ratio - 1.0).abs() < 0.01, "{ratio}");
    let ratio = out.friction.x / space.friction.x;
    assert!((ratio - 1.0).abs() < 0.04, "{ratio}");
    assert!(out.force.y.abs() < 1e-9 * out.force.x.abs());
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    assert!(told("slice of a round flow"));
    // On the other side of the bore than the slice there is a pressure too.
    let known = out.on_skin.pressure.iter().filter(|p| **p > 0.0).count();
    let all = space.on_skin.pressure.iter().filter(|p| **p > 0.0).count();
    assert!(10 * known > 9 * all, "{known} {all}");
    // About another axis it is not round.
    c.cells.section = Some(Section::Round {
        through: DVec3::new(0.0, 11.0, 10.0),
        axis: DVec3::X,
    });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("not round"), "{why}");
}

/// A gap 10 mm high between plates, open at both ends along x and as deep as the block along z:
/// on a flat section the loss is that between endless plates.
#[test]
fn a_gap_on_a_flat_section_loses_what_the_formula_says() {
    let block = block(DVec3::ZERO, DVec3::new(100.0, 20.0, 40.0));
    let slot = self::block(DVec3::new(-1.0, 5.0, 5.0), DVec3::new(102.0, 10.0, 30.0));
    let part = match subtract(&block, &slot).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    };
    let mut c = case(&part, FluidPlace::Inside);
    c.ends = vec![
        end(flat(&part, -DVec3::X), Passes::Open(100.0)),
        end(flat(&part, DVec3::X), Passes::Open(0.0)),
    ];
    c.cells.section = Some(Section::Flat { axis: 2, at: 20.0 });
    let out = computed(&c).unwrap();
    // h³ dp / (12 mu L) for each metre. From still air the 100 Pa also give the oil its speed.
    // At least: the friction of a full profile, 600 u Pa, and what this carries out,
    // 1.543 rho u² / 2: u is 0.862 of that of the plates at most. At most: the speed and the
    // entrance of an even profile at a low Reynolds number, together
    // (1 + 0.64 + 38 / Re) rho u² / 2 with Re = 50: 0.810 (R. Y. Chen, J. Fluids Eng. 95, 1973).
    // 0.02 for the cells.
    let plates = 1e-6 * 100.0 / (12.0 * OIL.viscosity * 0.1);
    let ratio = out.ends[0].volume / plates;
    assert!((0.79..0.882).contains(&ratio), "{ratio}");
    assert!((out.ends[0].area / 0.01 - 1.0).abs() < 1e-6);
    c.cells.section = Some(Section::Flat { axis: 2, at: 2.0 });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("does not meet the section"), "{why}");
}

/// Cells that follow the oil get more where it is needed, and the numbers of each round are
/// told.
#[test]
fn cells_follow_a_flow() {
    let part = pipe();
    let mut c = oiled(&part);
    c.cells.finer = 0.5;
    let coarse = computed(&c).unwrap();
    c.cells.follows = Some(Follows {
        rounds: 2,
        ..Follows::default()
    });
    let out = computed(&c).unwrap();
    assert!(out.cells > 2 * coarse.cells);
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    assert!(told("The cells followed the flow") && told("Meanwhile the pressure loss was"));
    // 192 Pa of friction, and the even profile that comes in becomes a full one:
    // (1.20 + 38 / Re) rho u² / 2 with Re = 34.8, 39.9 Pa (R. Y. Chen, J. Fluids Eng. 95, 1973).
    let friction = 32.0 * OIL.viscosity * 0.2 * 0.06 / 1e-4;
    let enters = (1.20 + 38.0 / 34.8) * 0.5 * OIL.density * 0.04;
    let off = |o: &FlowOutcome| (loss(o) - friction - enters).abs();
    assert!(
        off(&out) < off(&coarse) + 1.0,
        "{} {}",
        loss(&out),
        loss(&coarse)
    );
}

/// For the loss of one pipe cells are halved where that loss cares for them, and it is told how
/// far off it still is.
#[test]
fn cells_are_made_for_one_result() {
    let part = pipe();
    let mut c = oiled(&part);
    c.cells.finer = 0.5;
    let run = |c: &FlowCase, sought| {
        let mut watch = Watch {
            stage: &mut |_| true,
            stopped: || false,
        };
        flow_sensitivity(c, sought, &mut watch)
    };
    let coarse = run(&c, FlowSought::PressureLoss).unwrap();
    c.cells.follows = Some(Follows {
        rounds: 2,
        within: 1e-4,
        ..Follows::default()
    });
    let out = run(&c, FlowSought::PressureLoss).unwrap();
    println!("{} {} {:?}", coarse.value, out.value, out.remarks);
    assert!(out.is_sound() && out.pieces.len() > coarse.pieces.len());
    let told = |what: &str| out.remarks.iter().any(|n| n.contains(what));
    assert!(told("where this result cares for them") && told("In cells half as large"));
    // Heat, and a flow that swirls, have no such cells.
    c.turbulence = Stirred::Always;
    let why = run(&c, FlowSought::PressureLoss).unwrap_err().to_string();
    assert!(why.contains("turbulent"), "{why}");
}

/// A slit of half a millimetre lets the fluid out of the bore; closed up to one it does not.
#[test]
fn a_slit_beside_a_bore_is_closed() {
    let slit = block(DVec3::new(25.0, 9.75, 10.0), DVec3::new(10.0, 0.5, 11.0));
    let part = match subtract(&pipe(), &slit).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    };
    let mut c = oiled(&part);
    c.cells.size = Some(0.5);
    c.cells.at_walls = 0;
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("runs out"), "{why}");
    c.cells.closes = Some(Closes {
        gap: 1.0,
        inner: DVec3::new(30.0, 10.0, 10.0),
    });
    let out = computed(&c).unwrap();
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    assert!(told("were closed with walls, at places: 1."));
    let sum = out.ends[0].volume + out.ends[1].volume;
    assert!(sum.abs() < 1e-5 * out.ends[0].volume);
}

/// A plate along a stream of air, on a flat section: with its layers calm up to the middle it
/// rubs less than with turbulent ones from the edge on. Without thin cells it is refused, and so
/// is a stream that could not arrive so stirred.
#[test]
fn a_plate_rubs_less_where_its_layer_is_calm() {
    let plate = block(DVec3::ZERO, DVec3::new(200.0, 3.0, 40.0));
    let stream = Stream {
        velocity: DVec3::X * 20.0,
        temperature: 20.0,
        ground: None,
        mirror: None,
    };
    let mut c = case(&plate, FluidPlace::Around(stream));
    c.fluid = Fluid::AIR;
    c.turbulence = Stirred::Always;
    c.rounds = 6000;
    c.cells.section = Some(Section::Flat { axis: 2, at: 20.0 });
    c.runs.eddies.turn = LayersTurn::Behind(100.0);
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("thin cells"), "{why}");
    c.cells.flat = Some(FlatCells::Found(1.0));
    let calm = computed(&c).unwrap();
    assert!(calm.notes.iter().any(|n| n.contains("of the wall is calm")));
    c.runs.eddies.turn = LayersTurn::AtOnce;
    let all = computed(&c).unwrap();
    assert!(
        calm.friction.x < 0.95 * all.friction.x,
        "{} {}",
        calm.friction,
        all.friction
    );
    c.runs.eddies.turn = LayersTurn::Found(StreamStir {
        part: 0.05,
        ratio: 0.01,
    });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("cannot arrive"), "{why}");
}
