// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills by a rule (docs/design/implicit-core.md, "Fills by a rule"), driven
//! like a user: a share in place of a wall, faces without a skin, one side
//! solid, cells round an axis, loose ends; and a picture placed once.

use crate::command::{FieldValue, Pick};
use crate::common::plates::{field, id_of, pad_of};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::implicit::{made_of, ImplicitBody, StoredImage};
use crate::session::Session;
use glam::DVec3;

/// A cube of 40 with a corner at the origin, and the dialog open on it.
fn cube(tool: &str) -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 40.0, 40.0, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run(tool));
    s.click(body, false);
    s
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        FieldValue::Count(n) => n as f64,
        other => panic!("{key}: {other:?}"),
    }
}

fn made(s: &mut Session, name: &str) -> (FeatureId, f64) {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let id = id_of(s, name);
    let made = made_of(&s.cx.build, id).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    (id, made.volume())
}

fn data(doc: &Document, id: FeatureId) -> ImplicitBody {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::Implicit(x)) => x.clone(),
        _ => panic!("not an implicit body"),
    }
}

/// Struts along the edges of cubes fill `3 pi x² - 8 root(2) x³`: a fifth at a
/// radius of 0.16235 cells. Gyroid walls of a tenth of the cell fill 0.305.
#[test]
fn a_share_gives_the_wall_of_the_series() {
    let mut s = cube("gt_lattice_fill");
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_skin", 0.0);
    choose(&mut s, "f_gt_wall_by", 1);
    s.set_field("f_gt_share_goal", FieldValue::Number(20.0));
    let r = reading(&s, "f_gt_radius_used");
    assert!((r / 1.6235 - 1.0).abs() < 0.02, "{r}");
    assert!((reading(&s, "f_gt_share_inside") - 20.0).abs() < 0.5);
    // The corners of the mesh lie on the struts and its sides within them: at
    // cells of 0.78, 0.4 and 0.3 it lacks 636, 132 and 79 of 12800 mm³, as the
    // square of the cell. The cell a preview chooses is too coarse to measure.
    length(&mut s, "f_gt_preview_cell", 0.3);
    let (id, volume) = made(&mut s, "Lattice Fill.1");
    assert!((volume / 12_800.0 - 1.0).abs() < 0.01, "{volume}");
    // The share is kept, not the radius it gave.
    let kept = data(&s.cx.doc, id);
    assert_eq!(
        (kept.param("Share"), kept.param("Radius")),
        (Some(20.0), Some(1.0))
    );

    let mut s = cube("gt_tpms_fill");
    length(&mut s, "f_gt_skin", 0.0);
    choose(&mut s, "f_gt_wall_by", 1);
    s.set_field("f_gt_share_goal", FieldValue::Number(30.5));
    let wall = reading(&s, "f_gt_wall_used");
    assert!((wall - 1.0).abs() < 0.03, "{wall}");
    // Back to a size: it goes on from the one found.
    choose(&mut s, "f_gt_wall_by", 0);
    match field(&s, "f_gt_wall") {
        FieldValue::Length(v) => assert!((v - wall).abs() < 1e-3, "{v} {wall}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_share_that_cannot_be_had_says_what_can() {
    let mut s = cube("gt_lattice_fill");
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_skin", 0.0);
    choose(&mut s, "f_gt_wall_by", 1);
    s.set_field("f_gt_share_goal", FieldValue::Number(90.0));
    s.ok();
    assert_eq!(s.error, Some("err_gt_share"));
}

/// With one side solid half of the room is full, and half a wall beside it.
#[test]
fn one_side_of_the_sheet_is_solid() {
    let mut s = cube("gt_tpms_fill");
    length(&mut s, "f_gt_skin", 0.0);
    s.set_field("f_gt_one_side", FieldValue::Bool(true));
    let (_, volume) = made(&mut s, "TPMS Fill.1");
    let want = 64_000.0 * (0.5 + 0.5 * 0.3048);
    assert!((volume / want - 1.0).abs() < 0.03, "{volume} for {want}");
}

/// The skin is gone at the top, to the rim of the sides.
#[test]
fn a_face_without_a_skin_shows_the_fill() {
    let mut s = cube("gt_tpms_fill");
    length(&mut s, "f_gt_wall", 0.5);
    length(&mut s, "f_gt_skin", 2.0);
    let slot = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_gt_open", slot);
    let pad = id_of(&s, "Pad.1");
    let shape = s.cx.build.shape(pad).unwrap();
    let top = (0..shape.solid.faces.len())
        .find(|i| {
            let ends = shape.solid.faces[*i].loops.iter().flatten();
            ends.map(|c| &shape.solid.edges[c.edge])
                .all(|e| (e.curve.eval(e.t0).z - 40.0).abs() < 1e-9)
        })
        .unwrap();
    s.click_sub(pad, crate::naming::SubRef::Face(top), false);
    assert!(matches!(
        field(&s, "f_gt_open"),
        FieldValue::Slot {
            filled: Some(Pick::Face(_)),
            ..
        }
    ));
    let (id, _) = made(&mut s, "TPMS Fill.1");
    let made = made_of(&s.cx.build, id).unwrap();
    let tape = kangal_implicit::Tape::new(&made.graph, made.root).unwrap();
    let full = |z: f64| {
        let at = |n: u32| 5.0 + 1.5 * f64::from(n);
        (0..400)
            .filter(|n| tape.eval(DVec3::new(at(n % 20), at(n / 20), z)) < 0.0)
            .count()
    };
    assert_eq!(full(1.0), 400);
    assert!(full(39.0) < 200);
    assert!(tape.eval(DVec3::new(1.0, 17.3, 39.9)) < 0.0);
    // Kept in the file.
    let again = Document::from_json(&s.cx.doc.to_json()).unwrap();
    assert_eq!(data(&again, id).keep_out.open.len(), 1);
}

/// Nodes at 5, 15, 25 and 35: 144 struts are whole, 96 are cut at the six
/// faces; the net joins their ends by 24 struts on each face and 4 over each
/// edge.
#[test]
fn loose_ends_go_or_are_joined() {
    let mut s = cube("gt_lattice_fill");
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_skin", 0.0);
    for key in ["f_gt_shift_x", "f_gt_shift_y", "f_gt_shift_z"] {
        length(&mut s, key, 5.0);
    }
    choose(&mut s, "f_gt_ends", 2);
    assert_eq!(reading(&s, "f_gt_struts"), 144.0);
    assert_eq!(reading(&s, "f_gt_struts_net"), 192.0);
    choose(&mut s, "f_gt_ends", 1);
    assert_eq!(reading(&s, "f_gt_struts_out"), 96.0);
    let (id, _) = made(&mut s, "Lattice Fill.1");
    let made = made_of(&s.cx.build, id).unwrap();
    let tape = kangal_implicit::Tape::new(&made.graph, made.root).unwrap();
    // The outermost node stands, and nothing beside it to the face.
    assert!(tape.eval(DVec3::new(5.0, 5.0, 5.0)) < 0.0);
    assert!(tape.eval(DVec3::new(5.0, 5.0, 2.0)) > 0.0);
}

#[test]
fn cells_run_round_an_axis() {
    let mut s = cube("gt_tpms_fill");
    choose(&mut s, "f_gt_run", 1);
    s.set_field("f_gt_round", FieldValue::Number(20.0));
    let radius = reading(&s, "f_gt_true_radius");
    assert!((radius - 200.0 / std::f64::consts::TAU).abs() < 1e-9);
    let (id, _) = made(&mut s, "TPMS Fill.1");
    s.activate(id);
    assert_eq!(field(&s, "f_gt_round"), FieldValue::Number(20.0));
}

/// A white picture 10 wide, once in the middle of a face: 10 by 10 by 0.5 more.
#[test]
fn a_picture_stands_once_where_it_is_put() {
    let mut s = cube("gt_image_texture");
    let mut png = std::io::Cursor::new(Vec::new());
    image::GrayImage::from_pixel(2, 2, image::Luma([255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let picture = StoredImage::new("white.png", png.get_ref());
    let text = format!("white.png|{}", picture.png);
    s.set_field_text("f_gt_image", &text);
    choose(&mut s, "f_gt_mapping", 1);
    length(&mut s, "f_gt_image_width", 10.0);
    s.set_field("f_gt_once", FieldValue::Bool(true));
    length(&mut s, "f_gt_middle_u", 20.0);
    length(&mut s, "f_gt_middle_v", 20.0);
    s.ok();
    assert_eq!(s.error, None);
    let made = made_of(&s.cx.build, id_of(&s, "Image Texture.1")).unwrap();
    let tape = kangal_implicit::Tape::new(&made.graph, made.root).unwrap();
    // Above the top: out in the middle, flat beside it.
    assert!(tape.eval(DVec3::new(20.0, 20.0, 40.3)) < 0.0);
    assert!(tape.eval(DVec3::new(32.0, 20.0, 40.3)) > 0.0);
}
