// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wireframe and surface features of the all-features document.

use super::Made;
use crate::doc::{Document, FeatureKind, Reference, Revolution};
use crate::naming::{Role, SubName};

/// Extracts, swept surfaces, the first wireframe set and its operations.
pub(super) fn wireframe(doc: &mut Document, made: &Made) {
    let Made {
        xy,
        line,
        sketch_id,
        ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    // An extract of a face of the pad, in a geometrical set, and an extract of
    // the face it made.
    let extract = doc.add(
        "Extract",
        FeatureKind::Extract(crate::extract::Extract {
            elements: vec![Reference::Sub(SubName::Face(on(Role::Side, 1)))],
            propagation: crate::wireframe::Propagation::Tangent,
            complement: false,
            angle: 0.05,
        }),
    );
    doc.add(
        "Extract",
        FeatureKind::Extract(crate::extract::Extract {
            elements: vec![Reference::Sub(SubName::Face(crate::extract::element_name(
                extract, 0,
            )))],
            ..Default::default()
        }),
    );
    // A surface extrusion along a plane's normal and a surface revolution of
    // the same sketch.
    doc.add(
        "Extrude",
        FeatureKind::SurfaceExtrude(crate::surface_sweep::SurfaceExtrude {
            sketch: Some(sketch_id),
            curves: Vec::new(),
            first: 12.0,
            second: -2.0,
            reversed: true,
            mirrored: false,
            direction: Some(Reference::Plane(xy)),
            up_to: None,
            up_to_second: None,
        }),
    );
    // The same tools on curves, about every kind of axis.
    let edge = Reference::Element {
        sketch: sketch_id,
        element: line,
    };
    doc.add(
        "Extrude",
        FeatureKind::SurfaceExtrude(crate::surface_sweep::SurfaceExtrude {
            sketch: None,
            curves: vec![edge.clone()],
            first: 12.0,
            second: 0.0,
            reversed: false,
            mirrored: true,
            direction: None,
            up_to: Some(Reference::Plane(xy)),
            up_to_second: Some(Reference::Plane(xy)),
        }),
    );
    for axis in 0..3 {
        doc.add(
            "Revolute",
            FeatureKind::SurfaceRevolve(crate::surface_sweep::SurfaceRevolve {
                revolution: Revolution {
                    axis_line: (axis == 0).then_some(sketch_id),
                    axis_frame: (axis == 1).then(|| {
                        crate::reference::FrameRef::of(xy, crate::reference::FramePart::X)
                    }),
                    axis_ref: (axis == 2).then(|| edge.clone()),
                    ..Revolution::new(crate::doc::FeatureId(0), line)
                },
                curves: vec![edge.clone()],
                up_to: Some(Reference::Plane(xy)),
                up_to_second: Some(Reference::Plane(xy)),
            }),
        );
    }
    doc.add(
        "Revolute",
        FeatureKind::SurfaceRevolve(
            Revolution {
                first: 1.5,
                second: 0.25,
                ..Revolution::new(sketch_id, line)
            }
            .into(),
        ),
    );
    // The wireframe: a circle of every type field, a polyline, an intersection,
    // a projection along a direction and a boundary from an edge.
    let revolute = doc.state.features.last().map(|f| f.id).unwrap();
    let point = Reference::Element {
        sketch: sketch_id,
        element: line,
    };
    doc.add(
        "Circle",
        FeatureKind::Circle(crate::wireframe::WireCircle {
            center: Some(point.clone()),
            support: Some(Reference::Plane(xy)),
            points: vec![point.clone()],
            whole: false,
            start: 0.5,
            end: 2.0,
            ..crate::wireframe::WireCircle::new(crate::wireframe::CircleMode::CenterPoint)
        }),
    );
    doc.add(
        "Polyline",
        FeatureKind::Polyline(crate::wireframe::Polyline {
            points: vec![point.clone(), point.clone()],
            radius: 2.5,
            closed: true,
            corners: vec![crate::wireframe::CornerRadius {
                point: 1,
                radius: 1.0,
            }],
        }),
    );
    doc.add(
        "Intersect",
        FeatureKind::Intersection(crate::wireframe::Intersection {
            passing: true,
            area: true,
            ..crate::wireframe::Intersection::new(Reference::Plane(revolute), Reference::Plane(xy))
        }),
    );
    doc.add(
        "Intersect",
        FeatureKind::Intersection(crate::wireframe::Intersection {
            extend_first: true,
            extend_second: true,
            ..crate::wireframe::Intersection::new(Reference::Plane(revolute), Reference::Plane(xy))
        }),
    );
    doc.add(
        "Project",
        FeatureKind::Projection(crate::wireframe::Projection {
            projected: vec![point.clone()],
            support: Reference::Plane(revolute),
            direction: Some(Reference::Plane(xy)),
            nearest: true,
            smooth: 0.2,
            smooth_curvature: true,
        }),
    );
    doc.add(
        "Boundary",
        FeatureKind::Boundary(crate::wireframe::Boundary {
            from: Reference::Sub(SubName::Face(on(Role::Side, 1))),
            propagation: crate::wireframe::Propagation::Point,
            limits: vec![Reference::Plane(sketch_id)],
            other_part: true,
        }),
    );
    for propagation in [
        crate::wireframe::Propagation::None,
        crate::wireframe::Propagation::Complete,
    ] {
        doc.add(
            "Boundary",
            FeatureKind::Boundary(crate::wireframe::Boundary {
                from: Reference::Sub(SubName::Face(on(Role::Side, 1))),
                propagation,
                limits: Vec::new(),
                other_part: false,
            }),
        );
    }
    doc.add(
        "Circle",
        FeatureKind::Circle(crate::wireframe::WireCircle {
            center: Some(point.clone()),
            support: Some(Reference::Plane(xy)),
            radius: 7.5,
            ..crate::wireframe::WireCircle::new(crate::wireframe::CircleMode::CenterRadius)
        }),
    );
    doc.add(
        "Circle",
        FeatureKind::Circle(crate::wireframe::WireCircle {
            elements: vec![point.clone(), Reference::Plane(sketch_id)],
            support: Some(Reference::Plane(xy)),
            whole: false,
            solution: 1,
            other_part: true,
            ..crate::wireframe::WireCircle::new(crate::wireframe::CircleMode::TwoElements)
        }),
    );
    for (mode, n) in [
        (crate::wireframe::CircleMode::ThreeElements, 3),
        (crate::wireframe::CircleMode::CenterElement, 1),
    ] {
        doc.add(
            "Circle",
            FeatureKind::Circle(crate::wireframe::WireCircle {
                center: (n == 1).then(|| point.clone()),
                elements: vec![Reference::Plane(sketch_id); n],
                support: Some(Reference::Plane(xy)),
                ..crate::wireframe::WireCircle::new(mode)
            }),
        );
    }
    doc.add(
        "Circle",
        FeatureKind::Circle(crate::wireframe::WireCircle {
            points: vec![point.clone(), point.clone(), point.clone()],
            ..crate::wireframe::WireCircle::new(crate::wireframe::CircleMode::ThreePoints)
        }),
    );
    // The operations: a join of two surfaces, an inverse, pieces of both kinds
    // and every motion.
    let extrude = doc
        .state
        .features
        .iter()
        .find(|f| matches!(f.kind, FeatureKind::SurfaceExtrude(_)))
        .map(|f| f.id)
        .unwrap();
    let join = doc.add(
        "Join",
        FeatureKind::Join(crate::operations::Join {
            elements: vec![Reference::Plane(extrude), Reference::Plane(revolute)],
            connexity: false,
            tangency: true,
            distance: 0.01,
            simplify: true,
            simplify_curved: false,
            left_out: vec![Reference::Sub(SubName::Face(on(Role::Side, 1)))],
            angle: 0.02,
        }),
    );
    doc.add(
        "Inverse",
        FeatureKind::Invert(crate::operations::Invert {
            element: Reference::Plane(join),
        }),
    );
    doc.add(
        "Healing",
        FeatureKind::Healing(crate::operations::Healing {
            elements: vec![Reference::Plane(extrude), Reference::Plane(revolute)],
            distance: 0.05,
            distance_objective: 0.002,
            partial: false,
            continuity: crate::operations::HealContinuity::Tangent,
            tangency_angle: 0.02,
            tangency_objective: 0.002,
            sharp: vec![Reference::Plane(extrude)],
            frozen: vec![Reference::Plane(revolute)],
            clean: true,
        }),
    );
    doc.add(
        "Healing",
        FeatureKind::Healing(crate::operations::Healing {
            elements: vec![Reference::Plane(extrude)],
            continuity: crate::operations::HealContinuity::Point,
            ..Default::default()
        }),
    );
    for (cells, index) in [(true, 0), (false, 1)] {
        doc.add(
            "Disassemble",
            FeatureKind::Disassemble(crate::operations::Disassemble {
                element: Reference::Plane(join),
                cells,
                index,
            }),
        );
    }
    use crate::operations::Motion;
    for motion in [
        Motion::Translation(crate::doc::Translation {
            mode: crate::doc::TranslationMode::Coordinates,
            direction: None,
            distance: 5.0,
            vector: glam::DVec3::new(1.0, 2.0, 3.0),
            points: Vec::new(),
        }),
        Motion::Rotation(crate::doc::Rotation {
            mode: crate::doc::RotationMode::AxisAngle,
            axis: Some(point.clone()),
            angle: 0.5,
            elements: Vec::new(),
        }),
        Motion::Symmetry(crate::doc::Symmetry {
            reference: Reference::Plane(xy),
        }),
        Motion::Scaling(crate::doc::Scaling {
            reference: Reference::Plane(xy),
            ratio: 2.0,
        }),
    ] {
        doc.add(
            "Translate",
            FeatureKind::Moved(crate::operations::Moved {
                element: Reference::Plane(join),
                motion,
            }),
        );
    }
    // Split: every field with a value that is not the default.
    doc.add(
        "Split",
        FeatureKind::Split(crate::cutting::Split {
            cutter: Some(crate::doc::Reference::Plane(xy)),
            other_side: true,
            more: vec![crate::pieces::SplitTool {
                id: 2,
                cutter: crate::doc::Reference::Sub(crate::naming::SubName::Face(on(Role::Side, 2))),
                other_side: true,
            }],
            all: true,
            gap: 1.5,
            bodies: vec![vec![], vec![0], vec![2]],
        }),
    );
    let of = doc.state.features.last().map_or(xy, |f| f.id);
    let behind = vec![2];
    doc.add(
        "Piece",
        FeatureKind::Piece(crate::pieces::Piece { of, behind }),
    );
    // Mould Halves: every field with a value that is not the default.
    doc.add(
        "MouldHalves",
        FeatureKind::MouldHalves(crate::mould_halves::MouldHalves {
            body: Some(xy),
            pull: Some(crate::doc::Reference::Plane(xy)),
            reversed: true,
            shrinkage: [1.5, 1.0, 2.0],
            times: true,
            walls: crate::mould_halves::Walls::Height,
            height: 7.0,
            surface: Some(crate::doc::Reference::Plane(xy)),
            round: true,
            side: 25.0,
            above: 35.0,
            below: 45.0,
        }),
    );
    for walls in [
        crate::mould_halves::Walls::Core,
        crate::mould_halves::Walls::Cavity,
    ] {
        doc.add(
            "MouldHalves",
            FeatureKind::MouldHalves(crate::mould_halves::MouldHalves {
                walls,
                ..Default::default()
            }),
        );
    }
    doc.add(
        "ThickSurface",
        FeatureKind::ThickSurface(crate::cutting::ThickSurface {
            corners: crate::cutting::Corners::Round,
            ..Default::default()
        }),
    );
    // Thick Surface: every field with a value that is not the default.
    doc.add(
        "ThickSurface",
        FeatureKind::ThickSurface(crate::cutting::ThickSurface {
            first: 2.5,
            second: 3.5,
            surface: Some(crate::doc::Reference::Plane(xy)),
            flip: true,
            others: vec![crate::cutting::FaceOffsets {
                face: on(Role::Side, 1),
                first: 1.5,
                second: 0.5,
            }],
            corners: crate::cutting::Corners::Mitred,
        }),
    );
    // Layup: every field with a value that is not the default.
    let on_xy = || Some(crate::doc::Reference::Plane(xy));
    let mut layup = crate::layup::Layup {
        surface: on_xy(),
        flip: true,
        // 0 degrees along a line of the sketch.
        direction: Some(made.point()),
        follow: true,
        slope: 12.0,
        solid: false,
        zero: crate::layup::ZeroBy::Round,
        turns: vec![crate::layup::TurnRow {
            at: [1.0, 2.0, 3.0],
            angle: 10.0,
        }],
        stacks: vec![crate::layup::NamedStack {
            name: "skin".into(),
            laminate: "[45/-45]".into(),
        }],
        slant: 30.0,
        border: 15.0,
        joint: 8.0,
        stagger: 20.0,
        places: 5,
        ..Default::default()
    };
    layup.add(1, 30.0);
    layup.plies[0].contour = on_xy();
    // Cut along curves, and straight at two angles.
    layup.plies[0].cut = Some(made.point());
    layup.plies[0].cut_angles = vec![0.0, 90.0];
    layup.plies[0].rule = Some("ball(0,0,0; 10)".into());
    layup.materials[0].toughness = Some([0.2, 0.8]);
    layup.materials[0].lamina.shrink = [0.0, -0.002];
    layup.materials[0].width = Some(600.0);
    layup.materials[0].cost = Some(1e-4);
    layup.materials[0].strains = layup.materials[0].strain_limits().ok();
    // A core with cells, and a layer that is the same in every direction.
    let core = layup.materials[0].clone();
    let even = core.clone();
    layup.materials.extend([core, even]);
    let last = layup.materials.len() - 1;
    layup.materials[last - 1].kind = crate::layup::PlyKind::Core;
    layup.materials[last - 1].core = Some(crate::layup::PlyCore {
        e3: 130.0,
        cell: Some(5.0),
    });
    layup.materials[last].kind = crate::layup::PlyKind::Even;
    layup.zones.push(crate::layup::ZoneRow {
        name: "Zone.1".into(),
        contour: on_xy(),
        laminate: "[0/90]s".into(),
        rule: Some("slab(0,0,0; 1,0,0; 5)".into()),
        cell: Some([1, 2]),
        strip: Some(0.1),
    });
    layup.net.curves = [on_xy(), on_xy()];
    layup.materials[0].more_widths = vec![600.0];
    // The same out of a solid: every field of it.
    let mut filled = layup.clone();
    filled.zero = crate::layup::ZeroBy::Radial;
    filled.out_of = Some(crate::layup::OutOf {
        solid: None,
        laminate: "[45/-45/0/90]".into(),
        inside: 1.0,
        smallest: 12.0,
        covered: true,
        squeeze: 0.05,
        left: 1.0,
        core: Some(crate::layup::OutOfCore {
            under: 6,
            least: 2.0,
            body: true,
        }),
    });
    layup.plies[0].back = 5.0;
    layup.table.push(crate::layup::TableRow {
        name: "Ply.1".into(),
        material: 1,
        angle: 45.0,
        zones: vec![0],
    });
    let orders = [
        crate::layup::Ending::Inner,
        crate::layup::Ending::Outer,
        crate::layup::Ending::Alternating,
    ];
    for (n, order) in orders.into_iter().enumerate() {
        layup.borders.push(crate::layup::BorderRow {
            order,
            single: true,
            lengths: vec![4.0],
            ..crate::layup::BorderRow::of([n, n + 1], 10.0)
        });
    }
    layup.keep_free = on_xy();
    layup.keep_margin = 3.0;
    layup.seams = Some(crate::layup::SeamRules {
        per_seam: 50.0,
        ..Default::default()
    });
    let first = doc.add("Layup", FeatureKind::Layup(Box::new(layup)));
    super::mirrored_layup::mirrored_layup(doc, xy, first);
    doc.add("Layup", FeatureKind::Layup(Box::new(filled)));
    // Close Surface: every field with a value that is not the default.
    doc.add(
        "CloseSurface",
        FeatureKind::CloseSurface(crate::cutting::CloseSurface {
            surface: Some(crate::doc::Reference::Plane(xy)),
        }),
    );
    // Split: every field with a value that is not the default.
    doc.add(
        "SurfaceSplit",
        FeatureKind::SurfaceSplit(crate::cutting::SurfaceSplit {
            as_it_is: true,
            element: Some(crate::doc::Reference::Plane(xy)),
            cutter: Some(crate::doc::Reference::Plane(xy)),
            other_side: true,
            more: vec![crate::cutting::SplitCut {
                cutter: crate::doc::Reference::Plane(xy),
                other_side: true,
            }],
            pieces: vec![crate::cutting::SplitPiece {
                sides: vec![true, false],
                at: [1.0, 2.0, 3.0],
            }],
        }),
    );
    // Trim: every field with a value that is not the default.
    doc.add(
        "Trim",
        FeatureKind::Trim(crate::cutting::Trim {
            first: Some(crate::doc::Reference::Plane(xy)),
            second: Some(crate::doc::Reference::Plane(xy)),
            other_first: true,
            other_second: true,
            more: vec![crate::cutting::TrimNext {
                element: crate::doc::Reference::Plane(xy),
                other_side: true,
                other_before: true,
            }],
            pieces: vec![crate::cutting::TrimPiece {
                element: 1,
                from: Some(0),
                to: Some(2),
                nth: 1,
            }],
        }),
    );
}

/// Primitives, laws, curves and surfaces of Surface Design.
pub(super) fn gsd(doc: &mut Document, made: &Made) {
    let Made { xy, .. } = *made;
    let point = made.point();
    // Sphere and Cylinder: a patch and a whole sphere, a cylinder with two
    // lengths and a mirrored one.
    doc.add(
        "Sphere",
        FeatureKind::Sphere(crate::gsd_primitive::GsdSphere {
            center: Some(point.clone()),
            radius: 12.5,
            ..Default::default()
        }),
    );
    doc.add(
        "Sphere",
        FeatureKind::Sphere(crate::gsd_primitive::GsdSphere {
            center: Some(point.clone()),
            whole: true,
            axis_system: Some(Reference::Plane(xy)),
            ..Default::default()
        }),
    );
    doc.add(
        "Cylinder",
        FeatureKind::Cylinder(crate::gsd_primitive::GsdCylinder {
            point: Some(point.clone()),
            direction: Some(Reference::Plane(xy)),
            radius: 6.0,
            first: 15.0,
            second: 5.0,
            mirrored: false,
        }),
    );
    doc.add(
        "Cylinder",
        FeatureKind::Cylinder(crate::gsd_primitive::GsdCylinder {
            point: Some(point.clone()),
            direction: Some(Reference::Plane(xy)),
            mirrored: true,
            ..Default::default()
        }),
    );
    // Helix and Spline: every helix value, a spline with both tangents and a
    // closed one.
    doc.add(
        "Helix",
        FeatureKind::Helix(crate::gsd_curve::GsdHelix {
            start: Some(point.clone()),
            axis: Some(Reference::Plane(xy)),
            pitch: 4.0,
            height: 18.0,
            clockwise: true,
            start_angle: 0.25,
            taper: 0.1,
            inward: true,
            kind: crate::gsd_curve::HelixType::HeightPitch,
            revolutions: 10.0,
            end_pitch: Some(6.0),
            ..Default::default()
        }),
    );
    doc.add(
        "Helix",
        FeatureKind::Helix(crate::gsd_curve::GsdHelix {
            start: Some(point.clone()),
            axis: Some(Reference::Plane(xy)),
            kind: crate::gsd_curve::HelixType::Parts,
            coils: crate::spring::pressure_spring(2.0, 10.0),
            profile: Some(point.clone()),
            ..Default::default()
        }),
    );
    doc.add(
        "Helix",
        FeatureKind::Helix(crate::gsd_curve::GsdHelix {
            start: Some(point.clone()),
            axis: Some(Reference::Plane(xy)),
            kind: crate::gsd_curve::HelixType::PitchRevolutions,
            revolutions: 3.5,
            ..Default::default()
        }),
    );
    doc.add(
        "Helix",
        FeatureKind::Helix(crate::gsd_curve::GsdHelix {
            start: Some(point.clone()),
            axis: Some(Reference::Plane(xy)),
            kind: crate::gsd_curve::HelixType::HeightRevolutions,
            revolutions: 2.0,
            ..Default::default()
        }),
    );
    doc.add(
        "Spline",
        FeatureKind::Spline(crate::gsd_curve::GsdSpline {
            points: vec![point.clone(), point.clone(), point.clone()],
            start_tangent: Some(Reference::Plane(xy)),
            end_tangent: Some(Reference::Plane(xy)),
            closed: false,
            tangents: vec![crate::gsd_curve::PointTangent {
                point: 1,
                direction: Reference::Plane(xy),
            }],
            support: Some(Reference::Plane(xy)),
            shapes: vec![crate::spline_shape::PointShape {
                point: 1,
                tension: 1.5,
                radius: Some(12.0),
            }],
            start_as: crate::spline_ways::SplineEnd::Tangent,
            end_as: crate::spline_ways::SplineEnd::Bend,
            ..Default::default()
        }),
    );
    for way in crate::spline_ways::SplineWay::ALL {
        doc.add(
            "Spline",
            FeatureKind::Spline(crate::gsd_curve::GsdSpline {
                points: vec![point.clone(), point.clone(), point.clone()],
                support: Some(Reference::Plane(xy)),
                way,
                degree: Some(5),
                parameter: Some(0.625),
                ..Default::default()
            }),
        );
    }
    doc.add(
        "Spline",
        FeatureKind::Spline(crate::gsd_curve::GsdSpline {
            points: vec![point.clone(), point.clone(), point.clone()],
            closed: true,
            ..Default::default()
        }),
    );
    // Parallel Curve.
    doc.add(
        "Parallel",
        FeatureKind::Parallel(crate::gsd_curve::GsdParallel {
            curve: Some(point.clone()),
            support: Some(Reference::Plane(xy)),
            distance: 7.5,
            reversed: true,
            geodesic: true,
            law: Some(point.clone()),
            both_sides: true,
            sharp: true,
            through: Some(point.clone()),
        }),
    );
    // Laws, Points Repetition and Connect Curve.
    doc.add("Law", FeatureKind::Law(crate::law::Law::default()));
    // Kept analyses.
    use crate::surface_check::{CheckKind, SurfaceCheck};
    for kind in [CheckKind::Draft, CheckKind::Curvature, CheckKind::Connect] {
        doc.add(
            "Analysis",
            FeatureKind::SurfaceCheck(SurfaceCheck {
                kind,
                elements: vec![xy],
                direction: Some(Reference::Plane(xy)),
                reversed: true,
                colours: 1,
                own_range: true,
                internal: true,
                reading: 1,
                from_distance: 0.01,
                from_angle: 0.02,
                from_jump: 5.0,
                limited: true,
                ..Default::default()
            }),
        );
    }
    use crate::skin_check::{LightKind, SkinCheck, SkinLimit, SkinRule};
    for (kind, light) in [
        (CheckKind::Distance, LightKind::Isophotes),
        (CheckKind::Light, LightKind::Isophotes),
        (CheckKind::Light, LightKind::Highlight),
        (CheckKind::Light, LightKind::Reflection),
        (CheckKind::Cuts, LightKind::Isophotes),
        (CheckKind::List, LightKind::Isophotes),
        (CheckKind::Heights, LightKind::Isophotes),
    ] {
        doc.add(
            "Analysis",
            FeatureKind::SurfaceCheck(SurfaceCheck {
                kind,
                elements: vec![xy],
                direction: Some(Reference::Plane(xy)),
                shown: true,
                skin: SkinCheck {
                    against: vec![xy],
                    both_ways: true,
                    light,
                    lamp: Some(point.clone()),
                    eye: Some(point.clone()),
                    rules: SkinRule::ALL
                        .map(|rule| SkinLimit {
                            rule,
                            limit: rule.preset().0,
                        })
                        .to_vec(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }
    doc.add(
        "Law",
        FeatureKind::Law(crate::law::Law {
            curves: Some(crate::law::LawCurves {
                reference: Some(point.clone()),
                definition: Some(point.clone()),
                scale: 0.5,
            }),
            ..Default::default()
        }),
    );
    doc.add(
        "Points Repetition",
        FeatureKind::PointRepetition(crate::law::PointRepetition {
            curve: Some(point.clone()),
            spacing: Some(7.5),
            ..Default::default()
        }),
    );
    let end = crate::law::ConnectEnd {
        curve: Some(point.clone()),
        point: Some(point.clone()),
        ..Default::default()
    };
    doc.add(
        "Connect",
        FeatureKind::ConnectCurve(crate::law::ConnectCurve {
            first: end.clone(),
            second: end.clone(),
            trim: true,
            base: Some(point.clone()),
        }),
    );
    doc.add(
        "Points Repetition",
        FeatureKind::PointRepetition(crate::law::PointRepetition {
            mode: crate::law::RepetitionMode::Formula,
            formal: crate::law::FormalKind::Real,
            last: 1.0,
            ..Default::default()
        }),
    );
    doc.add(
        "Connect",
        FeatureKind::ConnectCurve(crate::law::ConnectCurve {
            first: crate::law::ConnectEnd {
                continuity: crate::law::Continuity::Point,
                ..end.clone()
            },
            second: crate::law::ConnectEnd {
                continuity: crate::law::Continuity::Curvature,
                ..end.clone()
            },
            trim: false,
            base: None,
        }),
    );
    doc.add(
        "Connect",
        FeatureKind::ConnectCurve(crate::law::ConnectCurve {
            first: crate::law::ConnectEnd {
                continuity: crate::law::Continuity::CurvatureRate,
                ..end.clone()
            },
            second: end,
            trim: false,
            base: None,
        }),
    );
    // The shape tools.
    doc.add(
        "Network",
        FeatureKind::Network(crate::shaping::Network {
            first: vec![point.clone(), point.clone()],
            second: vec![point.clone(), point.clone()],
            supports: vec![point.clone()],
            tolerance: 0.25,
        }),
    );
    doc.add(
        "Corner",
        FeatureKind::Corner(crate::shaping::Corner {
            first: Some(point.clone()),
            second: Some(point.clone()),
            solution: 1,
            support: Some(point.clone()),
            own: vec![crate::wireframe::CornerRadius {
                point: 2,
                radius: 3.0,
            }],
            seen: Some(point.clone()),
            soft: true,
            ..Default::default()
        }),
    );
    doc.add(
        "Deform",
        FeatureKind::Deform(crate::shaping::Deform {
            element: Some(point.clone()),
            kind: crate::shaping::DeformKind::Cage,
            hold: crate::shaping::Hold::Point,
            ..Default::default()
        }),
    );
    for kind in crate::shaping::DeformKind::ALL {
        // Only the kind that reads them writes them.
        let cure = match kind {
            crate::shaping::DeformKind::Cure => crate::shaping::Cure {
                growth: [2.72, 60.1],
                cooled: 160.0,
                shrink: [0.1, 0.5],
                tool: 12.0,
                warmed: 100.0,
                measured: 0.02,
            },
            _ => crate::shaping::Cure::default(),
        };
        doc.add(
            "Deform",
            FeatureKind::Deform(crate::shaping::Deform {
                element: Some(point.clone()),
                skin: true,
                kind,
                axis: Some(point.clone()),
                direction: Some(point.clone()),
                center: Some(point.clone()),
                onto: Some(point.clone()),
                base: Some(point.clone()),
                stretch: true,
                sizes: [2.0, 1.0, 0.5],
                cage: vec![crate::shaping::CagePoint {
                    point: 13,
                    by: [1.0, 2.0, 3.0],
                }],
                cage_sides: [4, 3, 6],
                cage_local: true,
                cage_frame: Some(point.clone()),
                held: vec![point.clone()],
                hold: crate::shaping::Hold::Tangent,
                outline: Some(point.clone()),
                soft: 4.5,
                from: vec![point.clone()],
                to: vec![point.clone()],
                fades: true,
                cure,
                ..Default::default()
            }),
        );
    }
    doc.add(
        "Near",
        FeatureKind::Near(crate::shaping::Near {
            element: Some(point.clone()),
            near: Some(point.clone()),
            furthest: true,
        }),
    );
    doc.add(
        "Untrim",
        FeatureKind::Untrim(crate::shaping::Untrim {
            element: Some(point.clone()),
            more: vec![point.clone()],
            holes_only: true,
        }),
    );
    for round in [false, true] {
        doc.add(
            "Surface Pattern",
            FeatureKind::SurfacePattern(crate::shaping::SurfacePattern {
                element: Some(point.clone()),
                round,
                direction: Some(point.clone()),
                direction2: Some(point.clone()),
                whole_turn: round,
                staggered: !round,
                by: Some(if round {
                    crate::shaping::PatternBy::Points
                } else {
                    crate::shaping::PatternBy::Curve
                }),
                points: vec![point.clone()],
                anchor: Some(point.clone()),
                curve: Some(point.clone()),
                turning: true,
                left_out: vec![2],
                ..Default::default()
            }),
        );
    }
    // Sweep, Multi-sections Surface, Fill.
    for (i, kind) in [
        crate::gsd_surface::SweepType::Explicit,
        crate::gsd_surface::SweepType::Line,
        crate::gsd_surface::SweepType::CircleThreeGuides,
        crate::gsd_surface::SweepType::CircleCenterRadius,
        crate::gsd_surface::SweepType::LineDraft,
        crate::gsd_surface::SweepType::LineMiddle,
        crate::gsd_surface::SweepType::LineSurface,
        crate::gsd_surface::SweepType::LineCurve,
        crate::gsd_surface::SweepType::LineTangent,
        crate::gsd_surface::SweepType::CircleGuidesRadius,
        crate::gsd_surface::SweepType::CircleAngles,
        crate::gsd_surface::SweepType::CircleTangent,
        crate::gsd_surface::SweepType::CircleToSurface,
        crate::gsd_surface::SweepType::ConicTwoGuides,
        crate::gsd_surface::SweepType::ConicThreeGuides,
        crate::gsd_surface::SweepType::ConicFourGuides,
        crate::gsd_surface::SweepType::ConicFiveGuides,
    ]
    .into_iter()
    .enumerate()
    {
        doc.add(
            "Sweep",
            FeatureKind::Sweep(crate::gsd_surface::GsdSweep {
                kind,
                profile: Some(point.clone()),
                guide: Some(point.clone()),
                guide2: Some(point.clone()),
                guide3: Some(point.clone()),
                radius: 6.5,
                spine: Some(point.clone()),
                direction: Some(point.clone()),
                angle: 0.25,
                angle_end: 0.5,
                law: crate::gsd_surface::SweepLaw::ALL[i % 3],
                length1: 4.0,
                length2: 3.0,
                draft: 0.125,
                guide4: Some(point.clone()),
                guide5: Some(point.clone()),
                support: Some(point.clone()),
                support2: Some(point.clone()),
                parameter: 0.4,
                solution: 1,
                angle_by: Some(point.clone()),
                radius_by: Some(point.clone()),
                length1_by: Some(point.clone()),
                length2_by: Some(point.clone()),
                carry: crate::gsd_surface::ProfileCarry {
                    hold: crate::gsd_surface::HoldBy::ALL[i % 4],
                    width_only: true,
                    scale: 1.25,
                    scale_end: 0.75,
                    scale_law: crate::gsd_surface::SweepLaw::Linear,
                    scale_by: Some(point.clone()),
                    moved: true,
                    anchor: Some(point.clone()),
                    anchor2: Some(point.clone()),
                    leave_folds: true,
                },
                limit1: Some(point.clone()),
                limit2: Some(point.clone()),
                smooth: 0.05,
                draft_end: 0.375,
                draft_law: crate::gsd_surface::SweepLaw::SType,
                draft_by: Some(point.clone()),
                wall: true,
                parameter_by: Some(point.clone()),
                places: vec![crate::gsd_surface::SweepPlace {
                    at: point.clone(),
                    angle: 0.75,
                    radius: 8.5,
                }],
                lighter: 0.03,
                by_curve: true,
            }),
        );
    }
    doc.add(
        "Multi-sections Surface",
        FeatureKind::MultiSectionsSurface(crate::gsd_surface::GsdMultiSections {
            sections: vec![
                crate::gsd_surface::GsdSection::new(point.clone()),
                crate::gsd_surface::GsdSection {
                    curve: point.clone(),
                    closing: Some(2),
                    reversed: true,
                    tangent: Some(point.clone()),
                    curvature: true,
                    closing_at: Some(point.clone()),
                    tension: 1.5,
                },
            ],
            coupling: crate::doc::SectionCoupling::Vertices,
            guides: vec![point.clone()],
            spine: Some(point.clone()),
            past_start: true,
            past_end: true,
            couplings: vec![vec![point.clone(), point.clone()]],
            guide_supports: vec![point.clone()],
            guides_curved: true,
            smooth: 0.02,
            lighter: 0.04,
            unrolls: Some(crate::gsd_surface::Unrolls { pieces: Some(12) }),
        }),
    );
    for continuity in crate::gsd_surface::FillContinuity::ALL {
        doc.add(
            "Fill",
            FeatureKind::Fill(crate::gsd_surface::GsdFill {
                boundary: vec![point.clone(), point.clone()],
                supports: vec![point.clone()],
                continuity,
                passing: Some(point.clone()),
                more_passing: vec![point.clone()],
                sides: vec![crate::gsd_surface::FillSide {
                    curve: point.clone(),
                    support: Some(point.clone()),
                    continuity: Some(continuity),
                    tension: Some(1.75),
                }],
                one_face: true,
                tension: 0.75,
                light: Some(crate::gsd_surface::FillNet {
                    count: [5, 7],
                    degree: [2, 4],
                }),
                even: Some(crate::gsd_surface::EvenFill {
                    free: vec![point.clone()],
                    holes: vec![point.clone()],
                }),
                joint: true,
            }),
        );
    }
}
