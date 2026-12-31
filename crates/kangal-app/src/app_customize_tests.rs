// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Customize window, the look, the tree's rows and the panes of several
//! documents as a user sees them (docs/design/interface-customize.md).

use super::prefs::{MemoryPrefs, Prefs as _, INTERFACE_KEY};
use super::tests::*;
use super::*;
use crate::files::MemoryFiles;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::interface::rows::Page;
use kangal_core::toolbar_custom::FAVOURITES;
use serde_json::json;

fn with_prefs(prefs: &MemoryPrefs) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default())).with_prefs(Box::new(prefs.clone()));
    harness_app(app, egui::vec2(1280.0, 800.0))
}

#[test]
fn a_command_without_a_button_gets_one_from_the_list() {
    let mut h = harness();
    menu(&mut h, "Tools", "Command List...");
    assert_eq!(h.state().session.interface().window(), Some(Page::Commands));
    h.get_by_role_and_label(egui::Role::TextInput, "Name, place or shortcut")
        .focus();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::TextInput, "Name, place or shortcut")
        .type_text("Command List");
    h.run_steps(3);
    assert!(!h.state().session.has_button("command_list"));
    press(&mut h, "Favourite: Command List...");
    let s = &h.state().session;
    assert!(s.is_favourite("command_list"));
    assert_eq!(s.custom().own(FAVOURITES).unwrap().tools, ["command_list"]);
    // Escape closes the window and leaves the button.
    h.key_press(Key::Escape);
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.interface().window(), None);
    assert!(s.has_button("command_list"));
}

#[test]
fn a_chosen_look_is_applied_and_comes_back_in_the_next_run() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    assert!(h.ctx.style_of(h.ctx.theme()).visuals.dark_mode);
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("theme", &json!("light")));
    assert!(interface.set("icon_size", &json!(150)));
    h.run_steps(3);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    assert!(prefs.get(INTERFACE_KEY).is_some());
    let mut again = with_prefs(&prefs);
    again.run_steps(3);
    assert_eq!(again.ctx.theme(), egui::Theme::Light);
    assert_eq!(again.state().look.sizes.large, 60.0);
    // The page's defaults: as delivered.
    let interface = again.state_mut().session.interface_mut();
    interface.reset_page(Page::Look);
    again.run_steps(3);
    assert_eq!(again.ctx.theme(), egui::Theme::Dark);
    assert_eq!(again.state().look.sizes, look::Sizes::default());
}

/// The window follows the background at once, a new document too, until a
/// theme is chosen by hand.
#[test]
fn the_window_is_light_on_a_light_background() {
    use kangal_core::options::Background;
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    let on = |h: &mut Harness<'static, App>, background, colour| {
        let s = &mut h.state_mut().session;
        s.sync_view();
        let mut o = s.options().clone();
        o.background = background;
        o.background_color = colour;
        s.change_options(o);
        h.run_steps(3);
    };
    on(&mut h, Background::Light, [0; 3]);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    assert!(h.state_mut().session.run("new"));
    h.run_steps(3);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    on(&mut h, Background::Single, [110, 16, 22]);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    on(&mut h, Background::Single, [250, 240, 160]);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    // The next run begins with the same background, so with the same theme.
    let mut again = with_prefs(&prefs);
    again.run_steps(3);
    assert_eq!(again.ctx.theme(), egui::Theme::Light);
    assert!(h.state_mut().session.run("theme_dark"));
    h.run_steps(3);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
    on(&mut h, Background::Light, [0; 3]);
    assert_eq!(h.ctx.theme(), egui::Theme::Dark);
}

#[test]
fn the_tree_leaves_out_the_planes_when_told() {
    let mut h = harness();
    assert!(h.query_by_label("xy plane").is_some());
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("tree_planes", &json!(false)));
    h.run_steps(3);
    assert!(h.query_by_label("xy plane").is_none());
    assert!(h.query_by_label("PartBody").is_some());
}

#[test]
fn a_click_on_the_pane_beside_makes_its_document_active() {
    let mut h = harness();
    h.state_mut().session.run("new");
    h.run_steps(3);
    let documents = h.state().session.documents();
    assert_eq!(documents.len(), 2);
    let whole = h.state().viewport.rect();
    h.state_mut().session.run("window_tile_vertical");
    h.run_steps(3);
    let half = h.state().viewport.rect();
    assert!(half.width() < whole.width() * 0.55, "{half:?}");
    let other = documents.iter().find(|d| !d.active).unwrap();
    // The middle of the pane that is not live.
    let x = match half.center().x > whole.center().x {
        true => whole.left() + whole.width() * 0.25,
        false => whole.left() + whole.width() * 0.75,
    };
    click_at(&mut h, egui::pos2(x, whole.center().y));
    h.run_steps(3);
    assert_eq!(h.state().session.active_document(), Some(other.id));
}

#[test]
fn closed_branches_of_the_tree_are_closed_again_in_the_next_run() {
    let prefs = MemoryPrefs::default();
    let text = include_str!("../../kangal-core/tests/samples/graphics.kpart");
    // Two documents: one id in two files would be the same one.
    let other = text.replace("03c927cc", "03c927cd");
    assert_ne!(text, other);
    let open = |h: &mut Harness<'static, App>, place: &str| {
        let session = &mut h.state_mut().session;
        let text = if place.contains("B.") { &other } else { text };
        assert!(session.opened(text, Some(place.to_owned())));
        h.run_steps(3);
    };
    let mut h = with_prefs(&prefs);
    open(&mut h, "/work/A.kpart");
    assert!(prefs.get("tree_branches").is_none(), "as it comes");
    h.state_mut().collapsed.insert(None);
    h.run_steps(3);
    // Another file has its own; the next run has both.
    open(&mut h, "/work/B.kpart");
    assert!(h.state().collapsed.is_empty());
    let mut again = with_prefs(&prefs);
    open(&mut again, "/work/A.kpart");
    assert_eq!(again.state().collapsed.iter().collect::<Vec<_>>(), [&None]);
    open(&mut again, "/work/B.kpart");
    assert!(again.state().collapsed.is_empty());
}
