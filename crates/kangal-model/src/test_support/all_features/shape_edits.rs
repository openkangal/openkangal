// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface operations and edits of finished solids of the all-features document.

use super::Made;
use crate::doc::{Document, FeatureId, FeatureKind, ProfileSource, Reference};
use crate::naming::{Meet, Role};

/// Surface operations, the edits of finished solids and the second wireframe
/// set; entries of new features go at the end.
pub(super) fn shape_edits(doc: &mut Document, made: &Made) {
    let Made { xy, sketch_id, .. } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    let point = made.point();
    // Offset, Extrapolate and Blend, every field with a value that is not the
    // default.
    for mode in crate::surface_ops::OffsetMode::ALL {
        doc.add(
            "Offset",
            FeatureKind::SurfaceOffset(crate::surface_ops::GsdOffset {
                mode,
                surface: Some(point.clone()),
                distance: 3.0,
                reversed: true,
                both_sides: true,
                removed: vec![point.clone()],
                parts: vec![crate::surface_ops::OffsetPart {
                    face: point.clone(),
                    variable: true,
                    distance: 0.0,
                }],
                deviation: 0.5,
                along: Some(crate::surface_ops::OffsetLaw {
                    along: point.clone(),
                    law: crate::gsd_surface::SweepLaw::SType,
                    end: 4.0,
                    by: Some(point.clone()),
                }),
                over: Some(point.clone()),
            }),
        );
    }
    doc.add(
        "Extrapol",
        FeatureKind::Extrapolate(crate::surface_ops::GsdExtrapolate {
            boundary: vec![point.clone()],
            extrapolated: Some(point.clone()),
            limit: crate::surface_ops::ExtrapolateLimit::UpTo,
            length: 12.0,
            up_to: Some(point.clone()),
            continuity: crate::surface_ops::SurfaceContinuity::Curvature,
            bend: crate::surface_ops::ExtrapolateBend::Fading,
            normal_extremities: true,
            assemble: false,
        }),
    );
    doc.add(
        "Extrapol",
        FeatureKind::Extrapolate(crate::surface_ops::GsdExtrapolate {
            extrapolated: Some(point.clone()),
            continuity: crate::surface_ops::SurfaceContinuity::Curvature,
            bend: crate::surface_ops::ExtrapolateBend::Own,
            ..Default::default()
        }),
    );
    let end = crate::surface_ops::BlendEnd {
        curve: Some(point.clone()),
        support: Some(point.clone()),
        continuity: crate::surface_ops::SurfaceContinuity::Point,
        tension: 1.5,
        flip: true,
        closing: Some(point.clone()),
        trim: true,
        coupled: vec![point.clone()],
        tension_law: crate::gsd_surface::SweepLaw::SType,
        tension_end: 1.25,
        rate: true,
        bulge: 0.5,
        led: [true, false],
    };
    doc.add(
        "Blend",
        FeatureKind::Blend(crate::surface_ops::GsdBlend {
            first: end.clone(),
            second: crate::surface_ops::BlendEnd {
                continuity: crate::surface_ops::SurfaceContinuity::Curvature,
                tension: 0.5,
                ..end
            },
        }),
    );
    // A fillet between surfaces for every section, and both ways to develop.
    for section in crate::doc::FilletSection::ALL {
        let support = crate::surface_fillet::FilletSupport {
            surface: Some(point.clone()),
            reversed: true,
        };
        doc.add(
            "Shape Fillet",
            FeatureKind::SurfaceFillet(crate::surface_fillet::GsdFillet {
                first: support.clone(),
                second: support,
                radius: 4.0,
                section,
                conic: 0.4,
                tension: 0.6,
                untrimmed: true,
                size: crate::surface_fillet::RoundSize::TwoRadii,
                end_radius: 6.0,
                variation: crate::doc::Variation::Linear,
                width: 7.0,
                hold: vec![point.clone()],
                long: true,
                stops: vec![point.clone()],
                other_part: true,
                whole_first: true,
                whole_second: true,
                middle: Some(crate::surface_fillet::FilletSupport {
                    surface: Some(point.clone()),
                    reversed: true,
                }),
            }),
        );
    }
    for size in [
        crate::surface_fillet::RoundSize::Width,
        crate::surface_fillet::RoundSize::HoldCurve,
    ] {
        doc.add(
            "Shape Fillet",
            FeatureKind::SurfaceFillet(crate::surface_fillet::GsdFillet {
                size,
                ..Default::default()
            }),
        );
    }
    doc.add(
        "Surface Edge Fillet",
        FeatureKind::SkinFillet(crate::skin_fillet::SkinFillet {
            surface: Some(point.clone()),
            fillet: crate::doc::EdgeFillet {
                radius: 3.0,
                propagation: crate::doc::Propagation::Minimal,
                ..crate::doc::EdgeFillet::new(Vec::new())
            },
        }),
    );
    for way in crate::develop::DevelopWay::ALL {
        doc.add(
            "Develop",
            FeatureKind::Develop(crate::develop::GsdDevelop {
                way,
                curve: Some(point.clone()),
                surface: Some(point.clone()),
                plane: Some(point.clone()),
                point: Some(point.clone()),
                direction: Some(point.clone()),
                mirrored: true,
                stretch: Some(crate::develop::LeastStretch {
                    keep: Some(point.clone()),
                }),
            }),
        );
    }
    doc.add(
        "Curve Smooth",
        FeatureKind::CurveSmooth(crate::curve_smooth::GsdSmooth {
            curve: Some(point.clone()),
            deviation: 0.25,
            corners_only: true,
            way: crate::curve_smooth::SmoothWay::Even,
            ends: crate::curve_smooth::SmoothEnds::Bend,
        }),
    );
    doc.add(
        "Curve Smooth",
        FeatureKind::CurveSmooth(crate::curve_smooth::GsdSmooth {
            curve: Some(point.clone()),
            way: crate::curve_smooth::SmoothWay::One,
            ends: crate::curve_smooth::SmoothEnds::Point,
            ..Default::default()
        }),
    );
    let ways = crate::table_curve::TableWay::ALL.into_iter().cycle();
    for (unit, way) in crate::table_curve::TableUnit::ALL.into_iter().zip(ways) {
        doc.add(
            "Curve from Table",
            FeatureKind::TableCurve(Box::new(crate::table_curve::TableCurve {
                text: "x;y\n0;0\n1,5;2\n4;1".into(),
                file: Some("measured.csv".into()),
                columns: [1, 2, 0],
                unit,
                skip: Some(1),
                way,
                tolerance: 0.02,
                closed: true,
                corners: vec![2],
                corner_angle: Some(0.5),
                start: Some(point.clone()),
                end: Some(point.clone()),
                plane: Some(point.clone()),
                at: [1.0, 2.0, 3.0],
                scale: 1.25,
                angle: 0.75,
                mirrored: true,
                cam: None,
                sheet: Some(crate::table_curve::TableSheet {
                    per_row: 3,
                    closed: true,
                    degree: [2, 4],
                }),
            })),
        );
    }
    use crate::kinematics::time_table::Between;
    for (between, roller) in Between::ALL.into_iter().zip([None, Some(8.0), Some(5.0)]) {
        let cam = crate::table_curve::CamLift {
            rows: vec![[0.0, 0.0], [2.0, 10.0], [3.0, 10.0], [5.0, 0.0]],
            between,
            base: 40.0,
            roller,
            beside: 3.0,
            clockwise: true,
        };
        let curve = crate::table_curve::TableCurve {
            closed: true,
            cam: Some(cam),
            ..Default::default()
        };
        doc.add("Cam", FeatureKind::TableCurve(Box::new(curve)));
    }
    for kind in crate::form_finding::FormKind::ALL {
        doc.add(
            "Form Finding",
            FeatureKind::FormFinding(crate::form_finding::FormFinding {
                kind,
                boundary: vec![point.clone()],
                second: vec![point.clone()],
                corners_only: true,
                direction: Some(point.clone()),
                tension: 2.5,
                across: 1.5,
                pressure: 0.02,
                cable: 300.0,
                rise: 12.0,
                cells: 16,
            }),
        );
    }
    // Remove Face: every field with a value that is not the default.
    doc.add(
        "RemoveFace",
        FeatureKind::RemoveFace(crate::doc::RemoveFace {
            faces: vec![on(Role::StartCap, 1)],
            keep: vec![on(Role::StartCap, 1)],
        }),
    );
    // Replace Face: every field with a value that is not the default.
    doc.add(
        "ReplaceFace",
        FeatureKind::ReplaceFace(crate::doc::ReplaceFace {
            faces: vec![on(Role::StartCap, 1)],
            surface: Some(crate::doc::Reference::Plane(xy)),
            reverse: true,
        }),
    );
    // Move Face: every way, with values that are not the defaults.
    for way in [
        crate::doc::MoveWay::Shift {
            distance: -2.5,
            direction: Some(Reference::Plane(xy)),
        },
        crate::doc::MoveWay::Turn {
            angle: 0.05,
            axis: Some(point.clone()),
        },
        crate::doc::MoveWay::Size { radius: 3.5 },
    ] {
        doc.add(
            "MoveFace",
            FeatureKind::MoveFace(crate::doc::MoveFace {
                faces: vec![on(Role::StartCap, 1)],
                way,
                smooth: false,
            }),
        );
    }
    // Remove Lump: every field with a value that is not the default.
    doc.add(
        "RemoveLump",
        FeatureKind::RemoveLump(crate::doc::RemoveLump {
            faces: vec![on(Role::StartCap, 1)],
            keep: vec![on(Role::StartCap, 1)],
        }),
    );
    // Solid Combine: every field with a value that is not the default.
    doc.add(
        "SolidCombine",
        FeatureKind::SolidCombine(crate::doc::SolidCombine {
            first: Some(sketch_id),
            second: Some(xy),
            first_profile: Some(ProfileSource::Elements(vec![made.line])),
            second_profile: Some(ProfileSource::Geometry(Reference::Plane(xy))),
            first_direction: Some(Reference::Plane(xy)),
            second_direction: Some(Reference::Plane(xy)),
        }),
    );
    // The second wireframe set and Sew Surface: every field with a value that
    // is not the default.
    let r = || Some(crate::doc::Reference::Plane(xy));
    doc.add(
        "CurveOffset3D",
        FeatureKind::CurveOffset3D(crate::gsd_wire::CurveOffset3D {
            curve: r(),
            direction: r(),
            distance: 3.0,
            reversed: true,
        }),
    );
    doc.add(
        "Combine",
        FeatureKind::Combine(crate::gsd_wire::Combine {
            first: r(),
            second: r(),
            first_direction: r(),
            second_direction: r(),
        }),
    );
    doc.add(
        "ReflectLine",
        FeatureKind::ReflectLine(crate::gsd_wire::ReflectLine {
            support: r(),
            direction: r(),
            source: r(),
            angle: 1.0,
            tangent: true,
        }),
    );
    doc.add(
        "Spine",
        FeatureKind::Spine(crate::gsd_wire::Spine {
            sections: vec![crate::doc::Reference::Plane(xy)],
        }),
    );
    doc.add(
        "IsoCurve",
        FeatureKind::IsoCurve(crate::gsd_wire::IsoCurve {
            support: r(),
            point: r(),
            swapped: true,
            more: r().into_iter().collect(),
        }),
    );
    doc.add(
        "Spiral",
        FeatureKind::Spiral(crate::gsd_wire::Spiral {
            support: r(),
            center: r(),
            reference: r(),
            mode: crate::gsd_wire::SpiralMode::RadiusPitch,
            start_radius: 2.0,
            end_radius: 9.0,
            revolutions: 2.0,
            end_angle: 0.5,
            pitch: 3.0,
            clockwise: true,
        }),
    );
    let dir = |max| crate::gsd_wire::ExtremumDirection {
        direction: r(),
        max,
    };
    doc.add(
        "Extremum",
        FeatureKind::Extremum(crate::gsd_wire::Extremum {
            element: r(),
            first: dir(false),
            second: Some(dir(true)),
            third: Some(dir(false)),
        }),
    );
    doc.add(
        "ExtremumPolar",
        FeatureKind::ExtremumPolar(crate::gsd_wire::ExtremumPolar {
            kind: crate::gsd_wire::PolarKind::MinAngle,
            contour: r(),
            support: r(),
            origin: r(),
            reference: r(),
        }),
    );
    // The other spiral types and polar kinds.
    for mode in [
        crate::gsd_wire::SpiralMode::AngleRadius,
        crate::gsd_wire::SpiralMode::AnglePitch,
    ] {
        doc.add(
            "Spiral",
            FeatureKind::Spiral(crate::gsd_wire::Spiral {
                support: r(),
                center: r(),
                mode,
                ..Default::default()
            }),
        );
    }
    for kind in [
        crate::gsd_wire::PolarKind::MaxRadius,
        crate::gsd_wire::PolarKind::MinRadius,
        crate::gsd_wire::PolarKind::MaxAngle,
    ] {
        doc.add(
            "ExtremumPolar",
            FeatureKind::ExtremumPolar(crate::gsd_wire::ExtremumPolar {
                kind,
                contour: r(),
                support: r(),
                ..Default::default()
            }),
        );
    }
    doc.add(
        "SewSurface",
        FeatureKind::SewSurface(crate::sew_surface::SewSurface {
            surface: r(),
            other_side: true,
        }),
    );
    doc.add(
        "TritangentFillet",
        FeatureKind::TritangentFillet(crate::doc::TritangentFillet {
            faces: vec![on(Role::Side, 1), on(Role::Side, 3)],
            removed: vec![on(Role::EndCap, 1)],
        }),
    );
    // Between two faces, a conic.
    doc.add(
        "FaceFillet",
        FeatureKind::FaceFillet(crate::doc::FaceFillet {
            faces: vec![on(Role::Side, 1), on(Role::EndCap, 1)],
            radius: 2.0,
            section: crate::doc::FilletSection::Conic,
            conic: 0.6,
            ..Default::default()
        }),
    );
    doc.add(
        "FaceFillet",
        FeatureKind::FaceFillet(crate::doc::FaceFillet {
            faces: vec![on(Role::Side, 1), on(Role::EndCap, 1)],
            radius: 2.0,
            section: crate::doc::FilletSection::Curvature,
            tension: 0.7,
            ..Default::default()
        }),
    );
    // From one radius to another, and up to an edge.
    doc.add(
        "FaceFillet",
        FeatureKind::FaceFillet(crate::doc::FaceFillet {
            faces: vec![on(Role::Side, 1), on(Role::EndCap, 1)],
            radius: 2.0,
            size: crate::doc::FaceFilletSize::TwoRadii,
            end_radius: 3.0,
            variation: crate::doc::Variation::Linear,
            ..Default::default()
        }),
    );
    doc.add(
        "FaceFillet",
        FeatureKind::FaceFillet(crate::doc::FaceFillet {
            faces: vec![on(Role::Side, 1), on(Role::EndCap, 1)],
            size: crate::doc::FaceFilletSize::HoldCurve,
            hold: vec![Meet::new(vec![on(Role::Side, 3), on(Role::EndCap, 1)])],
            ..Default::default()
        }),
    );
    // Axis To Axis from the part axes to an axis system's, and an Affinity on
    // its own frame.
    doc.add(
        "Axis To Axis",
        FeatureKind::AxisToAxis(crate::doc::AxisToAxis {
            reference: Reference::Frame(crate::reference::FrameRef::origin(
                crate::reference::FramePart::Origin,
            )),
            target: Reference::Frame(crate::reference::FrameRef::origin(
                crate::reference::FramePart::X,
            )),
        }),
    );
    doc.add(
        "Affinity",
        FeatureKind::Affinity(crate::doc::Affinity {
            origin: Some(Reference::Frame(crate::reference::FrameRef::origin(
                crate::reference::FramePart::Origin,
            ))),
            plane: Some(Reference::Plane(xy)),
            axis: Some(Reference::Frame(crate::reference::FrameRef::origin(
                crate::reference::FramePart::X,
            ))),
            ratios: [2.0, 1.0, 0.5],
        }),
    );
    bladed_wheels(doc, xy);
    lenses(doc, xy);
    standard_parts(doc, xy);
    frames(doc, xy);
    cable_bundle(doc, xy);
    pipes(doc, xy);
    // Cage Skin: every field with a value that is not the default.
    {
        use crate::cage_skin::{block, CageSkin, ENDLESS};
        let mut cage =
            block(glam::DVec3::ZERO, glam::DVec3::splat(20.0), [2; 3]).expect("a box is a cage");
        cage.set_sharp([0, 1], ENDLESS);
        cage.corners = vec![0];
        doc.add(
            "Cage Skin",
            FeatureKind::CageSkin(Box::new(CageSkin {
                cage,
                mirror: Some(point.clone()),
                sharp_middle: true,
                rounds: 2,
                through: true,
            })),
        );
    }
    // new-tool: all features
}

/// A screw with every option written, a bearing without length and a spring
/// with its free values.
fn standard_parts(doc: &mut Document, xy: FeatureId) {
    use crate::standard_part::library::{Choice, ThreadLook};
    use crate::standard_part::StandardPart;
    let mut screw = StandardPart::new(Choice::new("hexagon_screw", "M8").long(30.0).class("8.8"));
    screw.choice.thread = ThreadLook::Modelled;
    screw.plane = Some(Reference::Plane(xy));
    screw.axis = Some(Reference::Frame(crate::reference::FrameRef::origin(
        crate::reference::FramePart::Origin,
    )));
    screw.reversed = true;
    screw.turn = 0.5;
    let spring = Choice::new("compression_spring", "").long(40.0);
    let spring = spring
        .with("wire", 2.0)
        .with("mean", 16.0)
        .with("coils", 6.0);
    let bearing = Choice::new("deep_groove_bearing", "6204");
    let others = [spring, bearing].map(StandardPart::new);
    for part in std::iter::once(screw).chain(others) {
        doc.add("Standard Part", FeatureKind::StandardPart(Box::new(part)));
    }
}

/// A Frame with every option written.
fn frames(doc: &mut Document, xy: FeatureId) {
    use crate::frame::*;
    use crate::standard_part::library::Choice;
    let library = Profile::Library(Choice::new("tube_square", "50x50x3"));
    let mut frame = Frame::new(Section {
        at: OnLine::TopLeft,
        offset: [1.0, 2.0],
        turn: 0.5,
        mirrored: true,
        ..Section::new(library)
    });
    frame.lines = vec![FrameLine {
        id: 1,
        of: Reference::Plane(xy),
    }];
    frame.others = vec![OwnSection {
        bar: vec![1, 2],
        section: Section::new(Profile::Drawn(xy)),
    }];
    // Every other point of a section on its line.
    for (at, bar) in OnLine::ALL.into_iter().zip(4..) {
        frame.others.push(OwnSection {
            bar: vec![1, bar],
            section: Section {
                at,
                ..Section::new(Profile::Drawn(xy))
            },
        });
    }
    frame.up = Some(Reference::Plane(xy));
    frame.more = CornerKind::Mitre;
    frame.corners = vec![Corner {
        bar: vec![1, 2],
        end: true,
        kind: CornerKind::InTurn,
        order: vec![vec![1, 3]],
    }];
    (frame.gap, frame.flat, frame.parted) = (1.5, true, true);
    let kinds = [
        PlateKind::Cap,
        PlateKind::Inside { room: 0.5 },
        PlateKind::Foot {
            border: 20.0,
            hole: 9.0,
            edge: 10.0,
        },
        PlateKind::Gusset {
            other: vec![1, 3],
            legs: [80.0, 60.0],
            clear: 10.0,
        },
    ];
    frame.plates = (kinds.into_iter().zip(1..))
        .map(|(kind, id)| Plate {
            id,
            bar: vec![1, 2],
            end: id == 2,
            kind,
            thickness: 5.0,
        })
        .collect();
    (frame.own, frame.bodies) = (vec![1, 2], vec![vec![1, 3], vec![0, 1]]);
    doc.add("Frame", FeatureKind::Frame(Box::new(frame)));
}

/// A Cable Bundle with every option written: a run with slack, one of a given
/// length and a tight one.
fn cable_bundle(doc: &mut Document, xy: FeatureId) {
    use crate::cable_bundle::{BundleTape, BundleWire, CableBundle, Down, RunForm};
    let mut data = CableBundle::default();
    for at in [[0.0; 3], [200.0, 0.0, 0.0], [400.0, 50.0, 0.0], [600.0; 3]] {
        data.add_point().at = at;
    }
    let first = &mut data.points[0];
    first.place = Some(Reference::Frame(crate::reference::FrameRef::origin(
        crate::reference::FramePart::Origin,
    )));
    first.direction = Some(Reference::Plane(xy));
    first.reversed = true;
    first.straight = 20.0;
    data.points[1].along = Some([1.0, 0.0, 0.0]);
    let run = data.add_run("A", "B");
    run.form = RunForm::Slack(0.02);
    run.sleeve = 0.5;
    run.not = vec!["power".into()];
    let run = data.add_run("B", "C");
    run.form = RunForm::Length(230.0);
    run.diameter = Some(8.0);
    data.add_run("C", "D").form = RunForm::Tight;
    data.wires.push(BundleWire {
        name: "w1".into(),
        from: "A".into(),
        to: "D".into(),
        diameter: 2.0,
        mass: 12.0,
        group: "signal".into(),
    });
    data.stiffness = 5000.0;
    data.down = Down::MinusY;
    data.tape = Some(BundleTape::default());
    data.board_radius = 25.0;
    doc.add("Cable Bundle", FeatureKind::CableBundle(Box::new(data)));
    for down in Down::ALL.into_iter().filter(|d| *d != Down::MinusY) {
        let other = CableBundle {
            down,
            ..CableBundle::default()
        };
        doc.add("Cable Bundle", FeatureKind::CableBundle(Box::new(other)));
    }
}

/// A Pipe Run and a Hose with every option written.
fn pipes(doc: &mut Document, xy: FeatureId) {
    use crate::cable_bundle::Down;
    use crate::hose::{Hose, HosePlace};
    use crate::pipe_run::{PipeCorners, PipeItem, PipePoint, PipeRun, PipeSize};
    let origin = Reference::Frame(crate::reference::FrameRef::origin(
        crate::reference::FramePart::Origin,
    ));
    let mut run = PipeRun {
        size: "50".into(),
        corners: PipeCorners::Bent(90.0),
        flanged: [true, false],
        fall: 0.01,
        down: Down::MinusY,
        cover: 20.0,
        holders: 400.0,
        ..PipeRun::default()
    };
    for at in [[0.0; 3], [800.0, 0.0, 0.0], [800.0, 0.0, 500.0]] {
        run.points.push(PipePoint { at, place: None });
    }
    run.points[0].place = Some(origin.clone());
    run.items.push(PipeItem {
        name: "Valve".into(),
        leg: 1,
        at: 300.0,
        length: 120.0,
        flanged: true,
    });
    run.class.push(PipeSize {
        name: "50".into(),
        outer: 50.0,
        wall: 3.0,
        long: 76.0,
        short: 51.0,
        flange: 50.0,
        flange_diameter: 140.0,
        flange_thickness: 16.0,
        gasket: 3.0,
        bolts: "4 M16".into(),
        material: "Steel".into(),
        pressure: 1.6,
        ..PipeSize::default()
    });
    run.class.push(PipeSize {
        name: "Tray 300".into(),
        outer: 300.0,
        wall: 1.5,
        height: 60.0,
        open: true,
        ..PipeSize::default()
    });
    doc.add("Pipe Run", FeatureKind::PipeRun(Box::new(run)));
    for corners in [PipeCorners::Long, PipeCorners::Short] {
        let other = PipeRun {
            corners,
            ..PipeRun::default()
        };
        doc.add("Pipe Run", FeatureKind::PipeRun(Box::new(other)));
    }
    let mut hose = Hose {
        places: vec![HosePlace {
            at: [300.0, 0.0, 50.0],
            along: Some([0.0, 0.0, -1.0]),
            up: Some([0.0, 1.0, 0.0]),
        }],
        shown: 1,
        length: 600.0,
        change: -0.02,
        straight: Some(15.0),
        least: 60.0,
        twist: 0.1,
        mass: 300.0,
        stiffness: 5e4,
        down: Down::MinusY,
        ..Hose::default()
    };
    hose.ends[0].place = Some(origin);
    hose.ends[0].direction = Some(Reference::Plane(xy));
    hose.ends[0].reversed = true;
    hose.ends[0].up = Some([0.0, 1.0, 0.0]);
    hose.ends[1].at = [250.0, 0.0, 0.0];
    hose.ends[1].along = Some([0.0, 0.0, -1.0]);
    hose.ends[1].up = Some([0.0, 1.0, 0.0]);
    doc.add("Hose", FeatureKind::Hose(Box::new(hose)));
}

/// A Lens Row with every option written, and its other piece of glass.
fn lenses(doc: &mut Document, xy: FeatureId) {
    use crate::lens::optics::lens::rows::LensRow;
    use crate::lens::Lens;
    let mut lens = Lens::new(LensRow::cemented_pair());
    lens.row.stop = 1;
    lens.row.rows[2].conic = -0.5;
    lens.row.rows[2].terms = vec![1e-9];
    lens.margin = 1.0;
    lens.plane = Some(Reference::Plane(xy));
    lens.center = Some(Reference::Frame(crate::reference::FrameRef::origin(
        crate::reference::FramePart::Origin,
    )));
    lens.reversed = true;
    let first = doc.add("Lens", FeatureKind::Lens(Box::new(lens)));
    let next = Lens::piece_of(first, 1);
    doc.add("Lens", FeatureKind::Lens(Box::new(next)));
}

/// Bladed Wheels of every kind and with every option written, and the
/// passage and the housing of one.
fn bladed_wheels(doc: &mut Document, xy: FeatureId) {
    use crate::bladed_wheel::turbo::blade::{Load, Middle, Section};
    use crate::bladed_wheel::turbo::running::{Metal, Running};
    use crate::bladed_wheel::turbo::shaping::Shaping;
    use crate::bladed_wheel::turbo::{Duty, Fibres, WheelKind};
    use crate::bladed_wheel::{BladedWheel, WheelResult};
    use crate::volute::shapes::{Growth, Shape};
    use crate::volute::{Volute, VoluteResult};
    let mut add = |w: BladedWheel| doc.add("Bladed Wheel", FeatureKind::BladedWheel(Box::new(w)));
    let mut first = None;
    for (of, (kind, fibres)) in (WheelKind::ALL.into_iter().zip(
        [Fibres::Straight, Fibres::Radial, Fibres::Free]
            .into_iter()
            .cycle(),
    ))
    .enumerate()
    {
        let mut wheel = BladedWheel::new(kind);
        wheel.duty = Some(Duty::preset(kind));
        wheel.running = Some(Running {
            gap: 0.2,
            speed: 90_000.0,
            wheel_temperature: 400.0,
            housing_temperature: 350.0,
            wheel: Metal::ALUMINIUM,
            housing_expansion: 24.0,
            whole: true,
        });
        wheel.spec.fibres = fibres;
        wheel.spec.section = Section::ALL[of % 3];
        wheel.spec.middle = match of % 3 {
            0 => Middle::Loaded {
                hub: Load::default(),
                tip: Load::default(),
            },
            1 => Middle::EvenLoad,
            _ => Middle::Angles,
        };
        wheel.spec.hand = Shaping {
            hub: vec![[0.5, 0.01]],
            casing: vec![[0.4, 0.01]],
            angles: [
                vec![[0.5, 0.02]],
                Vec::new(),
                vec![[0.3, 0.01], [0.6, 0.02]],
            ],
            thickness: [vec![[0.5, 0.1]], vec![[0.5, 0.1]]],
        };
        wheel.plane = Some(Reference::Plane(xy));
        wheel.center = Some(Reference::Frame(crate::reference::FrameRef::origin(
            crate::reference::FramePart::Origin,
        )));
        let id = add(wheel);
        first = first.or(Some(id));
    }
    // Mould Holes: each kind, every field with a value that is not the default.
    let mut holes = None;
    for makes in crate::mould_holes::HolesFor::ALL {
        let x = crate::mould_holes::MouldHoles {
            makes,
            places: vec![Reference::Plane(xy)],
            pull: Some(Reference::Plane(xy)),
            reversed: true,
            diameter: 6.0,
            from: crate::mould_holes::DrilledFrom::Both,
            wall: 11.0,
            apart: 4.0,
            play: 0.03,
            guided: 15.0,
            relief: 0.6,
            of: holes,
            behind: 35.0,
            foot_diameter: 9.0,
            foot_height: 5.0,
            flat: true,
        };
        holes = Some(doc.add("MouldHoles", FeatureKind::MouldHoles(Box::new(x))));
    }
    use crate::mould_holes::{DrilledFrom, MouldHoles};
    for from in [DrilledFrom::Start, DrilledFrom::End, DrilledFrom::Drawn] {
        let other = MouldHoles {
            from,
            ..MouldHoles::default()
        };
        doc.add("MouldHoles", FeatureKind::MouldHoles(Box::new(other)));
    }
    let mut add_volute = |v: Volute| doc.add("Volute", FeatureKind::Volute(Box::new(v)));
    for (result, shape) in [
        (VoluteResult::Housing, Shape::Trapezium),
        (VoluteResult::Fluid, Shape::OneSided),
        (VoluteResult::Housing, Shape::Round),
    ] {
        let mut volute = Volute {
            result,
            of: first,
            plane: Some(Reference::Plane(xy)),
            reversed: true,
            ..Volute::default()
        };
        if shape == Shape::Round {
            volute.spec.growth = Growth::MeanSpeed;
            volute.center = Some(Reference::Frame(crate::reference::FrameRef::origin(
                crate::reference::FramePart::Origin,
            )));
        }
        volute.spec.shape = shape;
        volute.spec.to_back = shape == Shape::OneSided;
        add_volute(volute);
    }
    let mut add = |w: BladedWheel| doc.add("Bladed Wheel", FeatureKind::BladedWheel(Box::new(w)));
    for result in [WheelResult::Passage, WheelResult::Casing] {
        let mut part = BladedWheel::new(WheelKind::RadialCompressor);
        part.of = first;
        part.result = result;
        part.reversed = true;
        add(part);
    }
}
