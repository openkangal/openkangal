// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal, freeform and Generative Texture of the all-features document.

use super::Made;
use crate::doc::{Chamfer, ChamferObject, Document, FeatureId, FeatureKind};
use crate::implicit::SupportForm;
use crate::naming::{FaceName, Meet, Role};
use crate::sketch::ElementId;

/// Sheet metal and freeform.
pub(super) fn sheet_metal_and_freeform(doc: &mut Document, made: &Made) {
    let Made { sketch_id, .. } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    let point = made.point();
    // Sheet metal: the parameters (one per part) and both walls, every
    // field with a value that is not the default.
    doc.add_sheet_parameters(crate::doc::SheetMetalParameters {
        thickness: 1.5,
        bend_radius: 2.5,
        min_bend_radius: 0.5,
        k_factor: crate::doc::SmKFactor::Value(0.4),
        relief_l1: 1.25,
        relief_l2: 2.25,
        extremity: crate::doc::SmExtremity::Round,
        corner_relief: crate::doc::SmCornerRelief::TearDrop,
        corner_radius: Some(3.25),
        bends: Some(crate::doc::SmBendTable {
            shop: "Hall 2".into(),
            material: "S235".into(),
            rows: [
                (crate::workshop::Way::Length, 5.0),
                (crate::workshop::Way::Deduction, 3.0),
                (crate::workshop::Way::Factor, 0.4),
            ]
            .into_iter()
            .zip(["a", "b", "c"])
            .map(|((way, value), id)| crate::workshop::BendRow {
                id: id.into(),
                material: "S235".into(),
                thickness: 1.5,
                radius: 2.5,
                angle: 90.0,
                way,
                value,
                legs: crate::workshop::Legs::Outermost,
                die: Some(12.0),
                source: "strip".into(),
                date: "2026-12-30".into(),
            })
            .collect(),
            between: crate::workshop::Between::Nearest,
            outside: crate::doc::SmOutside::Part,
        }),
        k_formula: Some("0.3 + 0.01 * R / T".into()),
    })
    .unwrap();
    doc.add(
        "Wall",
        FeatureKind::SmWall(crate::doc::SmWall {
            sketch: Some(sketch_id),
            invert: true,
            position: crate::doc::SmSketchPosition::Middle,
            good: crate::doc::SmGoodSide::Top,
            line: Some(crate::doc::SmWallLine {
                length: 31.0,
                back: 7.0,
                stays: 2,
            }),
            radius: Some(3.0),
        }),
    );
    // A wall of the default sketch position (its other fields are
    // written above).
    doc.add("Wall", FeatureKind::SmWall(crate::doc::SmWall::new()));
    doc.add(
        "Wall",
        FeatureKind::SmWall(crate::doc::SmWall {
            good: crate::doc::SmGoodSide::Bottom,
            ..crate::doc::SmWall::new()
        }),
    );
    doc.add(
        "Wall On Edge",
        FeatureKind::SmWallOnEdge(crate::doc::SmWallOnEdge {
            edges: vec![Meet::new(vec![on(Role::Bend, 1), on(Role::Side, 1)])],
            height: 2.5,
            height_type: crate::doc::SmHeightType::InnerMould,
            angle: 0.5,
            clearance: 3.5,
            reverse: true,
            invert: true,
            radius: Some(3.0),
            k_factor: Some(crate::doc::SmKFactor::Din),
            limits: Some(crate::sheet_metal::SmLimits {
                start: 4.0,
                end: 5.0,
                relief: crate::sheet_metal::SmBendRelief::Square,
                way: crate::sheet_metal::SmLimitWay::Centred,
                width: 9.0,
                centre: 0.25,
                relief_depth: Some(1.75),
                relief_width: Some(1.25),
            }),
            place: crate::sheet_metal::SmBendPlace::Bend,
            ends: Some(crate::sheet_metal::SmEnds {
                start: 0.2,
                end: -0.3,
            }),
            up_to: Some(crate::sheet_metal::SmUpTo {
                face: Some(point.clone()),
                offset: 0.75,
            }),
            angle_by: Some(crate::sheet_metal::SmAngleBy {
                face: Some(point.clone()),
                square: true,
            }),
        }),
    );
    // A height type of the straight part (the other fields default).
    doc.add(
        "Wall On Edge",
        FeatureKind::SmWallOnEdge(crate::doc::SmWallOnEdge {
            height_type: crate::doc::SmHeightType::Straight,
            place: crate::sheet_metal::SmBendPlace::Outermost,
            ..crate::doc::SmWallOnEdge::new()
        }),
    );
    // Sheet metal cuts, flanges and bends.
    doc.add(
        "Cutout",
        FeatureKind::SmCutout(crate::doc::SmCutout {
            sketch: Some(sketch_id),
            over_bends: true,
            flat: Some(crate::doc::SmFlatHome {
                face: on(Role::Bend, 1),
                share: Some(0.25),
                origin: [1.0, 2.0],
                axis: [0.6, 0.8],
            }),
        }),
    );
    for shape in [
        crate::doc::SmCornerShape::Round,
        crate::doc::SmCornerShape::Cut,
    ] {
        doc.add(
            "Sheet Corners",
            FeatureKind::SmCorners(crate::doc::SmCorners {
                shape,
                size: 2.5,
                second: Some(3.5),
                all: true,
                openings: true,
                hollow: true,
                skip_below: 1.5,
                corners: vec![Meet::new(vec![on(Role::Side, 1), on(Role::Side, 2)])],
                fit: true,
            }),
        );
    }
    doc.add(
        "Wall Outline",
        FeatureKind::SmOutline(crate::doc::SmOutline {
            sketch: Some(sketch_id),
        }),
    );
    doc.add(
        "Flange",
        FeatureKind::SmFlange(crate::doc::SmFlange {
            shape: crate::doc::SmFlangeShape::Flange,
            edges: vec![Meet::new(vec![on(Role::Bend, 1), on(Role::Side, 1)])],
            length: 8.0,
            length_type: crate::doc::SmHeightType::Straight,
            angle: Some(1.0),
            reverse: true,
            radius: Some(2.0),
            k_factor: Some(crate::doc::SmKFactor::Din),
            limits: Some(crate::sheet_metal::SmLimits {
                start: 6.0,
                end: 7.0,
                relief: crate::sheet_metal::SmBendRelief::Round,
                way: crate::sheet_metal::SmLimitWay::FromStart,
                width: 8.0,
                ..Default::default()
            }),
            ends: Some(crate::sheet_metal::SmEnds {
                start: 0.1,
                end: 0.4,
            }),
            up_to: Some(crate::sheet_metal::SmUpTo {
                face: Some(point.clone()),
                offset: 0.5,
            }),
            hem: crate::sheet_metal::SmHemForm::Open,
            gap: Some(1.5),
            roll: Some(4.5),
            flat_length: Some(2.5),
        }),
    );
    // The other reliefs and bend line places.
    for relief in [
        crate::sheet_metal::SmBendRelief::Part,
        crate::sheet_metal::SmBendRelief::None,
    ] {
        let mut flange = crate::doc::SmFlange::new(crate::doc::SmFlangeShape::Flange);
        flange.limits = Some(crate::sheet_metal::SmLimits {
            start: 1.0,
            end: 0.0,
            relief,
            way: crate::sheet_metal::SmLimitWay::FromEnd,
            width: 5.0,
            ..Default::default()
        });
        doc.add("Flange", FeatureKind::SmFlange(flange));
    }
    let mut line = crate::doc::SmBendFromFlat::new();
    line.line = crate::sheet_metal::SmBendLine::End;
    doc.add("Bend From Flat", FeatureKind::SmBendFromFlat(line));
    let mut line = crate::doc::SmBendFromFlat::joggle(1.5, 2.0);
    line.line = crate::sheet_metal::SmBendLine::Outer;
    doc.add("Joggle", FeatureKind::SmBendFromFlat(line));
    for hem in [
        crate::sheet_metal::SmHemForm::Closed,
        crate::sheet_metal::SmHemForm::Rolled,
    ] {
        let mut flange = crate::doc::SmFlange::new(crate::doc::SmFlangeShape::Hem);
        flange.hem = hem;
        doc.add("Hem", FeatureKind::SmFlange(flange));
    }
    doc.add(
        "Close Corner",
        FeatureKind::SmClose(crate::doc::SmClose {
            ends: vec![Meet::new(vec![on(Role::Side, 1), on(Role::EndCap, 1)])],
            all: true,
            form: crate::sheet_metal::SmCloseForm::Over,
            cover: 0.5,
            swap: true,
            gap: 0.25,
        }),
    );
    for (size, other) in [
        (crate::doc::SmRollSize::Inner, None),
        (crate::doc::SmRollSize::Middle, Some(33.0)),
        (crate::doc::SmRollSize::Outer, None),
    ] {
        doc.add(
            "Rolled Wall",
            FeatureKind::SmRolled(crate::doc::SmRolled {
                sketch: Some(sketch_id),
                size,
                length: 45.0,
                back: 6.0,
                reverse: true,
                other,
                level: true,
                slit: 1.5,
                seam: 0.75,
                straight: [8.0, 9.0],
            }),
        );
    }
    doc.add(
        "Transition",
        FeatureKind::SmTransition(crate::doc::SmTransition {
            ends: [Some(sketch_id), None],
            folds: Some(6),
            radius: Some(3.5),
            seam: 0.4,
        }),
    );
    doc.add(
        "Sheet from Solid",
        FeatureKind::SmFromSolid(crate::doc::SmFromSolid {
            base: Some(on(Role::Side, 3)),
            open: vec![Meet::new(vec![on(Role::Side, 3), on(Role::Side, 4)])],
            radius: Some(2.75),
            gap: Some(0.35),
        }),
    );
    for form in crate::workshop::StampForm::ALL {
        let mut stamp = crate::doc::SmStamp::new(2.0);
        stamp.change_form(form, 2.0);
        stamp.sketch = Some(sketch_id);
        stamp.foot = form.has_foot().then_some(2.5);
        stamp.top = form.is_raised().then_some(1.5);
        let corners = matches!(
            form,
            crate::workshop::StampForm::Field | crate::workshop::StampForm::Louvre
        );
        stamp.corner = corners.then_some(14.0);
        stamp.gap = form.is_cut().then_some(0.3);
        stamp.turn = if form.is_long() { 0.5 } else { 0.0 };
        stamp.reverse = true;
        stamp.punch = Some("P 7".into());
        doc.add("Stamp", FeatureKind::SmStamp(stamp));
    }
    doc.add(
        "Sheet Mark",
        FeatureKind::SmMark(crate::doc::SmMark {
            sketch: Some(sketch_id),
            depth: 0.2,
            width: 0.75,
            areas: true,
            text: Some(crate::doc::SmMarkText {
                text: "A 12".into(),
                height: 7.0,
                turn: 0.25,
            }),
            reverse: true,
        }),
    );
    for shape in [
        crate::doc::SmFlangeShape::Hem,
        crate::doc::SmFlangeShape::TearDrop,
    ] {
        doc.add(
            "Hem",
            FeatureKind::SmFlange(crate::doc::SmFlange {
                length_type: crate::doc::SmHeightType::OuterMould,
                ..crate::doc::SmFlange::new(shape)
            }),
        );
    }
    doc.add(
        "Bend From Flat",
        FeatureKind::SmBendFromFlat(crate::doc::SmBendFromFlat {
            sketch: Some(sketch_id),
            angle: 1.0,
            reverse: true,
            flip_fixed: true,
            radius: Some(2.0),
            k_factor: Some(crate::doc::SmKFactor::Din),
            line: crate::sheet_metal::SmBendLine::Start,
            angles: vec![crate::sheet_metal::SmLineAngle {
                line: ElementId(3),
                angle: 2.0,
            }],
            step: Some(4.0),
        }),
    );
    // Freeform: every field with a value that is not the default.
    doc.add(
        "Rebuild",
        FeatureKind::Rebuild(crate::freeform::Rebuild {
            element: Some(point.clone()),
            count: [7, 5],
            degree: [4, 2],
            pins: [
                crate::freeform::FfPin::Free,
                crate::freeform::FfPin::Curvature,
            ],
            pin_boundary: false,
            within: Some(0.02),
            used_part: true,
        }),
    );
    doc.add(
        "Control Points",
        FeatureKind::ControlPoints(crate::freeform::ControlPoints {
            element: Some(point.clone()),
            net: [6, 5],
            edits: vec![crate::freeform::CpEdit {
                index: [2, 3],
                mode: crate::freeform::CpMode::MeshLines,
                law: crate::freeform::CpLaw::Bell,
                radius: 2,
                distance: 1.5,
                vector: [0.5, 1.0, 2.0],
                also: vec![crate::freeform::CpBox {
                    from: [1, 1],
                    to: [2, 2],
                }],
                apart: true,
                across: Some(crate::freeform::CpReach {
                    radius: 3,
                    law: crate::freeform::CpLaw::Linear,
                }),
                held: [1, 2, 0, 3],
                angle: 0.25,
                about: crate::freeform::CpAxis::Y,
                factors: [1.5, 1.0, 0.5],
                rounds: 7,
            }],
            symmetry: Some(point.clone()),
            half: Some(crate::freeform::CpHalf {
                plane: point.clone(),
                smooth: true,
            }),
            stages: vec![crate::freeform::CpStage {
                net: [5, 5],
                edits: [crate::freeform::CpAxis::X, crate::freeform::CpAxis::Z]
                    .map(|about| crate::freeform::CpEdit {
                        distance: 2.5,
                        about,
                        ..crate::freeform::CpEdit::default()
                    })
                    .into(),
                raise: [0, 1],
                knots: [vec![0.25], Vec::new()],
            }],
        }),
    );
    doc.add(
        "Match Curve",
        FeatureKind::MatchCurve(crate::freeform::MatchCurve {
            curve: Some(point.clone()),
            end: crate::freeform::FfEnd::Start,
            target: Some(point.clone()),
            order: crate::freeform::FfOrder::G3,
            keep_other: false,
            at: Some(point.clone()),
            other_way: true,
        }),
    );
    doc.add(
        "Match Surface",
        FeatureKind::MatchSurface(crate::freeform::MatchSurface {
            edge: Some(point.clone()),
            target: Some(point.clone()),
            order: crate::freeform::FfOrder::G1,
            keep_opposite: false,
            project_ends: true,
            edge2: Some(point.clone()),
            target2: Some(point.clone()),
            order2: Some(crate::freeform::FfOrder::G0),
            more: vec![crate::freeform::MatchSide {
                edge: Some(point.clone()),
                target: Some(point.clone()),
                order: Some(crate::freeform::FfOrder::G2),
            }],
            depth: Some(3),
            tension: 1.5,
            both: true,
        }),
    );
    // The other choices of the freeform enums.
    doc.add(
        "Rebuild",
        FeatureKind::Rebuild(crate::freeform::Rebuild {
            pins: [
                crate::freeform::FfPin::Position,
                crate::freeform::FfPin::Tangent,
            ],
            ..crate::freeform::Rebuild::default()
        }),
    );
    {
        use crate::freeform::{CpEdit, CpLaw, CpMode};
        let edit = |mode, law| CpEdit {
            index: [1, 1],
            mode,
            law,
            radius: 1,
            distance: 0.5,
            vector: [0.0, 0.0, 1.0],
            ..CpEdit::default()
        };
        doc.add(
            "Control Points",
            FeatureKind::ControlPoints(crate::freeform::ControlPoints {
                element: None,
                net: [4, 4],
                edits: vec![
                    edit(CpMode::StraightU, CpLaw::Constant),
                    edit(CpMode::StraightV, CpLaw::Constant),
                    edit(CpMode::Normal, CpLaw::Constant),
                    edit(CpMode::Plane, CpLaw::Linear),
                    edit(CpMode::Normal, CpLaw::Concave),
                    edit(CpMode::Plane, CpLaw::Convex),
                    edit(CpMode::Turn, CpLaw::Bell),
                    edit(CpMode::Scale, CpLaw::Bell),
                    edit(CpMode::Flatten, CpLaw::Bell),
                    edit(CpMode::Smooth, CpLaw::Bell),
                    edit(CpMode::Between, CpLaw::Bell),
                ],
                symmetry: None,
                half: None,
                stages: Vec::new(),
            }),
        );
    }
    doc.add(
        "Match Curve",
        FeatureKind::MatchCurve(crate::freeform::MatchCurve {
            order: crate::freeform::FfOrder::G0,
            ..crate::freeform::MatchCurve::default()
        }),
    );
    doc.add(
        "Match Surface",
        FeatureKind::MatchSurface(crate::freeform::MatchSurface::default()),
    );
}

/// Generative Texture and its conversion to a solid.
pub(super) fn texture(doc: &mut Document, made: &Made) {
    let Made {
        sketch_id, face, ..
    } = *made;
    // The Generative Texture features.
    {
        use crate::implicit::{FieldOp, ImplicitBody, MeshConversion, MeshMethod, Tpms};
        let fill = doc.add(
            "TPMS Fill",
            FeatureKind::Implicit(ImplicitBody::tpms_fill(
                Tpms::Diamond,
                Some(FeatureId(1)),
                8.0,
                1.0,
                2.0,
            )),
        );
        doc.add(
            "Shell Field",
            FeatureKind::Implicit(ImplicitBody {
                cell: 0.5,
                ..ImplicitBody::shell(Some(FeatureId(1)), 2.0)
            }),
        );
        doc.add(
            "Voxel Grid",
            FeatureKind::Implicit(ImplicitBody::voxel_grid(Some(FeatureId(1)), 2.0)),
        );
        for grid in kept_grids() {
            let origin = crate::implicit::GridOrigin {
                document: "Bracket".into(),
                study: "Topology.1".into(),
                stamp: "0123456789abcdef".into(),
            };
            let kept = ImplicitBody::from_grids(
                None,
                Vec::new(),
                Vec::new(),
                vec![grid.clone()],
                Some(origin.clone()),
            );
            let mut sized =
                ImplicitBody::tpms_fill(Tpms::Gyroid, Some(FeatureId(1)), 8.0, 1.0, 2.0);
            sized.size_by_field(grid, 3.0, Some(origin));
            for form in [SupportForm::Trees, SupportForm::Walls, SupportForm::Lattice] {
                let mut held = kept.clone();
                held.support = Some(supports_of(FeatureId(1), face, form));
                doc.add("Supports", FeatureKind::Implicit(held));
            }
            doc.add("Voxel Grid", FeatureKind::Implicit(kept));
            doc.add("TPMS Fill", FeatureKind::Implicit(sized));
        }
        doc.add(
            "Offset Field",
            FeatureKind::Implicit(ImplicitBody::offset(Some(FeatureId(1)), 1.0)),
        );
        for (op, t) in [
            (FieldOp::Union, Tpms::Diamond),
            (FieldOp::Subtract, Tpms::Gyroid),
            (FieldOp::Intersect, Tpms::SchwarzP),
            (FieldOp::Union, Tpms::Iwp),
            (FieldOp::Union, Tpms::Neovius),
            (FieldOp::Union, Tpms::Frd),
        ] {
            doc.add(
                "Field Boolean",
                FeatureKind::Implicit(ImplicitBody::boolean(
                    op,
                    Some(fill),
                    Some(FeatureId(1)),
                    0.5,
                )),
            );
            doc.add(
                "TPMS Fill",
                FeatureKind::Implicit(ImplicitBody::tpms_fill(
                    t,
                    Some(FeatureId(1)),
                    6.0,
                    0.8,
                    0.0,
                )),
            );
        }
        doc.add(
                "Implicit",
                FeatureKind::Implicit(ImplicitBody::graph(
                    r#"{"format":"kangal-implicit","version":1,"root":0,"nodes":[{"op":"sphere@1","radius":{"param":"Radius"}}]}"#.into(),
                    Vec::new(),
                    vec![crate::implicit::Param { name: "Radius".into(), value: 5.0 }],
                )),
            );
        doc.add(
            "Mesh Conversion",
            FeatureKind::MeshConversion(MeshConversion {
                source: Some(fill),
                tolerance: 0.2,
                method: MeshMethod::SurfaceNets,
            }),
        );
        doc.add(
            "Mesh Conversion",
            FeatureKind::MeshConversion(MeshConversion::default()),
        );
        // Graded fills and Lattice Fill: a TPMS graded linearly along a plane's
        // normal, a lattice by faces.
        use crate::implicit::{Grade, Grading, Lattice};
        let mut graded = ImplicitBody::tpms_fill(Tpms::Gyroid, Some(FeatureId(1)), 8.0, 1.0, 1.5);
        graded.set_grading(Grading {
            thickness: Grade::Linear,
            cell: Grade::Linear,
            direction: Some(crate::doc::Reference::Plane(FeatureId(2))),
            faces: Vec::new(),
        });
        // Its cells turned and moved.
        graded.set_placement("TurnX", 0.5);
        graded.set_placement("ShiftZ", 2.0);
        doc.add("TPMS Fill", FeatureKind::Implicit(graded));
        for l in Lattice::ALL {
            let mut lattice = ImplicitBody::lattice_fill(l, Some(FeatureId(1)), 8.0, 0.8, 0.3, 1.5);
            if l == Lattice::Octet {
                lattice.set_grading(Grading {
                    thickness: Grade::Faces,
                    cell: Grade::Constant,
                    direction: None,
                    faces: vec![face],
                });
            }
            doc.add("Lattice Fill", FeatureKind::Implicit(lattice));
        }
        // Keep-out zones: a bore face and a body.
        let mut kept = ImplicitBody::tpms_fill(Tpms::Diamond, Some(FeatureId(1)), 8.0, 1.0, 1.5);
        kept.set_keep_out(crate::implicit::KeepOut {
            faces: vec![face],
            bodies: vec![FeatureId(1)],
            open: vec![face],
        });
        let kept = doc.add("TPMS Fill", FeatureKind::Implicit(kept));
        // A fill by a rule: a share, cells round an axis.
        let mut ruled = ImplicitBody::tpms_fill(Tpms::Gyroid, Some(FeatureId(1)), 8.0, 1.0, 1.5);
        ruled.set_rule(crate::implicit::SHARE, 25.0);
        ruled.set_rule(crate::implicit::ROUND, 12.0);
        doc.add("TPMS Fill", FeatureKind::Implicit(ruled));
        // Surface Texture with every pattern and mapping, Image Texture and
        // Voronoi Fill.
        use crate::surface_texture::{StoredImage, SurfaceMap, SurfacePattern, TextureMap};
        let patterns = SurfacePattern::ALL
            .into_iter()
            .chain([SurfacePattern::Image]);
        // The image comes with Face UV: without one that is the default
        // and the whole mapping is left out of the file.
        for (pattern, map) in patterns.zip(
            [
                TextureMap::Planar,
                TextureMap::Cylindrical,
                TextureMap::Planar,
            ]
            .into_iter()
            .chain([TextureMap::FaceUv; 5]),
        ) {
            let mut texture = ImplicitBody::surface_texture(pattern, Some(FeatureId(1)));
            texture.grading.faces = vec![face];
            texture.surface = SurfaceMap {
                map,
                image: (pattern == SurfacePattern::Image)
                    .then(|| StoredImage::new("logo.png", b"\x89PNG\r\n\x1a\n")),
            };
            doc.add("Surface Texture", FeatureKind::Implicit(texture));
        }
        doc.add(
            "Voronoi Fill",
            FeatureKind::Implicit(ImplicitBody::voronoi_fill(
                Some(FeatureId(1)),
                6.0,
                0.8,
                3.0,
                1.2,
            )),
        );
        // A hole on it, in its set.
        let set = doc.container_of(kept);
        doc.add_to(
            set,
            "Hole",
            FeatureKind::Hole(crate::doc::Hole::new(sketch_id)),
        );
    }
    // Convert to Solid: every field with a value that is not the default,
    // and a chamfer on one of its facets (the role Facet).
    let converted = doc.add(
        "SolidConversion",
        FeatureKind::SolidConversion(crate::doc::SolidConversion {
            source: Some(FeatureId(1)),
            tolerance: 0.5,
            face_budget: 500,
            exact: false,
        }),
    );
    doc.add(
        "Chamfer",
        FeatureKind::Chamfer(Chamfer::new(vec![ChamferObject::Face(FaceName {
            feature: converted,
            role: Role::Facet,
            element: ElementId(1),
            piece: 0,
            instance: None,
            seen: None,
        })])),
    );
}

/// One kept voxel grid of each kind, a ball and a wall growing along x.
fn kept_grids() -> [crate::implicit::StoredGrid; 2] {
    use crate::implicit::{voxel, StoredGrid};
    let half = glam::DVec3::splat(6.0);
    let frame = voxel::Frame::around(-half, half, 1.0, 1).unwrap();
    let ball = voxel::Sparse::of(frame, 2.0, |p| p.length() - 5.0, &|| false).unwrap();
    let wall = voxel::Dense::of(frame, |p| (2.0 + 0.1 * p.x) as f32).unwrap();
    [
        StoredGrid::distance(&ball).unwrap(),
        StoredGrid::field(&wall).unwrap(),
    ]
}

/// Supports with every value set.
fn supports_of(
    body: FeatureId,
    face: FaceName,
    form: SupportForm,
) -> crate::implicit::SupportRecipe {
    use crate::implicit::{SupportMark, SupportRecipe, SupportSpot};
    let mark = |add, spot| SupportMark { add, face, spot };
    SupportRecipe {
        body,
        up: [0.0, 0.0, 1.0],
        form,
        angle: 0.8,
        pitch: 3.0,
        thick: 0.6,
        neck: 0.5,
        neck_height: 0.8,
        gap: 0.4,
        above: 0.2,
        below: 0.2,
        layer: 0.2,
        plate_only: true,
        keep_free: vec![face],
        marks: vec![
            mark(false, None),
            mark(
                true,
                Some(SupportSpot {
                    at: [1.0, 2.0],
                    radius: 3.0,
                }),
            ),
        ],
        made_for: vec![6.0, 8.0],
    }
}
