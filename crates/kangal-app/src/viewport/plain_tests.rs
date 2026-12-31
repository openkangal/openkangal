// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of models too large to draw whole.

use super::*;
use crate::viewport::finer::tests::{copies, ring};

#[test]
fn the_heavy_ones_become_boxes_and_the_sum_keeps_within() {
    use How::{Box, Not, Whole};
    assert_eq!(choose(&[500, 400], 900, 8), [Whole, Whole]);
    // Room for boxes is kept free, and the two light ones are whole.
    assert_eq!(
        choose(&[5_000, 100, 9_000, 200], 700, 8),
        [Box, Whole, Box, Whole]
    );
    let many = choose(&vec![1_000; 100_000], 9_600, 8);
    let count = |how: How| many.iter().filter(|h| **h == how).count();
    assert!(1_000 * count(Whole) + 96 * count(Box) <= 9_600);
    assert!(count(Box) > 0 && count(Not) > 0);
}

/// The vertices a window hands to its renderer when the painter draws
/// `session`, and whether it was drawn plainer.
fn painted_vertices(session: &Session, most: usize) -> (usize, bool) {
    let ctx = egui::Context::default();
    let mut view = Viewport {
        painted: most,
        ..Default::default()
    };
    view.rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    view.cam = view.fit(session, view.rect);
    let mut plainer = false;
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let painter = ui.painter_at(view.rect);
        plainer = view.paint_scene_cpu(&painter, session, view.rect.center());
    });
    out.textures_delta.clear();
    let drawn = ctx.tessellate(out.shapes, out.pixels_per_point);
    let count = |p: &egui::ClippedPrimitive| match &p.primitive {
        egui::epaint::Primitive::Mesh(m) => m.vertices.len(),
        egui::epaint::Primitive::Callback(_) => 0,
    };
    (drawn.iter().map(count).sum(), plainer)
}

#[test]
fn a_product_of_many_parts_keeps_within_what_a_window_can_draw() {
    let mut s = ring();
    copies(&mut s, 150);
    let (whole, plainer) = painted_vertices(&s, usize::MAX);
    assert!(!plainer);
    let most = 30_000;
    assert!(whole > 4 * most, "{whole}");
    let (some, plainer) = painted_vertices(&s, most);
    assert!(plainer && some > 0);
    // The symbols of the origin and the outlines come on top.
    assert!(some < 2 * most, "{some} of {whole}");
}

#[test]
fn a_full_card_is_given_less_until_nothing_is_left_to_save() {
    let mut view = Viewport::default();
    assert!(!view.draw_less(), "no card");
    view.enable_gpu();
    assert!(view.draw_less(), "without the finer meshes");
    assert!(view.finers.own_only);
    let vertex = gpu::LineVertex {
        position: [0.0; 3],
        color: [0.0; 4],
    };
    let drawn = |view: &mut Viewport, count: usize| {
        view.gpu.as_mut().unwrap().edges = Arc::new(vec![vertex; count]);
    };
    drawn(&mut view, 4 * LEAST);
    assert!(view.draw_less());
    assert_eq!(view.most_on_card, Some(2 * LEAST));
    drawn(&mut view, LEAST);
    assert!(!view.draw_less(), "the painter's turn");
    view.show_document(None);
    assert_eq!(view.most_on_card, None);
}
