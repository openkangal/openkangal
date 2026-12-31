// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pads, shafts and dress-up features of the all-features document.

use super::Made;
use crate::doc::{
    Chamfer, ChamferMode, ChamferObject, Document, Extrusion, FeatureId, FeatureKind, Limit,
    LimitType, Propagation, Reference, Revolution,
};
use crate::naming::{FaceName, Meet, Role, Seen, SeenKind, SubName};
use crate::sketch::{ElementId, Support};

/// `first` and a pick of every kind that says what it was .
fn described(face: FaceName, first: ChamferObject) -> Vec<ChamferObject> {
    use SeenKind::{Circle, Cone, Corner, Curve, Cylinder, Free, Line, Plane, Sphere, Torus};
    let seen = |kind| Seen {
        kind,
        at: [1.0, 2.0, 3.0],
        dir: [0.0, 0.0, 1.0],
        radius: -4.0,
        size: 20.0,
        of: 3,
        alike: 2,
        made: 4,
    };
    let kinds = [
        Plane, Cylinder, Cone, Sphere, Torus, Free, Line, Circle, Curve, Corner,
    ];
    let faces = kinds.map(|kind| {
        ChamferObject::Face(FaceName {
            seen: Some(seen(kind)),
            ..face
        })
    });
    let edge = Meet {
        seen: Some(seen(Line)),
        ..Meet::nth(vec![face, face], 2)
    };
    let mut out = vec![first, ChamferObject::Edge(edge)];
    out.extend(faces);
    out.extend(crate::doc::Between::new(face.feature, FeatureId(1)).map(ChamferObject::Between));
    out.push(ChamferObject::All);
    out.push(ChamferObject::Except(Meet::new(vec![face, face])));
    out
}

/// Pads, shafts and the dress-up features on the sketch.
pub(super) fn solids(
    doc: &mut Document,
    xy: FeatureId,
    line: ElementId,
    sketch_id: FeatureId,
) -> Made {
    // A pad with every limit type, a pocket, and a sketch on a face.
    let target_plane = Some(Support::Plane(FeatureId(2)));
    let face = FaceName {
        feature: FeatureId(0),
        role: Role::Side,
        element: ElementId(1),
        piece: 2,
        instance: None,
        seen: None,
    };
    let mut pad = Extrusion::new(sketch_id, 5.0);
    pad.first = Limit {
        kind: LimitType::UpToPlane,
        length: 0.0,
        target: target_plane,
        offset: 1.0,
    };
    pad.second = Limit {
        kind: LimitType::UpToNext,
        length: 0.0,
        target: None,
        offset: 0.0,
    };
    pad.reversed = true;
    let pad_id = doc.add("Pad", FeatureKind::Pad(pad));
    let mut pocket = Extrusion::new(sketch_id, 2.0);
    pocket.first = Limit {
        kind: LimitType::UpToSurface,
        length: 0.0,
        target: Some(Support::Face(FaceName {
            feature: pad_id,
            ..face
        })),
        offset: 0.0,
    };
    pocket.second = Limit {
        kind: LimitType::UpToLast,
        length: -1.0,
        target: None,
        offset: 0.0,
    };
    pocket.mirrored = true;
    doc.add("Pocket", FeatureKind::Pocket(pocket));
    let mut along = Extrusion::new(sketch_id, 3.0);
    along.direction = Some(Reference::Plane(xy));
    along.reverse_side = true;
    doc.add("Pad", FeatureKind::Pad(along));
    // A Multi-Pad: one region with lengths of its own.
    let mut multi = Extrusion::new(sketch_id, 4.0);
    multi.domains = vec![crate::doc::Domain {
        region: ElementId(1),
        first: 6.0,
        second: 1.0,
    }];
    doc.add("Multi-Pad", FeatureKind::Pad(multi));
    doc.add(
        "Shaft",
        FeatureKind::Shaft(Revolution {
            sketch: sketch_id,
            axis: line,
            first: 1.0,
            second: 0.5,
            reversed: true,
            axis_line: None,
            axis_frame: None,
            axis_ref: None,
            thin: None,
            profile: None,
            first_stop: None,
            second_stop: None,
            reverse_side: false,
        }),
    );
    let mut groove = Revolution::new(sketch_id, line);
    groove.reverse_side = true;
    doc.add("Groove", FeatureKind::Groove(groove));
    // Chamfers: an edge and a face, both modes and propagations, and
    // the chamfer face roles.
    let on = |role: Role, element: u32| FaceName {
        feature: pad_id,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    };
    let mut first = Chamfer::new(vec![
        ChamferObject::Edge(vec![on(Role::Side, 1), on(Role::EndCap, 1)].into()),
        ChamferObject::Face(on(Role::StartCap, 1)),
    ]);
    first.reversed = true;
    let first_id = doc.add("Chamfer", FeatureKind::Chamfer(first));
    let mut second = Chamfer::new(vec![ChamferObject::Edge(
        vec![
            FaceName {
                feature: first_id,
                role: Role::Chamfer,
                element: ElementId(1),
                piece: 0,
                instance: None,
                seen: None,
            },
            FaceName {
                feature: first_id,
                role: Role::Corner,
                element: ElementId(0),
                piece: 1,
                instance: None,
                seen: None,
            },
        ]
        .into(),
    )]);
    second.mode = ChamferMode::TwoLengths;
    second.length2 = 2.5;
    second.propagation = Propagation::Minimal;
    // An edge reversed on its own.
    second.flipped = second.objects.clone();
    // Limits.
    second.hold = Some(crate::doc::ChamferHold::Angle);
    second.limits = vec![crate::doc::FilletLimit {
        element: crate::doc::Reference::Plane(xy),
        at: None,
        other_side: true,
    }];
    let mut chord = second.clone();
    chord.hold = Some(crate::doc::ChamferHold::OtherLength);
    doc.add("Chamfer", FeatureKind::Chamfer(second));
    for mode in [ChamferMode::ChordAngle, ChamferMode::HeightAngle] {
        chord.mode = mode;
        doc.add("Chamfer", FeatureKind::Chamfer(chord.clone()));
    }
    // Edge fillets: an edge and a face, and the fillet face roles.
    let fillet_id = doc.add(
        "EdgeFillet",
        FeatureKind::EdgeFillet(crate::doc::EdgeFillet {
            objects: vec![
                // One of two edges between the same faces.
                ChamferObject::Edge(Meet::nth(vec![on(Role::Side, 2), on(Role::EndCap, 1)], 2)),
                // An edge with the faces at its ends.
                ChamferObject::Edge(
                    Meet::new(vec![on(Role::Side, 1), on(Role::EndCap, 1)])
                        .with_ends(vec![vec![on(Role::Side, 2)], vec![on(Role::Side, 4)]]),
                ),
                ChamferObject::Face(on(Role::Side, 3)),
            ],
            radius: 1.5,
            // Minimal propagation.
            propagation: Propagation::Minimal,
            variable: None,
            // A conic section between contacts of one width.
            options: crate::doc::FilletOptions {
                section: crate::doc::FilletSection::Conic,
                conic: 0.7,
                size: crate::doc::FilletSize::Width,
                width: 2.5,
                keep: vec![Meet::new(vec![on(Role::Side, 4), on(Role::EndCap, 1)])],
                limits: vec![
                    crate::doc::FilletLimit {
                        element: crate::doc::Reference::Sub(crate::naming::SubName::Face(on(
                            Role::Side,
                            2,
                        ))),
                        at: None,
                        other_side: true,
                    },
                    crate::doc::FilletLimit {
                        element: crate::doc::Reference::Sub(crate::naming::SubName::Edge(
                            Meet::new(vec![on(Role::Side, 1), on(Role::EndCap, 1)]),
                        )),
                        at: Some(glam::DVec3::new(10.0, 0.0, 10.0)),
                        other_side: false,
                    },
                ],
                ..Default::default()
            },
        }),
    );
    doc.add(
        "EdgeFillet",
        FeatureKind::EdgeFillet(crate::doc::EdgeFillet::new(described(
            on(Role::Side, 1),
            ChamferObject::Edge(
                vec![
                    FaceName {
                        feature: fillet_id,
                        role: Role::Fillet,
                        element: ElementId(1),
                        piece: 0,
                        instance: None,
                        seen: None,
                    },
                    FaceName {
                        feature: fillet_id,
                        role: Role::FilletCorner,
                        element: ElementId(0),
                        piece: 2,
                        instance: None,
                        seen: None,
                    },
                ]
                .into(),
            ),
        ))),
    );
    // A curvature continuous section, and a width alone.
    let edge = |a, b| ChamferObject::Edge(Meet::new(vec![on(Role::Side, a), on(Role::Side, b)]));
    for (at, options) in [
        (
            edge(2, 3),
            crate::doc::FilletOptions {
                section: crate::doc::FilletSection::Curvature,
                tension: 0.6,
                hollow: 2.0,
                ridge: true,
                corners: crate::doc::FilletCorners {
                    kind: crate::doc::CornerKind::Tangent,
                    ..Default::default()
                },
                ..Default::default()
            },
        ),
        (
            edge(3, 4),
            crate::doc::FilletOptions {
                size: crate::doc::FilletSize::Width,
                width: 3.0,
                ..Default::default()
            },
        ),
        // Up to an edge to keep; a size and a setback of an edge's own.
        (
            edge(4, 1),
            crate::doc::FilletOptions {
                size: crate::doc::FilletSize::KeptEdges,
                keep: vec![Meet::new(vec![on(Role::Side, 4), on(Role::EndCap, 1)])],
                own: vec![crate::doc::OwnSize {
                    edge: Meet::new(vec![on(Role::Side, 4), on(Role::Side, 1)]),
                    size: 3.5,
                }],
                corners: crate::doc::FilletCorners {
                    kind: crate::doc::CornerKind::Curvature,
                    setback: 6.0,
                    own: vec![crate::doc::EdgeSetback {
                        edge: Meet::new(vec![on(Role::Side, 4), on(Role::Side, 1)]),
                        at: glam::DVec3::new(0.0, 0.0, 2.0),
                        length: 7.5,
                    }],
                },
                ..Default::default()
            },
        ),
    ] {
        let fillet = crate::doc::EdgeFillet {
            options,
            ..crate::doc::EdgeFillet::new(vec![at])
        };
        doc.add("EdgeFillet", FeatureKind::EdgeFillet(fillet));
    }
    // A variable radius fillet: radii at two vertices, linear.
    doc.add(
        "EdgeFillet",
        FeatureKind::EdgeFillet(crate::doc::EdgeFillet {
            radius: 4.0,
            variable: Some(crate::doc::VariableRadii {
                points: vec![
                    crate::doc::RadiusAt {
                        vertex: Meet::new(vec![
                            on(Role::Side, 1),
                            on(Role::Side, 2),
                            on(Role::EndCap, 1),
                        ]),
                        radius: 2.0,
                        at: None,
                    },
                    crate::doc::RadiusAt {
                        vertex: Meet::new(vec![
                            on(Role::Side, 1),
                            on(Role::Side, 2),
                            on(Role::StartCap, 1),
                        ]),
                        radius: 6.0,
                        at: None,
                    },
                    // A point on the edge.
                    crate::doc::RadiusAt {
                        vertex: Meet::new(vec![on(Role::Side, 1), on(Role::Side, 2)]),
                        radius: 3.0,
                        at: Some(glam::DVec3::new(10.0, 0.0, 5.0)),
                    },
                ],
                variation: crate::doc::Variation::Linear,
            }),
            ..crate::doc::EdgeFillet::new(vec![ChamferObject::Edge(Meet::new(vec![
                on(Role::Side, 1),
                on(Role::Side, 2),
            ]))])
        }),
    );
    // A shell: a removed face, one other-thickness face.
    doc.add(
        "Shell",
        FeatureKind::Shell(crate::doc::Shell {
            inside: 1.5,
            outside: 0.5,
            removed: vec![on(Role::EndCap, 1)],
            others: vec![crate::doc::OtherThickness {
                face: on(Role::Side, 1),
                thickness: 2.0,
                outside: Some(0.5),
            }],
            ignored: vec![on(Role::Side, 2)],
        }),
    );
    // A thickness: a default face, one other-thickness face.
    doc.add(
        "Thickness",
        FeatureKind::Thickness(crate::doc::Thickness {
            thickness: -0.5,
            // A face of a stiffener's second side.
            faces: vec![on(Role::StartCap, 1), on(Role::OtherSide, 1)],
            others: vec![crate::doc::OtherThickness {
                face: on(Role::Side, 2),
                thickness: 1.5,
                outside: None,
            }],
            ignored: vec![on(Role::Side, 3)],
        }),
    );
    // Draft Angle: every field with a value that is not the default.
    doc.add(
        "Draft",
        FeatureKind::DraftAngle(crate::doc::DraftAngle {
            angle: 0.25,
            faces: vec![on(Role::StartCap, 1)],
            by_neutral: true,
            all_walls: true,
            neutral: Some(crate::doc::Reference::Plane(xy)),
            propagation: true,
            pulling: Some(crate::doc::Reference::Plane(xy)),
            reverse: true,
            parting_is_neutral: true,
            both_sides: true,
            parting: Some(crate::doc::Reference::Plane(xy)),
            // A limiting element.
            limit: Some(crate::doc::Reference::Plane(xy)),
            limit_reversed: true,
            // A second one, and the other side's angle.
            second_limit: Some(crate::doc::Reference::Plane(xy)),
            second_limit_reversed: true,
            other_angle: Some(0.125),
            from_round: true,
            points: vec![crate::doc::AngleAt {
                vertex: Meet::new(vec![on(Role::Side, 1), on(Role::StartCap, 1)]),
                angle: 0.2,
                at: Some(glam::DVec3::new(10.0, 0.0, 0.0)),
            }],
        }),
    );
    // Stiffener: every field with a value that is not the default.
    doc.add(
        "Stiffener",
        FeatureKind::Stiffener(crate::doc::Stiffener {
            sketch: sketch_id,
            mode: crate::doc::StiffenerMode::FromTop,
            thickness1: 2.5,
            thickness2: 3.5,
            neutral: false,
            reverse_thickness: true,
            reverse_depth: true,
            mould: crate::doc::RibMould {
                lean: 0.02,
                held: crate::doc::HeldAt::Foot,
                foot: 0.5,
                around: true,
                top: 0.25,
            },
        }),
    );
    // And one with the defaults (From Side).
    doc.add(
        "Stiffener",
        FeatureKind::Stiffener(crate::doc::Stiffener::new(sketch_id)),
    );
    // Thread/Tap: every field with a value that is not the default.
    doc.add(
        "ThreadTap",
        FeatureKind::ThreadTap(crate::doc::ThreadTap {
            diameter: 2.5,
            depth: 3.5,
            pitch: 4.5,
            lateral: Some(crate::doc::Reference::Plane(xy)),
            limit: Some(crate::doc::Reference::Plane(xy)),
            bottom_limit: Some(crate::doc::Reference::Plane(xy)),
            reversed: true,
            left_handed: true,
            standard: crate::doc::ThreadStandard::MetricFine,
            bottom: crate::doc::ThreadBottom::UpToPlane,
            more: vec![crate::doc::Reference::Plane(xy)],
        }),
    );
    // The other bottom types.
    for bottom in [
        crate::doc::ThreadBottom::Dimension,
        crate::doc::ThreadBottom::SupportDepth,
    ] {
        doc.add(
            "ThreadTap",
            FeatureKind::ThreadTap(crate::doc::ThreadTap {
                bottom,
                ..crate::doc::ThreadTap::new()
            }),
        );
    }
    // Rib: every field with a value that is not the default.
    doc.add(
        "Rib",
        FeatureKind::Rib(crate::doc::Rib {
            sketch: sketch_id,
            center: Some(crate::doc::Reference::Plane(sketch_id)),
            control: crate::doc::ProfileControl::PullingDirection,
            reference: Some(crate::doc::Reference::Plane(xy)),
            move_profile: true,
            merge_ends: true,
            thick: true,
            thickness1: 2.5,
            thickness2: 3.5,
            neutral: true,
            profile: Some(crate::doc::ProfileSource::Elements(vec![line])),
            twist: 0.5,
            more: crate::doc::RibMore {
                corner: Some(crate::doc::PathCorner::Round { radius: 12.0 }),
                end_size: Some(0.5),
                guide: Some(crate::doc::Reference::Plane(sketch_id)),
                longer: [1.5, 2.5],
                ..crate::doc::RibMore::default()
            },
        }),
    );
    // Tubes and bars of every section, with the other corners.
    for (section, corner, hollow) in [
        (
            crate::doc::BarSection::Round {
                outer: 20.0,
                inner: 16.0,
            },
            crate::doc::PathCorner::Segments {
                radius: 40.0,
                cuts: 3,
            },
            crate::doc::Hollow::FirstWall,
        ),
        (
            crate::doc::BarSection::Rectangle {
                width: 40.0,
                height: 30.0,
                wall: 2.0,
                radius: 4.0,
            },
            crate::doc::PathCorner::Mitre,
            crate::doc::Hollow::Through,
        ),
        (
            crate::doc::BarSection::Stock {
                family: "tube_round".to_owned(),
                size: "48.3x3.2".to_owned(),
            },
            crate::doc::PathCorner::Mitre,
            crate::doc::Hollow::Closed,
        ),
    ] {
        let mut tube = crate::doc::Rib::bar(section);
        tube.more.corner = Some(corner);
        tube.more.hollow = hollow;
        tube.more.points = vec![[0.0; 3], [100.0, 0.0, 0.0], [100.0, 80.0, 5.0]];
        tube.more.closed = true;
        tube.more.turn = Some(0.25);
        doc.add("Tube", FeatureKind::Rib(tube));
    }
    // A slot with the defaults, and one with a reference surface.
    doc.add("Slot", FeatureKind::Slot(crate::doc::Rib::new(sketch_id)));
    doc.add(
        "Slot",
        FeatureKind::Slot(crate::doc::Rib {
            control: crate::doc::ProfileControl::ReferenceSurface,
            reference: Some(crate::doc::Reference::Plane(xy)),
            ..crate::doc::Rib::new(sketch_id)
        }),
    );
    // A multi-sections solid of every non-default value, and removed
    // ones with the defaults and the other couplings.
    doc.add(
        "Multi-sections Solid",
        FeatureKind::MultiSections(crate::doc::MultiSections {
            sections: vec![
                crate::doc::MultiSection {
                    profile: crate::doc::Reference::Plane(sketch_id),
                    closing: Some(2),
                    reversed: true,
                    tangent: Some(crate::doc::Reference::Plane(xy)),
                },
                crate::doc::MultiSection::new(crate::doc::Reference::Plane(sketch_id)),
            ],
            coupling: crate::doc::SectionCoupling::Vertices,
            guides: vec![crate::doc::Reference::Plane(sketch_id)],
            spine: Some(crate::doc::Reference::Plane(xy)),
            relimit_start: false,
            relimit_end: false,
            smooth_angular: true,
            angular_correction: 0.375,
            smooth_deviation: true,
            deviation: 2.5,
        }),
    );
    doc.add(
        "Multi-sections Solid",
        FeatureKind::RemovedMultiSections(crate::doc::MultiSections::new()),
    );
    for coupling in [
        crate::doc::SectionCoupling::Tangency,
        crate::doc::SectionCoupling::TangencyCurvature,
    ] {
        doc.add(
            "Multi-sections Solid",
            FeatureKind::RemovedMultiSections(crate::doc::MultiSections {
                coupling,
                ..crate::doc::MultiSections::new()
            }),
        );
    }
    // A thin groove about an edge of the pad, its ends merged.
    doc.add(
        "Groove",
        FeatureKind::Groove(Revolution {
            first_stop: Some(crate::doc::TurnStop::UpToNext),
            second_stop: Some(crate::doc::TurnStop::UpToFace(Support::Plane(xy))),
            axis_ref: Some(Reference::Sub(SubName::Edge(
                vec![on(Role::Side, 1), on(Role::StartCap, 1)].into(),
            ))),
            thin: Some(crate::doc::ThinProfile {
                thickness1: 1.5,
                thickness2: 0.5,
                neutral: false,
                merge_ends: true,
            }),
            reverse_side: true,
            ..Revolution::new(sketch_id, line)
        }),
    );
    Made {
        xy,
        line,
        sketch_id,
        pad_id,
        target_plane,
        face,
    }
}
