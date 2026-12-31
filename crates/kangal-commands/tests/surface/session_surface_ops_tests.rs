// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset, Variable Offset, Rough Offset, Extrapolate and Blend of
//! Surface Design, driven through the session like a user: the
//! side skin of a rounded housing drawn in a sketch, extruded and offset;
//! a draft wall run on past its top; a bottle body blended to its neck.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::check_sheet;
use kangal_kernel::tess::tessellate;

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

/// A sketch on `plane` holding `curves`. Leaves the Sketcher.
fn sketch_of(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

/// OK, accepted; the new feature.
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

/// The sheet `feature` made, checked.
fn sheet(s: &Session, feature: FeatureId) -> &Solid {
    assert_eq!(s.cx.build.error(feature), None);
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(&shape.solid), Ok(()));
    &shape.solid
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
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
            filled: None,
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

/// Every tessellation vertex of `solid`.
fn samples(solid: &Solid) -> Vec<DVec3> {
    tessellate(solid).tris.iter().flat_map(|t| t.p).collect()
}

/// The face of `solid` whose tessellation centre satisfies `pick`.
fn face_where(solid: &Solid, pick: impl Fn(DVec3) -> bool) -> usize {
    let mesh = tessellate(solid);
    (0..solid.faces.len())
        .find(|&f| {
            let pts: Vec<DVec3> = mesh
                .tris
                .iter()
                .filter(|t| t.face as usize == f)
                .flat_map(|t| t.p)
                .collect();
            !pts.is_empty() && pick(pts.iter().sum::<DVec3>() / pts.len() as f64)
        })
        .expect("a face there")
}

/// The distance of `p` from the spine of the housing's stadium (the
/// segment between the arc centres), in the xy plane.
fn from_spine(p: DVec3) -> f64 {
    let x = p.x.clamp(-20.0, 20.0);
    DVec2::new(p.x - x, p.y).length()
}

/// The side skin of a rounded housing: a stadium 60 x 20 (two walls, two
/// half-round ends of radius 10) sketched on xy and extruded 30 up as a
/// surface.
fn housing_skin(s: &mut Session) -> FeatureId {
    let curves = [
        line(v(-20.0, -10.0), v(20.0, -10.0)),
        SketchEntity::Arc {
            center: v(20.0, 0.0),
            start: v(20.0, -10.0),
            end: v(20.0, 10.0),
        },
        line(v(20.0, 10.0), v(-20.0, 10.0)),
        SketchEntity::Arc {
            center: v(-20.0, 0.0),
            start: v(-20.0, 10.0),
            end: v(-20.0, -10.0),
        },
    ];
    let sketch = sketch_of(s, "xy plane", &curves);
    assert!(s.run("gsd_extrude"));
    s.click(sketch, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    ok(s)
}

#[test]
fn an_offset_housing_skin_with_a_face_removed() {
    let mut s = Session::new();
    let skin = housing_skin(&mut s);
    assert_eq!(sheet(&s, skin).faces.len(), 4);
    // The dialog opens at once with an empty Surface box: no error; OK
    // says what is missing and keeps the dialog.
    assert!(s.run("gsd_offset"));
    assert_eq!(s.error, None);
    assert_eq!(filled(&s, "f_offset_surface"), None);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    assert_eq!(s.active_id(), Some("gsd_offset"));
    s.error = None;
    // A click on a face of the skin takes the whole surface.
    let wall = face_where(sheet(&s, skin), |c| c.y < -9.0 && c.x.abs() < 1.0);
    s.click_sub(skin, SubRef::Face(wall), false);
    assert_eq!(filled(&s, "f_offset_surface"), Some(Pick::Feature(skin)));
    s.set_field("f_offset_distance", FieldValue::Length(2.0));
    assert!(s.preview.is_some(), "the offset is previewed");
    let offset = ok(&mut s);
    assert_eq!(s.cx.doc.feature(offset).unwrap().name, "Offset.1");
    let out = sheet(&s, offset);
    assert_eq!(out.faces.len(), 4);
    let pts = samples(out);
    let side = from_spine(pts[0]) - 10.0;
    assert!((side.abs() - 2.0).abs() < 1e-6);
    assert!(pts
        .iter()
        .all(|p| (from_spine(*p) - 10.0 - side).abs() < 1e-6));
    // Redefine: leave out the left end, offset the other way.
    s.activate(offset);
    assert_eq!(s.active_id(), Some("gsd_offset"));
    activate_box(&mut s, "f_offset_removed");
    let end = face_where(sheet(&s, skin), |c| c.x < -25.0);
    s.click_sub(skin, SubRef::Face(end), false);
    assert_eq!(
        filled(&s, "f_offset_removed"),
        Some(Pick::Face(s.cx.build.shape(skin).unwrap().faces[end]))
    );
    s.set_field("f_offset_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let out = sheet(&s, offset);
    assert_eq!(out.faces.len(), 3);
    let pts = samples(out);
    assert!(pts
        .iter()
        .all(|p| (from_spine(*p) - 10.0 + side).abs() < 1e-6));
    assert!(pts.iter().all(|p| p.x > -20.0 - 1e-6));
    // Both sides: two pieces, one each way.
    s.activate(offset);
    s.set_field("f_offset_both", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let out = sheet(&s, offset);
    assert_eq!(out.faces.len(), 6);
    assert_eq!(out.shells.len(), 2);
    // Too far inwards for the half-round ends: refused with the reason.
    s.activate(offset);
    s.set_field("f_offset_both", FieldValue::Bool(false));
    s.set_field("f_offset_reverse", FieldValue::Bool(side > 0.0));
    s.set_field("f_offset_distance", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, Some("err_offset_curvature"));
    assert_eq!(s.active_id(), Some("gsd_offset"));
    s.cancel();
    // Save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(sheet(&t, offset).faces.len(), 6);
    match &t.cx.doc.feature(offset).unwrap().kind {
        FeatureKind::SurfaceOffset(x) => {
            assert!(x.both_sides && x.removed.len() == 1);
        }
        other => panic!("{other:?}"),
    }
}

/// Four walls round a rectangle 60 x 40, 30 high, moved by 5: 70 x 50 or
/// 50 x 30, with the corners closed.
#[test]
fn a_box_of_walls_is_offset_with_its_corners() {
    let mut s = Session::new();
    let corners = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)];
    let curves: Vec<SketchEntity> = (0..4)
        .map(|k| {
            let ((a, b), (c, d)) = (corners[k], corners[(k + 1) % 4]);
            line(v(a, b), v(c, d))
        })
        .collect();
    let sketch = sketch_of(&mut s, "xy plane", &curves);
    assert!(s.run("gsd_extrude"));
    s.click(sketch, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    let walls = ok(&mut s);
    s.click_empty();
    assert!(s.run("gsd_offset"));
    s.click(walls, false);
    s.set_field("f_offset_distance", FieldValue::Length(5.0));
    s.set_field("f_offset_both", FieldValue::Bool(true));
    let made = ok(&mut s);
    let out = sheet(&s, made);
    assert_eq!((out.faces.len(), out.shells.len()), (8, 2));
    let mut xs: Vec<f64> = samples(out).iter().map(|p| p.x).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let want = [-5.0, 5.0, 55.0, 65.0];
    assert!(
        xs.iter().zip(want).all(|(x, w)| (x - w).abs() < 1e-6),
        "{xs:?}"
    );
    // No room for 25 inwards: the short walls would run backwards.
    s.activate(made);
    s.set_field("f_offset_distance", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, Some("err_offset_corners"));
    s.cancel();
}

#[test]
fn a_variable_offset_and_a_rough_offset() {
    let mut s = Session::new();
    let skin = housing_skin(&mut s);
    let bottom = face_where(sheet(&s, skin), |c| c.y < -9.0 && c.x.abs() < 1.0);
    let top = face_where(sheet(&s, skin), |c| c.y > 9.0 && c.x.abs() < 1.0);
    let right = face_where(sheet(&s, skin), |c| c.x > 25.0);
    let left = face_where(sheet(&s, skin), |c| c.x < -25.0);
    // Variable: the walls 1 and 3 mm, the ends between.
    assert!(s.run("gsd_variable_offset"));
    s.click_sub(skin, SubRef::Face(bottom), false);
    assert_eq!(filled(&s, "f_offset_surface"), Some(Pick::Feature(skin)));
    s.set_field("f_offset_distance", FieldValue::Length(1.0));
    activate_box(&mut s, "f_offset_faces");
    for f in [right, left, top] {
        s.click_sub(skin, SubRef::Face(f), false);
    }
    assert_eq!(filled(&s, "f_offset_faces"), Some(Pick::Several(3)));
    // The top wall (the third face listed) gets its own 3 mm.
    s.set_field(
        "f_offset_part",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 3,
        },
    );
    s.set_field("f_offset_part_variable", FieldValue::Bool(false));
    s.set_field("f_offset_part_distance", FieldValue::Length(3.0));
    let var = ok(&mut s);
    assert_eq!(s.cx.doc.feature(var).unwrap().name, "VarOffset.1");
    let pts = samples(sheet(&s, var));
    let sign = (from_spine(pts[0]) - 10.0).signum();
    for p in &pts {
        let d = (from_spine(*p) - 10.0) * sign;
        assert!(d > 1.0 - 1e-3 && d < 3.0 + 1e-3, "{p} {d}");
        if p.x.abs() < 19.0 {
            let want = if p.y < 0.0 { 1.0 } else { 3.0 };
            assert!((d - want).abs() < 1e-6, "{p} {d}");
        }
    }
    // Rough: within its deviation of the exact offset.
    assert!(s.run("gsd_rough_offset"));
    s.click(skin, false);
    s.set_field("f_offset_distance", FieldValue::Length(2.0));
    s.set_field("f_offset_deviation", FieldValue::Length(0.5));
    let rough = ok(&mut s);
    assert_eq!(s.cx.doc.feature(rough).unwrap().name, "RoughOffset.1");
    let pts = samples(sheet(&s, rough));
    let side = (from_spine(pts[0]) - 10.0).signum() * 2.0;
    assert!(pts
        .iter()
        .all(|p| (from_spine(*p) - 10.0 - side).abs() < 0.5));
    // The deviation is a parameter to drive.
    s.set_parameter_value(&crate::params::ParamRef::feature(rough, "Deviation"), 0.25)
        .unwrap();
    match &s.cx.doc.feature(rough).unwrap().kind {
        FeatureKind::SurfaceOffset(x) => assert_eq!(x.deviation, 0.25),
        other => panic!("{other:?}"),
    }
    sheet(&s, rough);
}

/// A draft wall: a line sketched on xy, extruded 30 up as a surface.
fn draft_wall(s: &mut Session) -> FeatureId {
    let sketch = sketch_of(s, "xy plane", &[line(v(0.0, 0.0), v(40.0, 0.0))]);
    assert!(s.run("gsd_extrude"));
    s.click(sketch, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    ok(s)
}

#[test]
fn extrapolate_a_surface_edge_and_a_curve_end() {
    let mut s = Session::new();
    let wall = draft_wall(&mut s);
    let solid = sheet(&s, wall);
    let top = solid
        .free_edges()
        .into_iter()
        .find(|&e| {
            let edge = &solid.edges[e];
            edge.eval(edge.t0).z > 29.0 && edge.eval(edge.t1).z > 29.0
        })
        .unwrap();
    assert!(s.run("gsd_extrapolate"));
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    s.error = None;
    // The top edge fills the Boundary box and names the surface.
    s.click_sub(wall, SubRef::Edge(top), false);
    assert_eq!(
        filled(&s, "f_extrapolate_extrapolated"),
        Some(Pick::Feature(wall))
    );
    s.set_field("f_extrapolate_length", FieldValue::Length(12.0));
    let ext = ok(&mut s);
    assert_eq!(s.cx.doc.feature(ext).unwrap().name, "Extrapol.1");
    let out = sheet(&s, ext);
    assert_eq!(out.faces.len(), 2);
    let zmax = samples(out).iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((zmax - 42.0).abs() < 1e-6, "{zmax}");
    // Up to a plane at z = 50, the extension alone.
    let plane = {
        s.click_empty();
        assert!(s.run("ref_plane"));
        let xy = id_of(&s, "xy plane");
        s.click(xy, false);
        s.set_field("f_pl_offset", FieldValue::Length(50.0));
        ok(&mut s)
    };
    s.activate(ext);
    s.set_field("f_extrapolate_limit", choice(1));
    activate_box(&mut s, "f_extrapolate_up_to");
    s.click(plane, false);
    s.set_field("f_extrapolate_assemble", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, None);
    let out = sheet(&s, ext);
    assert_eq!(out.faces.len(), 1);
    let zs: Vec<f64> = samples(out).iter().map(|p| p.z).collect();
    let zmax = zs.iter().copied().fold(f64::MIN, f64::max);
    let zmin = zs.iter().copied().fold(f64::MAX, f64::min);
    assert!((zmax - 50.0).abs() < 1e-6 && (zmin - 30.0).abs() < 1e-6);
    // A curve: the polyline of the wall's foot run on 10 mm at its end.
    let foot = {
        let a = point_at(&mut s, DVec3::new(0.0, -20.0, 0.0));
        let b = point_at(&mut s, DVec3::new(40.0, -20.0, 0.0));
        assert!(s.run("gsd_polyline"));
        s.click(a, false);
        s.click(b, false);
        let line = ok(&mut s);
        (line, b)
    };
    assert!(s.run("gsd_extrapolate"));
    s.click(foot.1, false);
    s.click(foot.0, false);
    s.set_field("f_extrapolate_length", FieldValue::Length(10.0));
    let run_on = ok(&mut s);
    let wire = &s.cx.build.shape(run_on).unwrap().solid;
    assert_eq!(wire.kind(), Some(BodyKind::Wire));
    let far = wire
        .edges
        .iter()
        .flat_map(|e| [e.eval(e.t0), e.eval(e.t1)])
        .fold(f64::MIN, |m, p| m.max(p.x));
    assert!((far - 50.0).abs() < 1e-9, "{far}");
}

/// A reference point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok(s)
}

/// A bottle body (a cylinder of radius 30 up to z = 60) and its neck (a
/// cylinder of radius 10 from z = 80 to 100), revolved surfaces of
/// sketched lines about the sketch's axis.
fn bottle(s: &mut Session) -> (FeatureId, FeatureId) {
    let tube = |s: &mut Session, r: f64, y0: f64, y1: f64| {
        s.click_empty();
        assert!(s.run("sketch"));
        let p = id_of(s, "xy plane");
        s.click(p, false);
        let id = s.cx.active_sketch.unwrap();
        let sk = s.cx.doc.sketch_mut(id).unwrap();
        sk.add(line(v(r, y0), v(r, y1)));
        let axis = sk.add(line(v(0.0, -10.0), v(0.0, 120.0)));
        sk.set_role(axis, crate::sketch::ElementRole::Axis);
        assert!(s.run("exit_sketch"));
        s.click_empty();
        assert!(s.run("gsd_revolve"));
        s.click(id, false);
        ok(s)
    };
    let body = tube(s, 30.0, 0.0, 60.0);
    let neck = tube(s, 10.0, 80.0, 100.0);
    (body, neck)
}

/// The free circle of `feature`'s sheet at height `y` (the sketch's y is
/// the model's y).
fn rim(s: &Session, feature: FeatureId, y: f64) -> usize {
    let solid = sheet(s, feature);
    solid
        .free_edges()
        .into_iter()
        .find(|&e| (solid.edges[e].eval(solid.edges[e].t0).y - y).abs() < 1e-6)
        .expect("a rim there")
}

#[test]
fn a_blend_from_bottle_shoulder_to_neck() {
    let mut s = Session::new();
    let (body, neck) = bottle(&mut s);
    assert!(s.run("gsd_blend"));
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_gsd_missing"));
    s.error = None;
    // First curve, first support, second curve, second support: each
    // click goes on to the next box. An edge of a surface brings its
    // support with it, so two clicks fill all four.
    let (low, high) = (rim(&s, body, 60.0), rim(&s, neck, 80.0));
    s.click_sub(body, SubRef::Edge(low), false);
    s.click_sub(neck, SubRef::Edge(high), false);
    assert_eq!(filled(&s, "f_blend_support1"), Some(Pick::Feature(body)));
    assert_eq!(filled(&s, "f_blend_support2"), Some(Pick::Feature(neck)));
    // Tangency on both sides by default.
    assert_eq!(
        field(&s, "f_blend_continuity1"),
        FieldValue::Choice {
            options: crate::surface_ops::SurfaceContinuity::LABELS,
            selected: 1
        }
    );
    let shoulder = ok(&mut s);
    assert_eq!(s.cx.doc.feature(shoulder).unwrap().name, "Blend.1");
    let out = sheet(&s, shoulder);
    for p in samples(out) {
        assert!(p.y > 60.0 - 1e-6 && p.y < 80.0 + 1e-6, "{p}");
        let r = DVec2::new(p.x, p.z).length();
        assert!(r < 30.0 + 1e-3 && r > 10.0 - 1e-3, "{p}");
    }
    // Curvature on the body side, a longer pull at the neck.
    s.activate(shoulder);
    s.set_field("f_blend_continuity1", choice(2));
    s.set_field("f_blend_tension2", FieldValue::Number(1.5));
    // Its change too, and a fuller shoulder.
    s.set_field("f_blend_rate1", FieldValue::Bool(true));
    s.set_field("f_blend_bulge1", FieldValue::Number(0.5));
    s.ok();
    assert_eq!(s.error, None);
    sheet(&s, shoulder);
    // Without its support a side is point continuous: the blend still
    // runs between the two rims.
    s.activate(shoulder);
    // An emptied box: the slot set empty clears it.
    activate_box(&mut s, "f_blend_support1");
    assert_eq!(filled(&s, "f_blend_support1"), None);
    s.ok();
    assert_eq!(s.error, None);
    sheet(&s, shoulder);
    // A point of the body's rim joined to the neck's a quarter turn on; a
    // point without its partner is refused.
    let low = point_at(&mut s, DVec3::new(30.0, 60.0, 0.0));
    let high = point_at(&mut s, DVec3::new(0.0, 80.0, 10.0));
    s.activate(shoulder);
    activate_box(&mut s, "f_blend_coupled1");
    s.click(low, false);
    s.ok();
    assert_eq!(s.error, Some("err_blend_coupled_count"));
    s.error = None;
    s.click(high, false);
    s.ok();
    assert_eq!(s.error, None);
    sheet(&s, shoulder);
    // Undo, save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    sheet(&t, shoulder);
}

/// The sample opens with its three surface operations.
#[test]
fn the_sample_keeps_its_surface_operations() {
    let text = include_str!("../../../kangal-core/tests/samples/surface_offsets.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(sheet(&s, id_of(&s, "Offset.1")).faces.len(), 4);
    assert_eq!(sheet(&s, id_of(&s, "Extrapol.1")).faces.len(), 5);
    sheet(&s, id_of(&s, "Blend.1"));
}

fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key} is {other:?}"),
    }
}

#[test]
fn the_analyses_read_a_drafted_housing() {
    let mut s = Session::new();
    let skin = housing_skin(&mut s);
    // Draft Analysis: empty, nothing shown and no error.
    assert!(s.run("gsd_draft_analysis"));
    assert_eq!(s.error, None);
    assert!(s.overlay().is_empty());
    assert_eq!(field(&s, "f_an_draft_min"), FieldValue::Info("an_none"));
    // The walls stand along the z axis: no draft anywhere, all red.
    s.click_sub(skin, SubRef::Face(0), false);
    assert_eq!(filled(&s, "f_an_elements"), Some(Pick::Feature(skin)));
    assert!(reading(&s, "f_an_draft_min").abs() < 1e-6);
    assert!(reading(&s, "f_an_draft_max").abs() < 1e-6);
    let overlay = s.overlay();
    assert!(!overlay.shaded.is_empty());
    assert!(overlay
        .shaded
        .iter()
        .all(|(_, c)| c.iter().all(|c| c[0] > 200)));
    // Pulled along x (the yz plane's normal), the round ends turn from
    // -90 to 90 degrees.
    activate_box(&mut s, "f_an_direction");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    assert!((reading(&s, "f_an_draft_max").to_degrees() - 90.0).abs() < 1.0);
    assert!((reading(&s, "f_an_draft_min").to_degrees() + 90.0).abs() < 1.0);
    s.ok();
    assert!(s.active_id().is_none());
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .all(|f| !f.name.contains("Analysis")));
    // Curvature Analysis: the ends' radius of 10 is the smallest.
    assert!(s.run("gsd_curvature_analysis"));
    s.click(skin, false);
    assert!((reading(&s, "f_an_min_radius") - 10.0).abs() < 1e-3);
    s.set_field("f_an_curvature_type", choice(1));
    assert!(!s.overlay().shaded.is_empty());
    s.cancel();
    // A curve: its comb.
    let a = point_at(&mut s, DVec3::new(0.0, 0.0, 0.0));
    let b = point_at(&mut s, DVec3::new(20.0, 10.0, 0.0));
    let c = point_at(&mut s, DVec3::new(40.0, 0.0, 0.0));
    assert!(s.run("gsd_spline"));
    for p in [a, b, c] {
        s.click(p, false);
    }
    let spline = ok(&mut s);
    assert!(s.run("gsd_curvature_analysis"));
    s.click(spline, false);
    assert!(!s.overlay().coloured.is_empty());
    s.cancel();
    // Connect Checker: two walls end to end, 0.05 apart.
    let first = draft_wall(&mut s);
    let sketch = sketch_of(&mut s, "xy plane", &[line(v(40.05, 0.0), v(80.0, 0.0))]);
    assert!(s.run("gsd_extrude"));
    s.click(sketch, false);
    s.set_field("f_gsd_limit1", FieldValue::Length(30.0));
    let second = ok(&mut s);
    assert!(s.run("gsd_connect_checker"));
    s.click(first, false);
    s.click(second, false);
    assert_eq!(field(&s, "f_an_connections"), FieldValue::Count(1));
    assert!((reading(&s, "f_an_gap_max") - 0.05).abs() < 1e-6);
    assert!(reading(&s, "f_an_angle_max") < 1e-6);
    s.set_field("f_an_max_gap", FieldValue::Length(0.01));
    assert_eq!(field(&s, "f_an_connections"), FieldValue::Count(0));
    s.cancel();
    // The housing's own inner edges, by their curvature.
    assert!(s.run("gsd_connect_checker"));
    s.click(first, false);
    assert_eq!(field(&s, "f_an_connections"), FieldValue::Count(0));
    s.set_field("f_an_internal", FieldValue::Bool(true));
    s.set_field("f_an_show", choice(2));
    assert_eq!(
        field(&s, "f_an_connections"),
        FieldValue::Count(0),
        "one face"
    );
    s.cancel();
}
