// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measure Between in the "Any geometry, infinite" selection mode and the
//! elements of sketches shown in Part Design (docs/design/measure.md
//! "Selection modes"): two bores of a flange plate measured axis to axis, a
//! sketch line against a bore and a face.

use crate::command::{FieldValue, Pick, SelFilter, SelItem};
use crate::common::plates::{exact_reading, field, id_of, plane_face, v};
use crate::doc::FeatureId;
use crate::measure::Selection;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec3;
use std::f64::consts::FRAC_PI_2;

#[track_caller]
fn about(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{a} vs {b}");
}

/// A plate 160 x 60 x 20 with two bores of diameter 20, 100 apart: at
/// (30, 30) and (130, 30). Drawn and padded like a user.
fn plate_with_two_bores() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(160.0, 60.0), 0.0);
    for x in [30.0, 130.0] {
        assert!(s.run("circle"));
        s.point(v(x, 30.0), 0.0);
        s.point(v(x + 10.0, 30.0), 0.0);
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

/// The cylindrical face of the bore whose axis passes through `(x, y)`.
fn bore(s: &Session, x: f64, y: f64) -> SubRef {
    let shape = &s.cx.build.shapes[0];
    let f = (0..shape.solid.faces.len())
        .find(|&f| match shape.solid.faces[f].surface {
            kangal_kernel::surface::Surface::Cylinder(c) => {
                let o = c.frame.origin;
                (o.x - x).abs() < 1e-9 && (o.y - y).abs() < 1e-9
            }
            _ => false,
        })
        .expect("a bore");
    SubRef::Face(f)
}

/// A sketch on the xy plane holding `curves` (element ids 1, 2, ...), shown
/// in Part Design.
fn sketch(s: &mut Session, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

const MODES: [&str; 2] = ["f_m_selection_1", "f_m_selection_2"];

/// Sets the selection mode of box `i`.
fn set_mode(s: &mut Session, i: usize, selection: Selection) {
    s.set_field(
        MODES[i],
        FieldValue::Choice {
            options: &[],
            selected: selection.index(),
        },
    );
    assert_eq!(selected(s, i), selection.index());
}

/// Sets both selection modes.
fn set_selection(s: &mut Session, selection: Selection) {
    set_mode(s, 0, selection);
    set_mode(s, 1, selection);
}

fn selected(s: &Session, i: usize) -> usize {
    match field(s, MODES[i]) {
        FieldValue::Choice { options, selected } => {
            assert_eq!(options, Selection::OPTIONS);
            selected
        }
        other => panic!("{other:?}"),
    }
}

/// The value of reading `key`, exact or not.
#[track_caller]
fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn has_row(s: &Session, key: &str) -> bool {
    s.dialog().unwrap().iter().any(|f| f.key == key)
}

#[test]
fn two_bores_measure_axis_to_axis_in_the_infinite_mode() {
    let mut s = plate_with_two_bores();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_between"));
    // A selection mode list before each box (after the Item / Between
    // mode row), Any geometry by default; Keep measure is offered.
    let keys: Vec<_> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert_eq!(
        keys[1..5],
        [
            "f_m_selection_1",
            "f_m_first",
            "f_m_selection_2",
            "f_m_second"
        ]
    );
    assert_eq!((selected(&s, 0), selected(&s, 1)), (0, 0));
    assert!(has_row(&s, "f_m_keep"));
    let (left, right) = (bore(&s, 30.0, 30.0), bore(&s, 130.0, 30.0));
    s.click_sub(body, left, false);
    s.click_sub(body, right, false);
    // Any geometry: the faces as they are, 100 - 2 x 10 apart.
    about(exact_reading(&s, "f_m_distance"), 80.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);

    // Any geometry, infinite: the two axes, 100 apart, parallel.
    set_selection(&mut s, Selection::Infinite);
    about(exact_reading(&s, "f_m_distance"), 100.0);
    about(exact_reading(&s, "f_m_dx"), 100.0);
    about(exact_reading(&s, "f_m_dy"), 0.0);
    about(exact_reading(&s, "f_m_dz"), 0.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);
    assert_eq!(field(&s, "f_m_accuracy"), FieldValue::Info("m_exact"));
    // The view draws the closest points on the axes, at a height of the
    // plate.
    let overlay = s.overlay();
    let [a, b] = overlay.lines[0];
    about(a.x, 30.0);
    about(a.y, 30.0);
    about(b.x, 130.0);
    about(b.y, 30.0);
    about(a.z, b.z);
    assert!((0.0..=20.0).contains(&a.z), "{a}");
    assert_eq!(overlay.labels[0].1, "100 mm");
    // A kept measure stores the modes.
    assert!(has_row(&s, "f_m_keep"));
    // Each box has its own mode: the axis of the left bore against the
    // right bore's face as it is, 100 - 10.
    set_mode(&mut s, 1, Selection::Any);
    about(reading(&s, "f_m_distance"), 90.0);
    set_mode(&mut s, 1, Selection::Infinite);

    // A bore against a side face: its axis lies parallel to the plane of
    // the face, 30 from it (Any geometry: 20, the wall).
    let front = plane_face(&s, -DVec3::Y, DVec3::ZERO);
    s.click_sub(body, front, false);
    about(exact_reading(&s, "f_m_distance"), 30.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);
    // The top face against the bottom face: parallel planes, 20 apart.
    let (top, bottom) = (
        plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0)),
        plane_face(&s, -DVec3::Z, DVec3::ZERO),
    );
    s.set_field(
        "f_m_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sub(body, top, false);
    s.click_sub(body, bottom, false);
    about(exact_reading(&s, "f_m_distance"), 20.0);
    // A bore against the top face: the axis crosses the plane.
    s.click_sub(body, left, false);
    about(exact_reading(&s, "f_m_distance"), 0.0);
    about(exact_reading(&s, "f_m_angle"), FRAC_PI_2);
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_intersect"));

    // Back to Any geometry: the bounded faces again (the bore meets the
    // top face).
    set_selection(&mut s, Selection::Any);
    about(exact_reading(&s, "f_m_distance"), 0.0);
    assert!(has_row(&s, "f_m_keep"));
    set_selection(&mut s, Selection::Infinite);
    let undo = s.cx.doc.can_undo();
    s.ok();
    assert_eq!(s.cx.doc.can_undo(), undo, "measuring adds no undo step");

    // The next Measure Between starts in the modes used last.
    assert!(s.run("measure_between"));
    assert_eq!((selected(&s, 0), selected(&s, 1)), (1, 1));
    s.click_sub(body, left, false);
    s.click_sub(body, right, false);
    about(exact_reading(&s, "f_m_distance"), 100.0);
    s.cancel();
}

#[test]
fn sketch_elements_shown_in_part_design_are_measured() {
    let mut s = plate_with_two_bores();
    let body = id_of(&s, "PartBody");
    // In front of the plate: a line along x at y = -15, a line at 45
    // degrees through (0, -15), a circle of radius 5 at (200, 30).
    let lines = sketch(
        &mut s,
        &[
            SketchEntity::Line {
                a: v(0.0, -15.0),
                b: v(100.0, -15.0),
            },
            SketchEntity::Line {
                a: v(0.0, -15.0),
                b: v(100.0, -115.0),
            },
            SketchEntity::Circle {
                center: v(200.0, 30.0),
                radius: 5.0,
            },
        ],
    );
    let (straight, slanted, circle) = (ElementId(1), ElementId(2), ElementId(3));
    s.click_empty();
    assert!(s.run("measure_between"));
    assert_eq!(s.request().pick, Some(SelFilter::Measurable));
    assert!(s.request().pick.unwrap().takes_sketch_elements());
    let element = |id| SelItem::Element { sketch: lines, id };
    assert!(s.pickable(&element(straight)));
    // The sketch line against the top face. Any geometry: the bounded
    // face, sqrt(15^2 + 20^2) = 25 away.
    s.click_sketch_element(lines, straight, false);
    assert_eq!(
        field(&s, "f_m_first"),
        FieldValue::Slot {
            filled: Some(Pick::Element(lines, straight)),
            active: false
        }
    );
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    s.click_sub(body, top, false);
    about(exact_reading(&s, "f_m_distance"), 25.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);
    // Infinite: the line is parallel to the plane of the face, 20 below it.
    set_selection(&mut s, Selection::Infinite);
    about(exact_reading(&s, "f_m_distance"), 20.0);
    about(exact_reading(&s, "f_m_dz"), 20.0);

    // The line against the left bore. Any geometry: 45 - 10 to the face;
    // infinite: 45 to the axis, square to it (skew lines).
    let left = bore(&s, 30.0, 30.0);
    s.click_sub(body, left, false);
    about(exact_reading(&s, "f_m_distance"), 45.0);
    about(exact_reading(&s, "f_m_angle"), FRAC_PI_2);
    set_selection(&mut s, Selection::Any);
    about(exact_reading(&s, "f_m_distance"), 35.0);

    // The slanted line against the axis of the left bore: skew lines, the
    // common perpendicular |(30 - 0) + (30 + 15)| / sqrt 2 long.
    set_selection(&mut s, Selection::Infinite);
    s.set_field(
        "f_m_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sketch_element(lines, slanted, false);
    s.click_sub(body, left, false);
    about(exact_reading(&s, "f_m_distance"), 75.0 / 2f64.sqrt());
    about(exact_reading(&s, "f_m_angle"), FRAC_PI_2);
    let overlay = s.overlay();
    let [a, b] = overlay.lines[0];
    // The first point on the sketch line (z = 0), the second on the axis.
    about(a.z, 0.0);
    about(b.x, 30.0);
    about(b.y, 30.0);
    // The sketch circle: its centre, 170 from the axis of the left bore.
    s.set_field(
        "f_m_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sketch_element(lines, circle, false);
    s.click_sub(body, left, false);
    about(exact_reading(&s, "f_m_distance"), 170.0);
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_m_angle"));
    // A sketch element can be kept (Any geometry).
    set_selection(&mut s, Selection::Any);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let kept = s.cx.doc.state.features.last().unwrap();
    assert_eq!(kept.name, "Measure.1");
    let crate::doc::FeatureKind::Measure(def) = &kept.kind else {
        panic!("{:?}", kept.kind);
    };
    assert_eq!(
        def.references[0],
        crate::doc::Reference::Element {
            sketch: lines,
            element: circle
        }
    );
    // Redefining it: with the modes it was made in.
    let m = kept.id;
    s.activate(m);
    assert_eq!(s.active_id(), Some("measure_between"));
    assert_eq!((selected(&s, 0), selected(&s, 1)), (0, 0));
    // Any geometry: circle to bore face, 170 - 5 - 10.
    about(exact_reading(&s, "f_m_distance"), 155.0);
    s.cancel();

    // Measure Item takes a sketch element in Part Design too.
    s.click_empty();
    assert!(s.run("measure_item"));
    assert!(s.pickable(&element(straight)));
    s.click_sketch_element(lines, straight, false);
    about(exact_reading(&s, "f_m_length"), 100.0);
    s.cancel();
    // Clicking a sketch element with no command running still selects the
    // sketch.
    s.click_sketch_element(lines, straight, false);
    assert_eq!(s.cx.selection, vec![SelItem::Feature(lines)]);
    // A Hole's limit (a face, edge, vertex or plane) still refuses it.
    assert!(!s.cx.accepts(SelFilter::Geometry, &element(straight)));
}
