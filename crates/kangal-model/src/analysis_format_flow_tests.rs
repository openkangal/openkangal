// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flows in the file (docs/design/flow-case.md): they fit the schema and come
//! back as they were.

use super::tests::check;
use crate::analysis::*;
use crate::doc::Document;

fn values(ends: Vec<FlowEnd>, stream: Option<StreamForce>) -> Values {
    Values::Flow(FlowValues {
        ends,
        stream,
        force: [1.0, 0.0, -0.5],
        mach: Some(0.4),
        fastest: 3.5,
        pressures: [-12.0, 900.0],
        heat: Some(40.0),
        temperatures: Some([20.0, 61.5]),
        temperatures_on: vec!["Liner.1".into(), "Casing.1".into()],
        density: 998.2,
        viscosity: 1.0e-3,
        reynolds: 8000.0,
        turbulent: true,
        rounds: vec![[0.1, 0.2, 0.0], [0.01, 0.02, 0.0]],
        course: Some(FlowCourse {
            force: [FlowSwing {
                mean: 1.0,
                half: 0.5,
                beats: Some(12.0),
            }; 3],
            history: vec![[0.5, 1.0, 0.0, 0.0, 30.0]],
            moments: vec![0.5, 1.0],
            averages: vec![
                FlowAverage::Mean,
                FlowAverage::Swing,
                FlowAverage::Tone(12.0),
            ],
            from: Some(0.5),
            doubt: Some([0.25, 0.0, 0.0]),
            steps: Some(FlowSteps {
                taken: 120,
                thrown: 3,
                shortest: 0.001,
                longest: 0.02,
            }),
            place: Some(FlowPlace {
                at: [1.0, 2.0, 3.0],
                pressure: FlowSwing::default(),
                speed: FlowSwing::default(),
            }),
            spectrum: Some(FlowSpectrum {
                width: 1.5,
                doubt: 0.25,
                lines: vec![[1.5, 0.5, 0.0, 0.0, 2.0]],
                tone: Some([12.0, 0.25]),
            }),
            noise: Some(FlowHeard {
                far: 1.0,
                level: 60.0,
                tone: Some([12.0, 58.0]),
                power: 70.0,
                holds_to: 340.0,
            }),
        }),
        grains: Some(GrainValues {
            caught: 0.25,
            left: 0.75,
            hits: Some(0.5),
            stay: Some(0.125),
            bounces: Some(1.5),
            by_size: vec![GrainGroup {
                sizes: [10.0, 40.0],
                caught: 0.25,
                left: 0.75,
            }],
            done: Some(GrainsDone {
                amount: 0.02,
                push: [-1.0, 0.0, 0.0],
                mean_left: Some(35.0),
                worn: Some(GrainWorn {
                    deepest: 0.4,
                    hardness: 1.53,
                    ..GrainWorn::default()
                }),
                film: Some(DropFilm {
                    lands: 0.01,
                    ..DropFilm::default()
                }),
                ..GrainsDone::default()
            }),
            dried: 0.125,
            ..GrainValues::default()
        }),
        ice: Some(IceValues {
            lands: 0.5,
            ice: 0.25,
            heat: Some(120.0),
            coldest: Some(2.0),
            force: Some([1.0, 0.0, 0.5]),
            ..IceValues::default()
        }),
        fire: Some(FireValues {
            power: 9_800.0,
            hottest: 1900.0,
            ..FireValues::default()
        }),
        air: Some(AirValues {
            age: Some(AirAge {
                mean: 900.0,
                leaves: 800.0,
                worth: 0.44,
                ..AirAge::default()
            }),
            dew: Some(1e-6),
            wettest: Some(0.875),
            felt: vec![AirFelt {
                height: 0.6,
                vote: -0.25,
                draught: Some(12.0),
                ..AirFelt::default()
            }],
            poor: Some(0.125),
        }),
        ..FlowValues::default()
    })
}

fn load(a: &mut Analysis, study: ItemId, what: Load) -> ItemId {
    let (id, name) = a.name_new(what.base());
    a.study_mut(study).unwrap().loads.push(Item {
        id,
        name,
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    id
}

fn flows() -> Analysis {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let heat = a.add_study(StudyKind::HeatSteady, mesh, None);
    let mut through = ThroughFlow::USUAL;
    through.flow.medium = Medium::Own(OwnFluid::USUAL);
    through.flow.heat = FlowHeat::Carried;
    through.flow.time = Some(FlowOverTime {
        pace: FlowPace::Careful,
        crossed: 3.0,
        means_from: Some(0.25),
        tone: Some(50.0),
        place: Some([1.0, 2.0, 3.0]),
        listener: Some(FlowListener {
            slice: Some(FlowSlice::USUAL),
            ..FlowListener::USUAL
        }),
        ..FlowOverTime::USUAL
    });
    through.flow.carries = Some(1e-9);
    through.flow.grains = Some(FlowGrains {
        spread: Some(GrainSpread::about(50.0)),
        at_walls: GrainAtWall::of_index(1),
        seed: 3,
        acts: Some(GrainActs {
            wear: Some(GrainWear::USUAL),
            drops: Some(GrainDrops {
                liquid: DropLiquid::of_index(1),
                dries: true,
                joins: Some(GrainDrops::JOINS),
                ..GrainDrops::USUAL
            }),
            ..GrainActs::USUAL
        }),
        ..FlowGrains::USUAL
    });
    let id = a.add_study(StudyKind::FlowThrough(through), mesh, None);
    let mut lit = ThroughFlow::USUAL;
    lit.flow.light();
    lit.flow.begins = FlowBegins::Last;
    lit.flow.layers = FlowLayers::Law;
    lit.flow.across = Some(8);
    lit.flow.bending = Some(FlowBending::USUAL);
    lit.flow.refine = Some(FlowRefine::USUAL);
    lit.flow.closing = Some(FlowClosing::USUAL);
    lit.flow.section = FlowSection::of_index(2);
    lit.flow.eddies = FlowEddies {
        model: FlowModel::Tunable(FlowTuning::USUAL),
        bends: true,
        onset: FlowOnset::of_index(2),
        ..FlowEddies::default()
    };
    let mut eddying = ThroughFlow::USUAL;
    eddying.flow.time = Some(FlowOverTime::USUAL);
    eddying.flow.eddies.model = FlowModel::Followed(FlowFollowed::USUAL);
    a.add_study(StudyKind::FlowThrough(eddying), mesh, None);
    lit.flow.ends = FlowEnds::Careful;
    lit.flow.short_steps = true;
    a.add_study(StudyKind::FlowThrough(lit), mesh, None);
    let mut room = ThroughFlow::USUAL;
    (room.flow.medium, room.flow.heat) = (Medium::Air, FlowHeat::Rising);
    room.flow.age = true;
    room.flow.gases = Some(FlowGases {
        kinds: [
            CarriedGas::CarbonDioxide,
            CarriedGas::Water,
            CarriedGas::None,
        ],
        weighs: false,
    });
    room.flow.people = Some(FlowPeople {
        work: 0.25,
        draught: FlowDraught::Older,
        ..FlowPeople::USUAL
    });
    let airy = a.add_study(StudyKind::FlowThrough(room), mesh, None);
    let moist = Filled::usual(&GASES_IN).with("first", 0.125).unwrap();
    load(&mut a, airy, Load::Form(moist));
    let inlets = [Amount::Speed(2.0), Amount::Volume(12.0), Amount::Mass(-0.2)];
    for amount in inlets {
        let temperature = 15.0;
        let what = Load::Inlet {
            amount,
            temperature,
            share: 0.25,
            stir: Some(0.1),
            swirl: 30.0,
        };
        load(&mut a, id, what);
    }
    let end = load(
        &mut a,
        id,
        Load::OpenEnd {
            pressure: 250.0,
            temperature: 20.0,
            share: 0.0,
            loss: 0.0,
            even: true,
        },
    );
    for zone in (0..FlowZone::KEYS.len()).map(FlowZone::of_index) {
        load(&mut a, id, Load::Zone(zone));
    }
    load(
        &mut a,
        id,
        Load::MovingWall {
            slides: [0.0, 1.0, 0.0],
            turns: 300.0,
            roughness: 0.05,
            slips: true,
        },
    );
    let study = a.study_mut(id).unwrap();
    study.inputs = vec![Input::new(heat, TEMPERATURE)];
    let passes = FlowEnd {
        item: end,
        volume: -2e-4,
        temperature: Some(31.0),
        share: Some([0.25, 0.01]),
        gases: Some([0.125, 0.0, 0.25]),
        ..FlowEnd::default()
    };
    let stamp = "0123456789abcdef".to_owned();
    study.solution = Some(Solution::new(
        stamp.clone(),
        5310,
        2874,
        values(vec![passes], None),
    ));
    study.kept.push(Kept {
        id: 900,
        name: "Picture.1".into(),
        what: KeptResult::Picture(Picture {
            shown: Shown::Speed,
            arrows: Some(Arrows::Velocity),
            flow_lines: 40,
            ..Picture::default()
        }),
    });
    a.next_id = 901;
    let sunny = StudyKind::FlowThrough(ThroughFlow {
        flow: Flowing {
            heat: FlowHeat::Rising,
            shine: Some(FlowShine {
                around: Some(15.0),
                sun: Some(FlowSun {
                    by: SunBy::Place(SunHere {
                        height: 800.0,
                        clouds: 0.25,
                        ..SunHere::USUAL
                    }),
                    through: 0.85,
                    ..FlowSun::USUAL
                }),
                ..FlowShine::USUAL
            }),
            ..Flowing::USUAL
        },
        ..ThroughFlow::USUAL
    });
    let id = a.add_study(sunny, mesh, None);
    load(&mut a, id, Load::Form(Filled::usual(&SHINING_WALL)));
    let smoky = StudyKind::FlowAround(StreamAround {
        flow: Flowing {
            heat: FlowHeat::Carried,
            shine: Some(FlowShine {
                swallows: 2.0,
                sun: Some(FlowSun::USUAL),
                ..FlowShine::USUAL
            }),
            ..Flowing::USUAL
        },
        ..StreamAround::USUAL
    });
    a.add_study(smoky, mesh, None);
    let around = StudyKind::FlowAround(StreamAround {
        flow: Flowing {
            fast: true,
            gas: FlowGas {
                law: GasLaw::Dense(Critical::AIR),
                quiet: Some(0.25),
            },
            ice: Some(FlowIce {
                evenness: Some(3.0),
                shots: 4,
                nose: Some(28.0),
                body_at: Some(-12.5),
                ..FlowIce::USUAL
            }),
            ..Flowing::USUAL
        },
        stands_on: StandsOn::Road,
        angles: [0.0, 12.0],
        ..StreamAround::USUAL
    });
    let id = a.add_study(around, mesh, None);
    let force = StreamForce {
        seen: 0.02,
        drag: 0.31,
        lift: -0.05,
    };
    a.study_mut(id).unwrap().solution = Some(Solution::new(
        stamp,
        5310,
        2874,
        values(Vec::new(), Some(force)),
    ));
    a
}

fn written(a: &Analysis) -> String {
    let mut doc = Document::new_analysis("Valve".into());
    doc.state.analysis = Some(a.clone().into());
    doc.to_json_at(None)
}

#[test]
fn flows_fit_the_schema_and_read_back() {
    let mut half = flows();
    for s in &mut half.studies {
        if let StudyKind::FlowAround(f) = &mut s.kind {
            (f.angles, f.mirror) = ([0.0; 2], Some(Toward::Y));
        }
    }
    for a in [flows(), half] {
        let text = written(&a);
        let file = serde_json::from_str(&text).unwrap();
        assert_eq!(check(&file), Vec::<String>::new());
        assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
    }
}

#[test]
fn a_flow_that_cannot_be_is_refused() {
    let refused = |change: &dyn Fn(&mut Analysis)| {
        let mut a = flows();
        change(&mut a);
        Document::read(&written(&a)).is_err()
    };
    assert!(!refused(&|_| ()));
    let own = |a: &mut Analysis, change: &dyn Fn(&mut Flowing)| {
        let all = a.studies.iter_mut();
        all.filter_map(|s| s.kind.flowing_mut()).for_each(change);
    };
    assert!(refused(&|a| own(a, &|f| f.rounds = 0)));
    assert!(refused(&|a| own(a, &|f| f.pressure = 0.0)));
    assert!(refused(&|a| own(a, &|f| f.at_walls = 9)));
    assert!(refused(&|a| own(a, &|f| f.carries = Some(0.0))));
    // Smoke is no water.
    assert!(refused(&|a| own(a, &|f| {
        f.light();
        f.medium = Medium::Water;
    })));
    assert!(refused(&|a| own(a, &|f| {
        f.eddies.model = FlowModel::Followed(FlowFollowed {
            small: 2.0,
            ..FlowFollowed::USUAL
        });
    })));
    // A factor beyond what it may be.
    assert!(refused(&|a| own(a, &|f| {
        f.eddies.model = FlowModel::Tunable(FlowTuning {
            jets: 3.0,
            ..FlowTuning::USUAL
        });
    })));
    assert!(refused(&|a| own(a, &|f| f.across = Some(1))));
    let at = f64::NAN;
    assert!(refused(
        &|a| own(a, &|f| f.section = FlowSection::Flat { axis: 1, at })
    ));
    let none = FlowRefine {
        rounds: 0,
        ..FlowRefine::USUAL
    };
    assert!(refused(&|a| own(a, &|f| f.refine = Some(none))));
    let mut still = FlowOverTime::USUAL;
    still.runs = 0.0;
    assert!(refused(&|a| own(a, &|f| f.time = Some(still))));
    for wrong in [
        FlowOverTime {
            crossed: 0.0,
            ..FlowOverTime::USUAL
        },
        FlowOverTime {
            tone: Some(0.0),
            ..FlowOverTime::USUAL
        },
        FlowOverTime {
            listener: Some(FlowListener {
                sound: 0.0,
                ..FlowListener::USUAL
            }),
            ..FlowOverTime::USUAL
        },
    ] {
        assert!(refused(&|a| own(a, &|f| f.time = Some(wrong))));
    }
    // The road would be in the way of its stream.
    assert!(refused(&|a| own(a, &|f| f.down = Toward::X)));
}

#[test]
fn loads_of_a_flow_are_not_those_of_statics() {
    let a = flows();
    let find = |wanted: fn(&StudyKind) -> bool| a.studies.iter().find(|s| wanted(&s.kind)).unwrap();
    let statics = &a.studies[0];
    let through = find(|k| matches!(k, StudyKind::FlowThrough(_)));
    let around = find(|k| matches!(k, StudyKind::FlowAround(_)));
    let inlet = through.loads[0].what;
    assert!(through.takes_load(&inlet));
    assert!(!around.takes_load(&inlet) && !statics.takes_load(&inlet));
    let warm = Load::FixedTemperature(50.0);
    assert!(through.takes_load(&warm) && around.takes_load(&warm));
    assert!(!through.takes_load(&Load::Pressure(1.0)));
    assert!(statics.takes_load(&Load::Pressure(1.0)));
}
