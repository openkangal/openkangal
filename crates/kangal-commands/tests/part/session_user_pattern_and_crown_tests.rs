// SPDX-License-Identifier: AGPL-3.0-or-later
//! User Pattern, the Crown Definition of Circular Pattern and Keep
//! specifications (docs/design/features.md §13), driven through the session
//! like a user.

use crate::command::{FieldValue, SelItem};
use crate::doc::{AngularMode, CrownMode, FeatureId, FeatureKind};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, SketchEntity};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    // The newest feature: axis systems go under the Axis Systems node,
    // before the bodies, so not always the last in the list.
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

/// A sketch on the plane feature `on` with a polygon, circles and points
/// (`true`: a construction point).
fn sketch_on(
    s: &mut Session,
    on: FeatureId,
    polygon: &[DVec2],
    circles: &[(DVec2, f64)],
    points: &[(DVec2, bool)],
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..polygon.len() {
        sk.add(SketchEntity::Line {
            a: polygon[i],
            b: polygon[(i + 1) % polygon.len()],
        });
    }
    for &(center, radius) in circles {
        sk.add(SketchEntity::Circle { center, radius });
    }
    for &(p, construction) in points {
        let e = sk.add(SketchEntity::Point { p });
        if construction {
            sk.elements.iter_mut().find(|x| x.id == e).unwrap().role = ElementRole::Construction;
        }
    }
    assert!(s.run("exit_sketch"));
    id
}

fn sketch(s: &mut Session, polygon: &[DVec2], circles: &[(DVec2, f64)]) -> FeatureId {
    let xy = id_of(s, "xy plane");
    sketch_on(s, xy, polygon, circles, &[])
}

fn extrude(s: &mut Session, command: &str, first: f64, second: f64) -> FeatureId {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [DVec2; 4] {
    [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)]
}

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    measured(s)
}

/// The volume, whatever the update has to say.
fn measured(s: &Session) -> f64 {
    let body = s.cx.doc.main_body().unwrap();
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .unwrap()
        .volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn slot(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

const HOLE: f64 = PI * 9.0 * 5.0;

/// The centre of the cylindrical face `face` of the pattern's shape that
/// copies `pocket`'s wall as instance `n`.
fn wall_centre(s: &Session, pattern: FeatureId, pocket: FeatureId, n: u32) -> Option<DVec3> {
    let wall = FaceName::new(pocket, Role::Side, ElementId(1), 0).copied(pattern, n);
    let shape = s.cx.build.shape(pattern)?;
    let SubRef::Face(f) = shape.resolve(&SubName::Face(wall)).ok()? else {
        return None;
    };
    match shape.solid.faces[f].surface {
        kangal_kernel::brep::Surface::Cylinder(c) => Some(c.frame.origin),
        _ => None,
    }
}

// ---- User Pattern -------------------------------------------------------------

#[test]
fn a_user_pattern_puts_a_hole_on_each_point_of_a_sketch_and_removes_one() {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 60.0), &[]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(10.0, 10.0), 3.0)]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    let block = 100.0 * 60.0 * 10.0;
    // Three points and a construction point; the positions sketch is
    // selected with the pocket before the tool starts.
    let xy = id_of(&s, "xy plane");
    let positions = sketch_on(
        &mut s,
        xy,
        &[],
        &[],
        &[
            (v(30.0, 10.0), false),
            (v(50.0, 10.0), false),
            (v(30.0, 40.0), false),
            (v(70.0, 40.0), true),
        ],
    );
    s.click(pocket, false);
    s.click(positions, true);
    assert!(s.run("user_pattern"));
    // Instances 2..5 (the original is 1); remove instance 3, (50, 10).
    s.set_field("f_pat_instance", int(3));
    s.press("f_pat_skip");
    assert_eq!(s.field_text("f_pat_skipped"), "3");
    // The instances are shown as points: the original and the three made.
    assert_eq!(s.overlay().points.len(), 4);
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert_eq!(s.cx.doc.feature(pattern).unwrap().name, "UserPattern.1");
    let FeatureKind::UserPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!(p.positions, Some(positions));
    assert_eq!(p.objects, vec![pocket]);
    assert_eq!(p.skipped, vec![3]);
    assert!(close(volume(&s), block - 4.0 * HOLE), "{}", volume(&s));
    // Instance 4 is at (30, 40); instance 3 is not made.
    let c = wall_centre(&s, pattern, pocket, 4).expect("instance 4");
    assert!(
        (c.x - 30.0).abs() < 1e-6 && (c.y - 40.0).abs() < 1e-6,
        "{c}"
    );
    assert!(wall_centre(&s, pattern, pocket, 3).is_none());
    // Moving a point of the sketch moves its instance.
    s.click_empty();
    s.activate(positions);
    assert_eq!(s.cx.active_sketch, Some(positions));
    let sk = s.cx.doc.sketch_mut(positions).unwrap();
    sk.elements[0].curve = SketchEntity::Point { p: v(80.0, 20.0) };
    assert!(s.run("exit_sketch"));
    let c = wall_centre(&s, pattern, pocket, 2).expect("instance 2");
    assert!(
        (c.x - 80.0).abs() < 1e-6 && (c.y - 20.0).abs() < 1e-6,
        "{c}"
    );
}

#[test]
fn a_user_pattern_with_an_anchor_and_an_empty_dialog() {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 60.0), &[]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(10.0, 10.0), 3.0)]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    let xy = id_of(&s, "xy plane");
    let positions = sketch_on(&mut s, xy, &[], &[], &[(v(50.0, 30.0), false)]);
    // The dialog opens empty: nothing is an error, OK says what is missing.
    s.click_empty();
    assert!(s.run("user_pattern"));
    s.ok();
    assert!(s.active_id().is_some());
    assert_eq!(s.error, Some("err_pattern_no_positions"));
    s.click(positions, false);
    slot(&mut s, "f_pat_objects");
    s.click(pocket, false);
    // The anchor: the part origin, so the hole moves by the point itself.
    slot(&mut s, "f_up_anchor");
    s.click_frame(FrameRef::origin(FramePart::Origin), false);
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    let c = wall_centre(&s, pattern, pocket, 2).expect("instance 2");
    assert!(
        (c.x - 60.0).abs() < 1e-6 && (c.y - 40.0).abs() < 1e-6,
        "{c}"
    );
    // Redefine, undo and save keep it.
    let text = s.cx.doc.to_json();
    let doc = crate::doc::Document::from_json(&text).unwrap();
    assert_eq!(doc.state, s.cx.doc.state);
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(pattern).is_none());
}

/// The Positions box takes what publishes points (a reference point, an Artisan
/// graph's points) as it takes a sketch, by what the feature gives, not by its
/// kind; a pick it refuses says why instead of doing nothing.
#[test]
fn user_pattern_positions_take_a_point_and_a_refused_pick_says_why() {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 60.0), &[]);
    let pad = extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(10.0, 10.0), 3.0)]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    let block = 100.0 * 60.0 * 10.0;
    // A graph that publishes no point yet, and a reference point.
    assert!(s.run("artisan_create"));
    let graph = last(&s);
    s.cx.doc.checkpoint();
    let point = s.cx.doc.add(
        "Point",
        FeatureKind::RefPoint(crate::reference::PointDef::Coordinates {
            x: 60.0,
            y: 40.0,
            z: 10.0,
            reference: None,
        }),
    );
    s.click_empty();
    assert!(s.run("user_pattern"));
    assert_eq!(s.request().pick, Some(crate::command::SelFilter::Positions));
    // A solid gives no points: refused, and the dialog says why.
    s.click(pad, false);
    assert_eq!(s.error, Some("err_up_positions_refused"));
    // The graph publishes none.
    s.click(graph, false);
    assert_eq!(s.error, Some("err_up_positions_no_points"));
    // The point is taken.
    s.click(point, false);
    assert_eq!(s.error, None);
    slot(&mut s, "f_pat_objects");
    s.click(pocket, false);
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    let FeatureKind::UserPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!(p.positions, Some(point));
    assert_eq!(s.cx.doc.user_positions_numbers(point), Some(2));
    // The hole's centre brought onto the point: one copy at (60, 40).
    assert!(close(volume(&s), block - 2.0 * HOLE), "{}", volume(&s));
    let c = wall_centre(&s, pattern, pocket, 2).expect("instance 2");
    assert!(
        (c.x - 60.0).abs() < 1e-6 && (c.y - 40.0).abs() < 1e-6,
        "{c}"
    );
}

/// The rule: a user pattern keeps specifications of one feature, not of a
/// list.
#[test]
fn a_user_pattern_keeps_specifications_of_one_feature_only() {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 60.0), &[]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(10.0, 10.0), 3.0)]);
    let first = extrude(&mut s, "pocket", 5.0, 0.0);
    sketch(&mut s, &[], &[(v(20.0, 10.0), 2.0)]);
    let second = extrude(&mut s, "pocket", 5.0, 0.0);
    let xy = id_of(&s, "xy plane");
    let positions = sketch_on(&mut s, xy, &[], &[], &[(v(60.0, 40.0), false)]);
    s.click(positions, false);
    s.click(first, true);
    s.click(second, true);
    assert!(s.run("user_pattern"));
    s.set_field("f_pat_keep_specs", FieldValue::Bool(true));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    assert!(s
        .field_text("f_pattern_state")
        .contains("Keep specifications works with one feature"));
    // One feature: made.
    slot(&mut s, "f_pat_objects");
    s.click(first, false);
    s.ok();
    assert_eq!(s.error, None);
    let FeatureKind::UserPattern(p) = &s.cx.doc.feature(last(&s)).unwrap().kind else {
        panic!("not a user pattern")
    };
    assert!(p.keep_specs);
    assert_eq!(p.objects, vec![first]);
}

// ---- Crown Definition -----------------------------------------------------------

/// A disc of radius 60, z -10..0, with a round pocket of radius 3 at
/// (20, 0), 5 deep; Circular Pattern of the pocket about the Z arrow of
/// the part origin, 4 instances in a complete crown.
fn disc_pattern() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch(&mut s, &[], &[(v(0.0, 0.0), 60.0)]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(20.0, 0.0), 3.0)]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    s.click(pocket, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: crate::commands::ANGULAR_MODES,
            selected: AngularMode::ALL
                .iter()
                .position(|m| *m == AngularMode::CompleteCrown)
                .unwrap(),
        },
    );
    s.set_field("f_cp_instances", int(4));
    (s, pocket)
}

#[test]
fn crowns_repeat_the_instances_on_circles_outward_from_the_axis() {
    let (mut s, pocket) = disc_pattern();
    let disc = PI * 3600.0 * 10.0;
    s.set_field("f_cp_circles", int(2));
    s.set_field("f_cp_circle_spacing", FieldValue::Length(25.0));
    // 8 instances: the Instance row goes to 8.
    match s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == "f_pat_instance")
    {
        Some(f) => assert!(matches!(f.value, FieldValue::Integer { max: 8, .. })),
        None => panic!("no instance row"),
    }
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert!(close(volume(&s), disc - 8.0 * HOLE), "{}", volume(&s));
    // Instance 1 + k + 4c: instance 6 is a quarter turn on, radius 45.
    let c = wall_centre(&s, pattern, pocket, 6).expect("instance 6");
    assert!(c.x.abs() < 1e-6 && (c.y - 45.0).abs() < 1e-6, "{c}");
    let c = wall_centre(&s, pattern, pocket, 5).expect("instance 5");
    assert!((c.x - 45.0).abs() < 1e-6 && c.y.abs() < 1e-6, "{c}");
    // Circles and crown thickness: 3 circles over 30 mm, radii 20, 35, 50.
    s.activate(pattern);
    s.set_field(
        "f_cp_crown_mode",
        FieldValue::Choice {
            options: crate::commands::CROWN_MODES,
            selected: CrownMode::ALL
                .iter()
                .position(|m| *m == CrownMode::CrownThickness)
                .unwrap(),
        },
    );
    s.set_field("f_cp_circles", int(3));
    s.set_field("f_cp_crown_thickness", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), disc - 12.0 * HOLE), "{}", volume(&s));
    let c = wall_centre(&s, pattern, pocket, 11).expect("instance 11");
    assert!((c.x + 50.0).abs() < 1e-6 && c.y.abs() < 1e-6, "{c}");
    let FeatureKind::CircPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        (p.crown.circles, p.crown.mode),
        (3, CrownMode::CrownThickness)
    );
    let text = s.cx.doc.to_json();
    assert_eq!(
        crate::doc::Document::from_json(&text).unwrap().state,
        s.cx.doc.state
    );
}

#[test]
fn without_radial_alignment_the_instances_keep_their_orientation() {
    // A square pocket off the axis: aligned instances turn with it, others
    // keep its sides along x and y.
    let mut s = Session::new();
    sketch(&mut s, &[], &[(v(0.0, 0.0), 60.0)]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &rect(18.0, -2.0, 22.0, 2.0), &[]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    s.click(pocket, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.set_field("f_cp_instances", int(2));
    s.set_field("f_cp_angle", FieldValue::Angle(PI / 4.0));
    s.set_field("f_cp_radial_alignment", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    // The bottom face of instance 2 has its edges along x and y, centred
    // on the turned position.
    let shape = s.cx.build.shape(pattern).unwrap();
    let r = 20.0 / 2f64.sqrt();
    let near = shape.solid.vertices.iter().filter(|p| {
        (p.z + 5.0).abs() < 1e-6 && (p.x - r).abs() < 2.0 + 1e-6 && (p.y - r).abs() < 2.0 + 1e-6
    });
    let corners: Vec<&DVec3> = near.collect();
    assert_eq!(corners.len(), 4, "{corners:?}");
    for c in corners {
        assert!(((c.x - r).abs() - 2.0).abs() < 1e-6 && ((c.y - r).abs() - 2.0).abs() < 1e-6);
    }
}

// ---- Keep specifications ---------------------------------------------------------

/// A stepped block: z 0..10 over x 0..60, a step z 10..20 over x 30..60;
/// a pad sketched on a plane at z = 30 over x 40..45, y 5..10, going down
/// Up to Next (it stops on the step, 10 high).
fn stepped_block() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 60.0, 20.0), &[]);
    extrude(&mut s, "pad", 10.0, 0.0);
    let xy = id_of(&s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(10.0));
    s.ok();
    let at10 = last(&s);
    sketch_on(&mut s, at10, &rect(30.0, 0.0, 60.0, 20.0), &[], &[]);
    extrude(&mut s, "pad", 10.0, 0.0);
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(30.0));
    s.ok();
    let at30 = last(&s);
    sketch_on(&mut s, at30, &rect(40.0, 5.0, 45.0, 10.0), &[], &[]);
    assert!(s.run("pad"));
    s.set_field(
        "f_type",
        FieldValue::Choice {
            options: crate::commands::LIMIT_TYPES,
            selected: 1,
        },
    );
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let post = last(&s);
    (s, post)
}

const STEPPED: f64 = 60.0 * 20.0 * 10.0 + 30.0 * 20.0 * 10.0;

#[test]
fn keep_specifications_rebuilds_each_instance_up_to_its_own_next_face() {
    let (mut s, post) = stepped_block();
    assert!(close(volume(&s), STEPPED + 250.0), "{}", volume(&s));
    // Two instances 30 apart along -x: the copy lands above the low part.
    s.click(post, false);
    assert!(s.run("rect_pattern"));
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.set_field("f_pat_instances1", int(2));
    s.set_field("f_pat_spacing1", FieldValue::Length(30.0));
    s.set_field("f_pat_reversed1", FieldValue::Bool(true));
    s.set_field("f_pat_keep_specs", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    // The instance goes down to z = 10: 20 high, not 10.
    assert!(close(volume(&s), STEPPED + 250.0 + 500.0), "{}", volume(&s));
    let FeatureKind::RectPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert!(p.keep_specs);
    // Off: the shape is copied (10 high, floating above the low part as a
    // second piece of the body).
    s.activate(pattern);
    s.set_field("f_pat_keep_specs", FieldValue::Bool(false));
    s.ok();
    let shape = s.cx.build.shape(pattern);
    let copied = shape.map(|sh| crate::measure::solid_properties(&sh.solid).unwrap().volume);
    assert!(
        copied.is_none_or(|v| close(v, STEPPED + 500.0)),
        "{copied:?}"
    );
    // Undo back to Keep specifications.
    assert!(s.run("undo"));
    assert!(close(volume(&s), STEPPED + 750.0));
}

#[test]
fn keep_specifications_needs_features_and_refuses_the_current_solid() {
    let (mut s, _) = stepped_block();
    s.click_empty();
    assert!(s.run("rect_pattern"));
    s.set_field(
        "f_pat_objects",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.click_frame(FrameRef::origin(FramePart::Y), false);
    s.set_field("f_pat_keep_specs", FieldValue::Bool(true));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    assert!(s
        .field_text("f_pattern_state")
        .contains("not the current solid"));
    s.cancel();
    let _ = SelItem::Feature(FeatureId(0));
}

#[test]
fn keep_specifications_on_a_circular_pattern_with_crowns() {
    let (mut s, post) = stepped_block();
    // About a vertical line through (30, 7.5): a half turn takes the post
    // from x 40..45 to x 15..20, over the low part.
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(30.0));
    s.set_field("f_pt_y", FieldValue::Length(7.5));
    s.ok();
    let centre = last(&s);
    s.click_empty();
    assert!(s.run("axis_system"));
    s.click(centre, false);
    s.ok();
    let sys = last(&s);
    s.click(post, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(FrameRef::of(sys, FramePart::Z), false);
    s.set_field("f_cp_instances", int(2));
    s.set_field("f_cp_angle", FieldValue::Angle(PI));
    s.set_field("f_pat_keep_specs", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), STEPPED + 250.0 + 500.0), "{}", volume(&s));
}

// ---- Position of Object in Pattern ---------------------------------------------

/// The block 0..100 x 0..40, z -10..0, with a round pocket of radius 3 at
/// (50, 20), 5 deep, and a rectangular pattern of it along x, 5 instances
/// 20 apart, with the object in row `row` of the first direction.
fn row_of_holes(row: i64) -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 40.0), &[]);
    extrude(&mut s, "pad", 0.0, 10.0);
    sketch(&mut s, &[], &[(v(50.0, 20.0), 3.0)]);
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    s.click(pocket, false);
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(5));
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    s.set_field("f_pat_row1", int(row));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    (s, pocket, pattern)
}

const LONG_BLOCK: f64 = 100.0 * 40.0 * 10.0;

/// Position of Object in Pattern. With the object in row 3 of 5 the
/// holes lie on both sides of it, all in the block; in row 1 (the default)
/// two of them run off its end.
#[test]
fn the_object_can_sit_in_any_row_of_a_rectangular_pattern() {
    let (mut s, pocket, pattern) = row_of_holes(3);
    assert!(close(volume(&s), LONG_BLOCK - 5.0 * HOLE), "{}", volume(&s));
    // The original stays instance 1; the others are numbered in row order.
    for (n, x) in [(2, 10.0), (3, 30.0), (4, 70.0), (5, 90.0)] {
        let c = wall_centre(&s, pattern, pocket, n).expect("the instance");
        assert!(
            (c.x - x).abs() < 1e-6 && (c.y - 20.0).abs() < 1e-6,
            "{n}: {c}"
        );
    }
    // The dialog shows the row, within the count; lowering the count
    // brings the row down with it.
    s.activate(pattern);
    let row1 = |s: &Session| {
        s.dialog()
            .unwrap()
            .into_iter()
            .find(|f| f.key == "f_pat_row1")
            .map(|f| f.value)
    };
    assert!(matches!(
        row1(&s),
        Some(FieldValue::Integer {
            value: 3,
            max: 5,
            ..
        })
    ));
    s.set_field("f_pat_row1", int(9));
    assert!(matches!(
        row1(&s),
        Some(FieldValue::Integer { value: 5, .. })
    ));
    s.set_field("f_pat_instances1", int(2));
    assert!(matches!(
        row1(&s),
        Some(FieldValue::Integer {
            value: 2,
            max: 2,
            ..
        })
    ));
    s.cancel();
    // Saved and opened again, the row is kept; the default is not written.
    let text = s.cx.doc.to_json();
    assert!(text.contains("\"row\": 3"), "{text}");
    let doc = crate::doc::Document::from_json(&text).unwrap();
    assert_eq!(doc.state, s.cx.doc.state);
    let (s1, _, beside) = row_of_holes(1);
    assert!(!s1.cx.doc.to_json().contains("\"row\""));
    // Those at 110 and 130 miss the block, and the pattern says so.
    assert_eq!(s1.cx.build.errors, [(beside, "warn_copies_some_nothing")]);
    let left = measured(&s1);
    assert!(close(left, LONG_BLOCK - 3.0 * HOLE), "{left}");
    // A row past the count (a file, a script) fails the pattern with why.
    if let Some(FeatureKind::RectPattern(p)) = s.cx.doc.feature_mut(pattern).map(|f| &mut f.kind) {
        p.first.row = 6;
    }
    s.cx.build = crate::build::build(&s.cx.doc);
    assert_eq!(s.cx.build.error(pattern), Some("err_pattern_row"));
}

/// Row in angular direction and Row in radial direction: the object is the
/// middle instance of three, 60 degrees apart, on the outer of two circles
/// 10 apart.
#[test]
fn the_object_can_sit_in_any_row_of_a_circular_pattern() {
    let (mut s, pocket) = disc_pattern();
    let disc = PI * 3600.0 * 10.0;
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: crate::commands::ANGULAR_MODES,
            selected: AngularMode::ALL
                .iter()
                .position(|m| *m == AngularMode::InstancesAngle)
                .unwrap(),
        },
    );
    s.set_field("f_cp_instances", int(3));
    s.set_field("f_cp_angle", FieldValue::Angle(60f64.to_radians()));
    s.set_field("f_cp_circles", int(2));
    s.set_field("f_cp_circle_spacing", FieldValue::Length(10.0));
    s.set_field("f_cp_row_angular", int(2));
    s.set_field("f_cp_row_radial", int(2));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert!(close(volume(&s), disc - 6.0 * HOLE), "{}", volume(&s));
    let at = |r: f64, deg: f64| v(r * deg.to_radians().cos(), r * deg.to_radians().sin());
    // Cells in order (angular first), the original's (the middle of the
    // outer circle) left out: 2, 3, 4 on the inner circle, 5 and 6 beside
    // the original.
    for (n, p) in [
        (2, at(10.0, -60.0)),
        (3, at(10.0, 0.0)),
        (4, at(10.0, 60.0)),
        (5, at(20.0, -60.0)),
        (6, at(20.0, 60.0)),
    ] {
        let c = wall_centre(&s, pattern, pocket, n).expect("the instance");
        assert!(
            (c.x - p.x).abs() < 1e-6 && (c.y - p.y).abs() < 1e-6,
            "{n}: {c}"
        );
    }
    let FeatureKind::CircPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!((p.row, p.crown.row), (2, 2));
    let text = s.cx.doc.to_json();
    assert_eq!(
        crate::doc::Document::from_json(&text).unwrap().state,
        s.cx.doc.state
    );
}

#[test]
fn a_saved_part_keeps_the_row_of_its_pattern() {
    let (t, _, _) = row_of_holes(3);
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(close(volume(&s), LONG_BLOCK - 5.0 * HOLE));
}

// ---- The third crown mode, the user pattern's centre of gravity ------------

fn crown_mode(s: &mut Session, mode: CrownMode) {
    s.set_field(
        "f_cp_crown_mode",
        FieldValue::Choice {
            options: crate::commands::CROWN_MODES,
            selected: CrownMode::ALL.iter().position(|m| *m == mode).unwrap(),
        },
    );
}

/// Circle spacing & crown thickness makes as many circles as fit in the
/// thickness, the spacing apart (as Spacing & Length of a rectangular pattern);
/// the count has no row then.
#[test]
fn crown_spacing_and_thickness_makes_as_many_circles_as_fit() {
    let (mut s, pocket) = disc_pattern();
    let disc = PI * 3600.0 * 10.0;
    crown_mode(&mut s, CrownMode::SpacingThickness);
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(!keys.contains(&"f_cp_circles"), "{keys:?}");
    assert!(keys.contains(&"f_cp_circle_spacing") && keys.contains(&"f_cp_crown_thickness"));
    // 31 / 15: three circles, radii 20, 35 and 50.
    s.set_field("f_cp_circle_spacing", FieldValue::Length(15.0));
    s.set_field("f_cp_crown_thickness", FieldValue::Length(31.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert!(close(volume(&s), disc - 12.0 * HOLE), "{}", volume(&s));
    // Instance 1 + k + 4c: instance 9 is on the third circle.
    let c = wall_centre(&s, pattern, pocket, 9).expect("instance 9");
    assert!((c.x - 50.0).abs() < 1e-6 && c.y.abs() < 1e-6, "{c}");
    let FeatureKind::CircPattern(p) = &s.cx.doc.feature(pattern).unwrap().kind else {
        panic!()
    };
    assert_eq!(p.crown.mode, CrownMode::SpacingThickness);
    assert_eq!(p.crown.layout(), Ok((3, 15.0)));
    // Exactly a multiple: the last circle is at the thickness.
    let mut crown = p.crown.clone();
    crown.thickness = 30.0;
    assert_eq!(crown.layout(), Ok((3, 15.0)));
    // A zero spacing gives no circles.
    crown.spacing = 0.0;
    assert_eq!(crown.layout(), Err("err_pattern_crown_spacing"));
    let text = s.cx.doc.to_json();
    assert_eq!(
        crate::doc::Document::from_json(&text).unwrap().state,
        s.cx.doc.state
    );
}

/// An L-shaped pad (its box centre (15, 15), its centre of gravity
/// (13.22, 13.22)) and a user pattern with one position at (100, 30).
fn l_pattern() -> Session {
    let mut s = Session::new();
    sketch(&mut s, &rect(0.0, 0.0, 100.0, 60.0), &[]);
    extrude(&mut s, "pad", 0.0, 10.0);
    let l = [
        v(10.0, 10.0),
        v(20.0, 10.0),
        v(20.0, 12.0),
        v(12.0, 12.0),
        v(12.0, 20.0),
        v(10.0, 20.0),
    ];
    sketch(&mut s, &l, &[]);
    let pad = extrude(&mut s, "pad", 0.0, 15.0);
    let xy = id_of(&s, "xy plane");
    let positions = sketch_on(&mut s, xy, &[], &[], &[(v(100.0, 30.0), false)]);
    s.click_empty();
    assert!(s.run("user_pattern"));
    s.click(positions, false);
    slot(&mut s, "f_pat_objects");
    s.click(pad, false);
    s.ok();
    assert_eq!(s.error, None);
    s
}

/// The body's largest x.
fn max_x(s: &Session) -> f64 {
    let body = s.cx.doc.main_body().unwrap();
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    crate::body::bounds(&shape.solid).unwrap().1.x
}

/// Without an anchor, the object's centre of gravity goes on each position
/// (the default), not the centre of its box.
#[test]
fn a_user_pattern_places_the_object_by_its_centre_of_gravity() {
    let s = l_pattern();
    // The centre of gravity (119 / 9, 119 / 9): the copy reaches
    // 100 + 20 - 119 / 9 in x.
    let cog = 119.0 / 9.0;
    assert!((max_x(&s) - (120.0 - cog)).abs() < 1e-6, "{}", max_x(&s));
}

/// A reference point by coordinates (in the body in work).
fn ref_point(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn choose(s: &mut Session, key: &str, options: &'static [&'static str], selected: usize) {
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// The part: a crown by circle spacing and crown thickness, then the body moved
/// point to point, turned by three points and by two elements.
fn k8_part() -> Session {
    let (mut s, _) = disc_pattern();
    crown_mode(&mut s, CrownMode::SpacingThickness);
    s.set_field("f_cp_circle_spacing", FieldValue::Length(15.0));
    s.set_field("f_cp_crown_thickness", FieldValue::Length(31.0));
    s.ok();
    assert_eq!(s.error, None);
    let o = ref_point(&mut s, DVec3::ZERO);
    let a = ref_point(&mut s, DVec3::new(5.0, 7.0, 0.0));
    let x = ref_point(&mut s, DVec3::new(10.0, 0.0, 0.0));
    let y = ref_point(&mut s, DVec3::new(0.0, 10.0, 0.0));
    s.click_empty();
    assert!(s.run("part_translation"));
    choose(
        &mut s,
        "f_tr_mode",
        crate::commands::PART_TRANSLATION_MODES,
        1,
    );
    s.click(o, false);
    s.click(a, false);
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("part_rotation"));
    choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 2);
    for p in [x, o, y] {
        s.click(p, false);
    }
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("part_rotation"));
    choose(&mut s, "f_rot_mode", crate::commands::ROTATION_MODES, 1);
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.click(id_of(&s, "zx plane"), false);
    s.click(id_of(&s, "yz plane"), false);
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_saved_part_keeps_the_new_modes() {
    let t = k8_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    // The disc less twelve holes, moved and turned: the volume stays.
    assert!(close(volume(&s), PI * 3600.0 * 10.0 - 12.0 * HOLE));
}
