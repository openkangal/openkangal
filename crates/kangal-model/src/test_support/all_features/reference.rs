// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reference elements and axis systems of the all-features document.

use super::Made;
use crate::doc::{
    Document, Extrusion, FeatureId, FeatureKind, Limit, LimitType, Reference, Revolution,
};
use crate::naming::{Role, SubName};
use crate::sketch::{Sketch, SketchEntity, Support};
use glam::DVec2;

/// A geometrical set with a point, line and plane of every type.
pub(super) fn reference_elements(doc: &mut Document, made: &Made) {
    let Made {
        line, sketch_id, ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    // A reference plane in a body, a geometrical set with a point of each type,
    // every line and plane type, and a shaft about a reference line.
    {
        use crate::reference::{CurveMeasure, LineDef, PlaneDef, PointDef};
        let xy = Reference::Plane(FeatureId(1));
        let main = doc.main_body();
        let in_body = doc.add_to(
            main,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Offset {
                plane: xy.clone(),
                offset: 5.0,
                reversed: false,
            }),
        );
        let set = doc.add_geometrical_set();
        let add = |doc: &mut Document, base: &str, kind: FeatureKind| {
            Reference::Plane(doc.add_to(Some(set), base, kind))
        };
        let origin = add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Coordinates {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                reference: None,
            }),
        );
        let p = add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Coordinates {
                x: 10.0,
                y: 0.0,
                z: 0.0,
                reference: Some(origin.clone()),
            }),
        );
        let edge = Reference::Element {
            sketch: sketch_id,
            element: line,
        };
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::OnCurve {
                curve: edge.clone(),
                measure: CurveMeasure::Ratio,
                distance: 1.0,
                ratio: 0.5,
                reversed: true,
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::OnCurve {
                curve: edge.clone(),
                measure: CurveMeasure::Distance,
                distance: 1.0,
                ratio: 0.5,
                reversed: false,
            }),
        );
        let q = add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::OnPlane {
                plane: xy.clone(),
                h: 0.0,
                v: 10.0,
                reference: Some(p.clone()),
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Center {
                element: Reference::Sub(SubName::Face(on(Role::Side, 2))),
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Between {
                first: origin.clone(),
                second: p.clone(),
                ratio: 0.5,
                reversed: false,
            }),
        );
        let l = add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::PointPoint {
                first: origin.clone(),
                second: p.clone(),
                start: 0.0,
                end: 0.0,
                length: crate::reference::LineLength::InfiniteStart,
                mirrored: true,
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::PointDirection {
                point: q.clone(),
                direction: xy.clone(),
                start: 0.0,
                end: 20.0,
                length: crate::reference::LineLength::Infinite,
                mirrored: true,
                reversed: false,
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::Normal {
                point: q.clone(),
                surface: xy.clone(),
                start: -5.0,
                end: 5.0,
                length: crate::reference::LineLength::InfiniteStart,
                mirrored: true,
                reversed: true,
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::ParallelThroughPoint {
                plane: Reference::Plane(in_body),
                point: q.clone(),
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Angle {
                axis: l.clone(),
                plane: xy.clone(),
                angle: 0.5,
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::ThreePoints {
                first: origin.clone(),
                second: p.clone(),
                third: q.clone(),
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::TwoLines {
                first: l.clone(),
                second: edge.clone(),
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::PointLine {
                point: q,
                line: l.clone(),
            }),
        );
        // Tangent to the side of the pad.
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Tangent {
                surface: Reference::Sub(SubName::Face(on(Role::Side, 2))),
                point: p.clone(),
            }),
        );
        // The curve, equation and mean modes.
        let arc = Reference::Sub(SubName::Edge(
            vec![on(Role::Side, 2), on(Role::EndCap, 1)].into(),
        ));
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::TangentOnCurve {
                curve: arc.clone(),
                direction: xy.clone(),
                other: true,
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::OnSurface {
                surface: xy.clone(),
                direction: Some(edge.clone()),
                distance: 7.5,
                reference: Some(p.clone()),
                across: Some(-2.5),
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::AngleToCurve {
                curve: edge.clone(),
                support: Some(xy.clone()),
                point: p.clone(),
                angle: 1.25,
                start: -5.0,
                end: 15.0,
                length: crate::reference::LineLength::InfiniteEnd,
                mirrored: true,
                reversed: false,
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::TangentToCurve {
                curve: arc.clone(),
                point: p.clone(),
                start: 0.0,
                end: 20.0,
                length: crate::reference::LineLength::Infinite,
                mirrored: true,
                reversed: true,
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::Bitangent {
                first: arc.clone(),
                second: p.clone(),
                solution: 2,
                start: 1.0,
                end: 2.0,
                length: crate::reference::LineLength::InfiniteEnd,
                mirrored: true,
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::Bisecting {
                first: edge.clone(),
                second: arc.clone(),
                point: None,
                other: true,
                start: 0.0,
                end: 30.0,
                length: crate::reference::LineLength::Infinite,
                mirrored: true,
                reversed: false,
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::NormalToCurve {
                curve: arc.clone(),
                point: None,
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Equation {
                a: 1.0,
                b: 0.0,
                c: 1.0,
                d: 10.0,
                point: Some(origin.clone()),
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::MeanThroughPoints {
                points: vec![origin.clone(), p.clone(), arc.clone(), edge.clone()],
            }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::ThroughCurve { curve: arc.clone() }),
        );
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Between {
                first: xy.clone(),
                second: Reference::Plane(in_body),
                ratio: 0.25,
            }),
        );
        // A set nested in the set, with a point.
        let inner = doc.add_set_in(Some(set));
        doc.add_to(
            Some(inner),
            "Point",
            FeatureKind::RefPoint(PointDef::Coordinates {
                x: 0.0,
                y: 0.0,
                z: 1.0,
                reference: None,
            }),
        );
        // External references (design in context, in-context.md): a
        // linked plane and line, an isolated point.
        let element =
            SubName::Vertex(vec![on(Role::Side, 1), on(Role::Side, 2), on(Role::EndCap, 1)].into());
        let link = crate::in_context::Link {
            product: "product-id".into(),
            instance: vec![2],
            source: vec![1],
            document: "source-part-id".into(),
            feature: FeatureId(3),
            element: Some(element),
            offer: Some(crate::in_context::OfferRef {
                id: 1,
                name: "Seat".into(),
            }),
            frozen: true,
            taken: Some("2027-01-31".into()),
        };
        add(
            doc,
            "Plane",
            FeatureKind::RefPlane(PlaneDef::Explicit {
                origin: [0.0, 0.0, 10.0],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
                link: Some(link.clone()),
            }),
        );
        add(
            doc,
            "Line",
            FeatureKind::RefLine(LineDef::Explicit {
                start: [0.0, 0.0, 0.0],
                end: [10.0, 0.0, 0.0],
                link: Some(link),
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Explicit {
                at: [5.0, 5.0, 0.0],
                link: None,
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Middle {
                face: Reference::Plane(FeatureId(1)),
                whole: true,
            }),
        );
        add(
            doc,
            "Point",
            FeatureKind::RefPoint(PointDef::Nearest {
                first: Reference::Plane(FeatureId(1)),
                second: Reference::Plane(FeatureId(2)),
            }),
        );
        let Reference::Plane(axis_line) = l else {
            unreachable!()
        };
        let shaft = doc.add_to(
            main,
            "Shaft",
            FeatureKind::Shaft(Revolution {
                axis_line: Some(axis_line),
                ..Revolution::new(sketch_id, line)
            }),
        );
        let _ = shaft;
    }
}

/// Axis systems and what refers to them; a sketch with linked elements.
pub(super) fn axis_systems_and_links(doc: &mut Document, made: &Made) {
    let Made {
        xy,
        line,
        sketch_id,
        ..
    } = *made;
    let on = |role: Role, element: u32| made.on(role, element);
    // An axis system on a point with all three axes given, one default, a
    // scaling about its plane, a shaft about its axis, a sketch on its plane, a
    // pad up to it, a user pattern, a circular pattern with crowns and patterns
    // keeping their specifications.
    {
        use crate::reference::{AxisSystemDef, FramePart, FrameRef};
        let main = doc.main_body();
        let point = doc.add_to(
            main,
            "Point",
            FeatureKind::RefPoint(crate::reference::PointDef::Coordinates {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                reference: None,
            }),
        );
        let sys = doc.add_to(
            main,
            "Axis System",
            FeatureKind::AxisSystem(AxisSystemDef::Standard {
                origin: Some(Reference::Plane(point)),
                x: Some(Reference::Frame(FrameRef::origin(FramePart::X))),
                y: Some(Reference::Frame(FrameRef::origin(FramePart::Y))),
                z: Some(Reference::Frame(FrameRef::origin(FramePart::Z))),
                reversed: [false, false, false],
            }),
        );
        doc.add_to(
            main,
            "Axis System",
            FeatureKind::AxisSystem(AxisSystemDef::Standard {
                origin: None,
                x: None,
                y: None,
                z: None,
                reversed: [true, true, false],
            }),
        );
        // An axis system under the Axis Systems node:
        // `add` puts it there.
        doc.add(
            "Axis System",
            FeatureKind::AxisSystem(AxisSystemDef::Standard {
                origin: None,
                x: None,
                y: None,
                z: None,
                reversed: [false, false, true],
            }),
        );
        doc.add(
            "Axis System",
            FeatureKind::AxisSystem(AxisSystemDef::Euler {
                origin: Some(Reference::Plane(point)),
                at: [4.0, 5.0, 6.0],
                angles: [0.1, 0.2, 0.3],
            }),
        );
        doc.add_to(
            main,
            "Scaling",
            FeatureKind::Scaling(crate::doc::Scaling {
                reference: Reference::Frame(FrameRef::of(sys, FramePart::Xy)),
                ratio: 1.5,
            }),
        );
        doc.add_to(
            main,
            "Shaft",
            FeatureKind::Shaft(Revolution {
                axis_frame: Some(FrameRef::of(sys, FramePart::X)),
                ..Revolution::new(sketch_id, line)
            }),
        );
        let on_frame = doc.add_to(
            main,
            "Sketch",
            FeatureKind::Sketch(Sketch::new(Support::Frame {
                system: sys,
                part: FramePart::Yz,
            })),
        );
        let mut up_to = Extrusion::new(on_frame, 5.0);
        up_to.first = Limit {
            kind: LimitType::UpToPlane,
            length: 0.0,
            target: Some(Support::Frame {
                system: sys,
                part: FramePart::Zx,
            }),
            offset: 0.0,
        };
        let up_to_pad = doc.add_to(main, "Pad", FeatureKind::Pad(up_to));
        doc.add_to(
            main,
            "UserPattern",
            FeatureKind::UserPattern(crate::doc::UserPattern {
                positions: Some(sketch_id),
                anchor: Some(Reference::Frame(FrameRef::of(sys, FramePart::Origin))),
                objects: vec![up_to_pad],
                skipped: vec![2],
                keep_specs: true,
                ..crate::doc::UserPattern::new()
            }),
        );
        // Places of its own, copies that change and miss.
        let places = [
            crate::doc::Places::Fill(crate::doc::FillPlaces {
                face: Some(Reference::Plane(FeatureId(1))),
                kind: crate::doc::FillKind::Hexagon,
                to_middle: true,
                angle: 0.5,
                centred: true,
                ..crate::doc::FillPlaces::default()
            }),
            crate::doc::Places::Table(crate::doc::TablePlaces {
                text: "x,y\n10,20\n".to_owned(),
                file: Some("places.csv".to_owned()),
                plane: Some(Reference::Plane(FeatureId(1))),
            }),
            crate::doc::Places::Fill(crate::doc::FillPlaces {
                kind: crate::doc::FillKind::Rings,
                ..crate::doc::FillPlaces::default()
            }),
            crate::doc::Places::Fill(crate::doc::FillPlaces::default()),
        ];
        let ways = [
            crate::doc::GrowWay::By(1.0),
            crate::doc::GrowWay::Times(1.5),
            crate::doc::GrowWay::List(vec![1.0, 2.0]),
            crate::doc::GrowWay::Formula("v0 + k".to_owned()),
        ];
        let sizes = ways.map(|way| crate::doc::Growth {
            feature: up_to_pad,
            path: "FirstLimit\\Length".to_owned(),
            way,
            columns: true,
        });
        for (places, on_miss) in places
            .into_iter()
            .zip([crate::doc::OnMiss::Name, crate::doc::OnMiss::Fail].repeat(2))
        {
            let rules = crate::doc::CopyRules {
                sizes: sizes.to_vec(),
                on_miss,
            };
            let pattern = crate::doc::UserPattern {
                objects: vec![up_to_pad],
                places: Some(places),
                rules,
                ..crate::doc::UserPattern::new()
            };
            doc.add_to(main, "UserPattern", FeatureKind::UserPattern(pattern));
        }
        let mut growing = crate::doc::RectPattern::new();
        growing.first.stretch = Some(crate::doc::Stretch::By(2.0));
        growing.second.stretch = Some(crate::doc::Stretch::Times(1.1));
        growing.rules.on_miss = crate::doc::OnMiss::Remove;
        doc.add_to(main, "RectPattern", FeatureKind::RectPattern(growing));
        // A user pattern placed by its centre of gravity.
        doc.add_to(
            main,
            "UserPattern",
            FeatureKind::UserPattern(crate::doc::UserPattern {
                positions: Some(sketch_id),
                anchor: None,
                objects: vec![up_to_pad],
                skipped: Vec::new(),
                keep_specs: false,
                ..crate::doc::UserPattern::new()
            }),
        );
        let mut rect = crate::doc::RectPattern::new();
        rect.first.reference = Some(Reference::Frame(FrameRef::origin(FramePart::Z)));
        rect.objects = vec![up_to_pad];
        rect.keep_specs = true;
        // Position of Object in Pattern.
        rect.first.row = 2;
        doc.add_to(main, "RectPattern", FeatureKind::RectPattern(rect));
        for mode in crate::doc::CrownMode::ALL {
            doc.add_to(
                main,
                "CircPattern",
                FeatureKind::CircPattern(crate::doc::CircPattern {
                    axis: Some(Reference::Frame(FrameRef::of(sys, FramePart::Z))),
                    crown: crate::doc::Crown {
                        circles: 2,
                        mode,
                        spacing: 15.0,
                        thickness: 30.0,
                        radial_alignment: false,
                        row: 2,
                    },
                    keep_specs: true,
                    row: 2,
                    objects: vec![up_to_pad],
                    ..crate::doc::CircPattern::new()
                }),
            );
        }
        // Kept measures: an item on the body, between a point and an axis of
        // the axis system.
        use crate::measure::{MeasureDef, MeasureMode};
        if let Some(body) = main {
            doc.add_to(
                main,
                "Measure",
                FeatureKind::Measure(MeasureDef::new(
                    MeasureMode::Item,
                    vec![Reference::Plane(body)],
                )),
            );
        }
        doc.add_to(
            main,
            "Measure",
            FeatureKind::Measure(MeasureDef {
                mode: MeasureMode::Between,
                references: vec![
                    Reference::Plane(point),
                    Reference::Frame(FrameRef::of(sys, FramePart::Z)),
                ],
                selection: [
                    crate::measure::Selection::Center,
                    crate::measure::Selection::Infinite,
                ],
                reach: Default::default(),
                axes: Some(Reference::Plane(sys)),
                after: main,
                values: [("Distance".to_owned(), 12.5)].into(),
            }),
        );
        if let Some(body) = main {
            doc.add_to(
                main,
                "Measure",
                FeatureKind::Measure(MeasureDef {
                    selection: [
                        crate::measure::Selection::Any,
                        crate::measure::Selection::Middle,
                    ],
                    reach: crate::measure::MeasureReach::Greatest,
                    ..MeasureDef::new(
                        MeasureMode::Between,
                        vec![Reference::Plane(point), Reference::Plane(body)],
                    )
                }),
            );
        }
    }
    // A sketch with a projected edge and an intersected plane, linked.
    {
        use crate::sketch::{ElementRole, LinkKind};
        let mut linked = Sketch::new(Support::Plane(xy));
        linked.add_linked(
            SketchEntity::Line {
                a: DVec2::new(0.0, 0.0),
                b: DVec2::new(10.0, 0.0),
            },
            ElementRole::Construction,
            LinkKind::Projection,
            Reference::Sub(SubName::Edge(
                vec![on(Role::EndCap, 1), on(Role::Side, 2)].into(),
            )),
        );
        linked.add_linked(
            SketchEntity::Line {
                a: DVec2::new(0.0, -100.0),
                b: DVec2::new(0.0, 100.0),
            },
            ElementRole::Standard,
            LinkKind::Intersection,
            Reference::Plane(FeatureId(2)),
        );
        linked.add_linked(
            SketchEntity::Circle {
                center: DVec2::new(4.0, 5.0),
                radius: 3.0,
            },
            ElementRole::Standard,
            LinkKind::Silhouette,
            Reference::Sub(SubName::Face(on(Role::Side, 3))),
        );
        let main = doc.main_body();
        doc.add_to(main, "Sketch", FeatureKind::Sketch(linked));
    }
}
