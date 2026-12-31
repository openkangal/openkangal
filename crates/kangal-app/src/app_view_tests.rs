// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the 3D view's robustness: the cached GPU scene follows the
//! session, and GPU failures fall back to the painter.

use super::chamfer_tests::block;
use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use kangal_core::DVec3;

/// Esc that ends a command must make the view draw anew: the cached GPU scene
/// would keep the ended command's preview and, for a dress-up, keep the body
/// hidden.
#[test]
fn esc_on_an_edge_fillet_draws_the_body_again() {
    let mut h = harness();
    // The cache is built by the GPU path; without a GPU its paint callback
    // is simply not run.
    h.state_mut().viewport.enable_gpu();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    let (faces, preview) = h.state().viewport.cached_scene().unwrap();
    assert!(faces > 0 && preview == 0, "the block");
    press(&mut h, "Edge Fillet");
    let at = h.state().viewport.screen_of(DVec3::new(40.0, 10.0, 10.0));
    click_at(&mut h, at);
    assert!(h.state().session.preview_replaces().is_some());
    h.run_steps(2);
    let (faces, preview) = h.state().viewport.cached_scene().unwrap();
    assert!(faces == 0 && preview > 0, "the preview stands for the body");
    h.key_press(eframe::egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().session.active_id(), None);
    let (faces, preview) = h.state().viewport.cached_scene().unwrap();
    assert!(faces > 0, "the body is drawn again");
    assert_eq!(preview, 0, "the preview is gone");
}

/// A GPU error switches the view to the painter and says so in the status bar.
#[test]
fn a_gpu_failure_falls_back_to_the_painter_and_says_so() {
    let mut h = harness();
    let health = crate::gpu::Health::default();
    h.state_mut().watch_gpu(health.clone());
    h.state_mut().viewport.enable_gpu();
    block(&mut h.state_mut().session);
    h.run_steps(4);
    assert!(h.state().viewport.cached_scene().is_some());
    health.report_error("validation error (test)");
    h.run_steps(2);
    assert!(h.state().viewport.cached_scene().is_none(), "painter path");
    h.get_by_label(kangal_core::i18n::tr(
        kangal_core::i18n::Lang::En,
        "note_gpu_error",
    ));
    // Device lost: the same, with its own note.
    let mut h = harness();
    let health = crate::gpu::Health::default();
    h.state_mut().watch_gpu(health.clone());
    h.state_mut().viewport.enable_gpu();
    h.run_steps(2);
    health.report_lost("device removed (test)");
    h.run_steps(2);
    assert!(h.state().viewport.cached_scene().is_none());
    h.get_by_label(kangal_core::i18n::tr(
        kangal_core::i18n::Lang::En,
        "note_gpu_lost",
    ));
}

/// A closed document leaves nothing of its bodies in the view, though the
/// window stands still afterwards.
#[test]
fn a_closed_document_leaves_no_bodies_in_the_view() {
    let mut h = harness();
    h.state_mut().viewport.enable_gpu();
    block(&mut h.state_mut().session);
    h.run_steps(4);
    assert!(h.state().viewport.held_bodies() > 0);
    let id = h.state().session.active_document().expect("the block");
    let closed = h.state_mut().session.close_document(id, true);
    assert!(closed.is_ok());
    h.run_steps(1);
    assert_eq!(h.state().viewport.held_bodies(), 0);
    assert_eq!(h.state().viewport.cached_scene(), Some((0, 0)));
}

/// The window that follows a lost one says so in its first picture, and is
/// there with the second. Its own device lost, it draws nothing and closes.
#[test]
fn the_next_window_begins_with_a_word_and_a_lost_one_draws_nothing() {
    use super::window::{Kept, Window};
    use eframe::{egui, App as _};
    use std::time::Duration;
    let mut app = App::with_files(Box::new(crate::files::MemoryFiles::default()));
    block(&mut app.session);
    let kept = Kept::default();
    *kept.borrow_mut() = Some(Box::new(app));
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let opened = std::rc::Rc::new(std::cell::Cell::new(false));
    let mut window = Window::open(&cc, kept.clone(), None, opened.clone());
    let mut frame = eframe::Frame::_new_kittest();
    let mut draw = |window: &mut Window, ctx: &egui::Context| {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            window.logic(&ui.ctx().clone(), &mut frame);
            window.ui(ui, &mut frame);
        });
        // Nothing renders here: given up on purpose.
        out.textures_delta.clear();
        out
    };
    let words = draw(&mut window, &ctx).shapes.len();
    assert!(words > 0 && !opened.get(), "only the words");
    let whole = draw(&mut window, &ctx).shapes.len();
    assert!(opened.get() && whole > words, "{whole} after {words}");
    drop(window);
    assert!(kept.borrow().is_none(), "closed by the person");

    let mut app = App::with_files(Box::new(crate::files::MemoryFiles::default()));
    let health = crate::gpu::Health::default();
    app.watch_gpu(health.clone());
    let mut window = Window::with_app(app, kept.clone(), Duration::from_secs(60));
    health.report_lost("device removed (test)");
    let ctx = egui::Context::default();
    let out = draw(&mut window, &ctx);
    let drawn = ctx.tessellate(out.shapes, out.pixels_per_point);
    assert!(drawn.is_empty(), "nothing goes to the device that is gone");
    let root = &out.viewport_output[&egui::ViewportId::ROOT];
    assert!(root.commands.contains(&egui::ViewportCommand::Close));
    drop(window);
    assert!(kept.borrow().is_some(), "kept for the next window");
}

/// Every texture of the window whose device went is given back; what is seen
/// in the next one is loaded there.
#[test]
fn the_next_window_takes_no_texture_of_the_one_before() {
    use eframe::egui::Context;
    use kangal_core::interface::recent::{RecentFile, PICTURE};
    let mut app = App::with_files(Box::new(crate::files::MemoryFiles::default()));
    let old = Context::default();
    let count = |ctx: &Context| ctx.tex_manager().read().num_allocated();
    let before = count(&old);
    app.study_map.pictures.put(&old, 1, "an analysis");
    let file = RecentFile {
        location: "/a.kpart".into(),
        name: "a".into(),
        picture: vec![17; PICTURE[0] * PICTURE[1]],
    };
    app.pictures.of(&old, &file);
    assert_eq!(count(&old), before + 2);
    let new = Context::default();
    app.moved_to(&eframe::CreationContext::_new_kittest(new.clone()));
    assert_eq!(count(&old), before, "all given back");
    let before = count(&new);
    app.pictures.of(&new, &file);
    assert_eq!(count(&new), before + 1, "loaded where it is seen");
}

/// A lost device takes the window with it, not the documents: they go on in
/// the next window. One lost at once again stays with the painter.
#[test]
fn a_lost_device_opens_another_window_with_the_same_documents() {
    use super::window::{Kept, Window};
    use std::time::Duration;
    let part = || {
        let mut app = App::with_files(Box::new(crate::files::MemoryFiles::default()));
        block(&mut app.session);
        let health = crate::gpu::Health::default();
        app.watch_gpu(health.clone());
        (app, health)
    };
    // The loss is seen on the way out, whether a frame ran after it or not.
    let kept = Kept::default();
    let (app, health) = part();
    let window = Window::with_app(app, kept.clone(), Duration::from_secs(60));
    health.report_lost("device removed (test)");
    drop(window);
    let mut app = kept.borrow_mut().take().expect("kept for the next window");
    assert_eq!(app.session.cx.build.shapes.len(), 1);
    let ctx = eframe::egui::Context::default();
    app.moved_to(&eframe::CreationContext::_new_kittest(ctx));
    assert_eq!(app.session.cx.build.shapes.len(), 1);
    assert_eq!(app.session.display_note, Some("note_gpu_reopened"));
    // Gone again within seconds: not a third window.
    let (app, health) = part();
    let window = Window::with_app(app, kept.clone(), Duration::ZERO);
    health.report_lost("device removed (test)");
    drop(window);
    assert!(kept.borrow().is_none());
    // And a window closed by the user is closed.
    let (app, _health) = part();
    drop(Window::with_app(app, kept.clone(), Duration::from_secs(60)));
    assert!(kept.borrow().is_none());
}
