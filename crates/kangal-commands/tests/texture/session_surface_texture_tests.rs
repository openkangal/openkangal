// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Texture, Image Texture and Voronoi Fill
//! (docs/design/surface-texture.md), driven like a user: a grip handle
//! (a pad, a shaft, fillets, a shell) knurled on its cylinder and
//! converted to a mesh and a solid; every pattern on a plate, saved,
//! reopened and redefined; an image embossed on a lid; a block filled with
//! seeded Voronoi cells.

use crate::command::{FieldValue, Pick};
use crate::common::handles::{face_where, grip_handle};
use crate::common::plates::{field, id_of, pad_of};
use crate::doc::{FeatureId, FeatureKind};
use crate::implicit::{Generator, SurfacePattern, TextureMap};
use crate::naming::SubRef;
use crate::session::Session;
use kangal_kernel::surface::Surface;

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn number(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Number(value));
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    s.set_field(
        key,
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

fn no_errors(s: &Session) {
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
}

fn the_body(s: &Session) -> std::sync::Arc<crate::body::Body> {
    let body = id_of(s, "PartBody");
    s.cx.build.body(body).expect("the body has a solid")
}

#[test]
fn a_grip_handle_is_knurled_on_its_cylinder_and_converts_to_a_solid() {
    let mut s = grip_handle();
    let volume = crate::measure::solid_properties(&the_body(&s).solid)
        .unwrap()
        .volume;
    // Surface Texture with nothing selected: its Faces box waits, no
    // error.
    s.click_empty();
    assert!(s.run("gt_surface_texture"));
    assert_eq!(s.error, None);
    assert_eq!(
        field(&s, "f_gt_faces"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    // The outer cylinder of the grip.
    let (f, grip) = face_where(
        &s,
        |x| matches!(x, Surface::Cylinder(c) if (c.radius - 12.0).abs() < 1e-9),
    );
    s.click_sub(f, SubRef::Face(grip), false);
    assert_eq!(s.error, None);
    assert!(matches!(
        field(&s, "f_gt_input"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(_)),
            ..
        }
    ));
    // A handle this large with the finest preview takes minutes in a test
    // build: a preview cell of a third of the knurl's still shows it.
    length(&mut s, "f_gt_preview_cell", 1.0);
    choose(&mut s, "f_gt_type", 0);
    choose(&mut s, "f_gt_mapping", 0);
    length(&mut s, "f_gt_depth", 0.5);
    length(&mut s, "f_gt_cell", 3.0);
    length(&mut s, "f_gt_falloff", 1.5);
    s.ok();
    no_errors(&s);
    let tex = id_of(&s, "Surface Texture.1");
    let Some(FeatureKind::Implicit(x)) = s.cx.doc.feature(tex).map(|f| &f.kind) else {
        panic!("not an implicit body");
    };
    assert_eq!(
        x.generator,
        Generator::SurfaceTexture(SurfacePattern::KnurlDiamond)
    );
    assert_eq!(x.grading.faces.len(), 1);
    assert_eq!(x.surface.map, TextureMap::FaceUv);
    let made = crate::implicit::made_of(&s.cx.build, tex).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    // The knurl cuts in: less than the handle, by at most the depth over
    // the grip's area.
    let knurled = made.mesh.volume();
    let grip_area = 2.0 * std::f64::consts::PI * 12.0 * 85.0;
    assert!(
        knurled < volume && knurled > volume - 0.5 * grip_area,
        "{knurled} of {volume}"
    );

    // Convert to Mesh: watertight.
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(tex, false);
    length(&mut s, "f_gt_tolerance", 0.3);
    s.ok();
    no_errors(&s);
    let mesh = id_of(&s, "Mesh Conversion.1");
    let m = crate::implicit::made_of(&s.cx.build, mesh).unwrap();
    assert!(m.topology.is_watertight(), "{:?}", m.topology);

    // Convert to Solid: a valid solid; the untextured plate keeps exact
    // planes.
    s.click_empty();
    assert!(s.run("gt_convert_solid"));
    s.click(tex, false);
    length(&mut s, "f_gt_convert_solid_tolerance", 0.3);
    s.ok();
    no_errors(&s);
    let conv =
        s.cx.doc
            .state
            .features
            .iter()
            .rev()
            .find(|f| matches!(f.kind, FeatureKind::SolidConversion(_)))
            .unwrap()
            .id;
    let body = s.cx.doc.body_of(conv).unwrap();
    let solid = s.cx.build.body(body).unwrap();
    assert!(kangal_kernel::check_solid(&solid.solid).is_ok());
    let planes = solid
        .solid
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface::Plane(_)))
        .count();
    assert!(planes >= 5, "{planes} exact planes");

    // Redefine: straight knurl; undo takes it back.
    s.activate(tex);
    assert_eq!(s.active_id(), Some("gt_surface_texture"));
    assert_eq!(field(&s, "f_gt_depth"), FieldValue::Length(0.5));
    choose(&mut s, "f_gt_type", 1);
    s.ok();
    no_errors(&s);
    assert!(s.run("undo"));
    let Some(FeatureKind::Implicit(x)) = s.cx.doc.feature(tex).map(|f| &f.kind) else {
        panic!("not an implicit body");
    };
    assert_eq!(
        x.generator,
        Generator::SurfaceTexture(SurfacePattern::KnurlDiamond)
    );
}

/// A 40 x 30 x 8 plate.
fn plate() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 30.0, 8.0, None);
    no_errors(&s);
    s
}

fn top(s: &Session) -> (FeatureId, usize) {
    face_where(
        s,
        |x| matches!(x, Surface::Plane(p) if (p.origin.z - 8.0).abs() < 1e-9),
    )
}

#[test]
fn every_pattern_textures_a_plate_and_survives_save_and_redefine() {
    let mut s = plate();
    let volume = crate::measure::solid_properties(&the_body(&s).solid)
        .unwrap()
        .volume;
    let (f, face) = top(&s);
    let mut made = Vec::new();
    for (i, pattern) in SurfacePattern::ALL.iter().enumerate() {
        s.click_empty();
        assert!(s.run("gt_surface_texture"));
        s.click_sub(f, SubRef::Face(face), false);
        choose(&mut s, "f_gt_type", i);
        length(&mut s, "f_gt_depth", 0.6);
        length(&mut s, "f_gt_cell", 4.0);
        if *pattern == SurfacePattern::Voronoi {
            number(&mut s, "f_gt_seed", 7.0);
        }
        s.ok();
        no_errors(&s);
        let id = s.cx.doc.state.features.last().unwrap().id;
        let m = crate::implicit::made_of(&s.cx.build, id).unwrap();
        let vol = m.mesh.volume();
        assert!(m.topology.is_watertight(), "{pattern:?}");
        if pattern.pattern().raised() {
            assert!(vol > volume + 1.0, "{pattern:?}: {vol} over {volume}");
        } else {
            assert!(vol < volume - 1.0, "{pattern:?}: {vol} under {volume}");
        }
        made.push((id, vol));
    }
    // Saved and reopened as it was.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
    for (id, vol) in &made {
        let m = crate::implicit::made_of(&t.cx.build, *id).unwrap();
        assert!((m.mesh.volume() - vol).abs() < 1e-6);
    }
    // A deeper dimple through its parameter: less volume.
    let (dimples, before) = made[2];
    let target = crate::params::ParamRef::feature(dimples, "Depth".to_string());
    s.set_parameter_value(&target, 1.2).unwrap();
    no_errors(&s);
    let after = crate::implicit::made_of(&s.cx.build, dimples)
        .unwrap()
        .mesh
        .volume();
    assert!(after < before, "{after} {before}");
    // Planar mapping without a direction: the part's Z; a mapping onto
    // the side plane through a line is refused in words when the pick
    // gives no direction.
    s.activate(made[0].0);
    choose(&mut s, "f_gt_mapping", 1);
    assert!(matches!(
        field(&s, "f_gt_direction"),
        FieldValue::Slot { .. }
    ));
    s.ok();
    no_errors(&s);
}

/// The faces box takes a whole body too; an edge beside a face does not stand
/// for it, and a face chosen then is the only one.
#[test]
fn a_body_in_the_tree_is_textured_all_over() {
    let mut s = plate();
    let body = id_of(&s, "PartBody");
    let (f, face) = top(&s);
    s.click_empty();
    assert!(s.run("gt_surface_texture"));
    let filled = |s: &Session, key: &str| match field(s, key) {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{key}: {other:?}"),
    };
    s.click_sub(f, SubRef::Edge(0), false);
    assert_eq!(filled(&s, "f_gt_input"), None);
    s.click(body, false);
    assert_eq!(
        filled(&s, "f_gt_input"),
        Some(crate::command::Pick::Feature(body))
    );
    assert_eq!(filled(&s, "f_gt_faces"), None);
    s.click_sub(f, SubRef::Face(face), false);
    assert!(matches!(
        filled(&s, "f_gt_faces"),
        Some(crate::command::Pick::Face(_))
    ));
}

/// A 1-bit-deep test pattern: a 8 x 8 gray PNG, white on the left half.
fn png() -> Vec<u8> {
    let mut img = image::GrayImage::new(8, 8);
    for (x, _, p) in img.enumerate_pixels_mut() {
        p.0 = [if x < 4 { 255 } else { 0 }];
    }
    let mut bytes = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut bytes),
        image::ImageFormat::Png,
    )
    .unwrap();
    bytes
}

#[test]
fn an_image_is_embossed_on_a_lid_and_kept_in_the_part() {
    let mut s = plate();
    let volume = crate::measure::solid_properties(&the_body(&s).solid)
        .unwrap()
        .volume;
    let (f, face) = top(&s);
    s.click_empty();
    assert!(s.run("gt_image_texture"));
    s.click_sub(f, SubRef::Face(face), false);
    // OK without an image: refused in words, the dialog stays.
    s.ok();
    assert_eq!(s.error, Some("err_gt_image_missing"));
    // Load Image...: the front end is asked for a file and answers with a
    // PNG.
    s.press("f_gt_image_load");
    assert_eq!(
        s.cx.file_request.take(),
        Some(crate::command::FileRequest::Import)
    );
    assert_eq!(s.import_filter().1, &["png"]);
    assert!(s.import_file("badge.png", &png()));
    assert_eq!(s.field_text("f_gt_image"), "badge.png");
    // Not an image: refused in words, the image kept.
    assert!(!s.import_file("notes.png", b"not a png"));
    assert_eq!(s.field_text("f_gt_image"), "badge.png");
    length(&mut s, "f_gt_depth", 0.8);
    length(&mut s, "f_gt_image_width", 10.0);
    s.ok();
    no_errors(&s);
    let id = id_of(&s, "Image Texture.1");
    let m = crate::implicit::made_of(&s.cx.build, id).unwrap();
    // Half of the top stands out by the depth, fading at the border.
    let raised = m.mesh.volume() - volume;
    let full = 0.5 * 40.0 * 30.0 * 0.8;
    assert!(
        raised > 0.4 * full && raised < 1.2 * full,
        "{raised} of {full}"
    );
    // Kept in the part: reopened with the same relief.
    let text = s.document_text();
    assert!(text.contains("badge.png"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    let n = crate::implicit::made_of(&t.cx.build, id).unwrap();
    assert!((n.mesh.volume() - m.mesh.volume()).abs() < 1e-6);
}

#[test]
fn a_block_is_filled_with_seeded_voronoi_cells() {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 30.0, 20.0, None);
    let body = id_of(&s, "PartBody");
    let volume = 40.0 * 30.0 * 20.0;
    s.click_empty();
    assert!(s.run("gt_voronoi_fill"));
    assert_eq!(s.error, None);
    s.click(body, false);
    length(&mut s, "f_gt_cell", 10.0);
    length(&mut s, "f_gt_wall", 1.2);
    number(&mut s, "f_gt_seed", 3.0);
    length(&mut s, "f_gt_skin", 1.5);
    s.ok();
    no_errors(&s);
    let fill = id_of(&s, "Voronoi Fill.1");
    let m = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(m.topology.is_watertight(), "{:?}", m.topology);
    let a = m.mesh.volume();
    assert!(a < 0.7 * volume && a > 0.1 * volume, "{a} of {volume}");
    // The same seed again: the same cells; another seed: others.
    let target = crate::params::ParamRef::feature(fill, "Seed".to_string());
    s.set_parameter_value(&target, 4.0).unwrap();
    no_errors(&s);
    let b = crate::implicit::made_of(&s.cx.build, fill)
        .unwrap()
        .mesh
        .volume();
    assert!((a - b).abs() > 1e-6);
    s.set_parameter_value(&target, 3.0).unwrap();
    let c = crate::implicit::made_of(&s.cx.build, fill)
        .unwrap()
        .mesh
        .volume();
    assert!((a - c).abs() < 1e-9);
    // Saved and reopened.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
}

/// The sample opens with its knurl, its image and its
/// Voronoi cells.
#[test]
fn the_sample_keeps_its_textures_and_cells() {
    let text = include_str!("../../../kangal-core/tests/samples/textures.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    no_errors(&s);
    for name in ["Surface Texture.1", "Image Texture.1", "Voronoi Fill.1"] {
        let id = id_of(&s, name);
        let m = crate::implicit::made_of(&s.cx.build, id).unwrap();
        assert!(m.topology.is_watertight(), "{name}");
    }
    let Some(FeatureKind::Implicit(x)) =
        s.cx.doc
            .feature(id_of(&s, "Image Texture.1"))
            .map(|f| &f.kind)
    else {
        panic!("not an implicit body");
    };
    assert_eq!(x.surface.map, TextureMap::Planar);
    assert_eq!(x.surface.image.as_ref().unwrap().name, "badge.png");
}
