// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes, transformations, bodies and patterns of the all-features document.

use super::{p, Bodies, Made};
use crate::doc::{
    Document, Extrusion, FeatureId, FeatureKind, Limit, LimitType, Reference, Rotation, Symmetry,
    Translation, TranslationMode,
};
use crate::naming::{FaceName, Role, SubName};
use crate::sketch::{ElementId, Sketch, SketchEntity, Support};

/// Holes and transformations. Returns the positioning sketch.
pub(super) fn holes_and_moves(doc: &mut Document, made: &Made) -> FeatureId {
    let Made {
        xy,
        line,
        sketch_id,
        target_plane,
        ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    // A hole of every non-default value, on its positioning sketch.
    let mut place = Sketch::new(Support::Plane(xy));
    place.add(SketchEntity::Point { p: p(5.0, 2.0) });
    let place = doc.add("Sketch", FeatureKind::Sketch(place));
    doc.add(
        "Hole",
        FeatureKind::Hole(crate::doc::Hole {
            kind: crate::doc::HoleType::Counterdrilled,
            limit: Limit {
                kind: LimitType::UpToPlane,
                length: 0.0,
                target: target_plane,
                offset: -1.0,
            },
            bottom: crate::doc::HoleBottom::V,
            reversed: true,
            anchor_middle: true,
            direction: Some(Reference::Plane(xy)),
            thread: crate::doc::Thread {
                threaded: true,
                standard: crate::doc::ThreadStandard::MetricCoarse,
                diameter: 12.0,
                pitch: 1.75,
                ..Default::default()
            },
            ..crate::doc::Hole::new(place)
        }),
    );
    // The other types (and the flat bottom) on the same sketch.
    for kind in [
        crate::doc::HoleType::Simple,
        crate::doc::HoleType::Tapered,
        crate::doc::HoleType::Counterbored,
        crate::doc::HoleType::Countersunk,
    ] {
        doc.add(
            "Hole",
            FeatureKind::Hole(crate::doc::Hole {
                kind,
                ..crate::doc::Hole::new(place)
            }),
        );
    }
    let edge = SubName::Edge(vec![on(Role::Side, 1), on(Role::EndCap, 1)].into());
    let vertex =
        SubName::Vertex(vec![on(Role::Side, 1), on(Role::Side, 2), on(Role::EndCap, 1)].into());
    doc.add(
        "Translate",
        FeatureKind::Translation(Translation {
            mode: TranslationMode::Direction,
            direction: Some(Reference::Sub(edge.clone())),
            distance: -4.0,
            vector: glam::DVec3::ZERO,
            points: Vec::new(),
        }),
    );
    doc.add(
        "Translate",
        FeatureKind::Translation(Translation {
            mode: TranslationMode::Coordinates,
            direction: None,
            distance: 0.0,
            vector: glam::DVec3::new(1.0, 2.0, 3.0),
            points: Vec::new(),
        }),
    );
    // Point to Point.
    doc.add(
        "Translate",
        FeatureKind::Translation(Translation {
            mode: TranslationMode::PointToPoint,
            direction: None,
            distance: 0.0,
            vector: glam::DVec3::ZERO,
            points: vec![
                Reference::Sub(vertex.clone()),
                Reference::Plane(FeatureId(0)),
            ],
        }),
    );
    doc.add(
        "Rotate",
        FeatureKind::Rotation(Rotation {
            mode: crate::doc::RotationMode::AxisAngle,
            axis: Some(Reference::Element {
                sketch: sketch_id,
                element: line,
            }),
            angle: 0.25,
            elements: Vec::new(),
        }),
    );
    doc.add(
        "Rotate",
        FeatureKind::Rotation(Rotation {
            mode: crate::doc::RotationMode::AxisAngle,
            axis: Some(Reference::Sub(SubName::Face(on(Role::Side, 3)))),
            angle: -1.0,
            elements: Vec::new(),
        }),
    );
    // Axis-Two Elements and Three Points.
    doc.add(
        "Rotate",
        FeatureKind::Rotation(Rotation {
            mode: crate::doc::RotationMode::AxisTwoElements,
            axis: Some(Reference::Sub(edge.clone())),
            angle: 0.0,
            elements: vec![
                Reference::Sub(vertex.clone()),
                Reference::Plane(FeatureId(1)),
            ],
        }),
    );
    doc.add(
        "Rotate",
        FeatureKind::Rotation(Rotation {
            mode: crate::doc::RotationMode::ThreePoints,
            axis: None,
            angle: 0.0,
            elements: vec![
                Reference::Sub(vertex.clone()),
                Reference::Element {
                    sketch: sketch_id,
                    element: line,
                },
                Reference::Plane(FeatureId(0)),
            ],
        }),
    );
    doc.add(
        "Symmetry",
        FeatureKind::Symmetry(Symmetry {
            reference: Reference::Plane(FeatureId(2)),
        }),
    );
    doc.add(
        "Symmetry",
        FeatureKind::Symmetry(Symmetry {
            reference: Reference::Sub(vertex),
        }),
    );
    place
}

/// Sketches on faces, bodies with their boolean features, patterns.
pub(super) fn bodies_and_patterns(doc: &mut Document, made: &Made) -> Bodies {
    let Made {
        xy,
        line,
        sketch_id,
        pad_id,
        ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    let on_face = Sketch::new(Support::Face(FaceName {
        feature: pad_id,
        role: Role::StartCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    }));
    let face_sketch = doc.add("Sketch", FeatureKind::Sketch(on_face));
    let mut second = Sketch::new(Support::Face(FaceName {
        feature: pad_id,
        role: Role::EndCap,
        element: ElementId(2),
        piece: 0,
        instance: None,
        seen: None,
    }));
    second.positioning = Some(Box::new(crate::sketch_positioning::Positioning {
        origin: Some(crate::doc::Reference::Plane(xy)),
        along: Some(crate::doc::Reference::Plane(xy)),
        along_v: true,
        origin_middle: true,
        origin_cross: Some(crate::doc::Reference::Plane(xy)),
        along_trace: true,
        origin_centre: true,
        along_normal: true,
        fixed: Some([[1.0, 2.0, 3.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]),
        swap: true,
        reverse_h: true,
        reverse_v: true,
    }));
    doc.add("Sketch", FeatureKind::Sketch(second));
    // A sketch on the plane tangent to a side face at a point (a hole's
    // positioning sketch on a curved face).
    doc.add(
        "Sketch",
        FeatureKind::Sketch(Sketch::new(Support::TangentAt {
            face: FaceName {
                feature: pad_id,
                role: Role::Side,
                element: ElementId(1),
                piece: 0,
                instance: None,
                seen: None,
            },
            at: [5.0, 0.0, 2.0],
        })),
    );
    doc.feature_mut(face_sketch).unwrap().hidden = true;
    // Bodies: four more, each operated by one boolean feature, and the last one
    // in work.
    let mut bodies = Vec::new();
    for _ in 0..5 {
        let body = doc.add_body();
        doc.set_in_work(body);
        doc.add("Pad", FeatureKind::Pad(Extrusion::new(sketch_id, 1.0)));
        bodies.push(body);
    }
    let part = doc.main_body().unwrap();
    for (op, body) in crate::doc::BooleanOp::ALL.into_iter().zip(&bodies) {
        doc.add_to(Some(part), op.base(), op.kind(*body));
    }
    // Patterns: a rectangular pattern of a pocket in both directions with a
    // removed instance, circular patterns of the current solid in every mode, a
    // mirror, a sketch on a copy's face.
    let pocket_id = doc
        .state
        .features
        .iter()
        .find(|f| matches!(f.kind, FeatureKind::Pocket(_)))
        .unwrap()
        .id;
    doc.set_in_work(part);
    let mut rect = crate::doc::RectPattern::new();
    rect.first.reference = Some(Reference::Plane(FeatureId(2)));
    rect.first.mode = crate::doc::SpacingMode::InstancesLength;
    rect.second = crate::doc::PatternDirection {
        mode: crate::doc::SpacingMode::SpacingLength,
        reference: Some(Reference::Sub(SubName::Face(on(Role::Side, 2)))),
        reversed: true,
        ..crate::doc::PatternDirection::new(2)
    };
    rect.objects = vec![pocket_id];
    rect.skipped = vec![2];
    let rect_id = doc.add("RectPattern", FeatureKind::RectPattern(rect));
    doc.add(
        "RectPattern",
        FeatureKind::RectPattern(crate::doc::RectPattern::new()),
    );
    for mode in crate::doc::AngularMode::ALL {
        doc.add(
            "CircPattern",
            FeatureKind::CircPattern(crate::doc::CircPattern {
                mode,
                axis: Some(Reference::Element {
                    sketch: sketch_id,
                    element: line,
                }),
                reversed: true,
                ..crate::doc::CircPattern::new()
            }),
        );
    }
    doc.add(
        "Mirror",
        FeatureKind::Mirror(crate::doc::Mirror {
            element: Reference::Plane(FeatureId(3)),
            objects: Vec::new(),
            sheet: true,
        }),
    );
    doc.add(
        "Sketch",
        FeatureKind::Sketch(Sketch::new(Support::Face(
            on(Role::EndCap, 1).copied(rect_id, 3),
        ))),
    );
    Bodies {
        face_sketch,
        bodies,
        rect_id,
    }
}
