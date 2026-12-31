// SPDX-License-Identifier: AGPL-3.0-or-later
//! More kinds of study (docs/design/study-kinds.md): they fit the schema and
//! come back as they were, and a link that cannot be is refused.

use super::tests::{check, example};
use crate::analysis::*;
use crate::doc::Document;

/// A static case and a solved buckling case of it.
fn buckling() -> Analysis {
    let mut a = Analysis::with_static_case();
    let (first, mesh) = (a.studies[0].id, a.studies[0].mesh);
    let kind = StudyKind::Buckling {
        factors: 4,
        turned: true,
    };
    let id = a.add_study(kind, mesh, None);
    let study = a.study_mut(id).unwrap();
    study.inputs = vec![Input::new(first, LOADED)];
    let factor = |factor| FactorValue {
        factor,
        remainder: 1e-8,
    };
    let values = Values::Buckling(BucklingValues {
        factors: vec![factor(12.5), factor(-30.0)],
        max_von_mises: 4.25,
        complete: false,
    });
    study.solution = Some(Solution::new("0123456789abcdef".into(), 5310, 2874, values));
    a
}

fn written(a: &Analysis) -> String {
    let mut doc = Document::new_analysis("Column".into());
    doc.state.analysis = Some(a.clone().into());
    doc.to_json_at(None)
}

#[test]
fn a_buckling_case_fits_the_schema_and_reads_back() {
    let a = buckling();
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
}

/// A pressure by a formula, one from points, and a body that is stiffer in some
/// places and stressed before the loads.
#[test]
fn values_by_place_fit_the_schema_and_read_back() {
    let mut a = Analysis::with_static_case();
    let id = a.studies[0].id;
    let mut formula = Varies::new(VariesBy::Formula("2 MPa * z / 10 mm".into()));
    formula.axes = PointAxes::Turned([0.1, 0.0, 0.0]);
    formula.at = Some([1.0, 2.0, 3.0]);
    formula.sums = Some([100.0, 0.0, 0.0, 0.0, 0.0, 5.0]);
    let points = Varies::new(VariesBy::Points {
        rows: vec![[0.0, 0.0, 0.0, 1.0], [10.0, 0.0, 0.0, 2.0]],
        between: Spreading::Smooth,
        beyond: OffPoints::Nearest,
    });
    for varies in [formula, points] {
        let (load, name) = a.name_new("Pressure");
        a.study_mut(id).unwrap().loads.push(Item {
            id: load,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::Pressure(1.0),
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: Some(varies),
        });
    }
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    // Not every load can, and never by something of another kind.
    a.studies[0].loads[1].what = Load::NormalForce(5.0);
    assert!(Document::read(&written(&a)).is_err());
    a.studies[0].loads.truncate(1);
    a.studies[0].loads[0].varies = Some(Varies::new(VariesBy::Formula("5 mm".into())));
    assert!(Document::read(&written(&a)).is_err());
    let warmer = |sums| Varies {
        sums,
        ..Varies::new(VariesBy::Formula("5 K * z / 10 mm".into()))
    };
    a.studies[0].kind = StudyKind::HeatSteady;
    // The largest displacement is no reading of a study of heat.
    a.studies[0].sensors.clear();
    a.studies[0].loads[0].what = Load::FixedTemperature(20.0);
    a.studies[0].loads[0].varies = Some(warmer(None));
    let text = written(&a);
    assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
    // Only a pressure comes to a force.
    a.studies[0].loads[0].varies = Some(warmer(Some([0.0; 6])));
    assert!(Document::read(&written(&a)).is_err());
}

/// What a solution was made of (an optional member) fits the schema and comes
/// back as it was.
#[test]
fn what_a_solution_was_made_of_reads_back() {
    let mut a = buckling();
    let made = |what, item, value: &str| MadeOf {
        what,
        item,
        name: "Column".into(),
        print: "0123456789abcdef".into(),
        value: value.into(),
    };
    let solution = a.studies[1].solution.as_mut().unwrap();
    solution.made_of = vec![
        made(MadeKind::Geometry, None, ""),
        made(MadeKind::Material, Some(4), "Steel"),
        made(MadeKind::Mesh, None, ""),
        made(MadeKind::Restraint, Some(5), "Clamp"),
        made(MadeKind::Load, Some(6), "1 MPa"),
        made(MadeKind::Connection, Some(7), ""),
        made(MadeKind::Settings, None, ""),
        made(MadeKind::Input, Some(8), ""),
    ];
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
}

/// The numbers of two computations and a weld without small elements.
#[test]
fn computations_and_a_plain_weld_fit_the_schema_and_read_back() {
    let mut a = example().analysis().unwrap().clone();
    let study = &mut a.studies[0];
    let solution = study.solution.take().unwrap();
    study.keep_solution(solution.clone(), &[("mass", 0.5)]);
    let stamp = "fedcba9876543210".into();
    study.keep_solution(Solution { stamp, ..solution }, &[]);
    assert_eq!(study.runs.len(), 2);
    let mut welds = 0;
    for c in &mut a.connections {
        if let Behaviour::Weld(w) = &mut c.behaviour {
            w.fine = false;
            welds += 1;
        }
    }
    assert!(welds > 0);
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    let back = back.analysis().unwrap();
    assert_eq!(back.studies, a.studies);
    assert_eq!(back.connections, a.connections);
}

#[test]
fn links_a_kind_does_not_take_are_refused() {
    let refused = |change: &dyn Fn(&mut Analysis)| {
        let mut a = buckling();
        change(&mut a);
        Document::read(&written(&a)).is_err()
    };
    assert!(!refused(&|_| ()));
    assert!(refused(&|a| a.studies[1].inputs[0].what = SOLUTION.into()));
    // Its solution belongs to another mesh.
    assert!(refused(&|a| a.studies[0].refine = Some(Refinement::USUAL)));
    let none = StudyKind::Buckling {
        factors: 0,
        turned: false,
    };
    assert!(refused(&|a| a.studies[1].kind = none));
}

/// A heat case and a solved study over time that starts from it, whose
/// temperatures strain the static case.
fn heat() -> Analysis {
    let mut a = Analysis::with_static_case();
    let (first, mesh) = (a.studies[0].id, a.studies[0].mesh);
    let steady = a.add_study(StudyKind::HeatSteady, mesh, None);
    let loads = [
        Load::FixedTemperature(120.0),
        Load::HeatFlow(5.5),
        Load::HeatFlux(-300.0),
        Load::Convection {
            film: 25.0,
            around: 20.0,
            film_over_time: false,
        },
        Load::Convection {
            film: 3.0,
            around: 20.0,
            film_over_time: true,
        },
        Load::Radiation {
            emissivity: 0.8,
            around: -40.0,
            sees: Sees::Surroundings,
        },
        Load::HeatSource(2.0),
        Load::Radiation {
            emissivity: 0.3,
            around: 20.0,
            sees: Sees::EachOther,
        },
        Load::StillAir {
            around: 22.0,
            up: [0.0, 1.0, 0.0],
        },
        Load::FrictionHeat(7.0),
        Load::HeatSymmetry,
        Load::MovingHeat(Moving::USUAL),
        Load::Voltage(0.4),
        Load::Current {
            amps: -300.0,
            one_voltage: true,
        },
    ];
    for what in loads {
        let (id, name) = a.name_new(what.base());
        a.study_mut(steady).unwrap().loads.push(Item {
            id,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    let kind = StudyKind::HeatOverTime(OverTime {
        settles: Some(0.5),
        until: Some(150.0),
        ..OverTime::USUAL
    });
    let warming = a.add_study(kind, mesh, None);
    let study = a.study_mut(warming).unwrap();
    study.inputs = vec![Input::new(steady, TEMPERATURE)];
    let moment = |time, highest| MomentValue {
        time,
        lowest: 20.0,
        highest,
    };
    let values = Values::Heat(HeatValues {
        highest: 90.0,
        lowest: 20.0,
        flows: vec![HeatFlowValue {
            item: 5,
            heat: 12.5,
        }],
        quality: HeatQualityValues {
            step_error: Some(0.2),
            steps: Some(31),
            critical: vec![[1.0, 2.0, 3.0]],
            ..HeatQualityValues::default()
        },
        moments: vec![moment(0.0, 20.0), moment(600.0, 90.0)],
        ..HeatValues::default()
    });
    study.solution = Some(Solution::new("0123456789abcdef".into(), 5310, 2874, values));
    a.study_mut(first).unwrap().inputs = vec![Input {
        moment: Moment::At(300.0),
        free_at: Some(25.0),
        by_place: true,
        ..Input::new(warming, TEMPERATURE)
    }];
    a
}

/// Two faces that pass heat in the way of row `i`.
fn joined(a: &mut Analysis, i: usize) {
    let (id, name) = a.name_new("Connection");
    a.connections.push(Connection {
        id,
        name,
        first: Side::default(),
        second: Side::default(),
        behaviour: Behaviour::Bonded,
        start: Start::Closed,
        reach: None,
        same_size: None,
        same_mesh: false,
        heat: HeatPass::of_index(i),
        contact_resistance: (i == 0).then_some(0.2),
        most_friction: (i == 0).then_some(138.0),
        wear: (i == 0).then_some(Wearing {
            sides: [10.0, 0.5],
            repeats: 2e4,
        }),
        enters: (i == 0).then_some(1.5),
        on: true,
        origin: Origin::User,
        reason: String::new(),
        measured: None,
        bolt: None,
        alike: None,
        line: Vec::new(),
    });
}

/// A rotor case and a fatigue case with their solutions.
fn rotor_and_fatigue() -> Analysis {
    let mut a = Analysis::with_static_case();
    let (first, mesh) = (a.studies[0].id, a.studies[0].mesh);
    let speeds = Speeds {
        also: 2.0,
        twisting: true,
        running: 9_000.0,
        running_to: 11_000.0,
        apart: 0.2,
        harmless: 2.5,
        map: Some(StiffnessRange::USUAL),
        ..Speeds::USUAL
    };
    let rotor = a.add_study(StudyKind::Rotor(speeds), mesh, None);
    let bearing = Restraint::ShaftBearing {
        stiffness: 5e4,
        damping: 0.5,
        faster: Some(BearingAt {
            speed: 20_000.0,
            stiffness: 8e4,
            damping: 0.2,
        }),
        uneven: None,
    };
    let film = Restraint::ShaftBearing {
        stiffness: 5e4,
        damping: 0.5,
        faster: None,
        uneven: Some(Uneven {
            down: DownAxis::Y,
            stiffness: 9e4,
            damping: 0.8,
            coupled_stiffness: [2e4, -3e4],
            coupled_damping: [0.0; 2],
        }),
    };
    for what in [bearing, film, Restraint::Wheel] {
        let (id, name) = a.name_new(what.base());
        a.study_mut(rotor).unwrap().restraints.push(Item {
            id,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    let solved = |values| Some(Solution::new("0123456789abcdef".into(), 5310, 2874, values));
    a.study_mut(rotor).unwrap().solution = solved(Values::Rotor(RotorValues {
        criticals: vec![CriticalValue {
            speed: 12_400.0,
            sense: 1.0,
            damping: 0.01,
            order: 2.0,
        }],
        lines: vec![vec![[0.0, 200.0], [30_000.0, 210.0]]],
        stable_up_to: Some(25_000.0),
        remainder: 1e-10,
        twist: Some(TwistValues {
            frequencies: vec![40.0, 210.0],
            orders: vec![2.0],
            torques: vec![TorqueSwing {
                name: "Shaft".into(),
                running: Some(12.0),
                most: 90.0,
                at: 12_400.0,
                shear: Some(31.0),
                over_speed: vec![[1000.0, 4.0], [12_400.0, 90.0]],
            }],
        }),
        map: vec![vec![[1e3, 2_000.0], [1e4, 5_900.0]]],
    }));
    let asked = Repeating {
        comes: Repeats::Ratio(0.1),
        wanted: 1e5,
        by_strain: true,
        made: AsMade {
            finish: Finish::Rough(6.3),
            size: Some(40.0),
            reached: Reached::Percent99,
            factor: Some(1.2),
        },
        judged: Judging {
            stress: CountedStress::Direction([0.0, 0.0, 1.0]),
            strain_mean: StrainMeanRule::Morrow,
            ..Judging::default()
        },
        ..Repeating::USUAL
    };
    let fatigue = a.add_study(StudyKind::Fatigue(asked), mesh, None);
    let study = a.study_mut(fatigue).unwrap();
    study.inputs = vec![Input::new(first, SOLUTION)];
    study.solution = solved(Values::Fatigue(FatigueValues {
        life: Some(4.5e5),
        damage: 0.22,
        safety: 1.6,
        at: [1.0, 2.0, 3.0],
        shortest: Some(3e5),
        longest: None,
        uncertain: true,
        over_load: vec![[0.5, 9e6], [2.0, 1e4]],
        cycles: vec![CycleCount {
            range: 200.0,
            mean: 50.0,
            count: 10.0,
            share: Some(0.4),
        }],
        turns: Some(0.3),
        temperature: Some(420.0),
    }));
    // One that follows a table, between two cases, over a third.
    let asked = Repeating {
        comes: Repeats::Levels(-1.0),
        judged: Judging {
            stress: CountedStress::PlaneByPull,
            mean: MeanRule::Walker(0.7),
            below: BelowCurve::Flatter,
            reserve: Reserve::Amplitude,
            ..Judging::default()
        },
        ..Repeating::USUAL
    };
    let spectrum = a.add_study(StudyKind::Fatigue(asked), mesh, None);
    let study = a.study_mut(spectrum).unwrap();
    study.inputs = [SOLUTION, SECOND, CONSTANT]
        .map(|what| Input::new(first, what))
        .to_vec();
    study.curve = vec![[1.0, 10.0], [0.5, 990.0]];
    // One of load events, and one of a history without its small turns.
    let asked = Repeating {
        comes: Repeats::Events,
        notch: NotchRule::Line(0.2),
        meet: EventsMeet::InOrder,
        ..Repeating::USUAL
    };
    let events = a.add_study(StudyKind::Fatigue(asked), mesh, None);
    let inputs = [SOLUTION, SECOND, THIRD, FOURTH].map(|what| Input::new(first, what));
    a.study_mut(events).unwrap().inputs = inputs.to_vec();
    let asked = Repeating {
        comes: Repeats::History,
        notch: NotchRule::Point(0.0),
        clean: 0.05,
        ..Repeating::USUAL
    };
    let history = a.add_study(StudyKind::Fatigue(asked), mesh, None);
    let study = a.study_mut(history).unwrap();
    study.inputs = vec![Input::new(first, SOLUTION)];
    study.curve = vec![[0.0, 0.0], [1.0, 1.0]];
    a
}

#[test]
fn rotor_and_fatigue_cases_fit_the_schema_and_read_back() {
    let a = rotor_and_fatigue();
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
}

#[test]
fn response_cases_fit_the_schema_and_read_back() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let peak = |value| Peak {
        value,
        at: [1.0, 2.0, 3.0],
    };
    let values = |is_rms| ResponseValues {
        frequencies: vec![580.0, 1150.0],
        taken: 0.9,
        reach: 4.0,
        enough: true,
        mass: 0.188,
        displacement: peak(0.03),
        von_mises: peak(12.0),
        acceleration: peak(39.0),
        is_rms,
        worst: (!is_rms).then_some(579.5),
        brings: vec![[580.0, 0.97], [1150.0, 0.03]],
        chart: vec![[400.0, 0.01], [580.0, 0.03]],
        remainder: 1e-9,
        full: !is_rms,
        damped: match is_rms {
            true => Vec::new(),
            false => vec![DampedMotion {
                frequency: 571.0,
                rate: 80.0,
            }],
        },
        room: (!is_rms).then_some(Room {
            still: [[0.0; 3], [120.0, 20.0, 10.0]],
            swinging: [[-0.1, -0.2, -0.3], [120.1, 20.2, 10.3]],
        }),
    };
    let of_loads = Shaking {
        by: ShakenBy::Loads,
        only: Some(4),
        link: 0.25,
        by_material: true,
        sum: Together::Squares,
        ..Shaking::USUAL
    };
    let beside = |beside| Shaking {
        by: ShakenBy::Z,
        beside,
        ground: 12.0,
        ..Shaking::USUAL
    };
    let kinds = [
        StudyKind::Harmonic(Sweep::USUAL),
        StudyKind::Harmonic(Sweep {
            looked: Looked::PerOctave(48),
            rate: 1.0,
            shaking: Shaking {
                by: ShakenBy::Loads,
                second: Some(TwoDampings::USUAL),
                ..Shaking::USUAL
            },
            ..Sweep::USUAL
        }),
        StudyKind::Random(beside(SupportsGo::Apart(0.5))),
        StudyKind::Random(beside(SupportsGo::Wave(Running::USUAL))),
        StudyKind::Shock(beside(SupportsGo::Worst)),
        StudyKind::Shock(Shaking {
            stiff: Stiff::ByGround,
            ..Shaking::USUAL
        }),
        StudyKind::Harmonic(Sweep {
            full: true,
            ..Sweep::USUAL
        }),
        StudyKind::Random(of_loads),
        StudyKind::Shock(Shaking::USUAL),
        StudyKind::MotionOverTime(Following::USUAL),
    ];
    for kind in kinds {
        let id = a.add_study(kind, mesh, None);
        let study = a.study_mut(id).unwrap();
        study.curve = vec![[20.0, 0.01], [80.0, 0.04]];
        if kind.has_phases() {
            study.swings = vec![LoadSwing {
                load: 7,
                times: 2.0,
                degrees: -90.0,
            }];
        }
        let values = Values::Response(values(matches!(kind, StudyKind::Random(_))));
        study.solution = Some(Solution::new("0123456789abcdef".into(), 5310, 2874, values));
    }
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    // A table with a zero has no place on logarithmic axes.
    a.studies.last_mut().unwrap().kind = StudyKind::Shock(Shaking::USUAL);
    a.studies.last_mut().unwrap().curve[0][1] = 0.0;
    assert!(Document::read(&written(&a)).is_err());
}

#[test]
fn a_nonlinear_case_fits_the_schema_and_reads_back() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let asked = Loading {
        way: Way::ToAndFro,
        times: 2.5,
        large: true,
        hours: 1000.0,
        bent: Some(Bent { shape: 1, by: 0.1 }),
        ..Loading::USUAL
    };
    let peak = Peak {
        value: 0.02,
        at: [1.0, 2.0, 3.0],
    };
    let state = StateValue {
        factor: 1.8,
        displacement: peak,
        path: -0.02,
        von_mises: peak,
        plastic_strain: peak,
        hours: 250.0,
        creep_strain: Some(peak),
    };
    let bolt = JointState {
        connection: 7,
        state: JointCondition::PartlyOpen,
        force: 900.0,
        tension: Some(850.0),
        area: 0.0,
        pressure: 0.0,
        gap: 0.01,
        worn: Some(WornValue {
            depth: [0.05, 0.0],
            volume: [0.8, 0.0],
        }),
        entered: Some(EnteredValue {
            area: 40.0,
            force: 720.0,
            through: true,
        }),
    };
    let id = a.add_study(StudyKind::Nonlinear(asked), mesh, None);
    let values = Values::Nonlinear(NonlinearValues {
        states: vec![state],
        joints: vec![vec![bolt]],
        curve: vec![[0.0, 0.0], [-0.02, 1.8]],
        steps: vec!["Bolts".into(), "Press".into()],
        rooms: vec![RoomCourse {
            name: "Closed Room.1".into(),
            points: vec![[0.0, 0.0], [2.0, 0.5]],
        }],
        reached: 1.8,
        ended: Some("The part gives way".into()),
        yielded: 0.3,
        reaction: [0.0, 0.0, 180.0],
        applied: [0.0, 0.0, -180.0],
        free: Some(FreeShape {
            away: peak,
            misses: vec![0.5, 1e-3],
        }),
    });
    a.study_mut(id).unwrap().solution =
        Some(Solution::new("0123456789abcdef".into(), 5310, 2874, values));
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
}

#[test]
fn a_table_of_steps_fits_the_schema_and_reads_back() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let asked = Loading {
        way: Way::Steps,
        large: true,
        damped: true,
        itself: Some(0.1),
        eased: true,
        drawn: Some(DrawnLoaded::USUAL),
        ..Loading::USUAL
    };
    let id = a.add_study(StudyKind::Nonlinear(asked), mesh, None);
    let mut press = LoadStep::new("Press".into());
    press.set(StepCell::GIVEN, Some(1.0));
    press.set(3, Some(-0.5));
    (press.moved, press.kept) = (Some(1.0), 4);
    let mut rest = LoadStep::new("Rest".into());
    rest.hours = 100.0;
    let change = |item, there, free_at| StepChange {
        item,
        there,
        free_at,
    };
    rest.set_change(5, Some(change(5, true, Some(1400.0))));
    rest.set_change(6, Some(change(6, false, None)));
    a.study_mut(id).unwrap().steps = vec![press, rest];
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
    // A step that takes less than no time is refused with the study's name.
    a.study_mut(id).unwrap().steps[1].hours = -1.0;
    assert!(Document::read(&written(&a)).is_err());
}

#[test]
fn a_drop_and_an_impact_fit_the_schema_and_read_back() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let peak = Peak {
        value: 180.0,
        at: [1.0, 2.0, 3.0],
    };
    let values = Values::Impact(ImpactValues {
        speed: 4.4,
        von_mises: peak,
        stressed_at: 0.02,
        contact: Some([0.0, 0.05]),
        quality: Some(BlowQuality {
            trust: BlowTrust::Fair,
            off: Some(-1.5),
            share: Some(0.02),
            at: 0.01,
            doubts: vec!["2 % of the energy is missing".into()],
        }),
        rebound: 0.9,
        shield: Some(Shielding {
            each: vec![ShieldValues {
                name: "Guard".into(),
                verdict: ShieldVerdict::Torn,
                bulge: 1.5,
                hole: Some(ShieldHole {
                    area: 80.0,
                    width: 12.0,
                }),
                taken: 40.0,
                ..ShieldValues::default()
            }],
            left: 12.0,
            over: true,
        }),
        left: Some(LeftUnbalance {
            mass: 0.1,
            offset: 40.0,
            turns: -3000.0,
            at: [40.0, 0.0, 7.0],
        }),
        bearings: vec![BearingPush {
            name: "Shaft Bearing.1".into(),
            force: 900.0,
            time: 0.03,
        }],
        moments: vec![BlowMoment {
            time: 0.02,
            von_mises: peak,
            ..BlowMoment::default()
        }],
        history: vec![BlowPoint {
            force: 35_000.0,
            ..BlowPoint::default()
        }],
        ..ImpactValues::default()
    });
    let hit = Hit {
        flies: Some(7),
        shields: Shields::try_from(vec![9, 11]).unwrap(),
        thrown: Some(Thrown {
            through: [1.0, 2.0, 3.0],
            along: Some([0.0, 1.0, 1.0]),
            piece: Some(Piece {
                of: Some([4.0, 5.0, 6.0]),
                ..Piece::half([1.0, 2.0, 3.0], [0.0, 1.0, 1.0])
            }),
            ..Thrown::USUAL
        }),
        blow: Blow {
            along: Some([1.0, 0.0, -2.0]),
            turns: -300.0,
            about: Toward::X,
            rigid: Shields::try_from(vec![4]).unwrap(),
            added: 0.02,
            filter: 600,
            ..Blow::USUAL
        },
        ..Hit::USUAL
    };
    let fall = Fall {
        floor: Some([0.0, 0.1, 1.0]),
        ..Fall::USUAL
    };
    for kind in [StudyKind::Drop(fall), StudyKind::Impact(hit)] {
        let id = a.add_study(kind, mesh, None);
        let solution = Solution::new("0123456789abcdef".into(), 5310, 2874, values.clone());
        a.study_mut(id).unwrap().solution = Some(solution);
    }
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    assert_eq!(Document::read(&text).unwrap().analysis(), Some(&a));
}

#[test]
fn studies_of_heat_fit_the_schema_and_read_back() {
    let mut a = heat();
    (0..HeatPass::KEYS.len()).for_each(|i| joined(&mut a, i));
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
}

#[test]
fn a_described_kind_fits_the_schema_and_reads_back() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let form = Filled::usual(&WHEEL).with("speed", 9000.0).unwrap();
    let wheel = a.add_study(StudyKind::Form(form), mesh, None);
    let cuts = load_forms().find(|l| l.id == "sector_cuts").unwrap();
    let what = Load::Form(Filled::usual(cuts));
    let (id, name) = a.name_new(what.base());
    let study = a.study_mut(wheel).unwrap();
    assert!(study.takes_load(&what), "a load of its own");
    assert!(!study.takes_load(&Load::HeatFlow(1.0)));
    study.loads.push(Item {
        id,
        name,
        supports: Vec::new(),
        groups: Vec::new(),
        what,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    let row: Vec<FormCell> = [2.0, 1.0, 431.5].map(FormCell::from).to_vec();
    let last = [FormCell::from("with it".to_owned()), 8630.0.into()];
    let values = FormValues::of(&WHEEL)
        .number("lowest", 431.5)
        .table("modes", vec![[row, last.to_vec()].concat()])
        .chart("over_speed", vec![("2 / 1".into(), vec![[0.0, 420.0]])])
        .say(Weight::Warning, "a sentence")
        .first_shown(1);
    let solved = Solution::new("0123456789abcdef".into(), 5310, 2874, Values::Form(values));
    study.solution = Some(solved);
    assert_eq!(study.number("lowest"), Some(vec![431.5]));
    assert_eq!(study.number("nearest_order"), None);
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    // Its values are of no other kind.
    a.studies[0].solution = a.study(wheel).unwrap().solution.clone();
    assert!(Document::read(&written(&a)).is_err());
}

/// The tables over time of a kind stay with it; one it does not ask for, or
/// one whose hours fall, is refused.
#[test]
fn tables_over_time_are_kept_with_the_study_that_asks_for_them() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let form = Filled::usual(&CREEP_LIFE).with("heat", 1.0).unwrap();
    let id = a.add_study(StudyKind::Form(form), mesh, None);
    let set = |a: &mut Analysis, of: &str, table: &[[f64; 2]]| {
        let courses = &mut a.study_mut(id).unwrap().courses;
        courses.clear();
        courses.insert(of.to_owned(), table.to_vec());
    };
    set(&mut a, "heat", &[[0.0, 20.0], [0.5, 650.0], [8.0, 650.0]]);
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    set(&mut a, "loads", &[[0.0, 1.0], [8.0, 1.0]]);
    assert!(Document::read(&written(&a)).is_err(), "not asked for");
    set(&mut a, "heat", &[[8.0, 20.0], [0.0, 650.0]]);
    assert!(Document::read(&written(&a)).is_err(), "falling hours");
}

/// A shape that was worked out is kept as a grid beside its numbers.
#[test]
fn an_optimised_shape_keeps_its_surface() {
    use crate::implicit::{voxel, StoredGrid};
    let (lo, hi) = (glam::DVec3::splat(-4.0), glam::DVec3::splat(4.0));
    let frame = voxel::Frame::around(lo, hi, 1.0, 1).unwrap();
    let ball = voxel::Dense::of(frame, |p| p.length() as f32 - 3.0).unwrap();
    let ball = voxel::Sparse::of_dense(&ball, 2.0).unwrap();
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let form = Filled::usual(&SHAPE).with("goal", 1.0).unwrap();
    let id = a.add_study(StudyKind::Form(form), mesh, None);
    let values = FormValues::of(&SHAPE)
        .number("volume", 31.0)
        .with_body(StoredGrid::distance(&ball).unwrap());
    let solved = Solution::new("0123456789abcdef".into(), 5310, 2874, Values::Form(values));
    a.study_mut(id).unwrap().solution = Some(solved);
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
}

/// An adjoint keeps the study it is of and a table with words in it. The rows are those of
/// the first version: two columns came behind them since.
#[test]
fn an_adjoint_keeps_what_it_is_of() {
    let mut a = Analysis::with_static_case();
    let (first, mesh) = (a.studies[0].id, a.studies[0].mesh);
    let form = Filled::usual(&ADJOINT).with("result", 1.0).unwrap();
    let id = a.add_study(StudyKind::Form(form), mesh, None);
    let row: Vec<FormCell> = vec![
        "Length.1".to_owned().into(),
        "20 mm".to_owned().into(),
        (-3.5).into(),
        "N/mm".to_owned().into(),
        (-0.7).into(),
        (-3.5).into(),
        "larger".to_owned().into(),
        String::new().into(),
    ];
    let values = FormValues::of(&ADJOINT)
        .number("result", 120.0)
        .table("parameters", vec![row]);
    let study = a.study_mut(id).unwrap();
    study.inputs = vec![Input::new(first, SOLVED)];
    let solved = Solution::new("0123456789abcdef".into(), 5310, 2874, Values::Form(values));
    study.solution = Some(solved);
    assert_eq!(a.links_hold(), Ok(()));
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    // It is computed from a study, not from the shape: none stands on it.
    let form = StudyKind::Form(Filled::usual(&ADJOINT));
    let second = a.add_study(form, mesh, None);
    a.study_mut(second).unwrap().inputs = vec![Input::new(id, SOLVED)];
    assert!(a.links_hold().is_err());
}

/// A flame that burns by the steps of a file, whose text the study holds.
#[test]
fn a_flame_keeps_its_reactions() {
    let mut a = Analysis::with_static_case();
    let mesh = a.studies[0].mesh;
    let by = Filled::usual(&FLAME).with("scheme", 1.0).unwrap();
    let id = a.add_study(StudyKind::Form(by), mesh, None);
    a.study_mut(id).unwrap().scheme = Some(HeldScheme {
        name: "small.dat".to_owned(),
        text: "ELEMENTS H END\n".to_owned(),
        heats: "THERMO\nEND\n".to_owned(),
    });
    let text = written(&a);
    let file = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), Some(&a));
    a.study_mut(id)
        .unwrap()
        .scheme
        .as_mut()
        .unwrap()
        .text
        .clear();
    assert!(Document::read(&written(&a)).is_err());
}
