// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface textures through the window (docs/design/surface-texture.md): a
//! cover plate built by mouse and keyboard, its top knurled with Surface
//! Texture (the face clicked in the view, the pattern chosen, the values
//! typed), a badge image loaded through Load Image... and embossed with Image
//! Texture, and a block beside it filled with Voronoi Fill picked from the
//! tree.

use super::harness_parts_tests::{
    centred_block, choose, click3d, field_of, key, pause, tree_row, type_into, H,
};
use super::tests::{click_at, harness_with, press, show_tab};
use crate::files::MemoryFiles;
use eframe::egui::Key;
use kangal_core::doc::FeatureKind;
use kangal_core::implicit::{Generator, SurfacePattern};
use kangal_core::DVec3;

/// The implicit body named `name`: its generator and whether its preview
/// mesh is closed.
fn texture(h: &H, name: &str) -> (Generator, bool) {
    let s = &h.state().session;
    let f =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no feature {name}: {:?}", s.cx.build.errors));
    let FeatureKind::Implicit(x) = &f.kind else {
        panic!("{name} is no implicit body");
    };
    let made = kangal_core::implicit::made_of(&s.cx.build, f.id).expect("made");
    (x.generator, made.topology.is_watertight())
}

/// A gray 16 x 16 PNG: a white disc on black.
fn badge() -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..16 {
        for x in 0..16 {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            data.push(if dx * dx + dy * dy < 36.0 { 255u8 } else { 0 });
        }
    }
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, 16, 16);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&data).unwrap();
    w.finish().unwrap();
    bytes
}

#[test]
fn a_cover_plate_is_knurled_embossed_and_a_block_filled_by_mouse_and_keyboard() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    // A cover plate 60 x 40 x 8, padded from a typed sketch.
    centred_block(&mut h, 30.0, 20.0, 8.0);
    let plate = h.state().session.cx.doc.state.features.len();

    // Surface Texture: the top face clicked, a diamond knurl 0.4 deep.
    show_tab(&mut h, Some("tab_gen_texture"));
    press(&mut h, "Surface Texture");
    assert_eq!(h.state().session.active_id(), Some("gt_surface_texture"));
    assert_eq!(h.state().session.error, None);
    pause(&mut h);
    click3d(&mut h, DVec3::new(10.0, 5.0, 8.0));
    choose(&mut h, "Type", "Diamond knurl");
    type_into(&mut h, "Depth", "0.4");
    type_into(&mut h, "Cell size", "3");
    type_into(&mut h, "Border falloff", "1");
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    assert_eq!(
        texture(&h, "Surface Texture.1"),
        (
            Generator::SurfaceTexture(SurfacePattern::KnurlDiamond),
            true
        )
    );

    // Image Texture: the same face, a PNG loaded with Load Image..., mapped
    // planar along Z.
    show_tab(&mut h, Some("tab_gen_texture"));
    press(&mut h, "Image Texture");
    assert_eq!(h.state().session.active_id(), Some("gt_image_texture"));
    pause(&mut h);
    click3d(&mut h, DVec3::new(-10.0, -5.0, 8.0));
    *files.foreign.borrow_mut() = Some(("badge.png".into(), badge()));
    press(&mut h, "Load Image...");
    h.run_steps(20);
    assert_eq!(h.state().session.field_text("f_gt_image"), "badge.png");
    choose(&mut h, "Mapping", "Planar");
    type_into(&mut h, "Depth", "0.6");
    type_into(&mut h, "Image width", "20");
    press(&mut h, "OK");
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    assert_eq!(
        texture(&h, "Image Texture.1"),
        (Generator::SurfaceTexture(SurfacePattern::Image), true)
    );

    // Voronoi Fill of the plate's body, picked in the tree, seed typed.
    show_tab(&mut h, Some("tab_gen_texture"));
    press(&mut h, "Voronoi Fill");
    assert_eq!(h.state().session.active_id(), Some("gt_voronoi_fill"));
    let body = tree_row(&h, "PartBody");
    pause(&mut h);
    click_at(&mut h, body);
    type_into(&mut h, "Cell size", "10");
    type_into(&mut h, "Wall thickness", "1.2");
    type_into(&mut h, "Seed", "4");
    // Enter in the last field is OK.
    let seed = field_of(&h, "Seed");
    pause(&mut h);
    click_at(&mut h, seed);
    key(&mut h, Key::Enter);
    h.run_steps(10);
    assert_eq!(h.state().session.error, None);
    assert_eq!(
        texture(&h, "Voronoi Fill.1"),
        (Generator::VoronoiFill, true)
    );
    assert!(h.state().session.cx.doc.state.features.len() > plate);
    assert!(h.state().session.cx.build.errors.is_empty());
}
