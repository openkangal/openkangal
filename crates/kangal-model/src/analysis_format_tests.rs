// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `.kanalysis` file against its description, a sample, and the generated parts of the specification.

use super::*;
use crate::analysis::*;
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::params::{ParamId, ParamKind, ParamRef};
use crate::product::{Link, LinkKind};
use crate::sketch::ElementId;
use std::collections::BTreeMap;

pub(super) fn check(file: &Value) -> Vec<String> {
    let schema = schema();
    let mut errs = Vec::new();
    crate::test_support::schema_validator::validate(&schema, &schema, file, "", &mut errs);
    errs.extend(crate::test_support::described::undescribed(TYPES, file));
    errs
}

fn support(element: u32) -> Support {
    Support {
        component: Vec::new(),
        body: FeatureId(4),
        face: FaceName {
            feature: FeatureId(6),
            role: Role::Side,
            element: ElementId(element),
            piece: 0,
            instance: None,
            seen: None,
        },
        label: format!("Pad.1\\Side.{element}"),
        edge: None,
    }
}

/// Two static cases of one material and a frequency case that has none
/// yet, on one mesh.
fn example_cases() -> Document {
    let mut doc = Document::new_analysis("Bracket analysis".into());
    let mut a = Analysis::with_static_case();
    a.document = Some(Link {
        id: "11111111-1111-4111-8111-111111111111".into(),
        kind: LinkKind::Part,
        name: "Bracket".into(),
        part_number: None,
        path: Some("Bracket.kpart".into()),
        revision: None,
        extra: Default::default(),
    });
    let first = a.studies[0].id;
    let mesh = a.studies[0].mesh;
    let (id, name) = a.name_new("Local Size");
    let m = a.mesh_mut(mesh).unwrap();
    (m.body, m.size, m.sag) = (Some(FeatureId(4)), Some(8.0), Some(1.28));
    m.local_sizes.push(Item {
        id,
        name,
        supports: vec![support(3)],
        groups: Vec::new(),
        what: LocalSize::of(2.0),
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    a.set_material(first, crate::material::builtin("Steel"));
    let own = a.studies[0].material;
    let second = a.add_study(StudyKind::Static, mesh, own);
    let third = a.add_study(StudyKind::Frequency { modes: 2 }, mesh, None);
    for (study, what) in [
        (first, Restraint::Clamp),
        (second, Restraint::SurfaceSlider),
        (third, Restraint::Clamp),
    ] {
        let (id, name) = a.name_new(what.base());
        a.study_mut(study).unwrap().restraints.push(Item {
            id,
            name,
            supports: vec![support(1), support(2)],
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    for (study, what) in [
        (first, Load::Pressure(0.5)),
        (second, Load::DistributedForce([0.0, 100.0, -250.0])),
    ] {
        let (id, name) = a.name_new(what.base());
        a.study_mut(study).unwrap().loads.push(Item {
            id,
            name,
            supports: vec![support(4)],
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    a.study_mut(first).unwrap().solution = Some(Solution {
        stamp: "0f1e2d3c4b5a6978".into(),
        nodes: 5310,
        elements: 2874,
        bodies: Vec::new(),
        joints: Vec::new(),
        notes: Vec::new(),
        peaks: None,
        made_of: Vec::new(),
        rounds: Vec::new(),
        values: Values::Static(StaticValues {
            max_displacement: 0.1234,
            max_displacement_at: [60.0, 0.0, 8.0],
            max_von_mises: 45.5,
            max_von_mises_at: [8.0, 25.0, 14.0],
            energy: Some(0.0451),
            reaction: [0.0, 0.0, 1150.0],
            ..StaticValues::default()
        }),
    });
    a.study_mut(third).unwrap().solution = Some(Solution {
        stamp: "8796a5b4c3d2e1f0".into(),
        nodes: 5310,
        elements: 2874,
        bodies: Vec::new(),
        joints: Vec::new(),
        notes: Vec::new(),
        peaks: None,
        made_of: Vec::new(),
        rounds: vec![RoundValue {
            nodes: 5310,
            elements: 2874,
            error: Some(3.5),
            value: Some(812.5),
            change: Some(0.25),
        }],
        values: Values::Frequency(FrequencyValues {
            mass: 0.4112,
            modes: vec![
                ModeValue {
                    frequency: 812.5,
                    participation: [0.01, 0.0, 0.44],
                    turning: None,
                },
                ModeValue {
                    frequency: 1430.25,
                    participation: [0.0, 0.52, 0.0],
                    turning: None,
                },
            ],
        }),
    });
    doc.state.analysis = Some(a.into());
    doc
}

/// The edge between two sides, for a size.
fn edge_support() -> Support {
    let mut s = support(1);
    s.edge = Some(crate::naming::Meet {
        seen: None,
        faces: vec![support(1).face, support(2).face],
        ..Default::default()
    });
    s.label = "Pad.1\\Edge.1".into();
    s
}

/// [`example_cases`], the finer mesh settings, a refined static case with more
/// kinds of restraints and loads, and a combined case.
fn example_loads() -> Document {
    let mut doc = example_cases();
    let mut a = doc.analysis().unwrap().clone();
    let [first, second] = [a.studies[0].id, a.studies[1].id];
    let (mesh, own) = (a.studies[0].mesh, a.studies[0].material);
    let (id, name) = a.name_new("Local Size");
    let m = a.mesh_mut(mesh).unwrap();
    m.detail = MeshDetail {
        min_size: Some(0.5),
        per_circle: Some(16),
        growth: Some(1.3),
        across: Some(2),
        in_any_case: true,
        close_gaps: Some(0.2),
        ..MeshDetail::default()
    };
    m.local_sizes.push(Item {
        id,
        name,
        supports: vec![edge_support()],
        groups: Vec::new(),
        what: LocalSize {
            divisions: Some(Divisions {
                count: 12,
                ratio: 3.0,
                short: ShortAt::Start,
            }),
            ..LocalSize::of(4.0)
        },
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    let refined = a.add_study(StudyKind::Static, mesh, own);
    let mut held = Vec::new();
    for what in [
        Restraint::Directions {
            axes: SupportAxes::Face,
            values: [Some(0.0), None, Some(-0.5)],
        },
        Restraint::Elastic {
            across: 50.0,
            along: 10.0,
        },
        Restraint::Point(PointHold {
            at: Some([0.0, 0.0, 80.0]),
            axes: PointAxes::Face,
            motions: [
                Motion::Held,
                Motion::Free,
                Motion::Driven(0.5),
                Motion::Elastic(1200.0),
                Motion::Free,
                Motion::Free,
            ],
            stiff: true,
            within: Some(12.0),
        }),
        Restraint::AsInStudy,
    ] {
        let (id, name) = a.name_new(what.base());
        held.push(id);
        a.study_mut(refined).unwrap().restraints.push(Item {
            id,
            name,
            supports: vec![support(1)],
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    for what in [
        Load::NormalForce(1500.0),
        Load::Remote {
            force: [0.0, 0.0, -300.0],
            moment: [12.0, 0.0, 0.0],
            at: Some([100.0, 0.0, 40.0]),
            axes: PointAxes::Turned([0.0, 0.5, 0.0]),
            follows: true,
        },
        Load::Bearing([800.0, 0.0, 0.0]),
        Load::Liquid {
            density: 1000.0,
            level: 60.0,
            up: [0.0, 0.0, 1.0],
        },
        Load::Acceleration([0.0, 0.0, -9.80665]),
        Load::Rotation {
            speed: 3000.0,
            spin_up: 20.0,
            point: [0.0, 0.0, 0.0],
            direction: [0.0, 0.0, 1.0],
        },
        Load::Temperature(40.0),
    ] {
        let (id, name) = a.name_new(what.base());
        let supports = match what.faces() {
            FacesNeeded::Some => vec![support(4)],
            FacesNeeded::Axis | FacesNeeded::Bodies | FacesNeeded::None => Vec::new(),
        };
        a.study_mut(refined).unwrap().loads.push(Item {
            id,
            name,
            supports,
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    }
    let more = [SensorKind::Safety, SensorKind::Error].map(|k| a.new_sensor(k));
    let study = a.study_mut(refined).unwrap();
    study.sensors.extend(more);
    study.refine = Some(Refinement {
        settles: Some(1.0),
        by_stress: true,
        most_nodes: Some(500_000),
        coarser: Some(2.0),
        ..Refinement::USUAL
    });
    let pass = |elements, error, max_displacement, max_von_mises| PassValue {
        elements,
        error: Some(error),
        max_displacement,
        max_von_mises,
    };
    study.solution = Some(Solution {
        stamp: "1122334455667788".into(),
        nodes: 21044,
        elements: 12770,
        bodies: Vec::new(),
        joints: Vec::new(),
        notes: Vec::new(),
        peaks: None,
        made_of: Vec::new(),
        rounds: Vec::new(),
        values: Values::Static(StaticValues {
            max_displacement: 0.052,
            max_displacement_at: [60.0, 0.0, 8.0],
            max_von_mises: 71.25,
            max_von_mises_at: [8.0, 25.0, 14.0],
            energy: Some(0.75),
            reaction: [-800.0, 0.0, 1804.5],
            reactions: vec![ReactionValue {
                item: held[0],
                at: [4.0, 25.0, 40.0],
                force: [-800.0, 0.0, 1804.5],
                moment: [2.5, -30.0, 0.25],
            }],
            applied: Some([800.0, 0.0, -1804.5]),
            error: Some(4.5),
            passes: vec![pass(2874, 11.5, 0.05, 60.5), pass(12770, 4.5, 0.052, 71.25)],
            safety: None,
        }),
    });
    let sum = a.add_study(StudyKind::Combined, mesh, own);
    let study = a.study_mut(sum).unwrap();
    study.inputs = vec![
        Input {
            factor: 1.5,
            ..Input::new(first, SOLUTION)
        },
        Input {
            factor: -1.0,
            ..Input::new(second, SOLUTION)
        },
    ];
    study.solution = Some(Solution {
        stamp: "8877665544332211".into(),
        nodes: 5310,
        elements: 2874,
        bodies: Vec::new(),
        joints: Vec::new(),
        notes: Vec::new(),
        peaks: None,
        made_of: Vec::new(),
        rounds: Vec::new(),
        values: Values::Static(StaticValues {
            max_displacement: 0.2,
            max_displacement_at: [60.0, 0.0, 8.0],
            max_von_mises: 66.0,
            max_von_mises_at: [8.0, 25.0, 14.0],
            reaction: [0.0, -100.0, 1475.0],
            ..StaticValues::default()
        }),
    });
    doc.state.analysis = Some(a.into());
    doc
}

/// A support on a body of a component of the product.
fn placed(component: &[u64], element: u32) -> Support {
    Support {
        component: component.to_vec(),
        ..support(element)
    }
}

/// An analysis with every member the format has: [`example_loads`] on a
/// product of two flanges, a bolt and a bracket, with every behaviour and a
/// group.
pub fn example() -> Document {
    let mut doc = example_loads();
    let mut a = doc.analysis().unwrap().clone();
    a.temperature = Some(150.0);
    let link = a.document.as_mut().unwrap();
    link.kind = LinkKind::Product;
    (link.name, link.path) = ("Joint".into(), Some("Joint.kproduct".into()));
    let names = ["Flange.1", "Flange.2", "Pump.1\\Screw.1", "Bracket.1"];
    let paths: [&[u64]; 4] = [&[1], &[2], &[3, 1], &[4]];
    let bodies: Vec<ItemId> = (names.iter().zip(paths))
        .map(|(n, p)| a.add_body((*n).to_owned(), p.to_vec(), FeatureId(4)))
        .collect();
    let own = a.materials[0].id;
    let mesh = a.meshes[0].id;
    let b = a.body_mut(bodies[1]).unwrap();
    (b.material, b.mesh, b.size) = (Some(own), Some(mesh), Some(3.0));
    a.body_mut(bodies[3]).unwrap().on = false;
    let mut small = Simpler::none(paths[0].to_vec(), FeatureId(4));
    small.away = vec![
        vec![support(8).face, support(9).face],
        vec![support(7).face],
    ];
    small.below = Some(4.0);
    a.make_simpler(small);
    let mut plain = Simpler::none(paths[2].to_vec(), FeatureId(4));
    plain.stand_in = Some(StandIn::Cylinder);
    a.make_simpler(plain);
    let (group, name) = a.name_new("Face Group");
    a.groups.push(FaceGroup {
        id: group,
        name,
        picked: vec![placed(&[1], 1)],
        rule: FillRule::Asked,
        found: vec![placed(&[1], 2)],
        asks: Some(selection::Rule::Test(selection::Test::RadiusBetween {
            min: 0.0,
            max: 5.0,
            hole: Some(true),
        })),
        dropped: vec![placed(&[1], 3)],
        by_itself: true,
    });
    a.studies[0].loads[0].groups.push(group);
    let spring = SpringValues {
        stiffness: [100.0, 100.0, 5000.0],
        turning: [0.0, 0.0, 12.5],
    };
    let bolt = BoltValues {
        preload: Some(25000.0),
        diameter: Some(9.0),
        head: Some(16.0),
        tightened: Tightened::Yield,
        engaged: Some(12.0),
        breaks: Some(BreakValues {
            pull: 6000.0,
            across: 9000.0,
            bending: 4.0,
            twisting: 5.0,
            energy: 2.0,
        }),
    };
    let glue = GlueValues {
        toughness: Some([0.3, 1.0]),
        mix: Some(1.75),
        friction: 0.1,
        ..Default::default()
    };
    let mut hinge = MotionValues {
        axis: Some([0.0, 0.0, 1.0]),
        ..Default::default()
    };
    hinge.motions[3] = Motion::Driven(0.1);
    hinge.motions[0] = Motion::Elastic(2000.0);
    let strut = StrutValues {
        stiffness: 40.0,
        tension: 100.0,
        damping: 0.2,
    };
    let weld = |form| WeldValues {
        form: WeldForm::of_index(form),
        repeats: Some(2.0e6),
        ..Default::default()
    };
    let butt = WeldValues {
        form: WeldForm::Butt { throat: Some(6.0) },
        ..Default::default()
    };
    let spots = WeldValues {
        form: WeldForm::Spots {
            diameter: Some(5.0),
            pitch: 25.0,
            inset: 8.0,
        },
        ..Default::default()
    };
    let behaviours = [
        (Behaviour::Bonded, Start::Closed, Origin::Found),
        (Behaviour::Sliding, Start::Closed, Origin::Found),
        (Behaviour::Touching, Start::AsDrawn, Origin::Changed),
        (Behaviour::Friction(0.2), Start::Gap(-0.02), Origin::Changed),
        (Behaviour::Rough, Start::Closed, Origin::User),
        (Behaviour::Bolt(bolt), Start::Closed, Origin::Changed),
        (Behaviour::Spring(spring), Start::Closed, Origin::User),
        (Behaviour::Weld(weld(0)), Start::Closed, Origin::User),
        (Behaviour::Weld(butt), Start::Closed, Origin::User),
        (Behaviour::Weld(spots), Start::Closed, Origin::User),
        (Behaviour::Glued(glue), Start::Closed, Origin::User),
        (Behaviour::Joint(hinge), Start::Closed, Origin::User),
        (Behaviour::Strut(strut), Start::Closed, Origin::User),
    ];
    for (i, (behaviour, start, origin)) in behaviours.into_iter().enumerate() {
        let (id, name) = a.name_new("Connection");
        let alike = (i < 2).then_some(id - i as u64);
        let to_ground = matches!(behaviour, Behaviour::Spring(_));
        a.connections.push(Connection {
            id,
            name,
            first: Side {
                faces: vec![placed(&[1], 3)],
                groups: if i == 4 { vec![group] } else { Vec::new() },
            },
            second: Side {
                faces: if to_ground {
                    Vec::new()
                } else {
                    vec![placed(&[2], 3)]
                },
                groups: Vec::new(),
            },
            behaviour,
            line: if i == 7 {
                vec![placed(&[2], 3)]
            } else {
                Vec::new()
            },
            same_size: (i == 0).then_some(true),
            same_mesh: i == 1,
            heat: HeatPass::Perfect,
            contact_resistance: None,
            most_friction: None,
            wear: None,
            enters: None,
            start,
            reach: (i == 3).then_some(0.05),
            on: i != 1,
            origin,
            reason: match origin {
                Origin::User => String::new(),
                _ => "Flat faces lie on each other.".into(),
            },
            measured: (i < 4).then_some(Measured {
                area: 5026.5,
                gap: [0.0, 0.01],
            }),
            bolt: (i == 5).then(|| FoundBolt {
                origin: [0.0, 0.0, 6.0],
                axis: [0.0, 0.0, 1.0],
                diameter: 10.0,
                clamped_length: 24.0,
                bearing: Some([8.0, 9.1]),
                fasteners: vec![BodyPlace {
                    component: vec![3, 1],
                    body: FeatureId(4),
                }],
            }),
            alike,
        });
    }
    let mut bolted = a.connections.iter();
    let last = bolted.position(|c| matches!(c.behaviour, Behaviour::Bolt(_)));
    let last = last.unwrap();
    let joint = JointValue {
        connection: a.connections[last].id,
        at: [40.0, 0.0, 12.0],
        force: [0.0, 0.0, 25400.0],
        moment: [1.5, 0.0, 0.0],
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        tension: Some(25400.0),
        state: JointCondition::Holding,
        detail: None,
        demands: vec![Demand {
            what: "Stress under the loads".into(),
            acting: 510.0,
            allowed: 640.0,
            of: DemandOf::Stress,
        }],
        remarks: vec!["Tightened with a torque wrench.".into()],
    };
    let detail = |at: usize, detail| JointValue {
        connection: a.connections[at].id,
        tension: None,
        detail: Some(detail),
        demands: Vec::new(),
        remarks: Vec::new(),
        ..joint.clone()
    };
    let piece = WeldPieceValue {
        at: [0.0, 5.0, 0.0],
        length: 10.0,
        force: [120.0, 0.0, 4.0],
        bending: 15.0,
        used: Some(0.4),
    };
    let more = [
        detail(
            7,
            JointDetail::Weld {
                pieces: vec![piece],
                averaged_over: Some(12.0),
            },
        ),
        detail(
            10,
            JointDetail::Glue {
                holds: 900.0,
                gone: 100.0,
                used: 0.9,
            },
        ),
        detail(
            11,
            JointDetail::Motion {
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                motion: [0.0, 0.0, 0.0, 0.1, 0.0, 0.0],
                force: [5.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            },
        ),
    ];
    let solution = a.studies[0].solution.as_mut().unwrap();
    solution.bodies = vec![SolvedBody {
        body: bodies[0],
        nodes: [0, 5310],
        skin: [0, 2600],
    }];
    solution.joints = std::iter::once(joint).chain(more).collect();
    solution.notes = vec!["The bolt was computed as a beam.".into()];
    a.disconnect(Shared::Material, a.studies[2].id).unwrap();
    let rows = [Base::Geometry, Base::Material(Some(own)), Base::Mesh(mesh)];
    let card = a.place_source(&rows, [-320.0, 0.0]).unwrap();
    a.lead_from(card, rows[1], a.studies[0].id);
    doc.state.analysis = Some(a.into());
    doc
}

/// A parameter study of the case `first`, with its basic members only.
fn example_parameter_study(id: ItemId, first: ItemId) -> ParameterStudy {
    let varied = |parameter, kind, values| Varied {
        document: "11111111-1111-4111-8111-111111111111".into(),
        parameter,
        name: "Pad.1 Length".into(),
        kind,
        values,
    };
    let range = VariedValues::Range {
        from: 6.0,
        to: 10.0,
        count: 2,
    };
    let row = |value, outcome| DesignRow {
        values: vec![value, 3.0],
        outcome,
        finer: None,
        mesh_kept: None,
        meshed_anew: None,
    };
    ParameterStudy {
        id,
        name: "Parameter Study.1".into(),
        varied: vec![
            varied(
                ParamRef::feature(FeatureId(6), "FirstLimit\\Length"),
                ParamKind::Length,
                range,
            ),
            varied(
                ParamRef::User(ParamId(1)),
                ParamKind::Integer,
                VariedValues::List(vec![3.0]),
            ),
        ],
        designs: Designs::Together,
        cases: vec![first],
        goal: Some(Goal {
            result: DesignResult::Safety,
            limit: 1.5,
            side: None,
        }),
        outcome: Some(DesignTable {
            stamps: vec!["0f1e2d3c4b5a6978".into()],
            cases: vec![first],
            sizes: Vec::new(),
            follow: None,
            rows: vec![
                row(6.0, DesignOutcome::Failed("Pad.1: no solid".into())),
                row(
                    10.0,
                    DesignOutcome::Solved {
                        mass: Some(0.41),
                        cases: vec![CaseNumbers {
                            von_mises: Some(45.5),
                            displacement: Some(0.12),
                            safety: Some(5.2),
                            frequency: Some(310.0),
                            load_factor: Some(3.5),
                        }],
                        numbers: Vec::new(),
                    },
                ),
            ],
        }),
        ..ParameterStudy::default()
    }
}

/// [`example_parameter_study`] with its optional members: materials, formulas,
/// limits, an order and every number of each design.
fn example_of_any_number(id: ItemId, first: ItemId) -> ParameterStudy {
    let varied = |parameter, kind, values| Varied {
        document: "11111111-1111-4111-8111-111111111111".into(),
        parameter,
        name: "Pad.1 Length".into(),
        kind,
        values,
    };
    let range = VariedValues::Range {
        from: 6.0,
        to: 10.0,
        count: 2,
    };
    let solved = |stress| DesignOutcome::Solved {
        mass: Some(0.41),
        cases: vec![CaseNumbers {
            von_mises: Some(stress),
            displacement: Some(0.12),
            safety: Some(5.2),
            frequency: Some(310.0),
            load_factor: Some(3.5),
        }],
        numbers: vec![StudyNumbers {
            study: first,
            numbers: BTreeMap::from([
                ("max_von_mises".to_owned(), vec![stress]),
                ("reaction".to_owned(), vec![0.0, 0.0, 100.0]),
            ]),
        }],
    };
    let row = |value, outcome, finer: Option<DesignOutcome>| DesignRow {
        values: vec![value, 3.0, 0.0, 4.0],
        outcome,
        mesh_kept: finer.is_some().then_some(0.9),
        meshed_anew: finer.is_none().then(|| "an element would turn over".into()),
        finer: finer.map(Box::new),
    };
    let length = || Reads::Input {
        document: "11111111-1111-4111-8111-111111111111".into(),
        parameter: ParamRef::feature(FeatureId(6), "FirstLimit\\Length"),
    };
    let reaction = DesignResult::Number(StudyNumber {
        study: first,
        id: "reaction".into(),
        place: 2,
    });
    ParameterStudy {
        id,
        name: "Parameter Study.1".into(),
        varied: vec![
            varied(
                ParamRef::feature(FeatureId(6), "FirstLimit\\Length"),
                ParamKind::Length,
                range,
            ),
            varied(
                ParamRef::User(ParamId(1)),
                ParamKind::Integer,
                VariedValues::List(vec![3.0]),
            ),
            Varied {
                document: String::new(),
                parameter: ParamRef::feature(FeatureId(first), MATERIAL),
                name: "Static.1\\material".into(),
                kind: ParamKind::Integer,
                values: VariedValues::Materials(vec![crate::material::builtin("Steel").unwrap()]),
            },
            varied(
                ParamRef::User(ParamId(2)),
                ParamKind::Length,
                VariedValues::Formula(Formula {
                    text: "{u:0} / 2".into(),
                    reads: vec![length()],
                }),
            ),
        ],
        designs: Designs::Together,
        plan: Some(DesignPlan {
            kind: PlanKind::Even,
            runs: 12,
            seed: 3,
            middle: true,
        }),
        follow: Some(0.5),
        cases: vec![first],
        goal: Some(Goal {
            result: DesignResult::Safety,
            limit: 1.5,
            side: None,
        }),
        limits: vec![Goal {
            result: reaction,
            limit: 90.0,
            side: Some(LimitSide::AtLeast),
        }],
        order: vec![Wish {
            result: DesignResult::Formula(1),
            largest: true,
            weight: 2.0,
        }],
        formulas: vec![ResultFormula {
            id: 1,
            name: "Stress for each kg".into(),
            formula: Formula {
                text: "{u:0} / {u:1}".into(),
                reads: vec![
                    Reads::Result(DesignResult::VonMises),
                    Reads::Result(DesignResult::Mass),
                ],
            },
        }],
        scatter: vec![InputScatter {
            document: "11111111-1111-4111-8111-111111111111".into(),
            parameter: ParamRef::feature(FeatureId(6), "FirstLimit\\Length"),
            kind: ScatterKind::Normal,
            wide: 0.05,
        }],
        relations: vec![Relation {
            less: Formula {
                text: "{u:0}".into(),
                reads: vec![length()],
            },
            more: Formula {
                text: "20 mm".into(),
                reads: Vec::new(),
            },
        }],
        measured: Some(Measurement {
            columns: vec![length(), Reads::Result(DesignResult::Displacement)],
            rows: vec![MeasuredRow {
                values: vec![Some(8.0), None],
                weight: 1.0,
            }],
        }),
        outcome: Some(DesignTable {
            stamps: vec!["0f1e2d3c4b5a6978".into()],
            cases: vec![first],
            sizes: vec![DesignSize { of: 1, size: 5.0 }],
            follow: Some(0.5),
            rows: vec![
                row(6.0, DesignOutcome::Failed("Pad.1: no solid".into()), None),
                row(10.0, solved(45.5), Some(solved(46.0))),
            ],
        }),
    }
}

/// [`example`] with kept results of every kind and a report of its own.
fn example_with_kept() -> Document {
    let mut doc = example();
    let a = doc.analysis_mut().unwrap();
    let (first, second) = (a.studies[0].id, a.studies[1].id);
    let more = a.new_id();
    a.parameter_studies.push(example_of_any_number(more, first));
    let full = Picture {
        shown: Shown::Stress(3),
        own: Some(OwnValue {
            text: "S.xx / 2 MPa".into(),
            name: "Mine".into(),
            unit: "1/s".into(),
        }),
        step: 1,
        axes: Some(support(2)),
        system: Some(SystemAxes {
            system: Some(FeatureId(9)),
            about: Some(2),
        }),
        amplify: Some(20.0),
        still: true,
        colours: Colours {
            range: Some([-5.0, 40.0]),
            bands: Some(12),
            log: true,
        },
        each_element: true,
        faces: vec![support(3)],
        bodies: vec![0],
        extremes: true,
        peaks: 5,
        flow_lines: 24,
        dye: true,
        grains: true,
        cut: Some(CutAt {
            axis: 1,
            at: 12.5,
            far: true,
            normal: Some([1.0, 0.0, 2.0]),
        }),
        beyond: Some(Beyond {
            value: 10.0,
            above: true,
        }),
        arrows: Some(Arrows::Principal),
        outline: true,
        target: Some(2.0),
        against: Some(Against {
            study: second,
            step: 0,
            how: AgainstHow::Difference,
        }),
    };
    let points = PointValues {
        shown: Shown::Along(2),
        step: 0,
        at: vec![[1.0, 2.0, 3.0]],
        system: None,
    };
    let path = |course| PathValues {
        shown: Shown::VonMises,
        step: 0,
        course,
        count: 50,
        split: true,
        system: Some(SystemAxes {
            system: None,
            about: Some(0),
        }),
        cuts: None,
    };
    let through = Course::Points(vec![[0.0; 3], [0.0, 0.0, 8.0]]);
    let cuts = PathValues {
        count: 1,
        split: false,
        cuts: Some(Cuts {
            bodies: a.bodies.iter().map(|b| b.id).take(1).collect(),
            piece: true,
            part_axes: true,
            about: Some([1.0, 2.0, 3.0]),
        }),
        ..path(through.clone())
    };
    for what in [
        KeptResult::Picture(Picture::default()),
        KeptResult::Picture(full),
        KeptResult::Points(points),
        KeptResult::Path(path(through)),
        KeptResult::Path(cuts),
        KeptResult::Path(path(Course::Edge(edge_support()))),
        KeptResult::Path(path(Course::Sketch(FeatureId(5)))),
        KeptResult::Limits(WallLimits {
            rules: "{}".into(),
            case: "design".into(),
            lines: vec![WallLine {
                ends: [[0.0; 3], [0.0, 0.0, 8.0]],
                at_change: true,
            }],
            loads: vec![WallLoad {
                study: second,
                group: "own".into(),
                secondary: true,
            }],
            system: Some(SystemAxes {
                system: None,
                about: Some(0),
            }),
            never_empty: true,
        }),
    ] {
        a.keep(first, what).unwrap();
    }
    a.parameter_studies = vec![example_parameter_study(a.new_id(), first)];
    let (id, name) = a.name_new(HandCheck::BASE);
    a.hand_checks = vec![HandCheck {
        id,
        name,
        study: first,
        formula: "beam".into(),
        typed: [("length".to_owned(), 60.0), ("supports".to_owned(), 1.0)].into(),
        at: Some([1.0, 2.0, 3.0]),
    }];
    a.mesh_limits = vec![OwnLimit {
        measure: "size_jump".into(),
        doubtful: Some(5.0),
        bad: Some(20.0),
    }];
    a.report = Some(ReportSetup {
        title: "Bracket under load".into(),
        author: "A. Person".into(),
        notes: "First design.".into(),
        target: 2.0,
        sections: vec![
            (ReportSection::Pictures, true),
            (ReportSection::Mesh, false),
        ],
        by_itself: true,
    });
    let all: Vec<ItemId> = a.studies.iter().map(|s| s.id).collect();
    let mut template = a.template_of("Bracket check", &all);
    template.comment = "Strength of a bracket.".into();
    template.asked = template.offered();
    a.templates.push(template);
    doc
}

#[test]
fn kept_results_fit_the_schema_and_read_back() {
    let doc = example_with_kept();
    let text = doc.to_json_at(None);
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), doc.analysis());
}

#[test]
fn a_kept_result_that_cannot_be_shown_is_refused() {
    let bad = |change: &dyn Fn(&mut Analysis)| {
        let mut doc = example_with_kept();
        change(doc.analysis_mut().unwrap());
        Document::read(&doc.to_json_at(None)).is_err()
    };
    let picture = |a: &mut Analysis, change: &dyn Fn(&mut Picture)| {
        let kept = &mut a.studies[0].kept[1].what;
        if let KeptResult::Picture(p) = kept {
            change(p);
        }
    };
    assert!(!bad(&|_| {}));
    assert!(bad(&|a| picture(a, &|p| p.colours.range = Some([4.0, 4.0]))));
    assert!(bad(&|a| picture(a, &|p| p.colours.bands = Some(1))));
    assert!(bad(&|a| picture(a, &|p| p.cut.as_mut().unwrap().axis = 3)));
    assert!(bad(&|a| picture(a, &|p| p
        .against
        .as_mut()
        .unwrap()
        .study = 999)));
    assert!(bad(&|a| a.report.as_mut().unwrap().target = 0.0));
}

#[test]
fn a_study_that_goes_takes_the_pictures_held_against_it_along() {
    let mut doc = example_with_kept();
    let a = doc.analysis_mut().unwrap();
    // The combined case that uses it goes too.
    let gone: Vec<ItemId> = a.studies[1..].iter().map(|s| s.id).rev().collect();
    assert!(a.remove(&gone));
    let left: Vec<&str> = a.studies[0].kept.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(
        left,
        [
            "Picture.1",
            "Points.1",
            "Path.1",
            "Path.2",
            "Path.3",
            "Path.4",
            "Limits.1"
        ]
    );
    // It takes the loads of several studies: only what it took of theirs goes.
    let KeptResult::Limits(own) = &a.studies[0].kept[6].what else {
        panic!("{:?}", a.studies[0].kept[6]);
    };
    assert!(own.loads.is_empty());
}

#[test]
fn a_report_holds_every_section_once_in_the_chosen_order() {
    let mut setup = ReportSetup::default();
    let all = setup.all_sections();
    assert!(all.iter().map(|s| s.0).eq(ReportSection::ALL));
    setup.sections = vec![
        (ReportSection::Pictures, true),
        (ReportSection::Mesh, false),
    ];
    let own = setup.all_sections();
    assert_eq!(own.len(), ReportSection::ALL.len());
    let at = |s| own.iter().position(|o| o.0 == s).unwrap();
    assert!(at(ReportSection::Pictures) < at(ReportSection::Mesh));
    assert_eq!(at(ReportSection::Summary), 0);
    assert!(!own[at(ReportSection::Mesh)].1);
}

#[test]
fn what_the_program_writes_fits_the_schema_and_reads_back() {
    let doc = example();
    let text = doc.to_json_at(Some("2026-12-23T18:00:00Z"));
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), doc.analysis());
    assert_eq!(back.meta.id, doc.meta.id);
    // A new analysis too.
    let new = Document::new_analysis("Analysis1".into()).to_json_at(None);
    assert_eq!(
        check(&serde_json::from_str(&new).unwrap()),
        Vec::<String>::new()
    );
}

/// The sample: the example with a study that has a table over time.
#[test]
fn the_sample_opens() {
    let text = include_str!("../../kangal-core/tests/samples/analysis.kanalysis");
    let file: Value = serde_json::from_str(text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let doc = Document::read(text).unwrap();
    let study = doc.analysis().unwrap().studies.last().unwrap();
    assert_eq!(study.kind.base(), "Creep Life");
    assert_eq!(study.courses["loads"].len(), 3);
    assert!(!study.lacks_curve());
    let again = Document::read(&doc.to_json_at(None)).unwrap();
    assert_eq!(again.analysis(), doc.analysis());
}

#[test]
fn a_file_with_links_to_nothing_or_a_body_twice_is_refused() {
    let refused = |change: &dyn Fn(&mut Analysis)| {
        let mut doc = example();
        let mut a = doc.analysis().unwrap().clone();
        change(&mut a);
        doc.state.analysis = Some(a.into());
        Document::read(&doc.to_json_at(None)).is_err()
    };
    assert!(!refused(&|_| ()));
    assert!(refused(&|a| a.bodies[0].material = Some(9999)));
    assert!(refused(&|a| a.bodies[0].mesh = Some(9999)));
    assert!(refused(&|a| a.bodies[0].size = Some(-1.0)));
    assert!(refused(&|a| a.bodies[1].component = vec![1]));
    assert!(refused(&|a| a.connections[0].first.groups = vec![9999]));
    assert!(refused(
        &|a| a.connections[0].behaviour = Behaviour::Friction(-0.1)
    ));
    assert!(refused(&|a| a.studies[0].loads[0].groups = vec![9999]));
    assert!(refused(&|a| a.groups[0].id = a.bodies[0].id));
    // A part has no components.
    assert!(refused(
        &|a| a.document.as_mut().unwrap().kind = LinkKind::Part
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_analysis_specification_and_schema_are_up_to_date() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format");
    let read = |path: &std::path::Path| {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.replace("\r\n", "\n")
    };
    let path = folder.join("kanalysis.md");
    let stored = read(&path);
    let wanted = crate::format::splice_reference_with(&stored, &reference_markdown())
        .expect("docs/format/kanalysis.md has the generated-reference markers");
    let schema_path = folder.join("kanalysis.schema.json");
    if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
        std::fs::write(&path, &wanted).expect("the specification can be written");
        std::fs::write(&schema_path, schema_text()).expect("the schema can be written");
        return;
    }
    let again = "run UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file";
    assert!(stored == wanted, "docs/format/kanalysis.md: {again}");
    let schema_stored = read(&schema_path);
    assert!(
        schema_stored == schema_text(),
        "docs/format/kanalysis.schema.json: {again}"
    );
    assert_eq!(SPEC_MD.replace("\r\n", "\n"), stored);
    assert_eq!(SCHEMA_JSON.replace("\r\n", "\n"), schema_stored);
}

/// A box written before boxes could be turned is read as a straight one, and
/// written as it was.
#[test]
fn a_straight_box_is_written_as_before() {
    let old = r#"{"Box":{"center":[0.0,0.0,0.0],"sides":[1.0,2.0,3.0]}}"#;
    let read: Region = serde_json::from_str(old).unwrap();
    assert!(matches!(read, Region::Box { turned, .. } if turned == [0.0; 3]));
    assert_eq!(serde_json::to_string(&read).unwrap(), old);
}

/// A size region, thin layers and the fineness (optional members) fit the
/// schema and come back as they were; what makes no sense is refused.
#[test]
fn finer_mesh_controls_fit_the_schema_and_read_back() {
    let mut doc = example();
    let mut a = doc.analysis().unwrap().clone();
    let whats = [
        LocalSize {
            region: Some(Region::Ball {
                center: [8.0, 25.0, 8.0],
                radius: 6.0,
            }),
            ..LocalSize::of(1.5)
        },
        LocalSize {
            region: Some(Region::Box {
                center: [0.0; 3],
                sides: [10.0, 20.0, 5.0],
                turned: [0.0; 3],
            }),
            ..LocalSize::of(1.5)
        },
        LocalSize {
            region: Some(Region::Box {
                center: [0.0; 3],
                sides: [10.0, 20.0, 5.0],
                turned: [0.0, 0.0, 0.5],
            }),
            ..LocalSize::of(1.5)
        },
        LocalSize {
            region: Some(Region::Body {
                body: FeatureId(4),
                beyond: 2.0,
            }),
            ..LocalSize::of(1.5)
        },
        LocalSize {
            region: Some(Region::Cylinder {
                ends: [[0.0; 3], [0.0, 0.0, 9.0]],
                radius: 6.0,
            }),
            ..LocalSize::of(1.5)
        },
        LocalSize {
            layers: Some(Layers {
                first: 0.4,
                growth: 1.3,
                count: 4,
            }),
            ..LocalSize::of(3.0)
        },
        LocalSize {
            swept: Some(SweptLayers {
                count: Some(6),
                ratio: 2.0,
                short: ShortAt::Start,
            }),
            ..LocalSize::of(3.0)
        },
        LocalSize {
            swept: Some(SweptLayers::default()),
            ..LocalSize::of(3.0)
        },
        LocalSize {
            rings: Some(HoleRings {
                around: 32,
                width: Some(4.0),
                count: Some(3),
            }),
            ..LocalSize::of(3.0)
        },
        LocalSize {
            rings: Some(HoleRings::default()),
            ..LocalSize::of(3.0)
        },
    ];
    let store = |a: &mut Analysis, what: LocalSize| {
        let (id, name) = a.name_new(what.base());
        let supports = match what.region {
            Some(_) => Vec::new(),
            None => vec![support(1)],
        };
        a.meshes[0].local_sizes.push(Item {
            id,
            name,
            supports,
            groups: Vec::new(),
            what,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
    };
    a.meshes[0].detail.fineness = Fineness::Fine;
    a.meshes[0].detail.filling = Filling::SweptWherePossible;
    whats.into_iter().for_each(|w| store(&mut a, w));
    doc.state.analysis = Some(a.clone().into());
    let text = doc.to_json_at(None);
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(check(&file), Vec::<String>::new());
    let back = Document::read(&text).unwrap();
    assert_eq!(back.analysis(), doc.analysis());

    // Layers without a height, and a cylinder without a length.
    let flat = Region::Cylinder {
        ends: [[1.0; 3]; 2],
        radius: 2.0,
    };
    let no_height = Layers {
        first: 0.0,
        growth: 1.3,
        count: 4,
    };
    let wrong = [
        LocalSize {
            region: Some(flat),
            ..LocalSize::of(1.0)
        },
        LocalSize {
            layers: Some(no_height),
            ..LocalSize::of(1.0)
        },
        LocalSize {
            swept: Some(SweptLayers {
                count: Some(0),
                ..SweptLayers::default()
            }),
            ..LocalSize::of(1.0)
        },
        LocalSize {
            rings: Some(HoleRings {
                around: 7,
                ..HoleRings::default()
            }),
            ..LocalSize::of(1.0)
        },
    ];
    for what in wrong {
        let mut b = a.clone();
        store(&mut b, what);
        doc.state.analysis = Some(b.into());
        assert!(Document::read(&doc.to_json_at(None)).is_err(), "{what:?}");
    }
}
