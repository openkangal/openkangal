// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface and curve options (docs/design/surface-options.md), driven
//! through the session like a user: a controller shell's parting line extruded
//! and revolved, a grip section swept with a changing size, corners, a network
//! of curves, deformations of a headband, and one piece or one face kept.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

fn sketch_of(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    let plane = id_of(s, plane);
    assert!(s.run("sketch"));
    s.click(plane, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok(s)
}

/// A spline through `points`, made with the tool.
fn spline(s: &mut Session, points: &[DVec3]) -> FeatureId {
    let ids: Vec<FeatureId> = points.iter().map(|p| point_at(s, *p)).collect();
    assert!(s.run("gsd_spline"));
    for id in ids {
        s.click(id, false);
    }
    ok(s)
}

#[track_caller]
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    };
    s.click_empty();
    id
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

fn has_field(s: &Session, key: &str) -> bool {
    s.dialog().expect("a dialog").iter().any(|f| f.key == key)
}

fn filled(s: &Session, key: &str) -> Option<Pick> {
    match field(s, key) {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{key} is {other:?}"),
    }
}

fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: filled(s, key),
            active: true,
        },
    );
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

#[track_caller]
fn result(s: &Session, feature: FeatureId, kind: BodyKind) -> &Solid {
    assert_eq!(s.cx.build.error(feature), None);
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(kind));
    &shape.solid
}

#[track_caller]
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} is not {b}");
}

fn area(s: &Session, feature: FeatureId) -> f64 {
    kangal_kernel::measure::sheet_properties(result(s, feature, BodyKind::Sheet))
        .unwrap()
        .area
}

fn length(s: &Session, feature: FeatureId) -> f64 {
    let solid = result(s, feature, BodyKind::Wire);
    let run = |e: &kangal_kernel::brep::Edge| {
        let at = |k: u32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 2000.0);
        (0..2000).map(|k| at(k).distance(at(k + 1))).sum::<f64>()
    };
    solid.edges.iter().map(run).sum()
}

/// The parting line of a controller half: a space curve over the grips.
fn parting_line(s: &mut Session) -> FeatureId {
    spline(
        s,
        &[
            DVec3::new(-70.0, 0.0, 0.0),
            DVec3::new(-35.0, 30.0, 6.0),
            DVec3::new(0.0, 36.0, 9.0),
            DVec3::new(35.0, 30.0, 6.0),
            DVec3::new(70.0, 0.0, 0.0),
        ],
    )
}

#[test]
fn a_parting_line_is_extruded_and_takes_its_new_shape_on_editing() {
    let mut s = Session::new();
    let curve = parting_line(&mut s);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_extrude"));
    s.click(curve, false);
    assert_eq!(filled(&s, "f_profile"), Some(Pick::Feature(curve)));
    // A space curve has no normal of its own: the direction must be picked.
    activate_box(&mut s, "f_gsd_direction");
    s.click(xy, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(12.0));
    assert!(s.preview.is_some());
    let sheet = ok(&mut s);
    let solid = result(&s, sheet, BodyKind::Sheet);
    // Its free border holds the curve and the curve 12 above it.
    let top = solid.vertices.iter().map(|p| p.z).fold(0.0, f64::max);
    near(top, 12.0, 1e-6);
    let FeatureKind::SurfaceExtrude(x) = &s.cx.doc.feature(sheet).unwrap().kind else {
        panic!("not an extrude");
    };
    assert_eq!(
        (x.sketch, &x.curves[..]),
        (None, &[Reference::Plane(curve)][..])
    );

    // Edited again: the box shows the curve; a click on it takes it out,
    // and OK says what is missing.
    s.activate(sheet);
    assert_eq!(filled(&s, "f_profile"), Some(Pick::Feature(curve)));
    activate_box(&mut s, "f_profile");
    s.click(curve, false);
    assert_eq!(filled(&s, "f_profile"), None);
    s.ok();
    assert_eq!(s.error, Some("err_no_profile"));
}

#[test]
fn one_curve_of_a_sketch_is_extruded_alone() {
    let mut s = Session::new();
    let sketch = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(50.0, 0.0)),
            line(v(50.0, 0.0), v(50.0, 20.0)),
        ],
    );
    let first = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_single_curves", FieldValue::Bool(true));
    s.click_sketch_element(sketch, first, false);
    assert_eq!(s.error, None);
    activate_box(&mut s, "f_gsd_direction");
    s.click(xy, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(10.0));
    let one = ok(&mut s);
    near(area(&s, one), 500.0, 1e-6);
}

#[test]
fn a_curve_is_revolved_about_a_line() {
    let mut s = Session::new();
    // The outer edge of an ear cup, revolved about its axis.
    let edge = spline(
        &mut s,
        &[
            DVec3::new(30.0, 0.0, 0.0),
            DVec3::new(36.0, 0.0, 10.0),
            DVec3::new(32.0, 0.0, 22.0),
        ],
    );
    let a = point_at(&mut s, DVec3::ZERO);
    let b = point_at(&mut s, DVec3::Z * 30.0);
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    let axis = ok(&mut s);
    assert!(s.run("gsd_revolve"));
    s.click(edge, false);
    s.click(axis, false);
    s.set_field("f_first_angle", FieldValue::Angle(TAU));
    s.set_field("f_second_angle", FieldValue::Angle(0.0));
    let cup = ok(&mut s);
    let solid = result(&s, cup, BodyKind::Sheet);
    for p in &solid.vertices {
        let r = v(p.x, p.y).length();
        assert!((29.9..36.1).contains(&r), "{r}");
    }
    // Turned all round, the only free edges are the two rims: whole circles
    // at the ends of the curve.
    let mut rims = [0.0; 2];
    for e in solid.free_edges() {
        let e = &solid.edges[e];
        let at = |k: u32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 2000.0);
        let top = at(0).z > 11.0;
        for k in 0..=2000 {
            near(at(k).z, if top { 22.0 } else { 0.0 }, 1e-9);
        }
        rims[usize::from(top)] += (0..2000).map(|k| at(k).distance(at(k + 1))).sum::<f64>();
    }
    near(rims[0], TAU * 30.0, 1e-3);
    near(rims[1], TAU * 32.0, 1e-3);
}

#[test]
fn a_box_says_why_it_takes_no_plane() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_extrude"));
    s.click(xy, false);
    assert!(s.error.is_some(), "a refused click is not silent");
    assert_eq!(filled(&s, "f_profile"), None);
}

#[test]
fn a_grip_section_grows_along_its_guide() {
    let mut s = Session::new();
    let section = sketch_of(
        &mut s,
        "yz plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 10.0,
        }],
    );
    let guide = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(80.0, 0.0))]);
    assert!(s.run("gsd_sweep"));
    s.click(section, false);
    s.click(guide, false);
    s.set_field("f_gsd_sweep_scale_law", choice(1));
    s.set_field("f_gsd_sweep_scale_end", FieldValue::Number(1.5));
    let sweep = ok(&mut s);
    // A frustum from radius 10 to 15.
    let slant = (80.0f64 * 80.0 + 25.0).sqrt();
    near(area(&s, sweep), PI * 25.0 * slant, 0.05);

    // The size is a parameter; a scale of zero says why it cannot be.
    s.activate(sweep);
    s.set_field("f_gsd_sweep_scale_end", FieldValue::Number(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_sweep_scale"));
}

#[test]
fn a_corner_rounds_two_curves_and_every_corner_of_one() {
    let mut s = Session::new();
    let frame = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(60.0, 0.0)),
            line(v(60.0, 0.0), v(60.0, 40.0)),
            line(v(60.0, 40.0), v(0.0, 40.0)),
        ],
    );
    assert!(s.run("gsd_corner"));
    s.click(frame, false);
    s.set_field("f_corner_radius", FieldValue::Length(8.0));
    assert!(!has_field(&s, "f_corner_solution"), "one curve: no choice");
    let round = ok(&mut s);
    // Each corner gives up two radii and gets a quarter circle.
    near(length(&s, round), 160.0 - 32.0 + 8.0 * PI, 1e-3);
    // The second corner by 4, then left sharp.
    let whole = |value| FieldValue::Integer {
        value,
        min: 1,
        max: 2,
    };
    for (own, saved) in [(4.0, 24.0 - 6.0 * PI), (0.0, 16.0 - 4.0 * PI)] {
        s.activate(round);
        s.set_field("f_gsd_corner", whole(2));
        s.set_field("f_gsd_corner_own", FieldValue::Length(own));
        s.ok();
        assert_eq!(s.error, None);
        near(length(&s, round), 160.0 - saved, 1e-3);
    }
    s.activate(round);
    s.set_field("f_corner_radius", FieldValue::Length(45.0));
    s.ok();
    assert_eq!(s.error, Some("err_corner_fit"));
    s.cancel();

    let a = sketch_of(&mut s, "xy plane", &[line(v(0.0, 100.0), v(90.0, 100.0))]);
    let b = sketch_of(&mut s, "xy plane", &[line(v(30.0, 80.0), v(30.0, 150.0))]);
    assert!(s.run("gsd_corner"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_corner_trim1", FieldValue::Bool(false));
    s.set_field("f_corner_trim2", FieldValue::Bool(false));
    let arc = ok(&mut s);
    near(length(&s, arc), 5.0 * FRAC_PI_2, 1e-4);
    let first = result(&s, arc, BodyKind::Wire).vertices.clone();
    s.activate(arc);
    s.set_field(
        "f_corner_solution",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 99,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_ne!(result(&s, arc, BodyKind::Wire).vertices, first);
}

#[test]
fn a_network_goes_through_curves_both_ways() {
    let mut s = Session::new();
    // A palm rest: z = 10 - x²/200 - y²/100 over 80 by 60, three curves each
    // way through common points.
    let at = |x: f64, y: f64| DVec3::new(x, y, 10.0 - x * x / 200.0 - y * y / 100.0);
    let (xs, ys) = ([-40.0, 0.0, 40.0], [-30.0, 0.0, 30.0]);
    let along: Vec<FeatureId> = ys
        .iter()
        .map(|&y| spline(&mut s, &xs.map(|x| at(x, y))))
        .collect();
    let across: Vec<FeatureId> = xs
        .iter()
        .map(|&x| spline(&mut s, &ys.map(|y| at(x, y))))
        .collect();
    assert!(s.run("gsd_network"));
    assert_eq!(s.error, None, "empty boxes wait");
    for id in &along {
        s.click(*id, false);
    }
    assert_eq!(filled(&s, "f_network_first"), Some(Pick::Several(3)));
    activate_box(&mut s, "f_network_second");
    for id in &across {
        s.click(*id, false);
    }
    let net = ok(&mut s);
    let solid = result(&s, net, BodyKind::Sheet);
    for x in xs {
        for y in ys {
            let p = at(x, y);
            let d = (solid.faces.iter())
                .map(|f| f.surface.distance(p))
                .fold(f64::INFINITY, f64::min);
            assert!(d < 1e-4, "{p} is {d} off");
        }
    }
    // A plane no curve lies on is no support.
    s.activate(net);
    activate_box(&mut s, "f_network_supports");
    let plane = s.cx.doc.state.features[0].id;
    s.click(plane, false);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_network_support_off"));
    s.cancel();
    // One way alone is not enough.
    s.activate(net);
    for id in &across {
        activate_box(&mut s, "f_network_second");
        s.click(*id, false);
    }
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
}

/// A flat strip 120 by 20 in the xy plane: a headband before it is bent.
fn strip(s: &mut Session) -> FeatureId {
    let edge = sketch_of(s, "yz plane", &[line(v(-10.0, 0.0), v(10.0, 0.0))]);
    assert!(s.run("gsd_extrude"));
    s.click(edge, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(120.0));
    ok(s)
}

#[test]
fn a_sheet_is_bent_twisted_and_pulled() {
    let mut s = Session::new();
    let band = strip(&mut s);
    near(area(&s, band), 2400.0, 1e-6);
    assert!(s.run("gsd_deform"));
    s.click(band, false);
    s.set_field("f_deform_angle", FieldValue::Angle(PI));
    let bent = ok(&mut s);
    // Bent up along Z, half a turn: the axis keeps its length, so the area
    // stays, and the ends stand two radii apart.
    near(area(&s, bent), 2400.0, 1e-2);
    let radius = 120.0 / PI;
    let high = (result(&s, bent, BodyKind::Sheet).vertices.iter())
        .map(|p| p.z.abs())
        .fold(0.0, f64::max);
    near(high, 2.0 * radius, 1e-5);

    // Twisted instead: the boxes stay, the direction row goes.
    s.activate(bent);
    s.set_field("f_deform_kind", choice(1));
    assert_eq!(filled(&s, "f_deform_element"), Some(Pick::Feature(band)));
    assert!(!has_field(&s, "f_deform_direction"));
    s.set_field("f_deform_angle", FieldValue::Angle(FRAC_PI_2));
    s.ok();
    assert_eq!(s.error, None);
    assert!(area(&s, bent) > 2400.0);

    // Pulled softly at a point: 6 up there, the ends unmoved.
    let spot = point_at(&mut s, DVec3::new(60.0, 0.0, 0.0));
    let up = id_of(&s, "xy plane");
    assert!(s.run("gsd_deform"));
    s.set_field("f_deform_kind", choice(5));
    s.click(band, false);
    s.click(spot, false);
    activate_box(&mut s, "f_deform_direction");
    s.click(up, false);
    s.set_field("f_deform_distance", FieldValue::Length(6.0));
    s.set_field("f_deform_radius", FieldValue::Length(40.0));
    let pulled = ok(&mut s);
    let solid = result(&s, pulled, BodyKind::Sheet);
    let d = solid.faces[0].surface.distance(DVec3::new(60.0, 0.0, 6.0));
    assert!(d < 1e-5, "{d}");
    assert!(solid.vertices.iter().all(|p| p.z.abs() < 1e-9));
}

#[test]
fn a_fold_is_refused_and_says_so() {
    let mut s = Session::new();
    let tube = {
        let c = sketch_of(
            &mut s,
            "yz plane",
            &[SketchEntity::Circle {
                center: v(0.0, 0.0),
                radius: 12.0,
            }],
        );
        assert!(s.run("gsd_extrude"));
        s.click(c, false);
        s.set_field("f_gsd_limit1", FieldValue::Length(40.0));
        ok(&mut s)
    };
    assert!(s.run("gsd_deform"));
    s.click(tube, false);
    s.set_field("f_deform_angle", FieldValue::Angle(1.5 * PI));
    s.ok();
    assert_eq!(s.error, Some("err_deform_folds"));
}

#[test]
fn near_keeps_the_piece_by_a_point() {
    let mut s = Session::new();
    // Two separate lines, extruded into one feature of two pieces.
    let two = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(30.0, 0.0)),
            line(v(0.0, 50.0), v(40.0, 50.0)),
        ],
    );
    assert!(s.run("gsd_extrude"));
    s.click(two, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(10.0));
    let walls = ok(&mut s);
    let spot = point_at(&mut s, DVec3::new(10.0, 60.0, 0.0));
    assert!(s.run("gsd_near"));
    s.click(walls, false);
    s.click(spot, false);
    let one = ok(&mut s);
    near(area(&s, one), 400.0, 1e-6);
    s.activate(one);
    s.set_field("f_near_furthest", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, one), 300.0, 1e-6);
}

#[test]
fn untrim_closes_the_holes_of_a_plate() {
    let mut s = Session::new();
    // The top of a triangular cover plate with a round hole.
    let plate = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(0.0, 0.0), v(80.0, 0.0)),
            line(v(80.0, 0.0), v(0.0, 60.0)),
            line(v(0.0, 60.0), v(0.0, 0.0)),
            SketchEntity::Circle {
                center: v(25.0, 20.0),
                radius: 8.0,
            },
        ],
    );
    s.click(plate, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    let shape = s.cx.build.shape(pad).expect("a solid");
    let top = (0..shape.solid.faces.len())
        .find(|&f| {
            shape.solid.faces[f].loops.len() == 2
                && shape.solid.edges[shape.solid.faces[f].loops[0][0].edge]
                    .eval(0.0)
                    .z
                    > 3.0
        })
        .expect("the top face");
    assert!(s.run("gsd_untrim"));
    s.click_sub(pad, SubRef::Face(top), false);
    assert_eq!(s.error, None);
    s.set_field("f_untrim_holes", FieldValue::Bool(true));
    let cover = ok(&mut s);
    near(area(&s, cover), 2400.0, 1e-6);
    s.activate(cover);
    s.set_field("f_untrim_holes", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    // The box round the triangle, 80 by 60 or as the plane's own axes lie.
    let whole = area(&s, cover);
    assert!(whole >= 4799.9);
    // The bottom too; the bottom again takes it out.
    let bottom = (0..s.cx.build.shape(pad).unwrap().solid.faces.len())
        .find(|&f| f != top && s.cx.build.shape(pad).unwrap().solid.faces[f].loops.len() == 2)
        .expect("the bottom face");
    s.activate(cover);
    s.set_field("f_untrim_holes", FieldValue::Bool(true));
    s.click_sub(pad, SubRef::Face(bottom), false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(result(&s, cover, BodyKind::Sheet).faces.len(), 2);
    near(area(&s, cover), 4800.0, 1e-6);
    s.activate(cover);
    s.click_sub(pad, SubRef::Face(bottom), false);
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, cover), 2400.0, 1e-6);
}

#[test]
fn a_connect_runs_on_with_the_rate_of_the_curvature() {
    let mut s = Session::new();
    let a = spline(
        &mut s,
        &[
            DVec3::new(-60.0, 10.0, 0.0),
            DVec3::new(-40.0, 4.0, 0.0),
            DVec3::new(-20.0, 0.0, 0.0),
        ],
    );
    let b = spline(
        &mut s,
        &[
            DVec3::new(20.0, 0.0, 8.0),
            DVec3::new(40.0, 6.0, 8.0),
            DVec3::new(60.0, 16.0, 8.0),
        ],
    );
    assert!(s.run("gsd_connect"));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_connect_continuity1", choice(3));
    s.set_field("f_connect_continuity2", choice(3));
    let c = ok(&mut s);
    let e = &result(&s, c, BodyKind::Wire).edges[0];
    let kangal_kernel::curve::Curve::Bspline(curve) = &e.curve else {
        panic!("not a B-spline");
    };
    assert_eq!(curve.degree(), 7, "eight conditions");
}

#[test]
fn a_parallel_curve_runs_on_both_sides() {
    let mut s = Session::new();
    let run = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(70.0, 0.0))]);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_parallel"));
    s.click(run, false);
    s.click(xy, false);
    s.set_field("f_gsd_offset", FieldValue::Length(4.0));
    s.set_field("f_gsd_parallel_both", FieldValue::Bool(true));
    let rails = ok(&mut s);
    near(length(&s, rails), 140.0, 1e-6);
    let ys: Vec<f64> = (result(&s, rails, BodyKind::Wire).vertices.iter())
        .map(|p| p.y)
        .collect();
    assert!(ys.iter().any(|y| (y - 4.0).abs() < 1e-9));
    assert!(ys.iter().any(|y| (y + 4.0).abs() < 1e-9));
}

#[test]
fn a_projection_gives_the_nearest_run_alone() {
    let mut s = Session::new();
    // A tube along X; a line above it falls on its top and its bottom.
    let round = sketch_of(
        &mut s,
        "yz plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 15.0,
        }],
    );
    assert!(s.run("gsd_extrude"));
    s.click(round, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(60.0));
    let tube = ok(&mut s);
    let a = point_at(&mut s, DVec3::new(10.0, 0.0, 30.0));
    let b = point_at(&mut s, DVec3::new(50.0, 0.0, 30.0));
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    let above = ok(&mut s);
    let xy = id_of(&s, "xy plane");
    assert!(s.run("gsd_projection"));
    s.click(above, false);
    activate_box(&mut s, "f_gsd_support");
    s.click(tube, false);
    s.set_field("f_gsd_project_type", choice(1));
    activate_box(&mut s, "f_gsd_direction");
    s.click(xy, false);
    s.set_field("f_gsd_project_nearest", FieldValue::Bool(true));
    let on = ok(&mut s);
    near(length(&s, on), 40.0, 1e-3);
    assert!((result(&s, on, BodyKind::Wire).vertices.iter()).all(|p| p.z > 14.0));
}

#[test]
fn a_vent_is_repeated_in_rows_and_round() {
    let mut s = Session::new();
    let slot = sketch_of(&mut s, "xy plane", &[line(v(20.0, 0.0), v(26.0, 0.0))]);
    assert!(s.run("gsd_extrude"));
    s.click(slot, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(5.0));
    let wall = ok(&mut s);
    let zx = id_of(&s, "zx plane");
    let yz = id_of(&s, "yz plane");
    let integer = |value| FieldValue::Integer {
        value,
        min: 1,
        max: 500,
    };
    assert!(s.run("gsd_pattern"));
    s.click(wall, false);
    s.click(yz, false);
    s.set_field("f_srf_pattern_count", integer(4));
    s.set_field("f_srf_pattern_spacing", FieldValue::Length(10.0));
    activate_box(&mut s, "f_srf_pattern_direction2");
    s.click(zx, false);
    s.set_field("f_srf_pattern_count2", integer(2));
    let grille = ok(&mut s);
    assert_eq!(result(&s, grille, BodyKind::Sheet).faces.len(), 8);
    near(area(&s, grille), 8.0 * 30.0, 1e-6);
    let mut names = s.cx.build.shape(grille).unwrap().faces.clone();
    names.sort_by_key(|n| format!("{n:?}"));
    names.dedup();
    assert_eq!(names.len(), 8, "every copy has names of its own");

    // The same slots round the z axis.
    let a = point_at(&mut s, DVec3::ZERO);
    let b = point_at(&mut s, DVec3::Z * 10.0);
    s.click(a, false);
    s.click(b, true);
    assert!(s.run("ref_line"));
    let axis = ok(&mut s);
    s.activate(grille);
    s.set_field("f_srf_pattern_kind", choice(1));
    assert_eq!(filled(&s, "f_srf_pattern_axis"), None);
    activate_box(&mut s, "f_srf_pattern_axis");
    s.click(axis, false);
    s.set_field("f_srf_pattern_count", integer(12));
    s.set_field("f_srf_pattern_whole", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(result(&s, grille, BodyKind::Sheet).faces.len(), 12);
}
