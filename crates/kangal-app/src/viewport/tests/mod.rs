// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of the 3D view: camera, navigation and view memory.

use super::*;
use kangal_core::command::FieldValue;

mod framing;
mod picking;

/// An L-shaped (concave) pad: the reference part of the picking test.
pub(crate) fn l_part() -> Session {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let p = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 10.0),
        (15.0, 10.0),
        (15.0, 30.0),
        (0.0, 30.0),
    ];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s.run("line");
        s.point(DVec2::new(a.0, a.1), 0.0);
        s.point(DVec2::new(b.0, b.1), 0.0);
    }
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(15.0));
    s.ok();
    s.click_empty();
    assert_eq!(s.cx.build.shapes.len(), 1, "{:?}", s.cx.build.errors);
    s
}

/// With zebra on, a click that only changes the selection keeps the projected
/// normals: they are made again only for a new shape or when zebra is turned
/// on or off.
#[test]
fn zebra_normals_survive_a_selection_change() {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 10.0,
    });
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    s.click_empty();
    let normals = |s: &Session, kept: Vec<LitShape>| {
        vertex_normals(s, &s.visible().solids, &kept, &Default::default(), None).0
    };
    let lit = normals(&s, Vec::new());
    assert!(!lit[0].exact);
    s.cx.display.zebra = true;
    let first = normals(&s, lit);
    assert!(first[0].exact, "zebra needs the exact ones");
    let feature = first[0].shape.feature;
    let before = first[0].normals.clone();
    s.click_sub(feature, SubRef::Face(0), false);
    assert!(!s.cx.selection.is_empty());
    let again = normals(&s, first);
    assert!(Arc::ptr_eq(&before, &again[0].normals));
    s.cx.display.zebra = false;
    assert!(!normals(&s, again)[0].exact);
}

#[test]
fn zebra_vertices_carry_the_exact_surface_normal() {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 10.0,
    });
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    s.click_empty();
    let shown = s.visible();
    let shape = shown.solids[0];
    let exact = kangal_core::kernel::tess::exact_vertex_normals(&shape.solid, &shape.mesh);
    let mut flat = SceneBuffers::default();
    let mut zebra = SceneBuffers::default();
    let paint = |_: usize| SOLID;
    flat.push(
        &shape.mesh,
        shape.solid.kind(),
        SOLID,
        &paint,
        &[],
        &[],
        None,
    );
    zebra.push(
        &shape.mesh,
        shape.solid.kind(),
        SOLID,
        &paint,
        &[],
        &[],
        Some(&exact),
    );
    assert_eq!(
        flat.faces.len(),
        zebra.faces.len(),
        "the triangles do not change"
    );
    let mut differs = 0;
    for (a, b) in flat.faces.iter().zip(&zebra.faces) {
        assert_eq!(a.position, b.position);
        let [x, y, z] = b.normal;
        if z.abs() < 1e-6 {
            // A side vertex: radial and exact.
            let r = (a.position[0].hypot(a.position[1])).max(1e-6);
            assert!((x - a.position[0] / r).abs() < 1e-4 && (y - a.position[1] / r).abs() < 1e-4);
            if (a.normal[0] - x).abs() > 1e-3 || (a.normal[1] - y).abs() > 1e-3 {
                differs += 1;
            }
        }
    }
    assert!(differs > 0, "the flat normals are not the exact ones");
}

#[test]
fn normal_to_a_degenerate_plane_keeps_the_camera_finite() {
    let s = l_part();
    let mut vp = view(&s);
    let before = vp.cam.rot;
    let rect = vp.rect;
    let mut plane = Plane::XY;
    for (x, y) in [
        (DVec3::ZERO, DVec3::Y),
        (DVec3::X, DVec3::X),
        (DVec3::X, DVec3::ZERO),
        (DVec3::NAN, DVec3::Y),
    ] {
        plane.x = x;
        plane.y = y;
        vp.goal = None;
        vp.apply_one(&s, ViewRequest::NormalTo(plane), rect);
        let goal = vp.goal.unwrap();
        assert!(goal.rot.is_finite(), "{x:?} {y:?}");
        assert_eq!(goal.rot, before);
    }
    // A fine plane, its y not square to its x, still turns the camera.
    plane.x = DVec3::Y;
    plane.y = DVec3::new(0.2, 0.0, 1.0);
    vp.goal = None;
    vp.apply_one(&s, ViewRequest::NormalTo(plane), rect);
    let goal = vp.goal.unwrap();
    assert!(goal.rot.is_finite());
    assert!((goal.rot.length() - 1.0).abs() < 1e-9);
}

#[test]
fn the_palette_key_follows_the_background() {
    let mut s = Session::new();
    let dark = palette_is_light(&s);
    let mut o = s.options().clone();
    o.background = kangal_core::options::Background::Light;
    s.set_options(o);
    assert_ne!(palette_is_light(&s), dark);
    assert!(std::ptr::eq(palette(&s), &LIGHT));
    let mut o = s.options().clone();
    o.background = kangal_core::options::Background::Gradient;
    s.set_options(o);
    assert_eq!(palette_is_light(&s), dark);
    assert!(std::ptr::eq(palette(&s), &DARK));
}

fn view(s: &Session) -> Viewport {
    let mut vp = Viewport {
        rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0)),
        ..Default::default()
    };
    vp.cam = vp.fit(s, vp.rect);
    vp
}

#[test]
fn a_reframe_keeps_clear_of_a_covering_window() {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0));
    let mut vp = Viewport::default();
    assert_eq!(vp.free_rect(rect), rect);
    // A window on the right: the strip left of it.
    vp.set_covered(
        Some(Rect::from_min_size(
            Pos2::new(700.0, 20.0),
            egui::vec2(280.0, 300.0),
        )),
        None,
    );
    let free = vp.free_rect(rect);
    assert_eq!((free.min.x, free.max.x), (0.0, 700.0), "{free:?}");
    // One filling most of the view leaves no usable strip: all of it.
    vp.set_covered(
        Some(Rect::from_min_size(
            Pos2::new(100.0, 10.0),
            egui::vec2(880.0, 780.0),
        )),
        None,
    );
    assert_eq!(vp.free_rect(rect), rect);
    vp.set_covered(Some(Rect::NOTHING), None);
    assert_eq!(vp.free_rect(rect), rect);
}

#[test]
fn zooming_keeps_the_point_under_the_cursor() {
    let s = l_part();
    for perspective in [false, true] {
        let mut vp = view(&s);
        vp.cam.perspective = perspective;
        let center = vp.rect.center();
        // A point on the plane through the centre of the view: it stays
        // exactly under the cursor, in parallel and in perspective.
        let point = vp.cam.target + vp.cam.rot.inverse() * DVec3::new(30.0, 20.0, 0.0);
        let at = vp.screen_of(point);
        vp.zoom_at(center, at, 2.5);
        assert!(vp.screen_of(point).distance(at) < 0.01);
        vp.zoom_at(center, at, 0.3);
        assert!(vp.screen_of(point).distance(at) < 0.01);
        if !perspective {
            // In parallel any point under the cursor stays, e.g. on the part.
            let at = center + egui::vec2(-60.0, 40.0);
            let under = vp.centre_point(&s, center, at).unwrap();
            vp.zoom_at(center, at, 1.7);
            assert!(vp.screen_of(under).distance(at) < 0.01);
        }
    }
}

#[test]
fn rolling_turns_about_the_view_axis() {
    let s = l_part();
    let mut vp = view(&s);
    let center = vp.rect.center();
    let looking = vp.cam.rot.inverse() * DVec3::Z;
    let target = vp.screen_of(vp.cam.target);
    // A quarter turn counter-clockwise on screen, outside the disc.
    let (from, to) = (
        center + egui::vec2(350.0, 0.0),
        center + egui::vec2(0.0, -350.0),
    );
    vp.roll(center, to, to - from);
    assert!((vp.cam.rot.inverse() * DVec3::Z).abs_diff_eq(looking, 1e-9));
    assert!(vp.screen_of(vp.cam.target).distance(target) < 0.01);
    // What was to the right of the centre is now above it.
    let right = vp.cam.target;
    let mut before = view(&s);
    before.roll(center, center, egui::Vec2::ZERO);
    let p = right + before.cam.rot.inverse() * DVec3::X * 10.0;
    let q = vp.screen_of(p) - center;
    assert!(q.x.abs() < 0.01 && q.y < 0.0, "{q:?}");
}

#[test]
fn a_middle_click_centres_on_the_surface_under_the_cursor() {
    let s = l_part();
    let vp = view(&s);
    let center = vp.rect.center();
    // On the top face of the long leg.
    let top = DVec3::new(30.0, 5.0, 15.0);
    let p = vp.centre_point(&s, center, vp.screen_of(top)).unwrap();
    assert!(p.distance(top) < 1e-6, "{p}");
    // Off the part: a point on the plane through the centre, facing the viewer.
    let q = vp.centre_point(&s, center, Pos2::new(20.0, 20.0)).unwrap();
    let normal = vp.cam.rot.inverse() * DVec3::Z;
    assert!((q - vp.cam.target).dot(normal).abs() < 1e-6);
}

/// A sketch far from the camera target must not be clipped by the depth range:
/// part of it would vanish until panning.
#[test]
fn the_depth_range_holds_inactive_sketch_lines() {
    let vp = Viewport::default();
    let far = DVec3::new(900.0, -400.0, 250.0);
    let mut lines = Vec::new();
    push_line(&mut lines, far, far + DVec3::X * 50.0, DARK.sketch);
    let depth = vp.depth_range(None, &lines);
    let reach = (far + DVec3::X * 50.0 - vp.cam.target).length();
    assert!(depth >= reach, "{depth} < {reach}");
}

/// A browser canvas can report no size on the first frame: fitting then
/// would leave the camera at zero scale (found in the web build).
#[test]
fn view_requests_wait_for_a_view_with_a_size() {
    let mut s = l_part();
    let mut vp = Viewport::default();
    s.cx.view_requests = vec![ViewRequest::FitAll];
    vp.apply_view_request(&mut s, Rect::ZERO);
    assert_eq!(
        s.cx.view_requests,
        vec![ViewRequest::FitAll],
        "kept for later"
    );
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
    vp.apply_view_request(&mut s, rect);
    assert!(s.cx.view_requests.is_empty());
    assert!(vp.goal.unwrap().scale > 1.0);
}

/// The zebra of a perspective view reflects the ray from the eye, the one picks
/// are made with; a parallel view has no eye.
#[test]
fn the_perspective_zebra_reflects_the_ray_from_the_eye() {
    let mut vp = Viewport::default();
    assert_eq!(vp.eye_uniform(), [0.0; 4]);
    vp.cam.perspective = true;
    vp.cam.target = DVec3::new(10.0, -5.0, 3.0);
    vp.cam.rot = DQuat::from_rotation_x(0.7) * DQuat::from_rotation_z(-0.4);
    let [x, y, z, w] = vp.eye_uniform();
    assert_eq!(w, 1.0);
    let center = Pos2::new(400.0, 300.0);
    let ray = vp.cam.ray(center, Pos2::new(130.0, 470.0));
    let eye = DVec3::new(x as f64, y as f64, z as f64);
    assert!(eye.distance(ray.origin) < 1e-3, "{eye} {}", ray.origin);
    // The direction the shader takes for a point is the pick ray's.
    let p = ray.origin + ray.dir * 250.0;
    let d = (p - eye).normalize();
    assert!(d.dot(ray.dir) > 1.0 - 1e-9);
}

/// The dark share and the lamps go to the shader in one number, which it takes
/// apart by its whole and its broken part.
#[test]
fn the_shader_is_told_the_dark_share_and_the_lamps() {
    use kangal_core::view_settings::{row, Value};
    let mut s = Session::new();
    let told = |s: &Session| super::paint_gpu::zebra_uniform(s)[3];
    assert_eq!(told(&s), 0.5);
    let set = |s: &mut Session, key: &str, v: Value| row(key).unwrap().set(&mut s.cx.view, v);
    for (given, dark) in [(20.0, 0.2), (0.0, 0.1), (100.0, 0.9)] {
        set(&mut s, "v_stripe_dark", Value::Number(given));
        for (lamps, whole) in [(0, 0.0), (1, 1.0)] {
            set(&mut s, "v_stripe_lamps", Value::Choice(lamps));
            let w = told(&s);
            assert_eq!(w.floor(), whole);
            assert!((w.fract() - dark).abs() < 1e-6, "{w}");
        }
    }
}

/// Carries out the pending camera requests and ends the animation.
fn settle(vp: &mut Viewport, s: &mut Session) {
    let rect = vp.rect;
    vp.apply_view_request(s, rect);
    if let Some(goal) = vp.goal.take() {
        vp.cam = goal;
    }
}

fn same(a: Camera, b: Camera) -> bool {
    a.target.distance(b.target) < 1e-9
        && (a.scale - b.scale).abs() < 1e-9
        && a.rot.dot(b.rot).abs() > 1.0 - 1e-12
}

/// A sketch with one line on the yz plane, entered from Part Design.
fn enter_sketch(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let yz = s.cx.doc.state.features[1].id;
    s.click(yz, false);
    let sketch = s.cx.active_sketch.expect("in the sketch");
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Line {
            a: DVec2::new(0.0, 0.0),
            b: DVec2::new(10.0, 5.0),
        });
    sketch
}

#[test]
fn leaving_the_sketcher_brings_back_the_view_from_before() {
    let mut s = l_part();
    let mut vp = view(&s);
    settle(&mut vp, &mut s);
    let before = vp.cam;
    enter_sketch(&mut s);
    settle(&mut vp, &mut s);
    assert!(!same(vp.cam, before), "normal to the sketch");
    assert!(s.run("exit_sketch"));
    settle(&mut vp, &mut s);
    assert!(same(vp.cam, before));
    assert!(vp.saved.is_none());
}

#[test]
fn entering_and_leaving_before_the_view_draws_restores_the_view() {
    // An agent can enter and leave a sketch, and turn the view in
    // between, before the window draws a frame.
    let mut s = l_part();
    let mut vp = view(&s);
    settle(&mut vp, &mut s);
    let before = vp.cam;
    enter_sketch(&mut s);
    assert!(s.run("view_front"));
    assert!(s.run("exit_sketch"));
    settle(&mut vp, &mut s);
    assert!(same(vp.cam, before));
    // Entered while the view still turns: the view saved is where the
    // turn goes, not one from the middle of it.
    s.cx.request_view(ViewRequest::Iso);
    let rect = vp.rect;
    vp.apply_view_request(&mut s, rect);
    let iso = vp.goal.expect("turning to iso");
    enter_sketch(&mut s);
    settle(&mut vp, &mut s);
    assert!(s.run("exit_sketch"));
    settle(&mut vp, &mut s);
    assert!(same(vp.cam, iso));
}

#[test]
fn undoing_the_sketch_while_in_it_restores_the_view() {
    let mut s = l_part();
    let mut vp = view(&s);
    settle(&mut vp, &mut s);
    let before = vp.cam;
    enter_sketch(&mut s);
    settle(&mut vp, &mut s);
    while s.cx.active_sketch.is_some() {
        assert!(s.run("undo"));
    }
    settle(&mut vp, &mut s);
    assert!(same(vp.cam, before));
}

/// New or Open while in a sketch forgets the view saved for that sketch:
/// leaving the next sketch, in the new document, must not go to the old
/// document's view, which can show none of the new model.
#[test]
fn a_new_or_opened_document_does_not_inherit_the_saved_view() {
    for open in [false, true] {
        let mut s = l_part();
        let mut vp = view(&s);
        // Somewhere far from the origin, where the new model is not.
        vp.cam.target = DVec3::new(5000.0, 0.0, 0.0);
        vp.cam.scale = 40.0;
        enter_sketch(&mut s);
        settle(&mut vp, &mut s);
        if open {
            let text = kangal_core::doc::Document::new().to_json();
            assert!(s.opened(&text, None));
        } else {
            assert!(s.run("new"));
            s.answer(kangal_core::session::Answer::No);
        }
        assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
        settle(&mut vp, &mut s);
        assert!(vp.saved.is_none(), "dropped with the old document");
        let fitted = vp.cam;
        assert!(fitted.target.length() < 100.0, "fitted to the new one");
        enter_sketch(&mut s);
        settle(&mut vp, &mut s);
        assert!(s.run("exit_sketch"));
        settle(&mut vp, &mut s);
        assert!(same(vp.cam, fitted), "open = {open}");
    }
}

#[test]
fn opening_and_entering_a_sketch_before_the_view_draws_fits_first() {
    let mut s = l_part();
    let mut vp = view(&s);
    vp.cam.target = DVec3::new(5000.0, 0.0, 0.0);
    let text = kangal_core::doc::Document::new().to_json();
    assert!(s.opened(&text, None));
    enter_sketch(&mut s);
    settle(&mut vp, &mut s);
    assert!(vp.cam.target.length() < 100.0, "the FitAll was not lost");
    assert!(s.run("exit_sketch"));
    settle(&mut vp, &mut s);
    assert!(vp.cam.target.length() < 100.0);
}

/// The sample `extract`: a plate 60 x 40 x 10 with a bore of radius 8 at
/// (20, 20) (PartBody), an Extract of its top face (Extract.1, a sheet),
/// of two of its top edges (Extract.2, a wire) and of two of its top
/// corners (Extract.3, points).
pub(crate) fn open_bodies_part() -> Session {
    let mut s = Session::new();
    let text = include_str!("../../../../kangal-core/tests/samples/extract.kpart");
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

pub(crate) fn feature_named(s: &Session, name: &str) -> FeatureId {
    let f = s.cx.doc.state.features.iter().find(|f| f.name == name);
    f.unwrap_or_else(|| panic!("no {name}")).id
}
