// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smaller rows of the sketcher's tools, driven like a user
//! (docs/design/sketch-options.md, sketch-dimensions.md).

use crate::command::FieldValue;
use crate::constrain;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{
    Constraint, ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity, Tolerance,
};
use glam::{DVec2, DVec3};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    let found = s.cx.doc.state.features.iter().find(|f| f.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).id
}

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn put(s: &mut Session, curve: SketchEntity) -> ElementId {
    let sk = s.cx.active_sketch.unwrap();
    let id = s.cx.doc.sketch_mut(sk).unwrap().add(curve);
    s.refresh();
    id
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

fn ok(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
}

fn last(s: &Session) -> &Constraint {
    sketch(s).constraints.last().expect("a constraint")
}

#[test]
fn an_angle_is_measured_in_the_sector_its_value_is_put_in() {
    let mut s = sketcher();
    let flat = put(&mut s, line(v(0.0, 0.0), v(40.0, 0.0)));
    let end = 40.0 * DVec2::from_angle(50_f64.to_radians());
    let steep = put(&mut s, line(v(0.0, 0.0), end));
    assert!(s.run("constraint"));
    s.click_element(flat, false);
    s.click_element(steep, false);
    // To the left of both, above the flat line: the obtuse sector.
    s.hover(v(-15.0, 5.0), 0.0);
    let (shown, _) = s.dimension_preview().expect("the preview");
    assert!((shown.value().unwrap() - 130_f64.to_radians()).abs() < 1e-9);
    s.point(v(-15.0, 5.0), 0.0);
    let value = |s: &Session| last(s).kind.value().unwrap().to_degrees();
    assert!((value(&s) - 130.0).abs() < 1e-9, "{}", value(&s));
    // The definition turns it to the acute one, with a tolerance.
    let id = last(&s).id;
    s.edit_constraint(id);
    let options = &[];
    s.set_field(
        "f_angle_sector",
        FieldValue::Choice {
            options,
            selected: 0,
        },
    );
    s.set_field("f_value", FieldValue::Angle(60_f64.to_radians()));
    s.set_field("f_tolerance", FieldValue::Bool(true));
    s.set_field("f_tolerance_upper", FieldValue::Angle(0.01));
    ok(&mut s);
    assert!((value(&s) - 60.0).abs() < 1e-9);
    assert_eq!(
        last(&s).tolerance,
        Some(Tolerance {
            upper: 0.01,
            lower: -0.01
        })
    );
    let of = |id: ElementId| match sketch(&s).element(id).unwrap().curve {
        SketchEntity::Line { a, b } => b - a,
        _ => unreachable!("a line"),
    };
    let between = of(flat).angle_to(of(steep)).abs().to_degrees();
    assert!((between - 60.0).abs() < 1e-6, "{between}");
}

#[test]
fn a_tolerance_typed_for_several_dimensions_is_kept_in_the_file() {
    let mut s = sketcher();
    let id = put(&mut s, line(v(0.0, 0.0), v(40.0, 0.0)));
    let sk = s.cx.active_sketch.unwrap();
    let kind = ConstraintKind::Length {
        line: Ref::curve(id),
        value: 40.0,
    };
    s.cx.doc.sketch_mut(sk).unwrap().constrain(kind);
    s.refresh();
    s.click_empty();
    assert!(s.run("edit_multi_constraint"));
    s.set_field("f_tolerance", FieldValue::Bool(true));
    s.set_field("f_tolerance_upper", FieldValue::Length(0.1));
    s.set_field("f_tolerance_lower", FieldValue::Length(0.2));
    s.ok();
    assert_eq!(s.error, Some("err_tolerance_order"));
    s.set_field("f_tolerance_lower", FieldValue::Length(-0.05));
    ok(&mut s);
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    let kept = t.cx.doc.sketch(sk).unwrap().constraints[0].tolerance;
    let want = Tolerance {
        upper: 0.1,
        lower: -0.05,
    };
    assert_eq!(kept, Some(want));
}

#[test]
fn a_line_leaves_a_circle_square_to_it_at_a_typed_length() {
    let mut s = sketcher();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 10.0,
    };
    put(&mut s, circle);
    assert!(s.run("line_normal"));
    let out = DVec2::from_angle(0.7);
    s.point(out * 10.0, 0.5);
    s.hover(out * 30.0, 0.5);
    s.set_live("lf_length", Some(FieldValue::Length(12.0)));
    let sk = sketch(&s);
    let SketchEntity::Line { a, b } = sk.elements[1].curve else {
        panic!("{:?}", sk.elements)
    };
    assert!(a.distance(out * 10.0) < 1e-9 && b.distance(out * 22.0) < 1e-9);
    // On the circle, through its centre, 12 long.
    assert_eq!(sk.constraints.len(), 3, "{:?}", sk.constraints);
}

#[test]
fn a_polar_point_keeps_its_radius_and_angle_when_asked() {
    let mut s = sketcher();
    assert!(s.run("point_coordinates"));
    let options = &[];
    s.set_field(
        "pc_system",
        FieldValue::Choice {
            options,
            selected: 1,
        },
    );
    s.set_field("pc_radius", FieldValue::Length(25.0));
    s.set_field("pc_angle", FieldValue::Angle(30_f64.to_radians()));
    s.set_field("pc_keep", FieldValue::Bool(true));
    ok(&mut s);
    let sk = sketch(&s);
    assert_eq!(sk.elements[1].role, ElementRole::Construction);
    let mut trial = sk.clone();
    let solved = constrain::solve(&mut trial, &[]);
    assert_eq!(solved.dof, 0, "{:?}", sk.constraints);
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
}

#[test]
fn mirror_images_about_a_picked_line_are_made_symmetric() {
    let mut s = sketcher();
    let ids = [
        put(&mut s, line(v(5.0, 0.0), v(20.0, 12.0))),
        put(&mut s, line(v(-20.0, 12.0), v(-5.0, 0.0))),
        put(
            &mut s,
            SketchEntity::Circle {
                center: v(9.0, 20.0),
                radius: 3.0,
            },
        ),
        put(
            &mut s,
            SketchEntity::Circle {
                center: v(-9.0, 20.0),
                radius: 3.0,
            },
        ),
        put(
            &mut s,
            SketchEntity::Circle {
                center: v(0.0, 30.0),
                radius: 2.0,
            },
        ),
    ];
    s.click_empty();
    for (k, id) in ids.iter().enumerate() {
        s.click_element(*id, k > 0);
    }
    assert!(s.run("auto_constraint"));
    s.set_field(
        "ac_symmetry",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_point(Ref::V_AXIS, false);
    ok(&mut s);
    let symmetric = |c: &&Constraint| matches!(c.kind, ConstraintKind::Symmetric { .. });
    assert_eq!(sketch(&s).constraints.iter().filter(symmetric).count(), 2);
}

/// A plate 60 x 40, `height` high, and its pad.
fn plate(height: f64) -> (Session, FeatureId) {
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(60.0, 40.0), 0.0);
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    ok(&mut s);
    let pad = id_of(&s, "Pad.1");
    (s, pad)
}

fn top(s: &Session, pad: FeatureId) -> SubRef {
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let up = |f: &kangal_kernel::brep::Face| {
        let plane = f.plane();
        plane.is_some_and(|p| p.normal().distance(DVec3::Z) < 1e-9 && p.origin.z > 1.0)
    };
    SubRef::Face(solid.faces.iter().position(up).expect("the top"))
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn pad_height(s: &mut Session, pad: FeatureId, height: f64) {
    s.click_empty();
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(height));
    ok(s);
}

#[test]
fn an_isolated_sketch_stays_when_its_support_moves() {
    let (mut s, pad) = plate(20.0);
    let face = top(&s, pad);
    s.click_empty();
    assert!(s.run("positioned_sketch"));
    s.click_sub(pad, face, false);
    // The origin is the centre of the face.
    choose(&mut s, "f_pos_origin_kind", 3);
    s.click_sub(pad, face, false);
    ok(&mut s);
    let id = s.cx.active_sketch.expect("in the Sketcher");
    s.run("exit_sketch");
    let origin = |s: &Session| s.cx.sketch_plane(id).unwrap().origin;
    assert!(origin(&s).distance(DVec3::new(30.0, 20.0, 20.0)) < 1e-9);
    pad_height(&mut s, pad, 25.0);
    assert!(origin(&s).distance(DVec3::new(30.0, 20.0, 25.0)) < 1e-9);
    // Isolated it no longer follows, nor does it need the pad.
    s.click(id, false);
    assert!(s.run("change_sketch_support"));
    choose(&mut s, "f_pos_type", 2);
    ok(&mut s);
    pad_height(&mut s, pad, 10.0);
    assert!(origin(&s).distance(DVec3::new(30.0, 20.0, 25.0)) < 1e-9);
    assert!(!s.cx.doc.users_of(pad).contains(&id));
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    assert!(origin(&t).distance(DVec3::new(30.0, 20.0, 25.0)) < 1e-9);
}

#[test]
fn a_sketch_moved_to_the_bottom_face_can_leave_its_geometry_in_place() {
    let (mut s, pad) = plate(20.0);
    // A hole outline on the xy plane, off the centre.
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let ring = put(
        &mut s,
        SketchEntity::Circle {
            center: v(12.0, 9.0),
            radius: 4.0,
        },
    );
    let id = s.cx.active_sketch.unwrap();
    s.run("exit_sketch");
    let centre = |s: &Session| {
        let plane = s.cx.sketch_plane(id).unwrap();
        match s.cx.doc.sketch(id).unwrap().element(ring).unwrap().curve {
            SketchEntity::Circle { center, .. } => plane.point(center, 0.0),
            _ => unreachable!("a circle"),
        }
    };
    let face = top(&s, pad);
    s.click_empty();
    s.click(id, false);
    assert!(s.run("change_sketch_support"));
    s.click_sub(pad, face, false);
    s.set_field("f_css_keep", FieldValue::Bool(true));
    choose(&mut s, "f_pos_type", 1);
    s.set_field("f_pos_swap", FieldValue::Bool(true));
    ok(&mut s);
    // Its frame is turned over, the hole stays above where it was.
    let now = centre(&s);
    assert!(now.distance(DVec3::new(12.0, 9.0, 20.0)) < 1e-9, "{now}");
}

#[test]
fn leaving_a_sketch_that_can_move_says_so_if_wanted() {
    use crate::options::{sketcher::LEAVING_FREE, RowValue};
    for (choice, note, notice) in [(0, false, false), (1, true, false), (2, false, true)] {
        let mut s = sketcher();
        let mut o = s.options().clone();
        o.set(&LEAVING_FREE, &RowValue::Choice(choice)).unwrap();
        s.change_options(o);
        assert!(s.run("rectangle"));
        s.point(v(5.0, 5.0), 0.0);
        s.point(v(25.0, 15.0), 0.0);
        s.run("exit_sketch");
        let said = Some("note_sketch_free");
        assert_eq!((s.status_note == said, s.notice == said), (note, notice));
        assert_eq!(s.cx.active_sketch, None);
    }
}

/// H runs along the normal of a round face where it is nearest the origin.
#[test]
fn a_sketch_runs_square_to_a_round_face() {
    let mut s = sketcher();
    put(
        &mut s,
        SketchEntity::Circle {
            center: v(30.0, 40.0),
            radius: 5.0,
        },
    );
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    ok(&mut s);
    let pad = id_of(&s, "Pad.1");
    let round = |f: &kangal_kernel::brep::Face| f.plane().is_none();
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let side = SubRef::Face(solid.faces.iter().position(round).expect("the side"));
    let xy = id_of(&s, "xy plane");
    s.click_empty();
    assert!(s.run("positioned_sketch"));
    s.click(xy, false);
    let along = |s: &Session| s.dialog_row("f_pos_along").map(|f| f.value);
    if !matches!(along(&s), Some(FieldValue::Slot { active: true, .. })) {
        s.set_field(
            "f_pos_along",
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
    }
    s.click_sub(pad, side, false);
    s.set_field("f_pos_along_normal", FieldValue::Bool(true));
    ok(&mut s);
    let id = s.cx.active_sketch.expect("in the Sketcher");
    let x = s.cx.sketch_plane(id).unwrap().x;
    // From the origin the near side of the cylinder looks back at it.
    assert!(x.distance(DVec3::new(-0.6, -0.8, 0.0)) < 1e-9, "{x}");
}
