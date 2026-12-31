// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sketch frame follows its support continuously
//! (docs/design/sketch-frame.md): on a reference plane H and V are the plane's
//! own axes, so a parameter that tilts the plane only tilts what is sketched on
//! it; on a face they follow the closest origin plane; sketches of v22..v28
//! files whose frame the new rule would move keep the old one.

use crate::command::FieldValue;
use crate::commands::{REF_LINE_TYPES, REF_PLANE_TYPES, REF_POINT_TYPES};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::params::ParamRef;
use crate::session::Session;
use crate::sketch::{made_axes, SketchEntity, Support};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;
use kangal_kernel::geom::Plane;
use std::f64::consts::PI;

const EPS: f64 = 1e-9;

fn d3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-9)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn start_ref(s: &mut Session, tool: &str, ty: &str) {
    s.click_empty();
    assert!(s.run(tool), "{tool} starts");
    let (key, options) = match tool {
        "ref_point" => ("f_pt_type", REF_POINT_TYPES),
        "ref_line" => ("f_ln_type", REF_LINE_TYPES),
        _ => ("f_pl_type", REF_PLANE_TYPES),
    };
    let selected = options.iter().position(|t| *t == ty).unwrap_or(0);
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn ok_ref(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    last(s)
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    start_ref(s, "ref_point", "");
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok_ref(s)
}

/// A sketch on the plane feature `on` holding `curves` (sketch
/// coordinates, as typed), the Sketcher left.
fn sketch_on(s: &mut Session, on: FeatureId, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

fn circle(h: f64, v: f64, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: DVec2::new(h, v),
        radius,
    }
}

/// Pad of the selected sketch, `length` each way.
fn pad_mirrored(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn properties(solid: &kangal_kernel::brep::Solid) -> kangal_kernel::measure::SolidProperties {
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).expect("measurable")
}

/// The part's exact volume.
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    properties(&s.cx.build.shapes[0].solid).volume
}

/// The axis of the cylinder of `feature`'s tool.
fn tool_axis(s: &Session, feature: FeatureId) -> DVec3 {
    let tool = s.cx.build.tool(feature).expect("a tool");
    tool.solid
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface::Cylinder(c) => Some(c.frame.z),
            _ => None,
        })
        .expect("a cylinder")
}

const BOSS_1: f64 = PI * 30.0 * 30.0 * 40.0;
const BOSS_2: f64 = PI * 25.0 * 25.0 * 34.0;

/// A robot arm link, its two bosses: boss 1 Ø60 x 40 on xy about the z axis;
/// Plane.1 through a line along x at an angle of 90 degrees to xy; boss 2 Ø50 x
/// 34 (17 each way) sketched on it at H = 100 (the circle typed at (100, 0)).
fn link() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch_on(&mut s, xy, &[circle(0.0, 0.0, 30.0)]);
    pad_mirrored(&mut s, 20.0);
    let a = point_at(&mut s, d3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, d3(10.0, 0.0, 0.0));
    start_ref(&mut s, "ref_line", "");
    s.click(a, false);
    s.click(b, false);
    let axis = ok_ref(&mut s);
    start_ref(&mut s, "ref_plane", "pl_type_angle");
    s.click(axis, false);
    s.click(xy, false);
    s.set_field("f_pl_angle", FieldValue::Angle(90f64.to_radians()));
    let plane = ok_ref(&mut s);
    let sketch = sketch_on(&mut s, plane, &[circle(100.0, 0.0, 25.0)]);
    let boss = pad_mirrored(&mut s, 17.0);
    (s, plane, sketch, boss)
}

/// The boss angle edited by its parameter 90 -> 75 -> 60 degrees: the sketch
/// keeps H along the rotation axis (x), so boss 2 stays centred on (100, 0, 0)
/// and only tilts with the plane; its volume and the part's stay those of the
/// hand calculation.
#[test]
fn a_parameter_edit_of_the_plane_angle_only_tilts_the_boss() {
    let (mut s, plane, sketch, boss) = link();
    let angle = ParamRef::feature(plane, "Angle");
    for deg in [90.0f64, 75.0, 60.0] {
        if deg != 90.0 {
            s.set_parameter(&angle, &format!("{deg}")).unwrap();
        }
        let t = deg.to_radians();
        // The plane: through x, its normal turned from +z about x.
        let n = d3(0.0, -t.sin(), t.cos());
        let frame = s.cx.sketch_plane(sketch).unwrap();
        assert!(same(frame.normal(), n), "{deg}: normal {}", frame.normal());
        assert!(same(frame.x, DVec3::X), "{deg}: H {}", frame.x);
        assert!(same(frame.y, n.cross(DVec3::X)), "{deg}: V {}", frame.y);
        assert!(same(frame.origin, DVec3::ZERO), "{deg}: {}", frame.origin);
        // Boss 2: π 25² 34 about (100, 0, 0), along the plane normal.
        let tool = properties(&s.cx.build.tool(boss).unwrap().solid);
        assert!(
            (tool.volume - BOSS_2).abs() < 1e-6 * BOSS_2,
            "{deg}: {}",
            tool.volume
        );
        assert!(
            tool.centroid.abs_diff_eq(d3(100.0, 0.0, 0.0), 1e-6),
            "{deg}: centre {}",
            tool.centroid
        );
        assert!(tool_axis(&s, boss).cross(n).length() < 1e-9, "{deg}");
        // The bosses stay apart: the part is their sum.
        let v = volume(&s);
        assert!((v - BOSS_1 - BOSS_2).abs() < 1e-6 * v, "{deg}: {v}");
    }
    // Undo goes back through 75 to 90 degrees, and the boss with it.
    assert!(s.run("undo"));
    assert!(s.run("undo"));
    let tool = properties(&s.cx.build.tool(boss).unwrap().solid);
    assert!(tool.centroid.abs_diff_eq(d3(100.0, 0.0, 0.0), 1e-6));
    assert!(tool_axis(&s, boss).cross(DVec3::Y).length() < 1e-9);
}

/// A small tilt of the plane moves the sketch geometry by a small amount:
/// the frame is continuous at the axis-aligned position.
#[test]
fn the_frame_on_a_reference_plane_is_continuous_through_an_axis_aligned_angle() {
    let (mut s, plane, sketch, _) = link();
    let angle = ParamRef::feature(plane, "Angle");
    // A sketch point off both axes, (100, 10), in 3D.
    let at = |s: &Session| {
        s.cx.sketch_plane(sketch)
            .unwrap()
            .point(DVec2::new(100.0, 10.0), 0.0)
    };
    let p90 = at(&s);
    assert!(same(p90, d3(100.0, 0.0, 10.0)), "{p90}");
    s.set_parameter(&angle, "89.9").unwrap();
    let p899 = at(&s);
    // 10 mm from the axis turned by 0.1 degree: 0.0175 mm.
    let moved = p90.distance(p899);
    assert!((moved - 10.0 * 0.1f64.to_radians()).abs() < 1e-6, "{moved}");
}

/// On a plane tangent to a cylinder, H runs along the cylinder's axis (the
/// plane's own x), V = normal x H.
#[test]
fn a_sketch_on_a_tangent_plane_has_h_along_the_cylinder_axis() {
    let (mut s, _, _, _) = link();
    let body = s.cx.build.shapes[0].feature;
    let solid = &s.cx.build.shapes[0].solid;
    let hub = (0..solid.faces.len())
        .find(|&f| matches!(&solid.faces[f].surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9))
        .unwrap();
    let at = point_at(&mut s, d3(40.0, 0.0, 5.0));
    start_ref(&mut s, "ref_plane", "pl_type_tangent");
    s.click_sub(body, SubRef::Face(hub), false);
    s.click(at, false);
    let plane = ok_ref(&mut s);
    let sketch = sketch_on(&mut s, plane, &[]);
    let frame = s.cx.sketch_plane(sketch).unwrap();
    assert!(same(frame.normal(), DVec3::X), "{}", frame.normal());
    assert!(
        frame.x.cross(DVec3::Z).length() < EPS,
        "H along z: {}",
        frame.x
    );
    assert!(same(frame.y, DVec3::X.cross(frame.x)));
    assert!(same(frame.origin, d3(30.0, 0.0, 0.0)), "{}", frame.origin);
}

/// On a face that nothing gave a frame: H is x on one that faces up or down,
/// level on a side, whose V then points up; a face tilted a little keeps it.
#[test]
fn a_face_without_a_frame_of_its_own_has_a_level_h() {
    let flat = |n: DVec3| {
        let x = n.any_orthonormal_vector();
        Plane {
            origin: n * 5.0,
            x,
            y: n.cross(x),
        }
    };
    // (normal, H, V) of faces parallel to the origin planes.
    for (n, h, v) in [
        (DVec3::Z, DVec3::X, DVec3::Y),
        (-DVec3::Z, DVec3::X, -DVec3::Y),
        (DVec3::X, DVec3::Y, DVec3::Z),
        (-DVec3::X, -DVec3::Y, DVec3::Z),
        (DVec3::Y, -DVec3::X, DVec3::Z),
        (-DVec3::Y, DVec3::X, DVec3::Z),
    ] {
        let f = made_axes(&flat(n));
        assert!(same(f.x, h) && same(f.y, v), "{n}: {f:?}");
        assert!(same(f.origin, n * 5.0));
    }
    // The -y face turned 0.1 degree about x: H stays, V turns with it.
    let t = 0.1f64.to_radians();
    let f = made_axes(&flat(d3(0.0, -t.cos(), t.sin())));
    assert!(same(f.x, DVec3::X), "{}", f.x);
    assert!(f.y.angle_between(DVec3::Z) < 0.002, "{}", f.y);
    // A reference plane offset from a face takes the face rule; one built
    // by its definition keeps its own axes.
    let own = Plane {
        origin: d3(0.0, 3.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let on = Support::Plane(FeatureId(7));
    assert_eq!(on.sketch_frame(own, false), own);
    assert_eq!(
        on.sketch_frame(own, true),
        made_axes(&own),
        "copied from a face"
    );
    assert!(same(made_axes(&own).x, -DVec3::X));
}

/// An offset of a planar face is face-framed through a chain of copies;
/// an offset of an origin plane is not.
#[test]
fn offsets_of_faces_take_the_face_rule() {
    let (mut s, _, _, _) = link();
    let body = s.cx.build.shapes[0].feature;
    let solid = &s.cx.build.shapes[0].solid;
    // Boss 1's top face (z = 20).
    let top = (0..solid.faces.len())
        .find(|&f| {
            solid.faces[f]
                .plane()
                .is_some_and(|p| same(p.normal(), DVec3::Z) && (p.origin.z - 20.0).abs() < EPS)
        })
        .unwrap();
    start_ref(&mut s, "ref_plane", "pl_type_offset");
    s.click_sub(body, SubRef::Face(top), false);
    s.set_field("f_pl_offset", FieldValue::Length(5.0));
    let off = ok_ref(&mut s);
    start_ref(&mut s, "ref_plane", "pl_type_offset");
    s.click(off, false);
    s.set_field("f_pl_offset", FieldValue::Length(5.0));
    let off2 = ok_ref(&mut s);
    assert!(crate::reference::plane_axes_from_face(&s.cx.doc, off));
    assert!(crate::reference::plane_axes_from_face(&s.cx.doc, off2));
    let xy = id_of(&s, "xy plane");
    assert!(!crate::reference::plane_axes_from_face(&s.cx.doc, xy));
    let sketch = sketch_on(&mut s, off2, &[]);
    let frame = s.cx.sketch_plane(sketch).unwrap();
    assert!(
        same(frame.x, DVec3::X) && same(frame.y, DVec3::Y),
        "{frame:?}"
    );
    assert!(same(frame.origin, d3(0.0, 0.0, 30.0)), "{}", frame.origin);
}

// ---- A saved part --------------------------------------------------------------

/// A whole part: the link with the plane's Angle parameter edited to 75
/// degrees.
fn whole_part() -> Session {
    let (mut s, plane, _, _) = link();
    let angle = ParamRef::feature(plane, "Angle");
    s.set_parameter(&angle, "75").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "sketch frame".into();
    s
}

#[test]
fn a_saved_part_keeps_the_tilted_boss() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let sketch = id_of(&s, "Sketch.2");
    let frame = s.cx.sketch_plane(sketch).unwrap();
    assert!(same(frame.x, DVec3::X), "{}", frame.x);
    let boss = id_of(&s, "Pad.2");
    let tool = properties(&s.cx.build.tool(boss).unwrap().solid);
    assert!(tool.centroid.abs_diff_eq(d3(100.0, 0.0, 0.0), 1e-6));
}
