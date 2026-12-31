// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Preview button and Options > General > Live preview
//! (session_preview.rs), driven like a user on a plate with a hole: a boss
//! padded on its top face, then fillets on its vertical edges.

use crate::command::FieldValue;
use crate::common::plates::{id_of, plane_face, plate_with_hole, v};
use crate::session::Session;
use glam::DVec3;
use std::f64::consts::PI;

/// The plate 80 x 50 x 20 with its hole of diameter 20 (8000 * 10 - 100 pi
/// * 20 mm3).
fn plate_volume() -> f64 {
    80.0 * 50.0 * 20.0 - PI * 100.0 * 20.0
}

fn live_preview(s: &mut Session, on: bool) {
    assert!(s.run("options"));
    s.set_field("o_live_preview", FieldValue::Bool(on));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.live_preview(), on);
}

/// A circle of radius 6 on the top face of the plate, away from the hole,
/// and Pad started on it (Pad.2 not made yet).
fn boss_dialog(s: &mut Session) {
    let pad = id_of(s, "Pad.1");
    s.click_empty();
    assert!(s.run("sketch"));
    let top = plane_face(s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    s.click_sub(pad, top, false);
    let sketch = s.cx.active_sketch.expect("in the Sketcher");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    // The circle's centre at (15, 15) of the part, whatever the sketch axes.
    let c = plane.project(DVec3::new(15.0, 15.0, 20.0));
    assert!(s.run("circle"));
    s.point(c, 0.0);
    s.point(c + v(6.0, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    assert_eq!(s.active_id(), Some("pad"));
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 2e-3 * b, "{a} vs {b}");
}

#[test]
fn live_preview_is_on_by_default_and_the_preview_follows_every_value() {
    let mut s = plate_with_hole();
    assert!(s.live_preview());
    boss_dialog(&mut s);
    let tall = s.preview.as_ref().expect("the boss is previewed at once");
    near(tall.volume(), PI * 36.0 * 20.0);
    assert!(!s.preview_waiting());
    s.set_field("f_length", FieldValue::Length(8.0));
    near(s.preview.as_ref().unwrap().volume(), PI * 36.0 * 8.0);
    // Preview refreshes and changes nothing; the view is not reframed again.
    let generation = s.generation;
    s.cx.view_requests.clear();
    s.preview_now();
    assert!(s.generation > generation, "the view draws again");
    near(s.preview.as_ref().unwrap().volume(), PI * 36.0 * 8.0);
    assert!(s.cx.view_requests.is_empty(), "{:?}", s.cx.view_requests);
    assert!(!s.preview_waiting());
    s.ok();
    near(volume(&s), plate_volume() + PI * 36.0 * 8.0);
}

#[test]
fn without_live_preview_a_dialog_shows_its_preview_only_when_preview_is_pressed() {
    let mut s = plate_with_hole();
    live_preview(&mut s, false);
    boss_dialog(&mut s);
    assert!(s.preview.is_none(), "nothing shown before Preview");
    assert!(s.preview_waiting(), "the result waits for Preview");
    s.preview_now();
    near(s.preview.as_ref().unwrap().volume(), PI * 36.0 * 20.0);
    assert!(!s.preview_waiting());

    // A changed row makes the shown preview stale: it goes until Preview.
    s.set_field("f_length", FieldValue::Length(8.0));
    assert!(
        s.preview.is_none(),
        "the preview of 20 mm is not shown for 8 mm"
    );
    assert!(s.preview_waiting());
    s.preview_now();
    near(s.preview.as_ref().unwrap().volume(), PI * 36.0 * 8.0);

    // Something that changes no row (a refresh) keeps it shown.
    s.refresh();
    assert!(s.preview.is_some());

    // OK computes whatever was last previewed: 12 mm, never previewed.
    s.set_field("f_length", FieldValue::Length(12.0));
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    near(volume(&s), plate_volume() + PI * 36.0 * 12.0);
    assert!(!s.preview_waiting(), "no dialog, nothing waits");

    // The next dialog starts without a preview again, also after Cancel.
    assert!(s.run("pad"));
    assert!(!s.preview_waiting(), "no profile yet: nothing to preview");
    s.preview_now();
    s.cancel();
    assert!(s.run("edge_fillet"));
    assert!(s.preview.is_none());
    s.cancel();

    // Undo and redo are not touched by Preview.
    assert!(s.run("undo"));
    near(volume(&s), plate_volume());
    assert!(s.run("redo"));
    near(volume(&s), plate_volume() + PI * 36.0 * 12.0);
}

#[test]
fn without_live_preview_a_dress_up_keeps_the_body_until_preview_and_picks_make_it_stale() {
    let mut s = plate_with_hole();
    live_preview(&mut s, false);
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(5.0));
    // Two vertical edges of the plate, picked in the view.
    let edges: Vec<_> = {
        let shape = &s.cx.build.shapes[0];
        (0..shape.solid.edges.len())
            .filter(|&e| {
                let edge = &shape.solid.edges[e];
                let (a, b) = (
                    shape.solid.vertices[edge.start],
                    shape.solid.vertices[edge.end],
                );
                (a.x == b.x && a.y == b.y) && (a.x == 0.0 || a.x == 80.0) && a.y == 0.0
            })
            .collect()
    };
    assert_eq!(edges.len(), 2, "the two front vertical edges");
    s.click_sub(pad, crate::naming::SubRef::Edge(edges[0]), false);
    assert!(s.preview.is_none());
    assert_eq!(s.preview_replaces(), None, "the body is drawn as it is");
    assert!(s.preview_waiting());
    s.preview_now();
    let one = s.preview.as_ref().expect("the filleted body").volume();
    assert!(s.preview_replaces().is_some(), "drawn instead of the body");
    let cut = (25.0 - 25.0 * PI / 4.0) * 20.0;
    near(one, plate_volume() - cut);
    // A second edge picked: the shown preview is stale.
    s.click_sub(pad, crate::naming::SubRef::Edge(edges[1]), true);
    assert!(s.preview.is_none());
    assert!(s.preview_waiting());
    s.ok();
    assert_eq!(s.error, None);
    near(volume(&s), plate_volume() - 2.0 * cut);
    assert!(s.dialog().is_none());
}

/// A chamfer's preview is made by the same operation OK commits; it keeps the
/// exact solid, whose volume is the committed one, while its mesh is off only
/// by the chords of the 64-segment tessellation.
#[test]
fn a_chamfer_preview_keeps_the_exact_solid_ok_commits() {
    use crate::measure::solid_properties;
    let mut s = plate_with_hole();
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    assert!(s.preview_solid().is_none(), "nothing picked, nothing kept");
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    // The bore: both its rims are chamfered.
    let bore = crate::common::plates::face_where(&s, crate::common::plates::is_cylinder);
    s.click_sub(pad, bore, false);
    let mesh = s.preview.as_ref().expect("the chamfered body").volume();
    let kept = solid_properties(s.preview_solid().expect("the exact solid")).unwrap();
    assert!(kept.exact);
    // Two rims 2 x 2 at 45 degrees around the bore of radius 10 (Pappus:
    // the triangle of area 2 turned about the axis at radius 10 + 2/3).
    let rim = 2.0 * PI * (10.0 + 2.0 / 3.0) * 2.0;
    assert!(
        (kept.volume - (plate_volume() - 2.0 * rim)).abs() < 1e-6,
        "{}",
        kept.volume
    );
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.preview_solid().is_none());
    let shape = &s.cx.build.shapes[0];
    let committed = solid_properties(&shape.solid).unwrap();
    assert!(committed.exact);
    assert!((committed.volume - kept.volume).abs() < 1e-9 * kept.volume);
    // The same tessellation of the same solid: the meshes agree too, and
    // differ from the exact volume only by the chords around the bore
    // (radius 10 to 12, 20 deep: well under 0.2 % of its volume).
    assert!((shape.mesh.volume() - mesh).abs() < 1e-9 * mesh);
    let off = mesh - kept.volume;
    assert!(off > 0.0 && off < 2e-3 * PI * 144.0 * 20.0, "{off}");
}

#[test]
fn live_preview_is_stored_with_the_options_and_offered_in_general() {
    let mut s = Session::new();
    assert!(s.run("options"));
    let rows = s.dialog().unwrap();
    let at = |key: &str| rows.iter().position(|f| f.key == key).unwrap();
    // General is the page the window opens with.
    assert!(at("og_editing") < at("o_live_preview"));
    s.set_field("o_live_preview", FieldValue::Bool(false));
    s.ok();
    let stored = s.take_options_change().expect("stored on OK");
    assert!(!stored.live_preview);
    let back = crate::options::Options::from_json(&stored.to_json());
    assert!(!back.live_preview);
    let mut again = Session::new();
    again.set_options(back);
    assert!(!again.live_preview());
}
