// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the regrouped ribbon: family buttons and their flyouts, the
//! compact sketch palette, and the Sketcher's default layout.

use super::family_arrow_label;
use super::tests::{harness, harness_sized, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::i18n::{tr, Lang};
use kangal_core::workbench::family;

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(5);
}

fn arrow(name: &str) -> String {
    family_arrow_label(Lang::En, family(name).unwrap())
}

fn count(h: &Harness<'static, App>, label: &str) -> usize {
    h.query_all_by_label(label).count()
}

fn double_click(h: &mut Harness<'static, App>, label: &str) {
    let pos = h.get_by_label(label).rect().center();
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(3);
}

#[test]
fn the_default_sketcher_ribbon_is_the_calm_layout_at_1280() {
    let mut h = harness();
    in_sketcher(&mut h);
    // CREATE: Profile, Line, Rectangle and Circle (families), nothing else.
    for shown in ["Profile", "Line", "Rectangle", "Circle"] {
        h.get_by_label(shown);
    }
    for hidden in ["Arc", "Point", "Axis", "Polygon", "Centered Rectangle"] {
        assert_eq!(count(&h, hidden), 0, "{hidden} is in a menu or flyout only");
    }
    // MODIFY: the three families, each showing its first command.
    for shown in ["Corner", "Trim", "Mirror"] {
        h.get_by_label(shown);
    }
    for hidden in ["Chamfer", "Quick Trim", "Offset"] {
        assert_eq!(count(&h, hidden), 0, "{hidden}");
    }
    // CONSTRAINTS (three), the palette, INSPECT (one), the finish button.
    for shown in [
        tr(Lang::En, "constraint_dialog"),
        "Constraint",
        "Contact Constraint",
        "Construction/Standard Element",
        "Snap to Point",
        "Grid",
        "Sketch Analysis",
        "Finish Sketch",
    ] {
        assert!(count(&h, shown) >= 1, "{shown}");
    }
    assert_eq!(count(&h, "Sketch Solving Status"), 0);
    // Three family arrows only: Corners, Trimming, Transform. The mode
    // families (Rectangles, Circles) have none: their modes are chosen in the
    // tool's window.
    let arrows: Vec<_> = h
        .query_all_by_label_contains(tr(Lang::En, "ribbon_family_open"))
        .collect();
    assert_eq!(arrows.len(), 3);
    for name in ["fam_corner", "fam_trim", "fam_transform"] {
        h.get_by_label(&arrow(name));
    }
    for name in ["fam_rectangle", "fam_circle", "fam_arc", "fam_measure"] {
        assert_eq!(count(&h, &arrow(name)), 0, "{name} has no flyout");
    }
}

#[test]
fn a_mode_family_button_starts_the_last_used_mode_and_has_no_flyout() {
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "Rectangle");
    assert_eq!(h.state().session.active_id(), Some("rectangle"));
    // The mode is chosen in the tool's window; the button follows.
    h.state_mut().session.run("rectangle_oriented");
    h.key_press(Key::Escape);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h, "Rectangle"), 0, "the button shows the last mode");
    press(&mut h, "Oriented Rectangle");
    assert_eq!(h.state().session.active_id(), Some("rectangle_oriented"));
    // Holding the button opens nothing.
    h.key_press(Key::Escape);
    h.key_press(Key::Escape);
    h.run_steps(3);
    let pos = h.get_by_label("Oriented Rectangle").rect().center();
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(40);
    assert_eq!(count(&h, "Centered Rectangle"), 0, "no flyout on hold");
}

#[test]
fn a_family_button_runs_its_current_command_and_the_arrow_changes_it() {
    let mut h = harness();
    in_sketcher(&mut h);
    // The button runs the first command of the family.
    press(&mut h, "Trim");
    assert_eq!(h.state().session.active_id(), Some("trim"));
    // The button of the running family is the highlighted one (the Trim tool's
    // own mode row, is named Trim too).
    assert!(h
        .query_all_by_label("Trim")
        .any(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    // The arrow opens a flyout with all three, by name.
    assert_eq!(count(&h, "Quick Trim"), 0);
    h.get_by_label(&arrow("fam_trim")).click();
    h.run_steps(3);
    h.get_by_label("Quick Trim");
    h.get_by_label("Break");
    assert_eq!(h.state().session.active_id(), None, "opening runs nothing");
    // Choosing one runs it and the button shows it from then on.
    h.get_by_label("Quick Trim").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("quick_trim"));
    let fam = family("fam_trim").unwrap();
    assert_eq!(h.state().session.ribbon.current(fam), "quick_trim");
    assert_eq!(count(&h, "Break"), 0, "the flyout closed");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h, "Trim"), 0, "the button changed its command");
    // One click on the button now runs Quick Trim.
    press(&mut h, "Quick Trim");
    assert_eq!(h.state().session.active_id(), Some("quick_trim"));
}

#[test]
fn a_double_click_on_a_family_button_repeats_its_command_until_esc() {
    let mut h = harness();
    in_sketcher(&mut h);
    double_click(&mut h, "Circle");
    assert_eq!(h.state().session.sticky(), Some("circle"));
    assert_eq!(h.state().session.active_id(), Some("circle"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.sticky(), None);
    // The mode run last is the button's from then on, and the button can be
    // made sticky like any other.
    h.state_mut().session.run("circle_3pt");
    h.key_press(Key::Escape);
    h.run_steps(3);
    double_click(&mut h, "Three Point Circle");
    assert_eq!(h.state().session.sticky(), Some("circle_3pt"));
}

#[test]
fn f2_on_a_family_button_opens_the_entry_of_its_current_command() {
    let mut h = harness();
    in_sketcher(&mut h);
    h.get_by_label("Trim").hover();
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert_eq!(h.state().library.selected, Some("trim"));
    // After Break was used the button, and F2 over it, is Break's.
    h.state_mut().session.run("break");
    h.key_press(Key::Escape);
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.event(egui::Event::PointerGone);
    h.run_steps(3);
    h.get_by_label("Break").hover();
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert_eq!(h.state().library.selected, Some("break"));
}

#[test]
fn the_library_lists_families_under_their_own_heading() {
    let mut h = harness();
    super::tests::menu(&mut h, "?", "Tool Library (F2)");
    h.get_by_label("Sketcher › CREATE › Rectangles");
    h.get_by_label("Sketcher › MODIFY › Transform");
    h.get_by_label("Sketcher › CREATE");
}

const ELEMENT: &str = "Construction/Standard Element";

#[test]
fn the_palette_toggles_are_small_and_show_their_state() {
    let mut h = harness();
    in_sketcher(&mut h);
    let line = h.get_by_label("Line").rect();
    let standard = h.get_by_label(ELEMENT).rect();
    // Nine toggles in two rows: what the sketch shows is below.
    let below = h.get_by_label("Show Geometrical Constraints").rect();
    assert!(
        standard.height() <= line.height() / 2.0 + 0.5,
        "{standard:?} against {line:?}"
    );
    assert!(below.top() >= standard.bottom() - 0.5, "two rows");
    // Snap to Point and Grid share the first row with the element toggle.
    for l in ["Snap to Point", "Grid", "Geometrical Constraints"] {
        let first = h.get_by_label(l).rect();
        assert!((first.top() - standard.top()).abs() < 0.5, "{l}");
    }
    let toggled = |h: &Harness<'static, App>, l: &str| h.get_by_label(l).accesskit_node().toggled();
    // The element type is one toggle: off is Standard, on is Construction.
    let off = Some(egui::accesskit::Toggled::False);
    let on = Some(egui::accesskit::Toggled::True);
    assert_eq!(toggled(&h, ELEMENT), off);
    press(&mut h, ELEMENT);
    assert_eq!(toggled(&h, ELEMENT), on);
    // No axis toggle: an axis is made by the Axis tool of CREATE only.
    assert!(h.query_by_label("Axis Element").is_none());
    assert!(h.query_by_label("Standard Element").is_none(), "one toggle");
    press(&mut h, ELEMENT);
    assert_eq!(toggled(&h, ELEMENT), off);
    // Snap to Point and Grid toggle without ending anything.
    let before = h.state().session.checked("snap_to_point");
    press(&mut h, "Snap to Point");
    assert_ne!(h.state().session.checked("snap_to_point"), before);
    let before = h.state().session.checked("grid_display");
    press(&mut h, "Grid");
    assert_ne!(h.state().session.checked("grid_display"), before);
    // Grid Options is in the group's menu, with no pin boxes there.
    press(&mut h, "SKETCH PALETTE");
    h.get_by_label("Grid Options");
    assert_eq!(
        h.query_all_by_label_contains(tr(Lang::En, "ribbon_pin"))
            .count(),
        0
    );
    h.get_by_label("Grid Options").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("grid_options"));
}

#[test]
fn f2_on_a_palette_toggle_opens_its_entry() {
    let mut h = harness();
    in_sketcher(&mut h);
    h.get_by_label("Snap to Point").hover();
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert_eq!(h.state().library.selected, Some("snap_to_point"));
}

/// The default Sketcher ribbon at every width: nothing leaves the window or
/// overlaps (the arrow of a family lies on its button by design).
#[test]
fn the_default_sketcher_ribbon_fits_every_width() {
    for width in [1280.0, 1024.0, 800.0, 640.0, 520.0] {
        let size = egui::vec2(width, 600.0);
        let mut h = harness_sized(MemoryFiles::default(), size);
        in_sketcher(&mut h);
        h.run_steps(5);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let below = super::tests::ribbon_bottom(&h);
        let top: Vec<_> = h
            .root()
            .children_recursive()
            .filter_map(|n| {
                let node = n.accesskit_node();
                let b = node.bounding_box()?;
                let rect = egui::Rect::from_min_max(
                    egui::pos2(b.x0 as f32, b.y0 as f32),
                    egui::pos2(b.x1 as f32, b.y1 as f32),
                );
                (super::tests::is_bar_control(node.role()) && rect.bottom() < below)
                    .then(|| (node.label().unwrap_or_default(), egui::Role::Button, rect))
            })
            .collect();
        assert!(top.len() > 8, "{width}: {} buttons", top.len());
        for (i, a) in top.iter().enumerate() {
            assert!(window.expand(0.5).contains_rect(a.2), "{width}: {a:?}");
            for b in &top[i + 1..] {
                if super::tests::arrow_on_its_button(a, b) {
                    continue;
                }
                let o = a.2.intersect(b.2);
                assert!(
                    o.width() <= 0.5 || o.height() <= 0.5,
                    "{width}: {} overlaps {}",
                    a.0,
                    b.0
                );
            }
        }
    }
}

#[test]
fn f2_over_the_arrow_of_a_family_button_opens_the_current_command() {
    let mut h = harness();
    in_sketcher(&mut h);
    h.state_mut().session.run("break");
    h.key_press(Key::Escape);
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.get_by_label(&arrow("fam_trim")).hover();
    h.run_steps(3);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert_eq!(h.state().library.selected, Some("break"));
}

#[test]
fn holding_a_family_button_opens_its_flyout_without_running_the_command() {
    let mut h = harness();
    in_sketcher(&mut h);
    let pos = h.get_by_label("Trim").rect().left_top() + egui::vec2(8.0, 8.0);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    assert_eq!(count(&h, "Quick Trim"), 0, "not yet");
    // Time passes with the button down.
    h.run_steps(40);
    h.get_by_label("Quick Trim");
    h.event(button(false));
    h.run_steps(3);
    assert_eq!(
        h.state().session.active_id(),
        None,
        "the release ran nothing"
    );
    h.get_by_label("Quick Trim");
    // A short press still runs the command.
    h.get_by_label("Quick Trim").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("quick_trim"));
}
