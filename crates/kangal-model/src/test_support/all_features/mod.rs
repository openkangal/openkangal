// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document that uses everything the format describes: this file makes its
//! first sketch and calls one function per family of features.

mod document;
mod freeform;
mod holes_patterns;
mod imported;
mod mirrored_layup;
mod part_notes;
mod part_options;
mod reference;
mod shape_edits;
mod solids;
mod surfaces;

use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::naming::{FaceName, Role};
use crate::sketch::ConstraintKind as K;
use crate::sketch::{ElementId, ElementRole, Ref, Sketch, SketchEntity, Support};
use glam::DVec2;

/// What the parts of the document refer to of the ones before.
struct Made {
    xy: FeatureId,
    line: ElementId,
    sketch_id: FeatureId,
    pad_id: FeatureId,
    target_plane: Option<Support>,
    face: FaceName,
}

impl Made {
    /// A face of the pad.
    fn on(&self, role: Role, element: u32) -> FaceName {
        let pad_id = self.pad_id;
        FaceName {
            feature: pad_id,
            role,
            element: ElementId(element),
            piece: 0,
            instance: None,
            seen: None,
        }
    }

    /// The first line of the sketch, as an element to refer to.
    fn point(&self) -> Reference {
        Reference::Element {
            sketch: self.sketch_id,
            element: self.line,
        }
    }
}

/// The bodies and what the end of the document says about them.
struct Bodies {
    face_sketch: FeatureId,
    bodies: Vec<FeatureId>,
    rect_id: FeatureId,
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A document that uses every feature kind, element kind and role,
/// constraint kind, limit type and optional field of the format.
pub(crate) fn all_features() -> Document {
    let mut doc = Document::new();
    let xy = FeatureId(1);
    let mut sketch = Sketch::new(Support::Plane(xy));
    let line = sketch.add(SketchEntity::Line {
        a: p(0.0, 0.0),
        b: p(10.0, 0.0),
    });
    let line2 = sketch.add(SketchEntity::Line {
        a: p(0.0, 5.0),
        b: p(10.0, 5.0),
    });
    let circle = sketch.add(SketchEntity::Circle {
        center: p(20.0, 5.0),
        radius: 3.0,
    });
    let arc = sketch.add(SketchEntity::Arc {
        center: p(30.0, 0.0),
        start: p(33.0, 0.0),
        end: p(30.0, 3.0),
    });
    let point = sketch.add(SketchEntity::Point { p: p(-1.0, -1.0) });
    // An open spline with tangents at its ends, and a closed one.
    let spline = sketch.add(SketchEntity::Spline {
        points: vec![p(40.0, 0.0), p(45.0, 4.0), p(50.0, 1.0)],
        closed: false,
        start_tangent: Some(DVec2::Y),
        end_tangent: Some(DVec2::X),
        shape: Default::default(),
    });
    sketch.add(SketchEntity::Spline {
        points: vec![p(60.0, 0.0), p(66.0, 2.0), p(63.0, 6.0)],
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    });
    // An ellipse and an elliptic arc.
    let ellipse = sketch.add(SketchEntity::Ellipse {
        center: p(80.0, 0.0),
        major: DVec2::new(6.0, 2.0),
        minor: 3.0,
        arc: None,
    });
    sketch.add(SketchEntity::Ellipse {
        center: p(80.0, 20.0),
        major: DVec2::new(6.0, 0.0),
        minor: 3.0,
        arc: Some([p(86.0, 20.0), p(80.0, 23.0)]),
    });
    // A spline by control points, a conic and a spline with a handle.
    use crate::kernel::spline_shape::{SplineForm, SplineHandle, SplineShape};
    let shaped = |points: Vec<DVec2>, form, handles| SketchEntity::Spline {
        points,
        closed: false,
        start_tangent: None,
        end_tangent: None,
        // A control point that pulls harder.
        shape: SplineShape {
            weights: match form {
                SplineForm::Control { .. } => vec![1.0, 3.0, 1.0, 1.0],
                _ => Vec::new(),
            },
            form,
            handles,
        },
    };
    sketch.add(shaped(
        vec![p(0.0, -40.0), p(5.0, -45.0), p(10.0, -35.0), p(15.0, -40.0)],
        SplineForm::Control { degree: 3 },
        Vec::new(),
    ));
    sketch.add(shaped(
        vec![p(20.0, -40.0), p(25.0, -30.0), p(30.0, -40.0)],
        SplineForm::Conic { rho: 0.4 },
        Vec::new(),
    ));
    let handled = sketch.add(shaped(
        vec![p(40.0, -40.0), p(45.0, -38.0), p(50.0, -40.0)],
        SplineForm::Through,
        vec![SplineHandle {
            point: 1,
            tip: p(47.0, -38.0),
            curvature: Some(-0.1),
        }],
    ));
    let copy = sketch.add(SketchEntity::Point { p: p(60.0, -30.0) });
    let original = sketch.add(SketchEntity::Point { p: p(50.0, -30.0) });
    // An infinite line.
    sketch.add_infinite(p(0.0, -30.0), DVec2::new(1.0, 1.0));
    sketch.set_role(line2, ElementRole::Construction);
    sketch.set_role(line, ElementRole::Axis);
    let ln = Ref::curve(line);
    let l2 = Ref::curve(line2);
    let c = Ref::curve(circle);
    let a = Ref::curve(arc);
    let (s1, e1, c1) = (Ref::start(line), Ref::end(line), Ref::center(circle));
    let kinds = [
        K::Coincident {
            a: s1,
            b: Ref::ORIGIN,
        },
        K::Horizontal { line: ln },
        K::Vertical { line: l2 },
        K::Parallel {
            a: ln,
            b: l2,
            reversed: false,
        },
        K::Perpendicular {
            a: ln,
            b: l2,
            ccw: true,
        },
        K::Tangent {
            a: ln,
            b: c,
            side: 1,
        },
        K::Concentric { a: c, b: a },
        K::Equal { a: c, b: a },
        K::Midpoint {
            point: Ref::start(point),
            line: ln,
        },
        K::Symmetric {
            a: s1,
            b: e1,
            axis: Ref::V_AXIS,
            ccw: false,
        },
        K::Equidistant {
            point: Ref::start(point),
            a: s1,
            b: e1,
            side: 1,
        },
        K::Fix {
            geom: Ref::center(arc),
            values: vec![30.0, 0.0],
        },
        K::Distance {
            a: s1,
            b: c1,
            value: 20.0,
            side: 0,
        },
        K::DirectedDistance {
            a: s1,
            b: e1,
            value: 12.0,
            side: -1,
            dir: crate::sketch::Measure::Horizontal,
        },
        K::DirectedDistance {
            a: s1,
            b: c1,
            value: 0.0,
            side: 1,
            dir: crate::sketch::Measure::Vertical,
        },
        K::Length {
            line: ln,
            value: 10.0,
        },
        K::Angle {
            a: ln,
            b: l2,
            value: 0.5,
        },
        K::Radius {
            circle: c,
            value: 3.0,
        },
        K::Diameter {
            circle: c,
            value: 6.0,
        },
        K::SemiMajor {
            ellipse: Ref::curve(ellipse),
            value: 40.0f64.sqrt(),
        },
        K::SemiMinor {
            ellipse: Ref::curve(ellipse),
            value: 3.0,
        },
        // An arc's angle.
        K::ArcAngle { arc: a, value: 1.0 },
        // A chain (its length alone, not whether it is one, is stored).
        K::ChainLength {
            elements: vec![a],
            value: 3.0,
        },
        // A rigid set.
        K::FixTogether {
            elements: vec![c, Ref::curve(point)],
            values: vec![vec![20.0, 5.0, 3.0], vec![-1.0, -1.0]],
        },
        K::Offset {
            links: vec![
                crate::sketch::OffsetLink {
                    source: ln,
                    copy: l2,
                    reversed: false,
                    side: 1,
                    next: crate::sketch::OffsetJoint::Corner,
                },
                crate::sketch::OffsetLink {
                    source: c,
                    copy: a,
                    reversed: true,
                    side: -1,
                    next: crate::sketch::OffsetJoint::Smooth,
                },
                crate::sketch::OffsetLink {
                    source: ln,
                    copy: l2,
                    reversed: false,
                    side: 1,
                    next: crate::sketch::OffsetJoint::Open,
                },
            ],
            value: 2.0,
        },
        K::Coincident {
            a: Ref {
                geom: crate::sketch::Geom::Element(spline),
                part: crate::sketch::Part::Through(1),
            },
            b: Ref::end(arc),
        },
        K::Horizontal {
            line: Ref {
                geom: crate::sketch::Geom::Element(handled),
                part: crate::sketch::Part::Handle(1),
            },
        },
        K::Distance {
            a: Ref {
                part: crate::sketch::Part::FarSide,
                ..c
            },
            b: l2,
            value: 3.0,
            side: 1,
        },
        K::Pattern {
            source: vec![Ref::curve(original)],
            copies: vec![crate::sketch::PatternCopy {
                elements: vec![Ref::curve(copy)],
                step: [1, 0],
            }],
            layout: crate::sketch::PatternLayout::Rows {
                directions: [
                    crate::sketch::PatternAlong {
                        line: Some(ln),
                        reversed: true,
                    },
                    Default::default(),
                ],
            },
        },
        K::Pattern {
            source: vec![Ref::curve(original)],
            copies: vec![crate::sketch::PatternCopy {
                elements: vec![Ref::curve(copy)],
                step: [1, 0],
            }],
            layout: crate::sketch::PatternLayout::Circle {
                center: c1,
                value: 1.0,
                turned: true,
            },
        },
        // Along a curve, and a focus.
        K::Pattern {
            source: vec![Ref::curve(original)],
            copies: vec![crate::sketch::PatternCopy {
                elements: vec![Ref::curve(copy)],
                step: [1, 0],
            }],
            layout: crate::sketch::PatternLayout::Curve {
                curve: Ref::curve(ellipse),
                step: crate::sketch::CurveStep::Share(5),
                reversed: true,
                turned: true,
                inset: true,
            },
        },
        K::Pattern {
            source: vec![Ref::curve(original)],
            copies: vec![crate::sketch::PatternCopy {
                elements: vec![Ref::curve(copy)],
                step: [1, 0],
            }],
            layout: crate::sketch::PatternLayout::Curve {
                curve: Ref::curve(ellipse),
                step: crate::sketch::CurveStep::Length(4.0),
                reversed: false,
                turned: false,
                inset: false,
            },
        },
        K::Focus {
            point: Ref::curve(copy),
            ellipse: Ref::curve(ellipse),
            second: true,
        },
        K::SameCurvature {
            end: Ref::start(handled),
            other: ln,
        },
        K::Coincident {
            a: Ref::end(line2),
            b: Ref {
                geom: crate::sketch::Geom::HAxis,
                part: crate::sketch::Part::Curve,
            },
        },
    ];
    for kind in kinds {
        sketch.constrain(kind);
    }
    if let Some(dimension) = sketch
        .constraints
        .iter_mut()
        .find(|c| c.kind.value().is_some())
    {
        dimension.tolerance = Some(crate::sketch::Tolerance {
            upper: 0.1,
            lower: -0.05,
        });
    }
    sketch.constrain_at(
        K::Length {
            line: l2,
            value: 10.0,
        },
        p(5.0, 7.0),
    );
    // Labels of the other shapes.
    sketch.constrain_at(
        K::Radius {
            circle: c,
            value: 3.0,
        },
        p(9.0, 9.0),
    );
    sketch.constrain_at(
        K::Angle {
            a: ln,
            b: l2,
            value: 0.5,
        },
        p(-4.0, 6.0),
    );
    // A reference dimension and a deactivated constraint.
    if let Some(c) = sketch.constraints.last_mut() {
        c.mode = crate::sketch::ConstraintMode::Reference;
    }
    if let Some(c) = sketch.constraints.first_mut() {
        c.deactivated = true;
    }
    let sketch_id = doc.add("Sketch", FeatureKind::Sketch(sketch));
    let made = solids::solids(&mut doc, xy, line, sketch_id);
    surfaces::wireframe(&mut doc, &made);
    imported::imported(&mut doc);
    surfaces::gsd(&mut doc, &made);
    freeform::sheet_metal_and_freeform(&mut doc, &made);
    freeform::texture(&mut doc, &made);
    shape_edits::shape_edits(&mut doc, &made);
    let place = holes_patterns::holes_and_moves(&mut doc, &made);
    let bodies = holes_patterns::bodies_and_patterns(&mut doc, &made);
    reference::reference_elements(&mut doc, &made);
    reference::axis_systems_and_links(&mut doc, &made);
    part_options::add(&mut doc, &made);
    document::document(&mut doc, &made, place, bodies);
    doc
}
