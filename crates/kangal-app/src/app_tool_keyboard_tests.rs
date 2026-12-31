// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tab, digits and Enter belong to the running tool: they reach the value
//! bar or the dialog, never the menus (tool_keyboard.rs).

use super::long_ops_tests::{key, typed};
use super::tests::{click_at, harness, on_xy, press};
use super::App;
use eframe::egui::{self, Event, Key};
use egui_kittest::Harness;
use kangal_core::sketch::SketchEntity;

type H = Harness<'static, App>;

fn sketcher() -> H {
    let mut h = harness();
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
    h
}

fn keys(h: &mut H, events: Vec<Event>) {
    for e in events {
        typed(h, vec![e]);
        h.run_steps(2);
    }
}

fn text(t: &str) -> Event {
    Event::Text(t.into())
}

/// Where the keyboard is.
fn focus(h: &H) -> Option<egui::Rect> {
    let id = h.ctx.memory(|m| m.focused())?;
    h.ctx.read_response(id).map(|r| r.rect)
}

#[test]
fn tab_goes_into_the_value_bar_and_the_digits_after_it_too() {
    let mut h = sketcher();
    press(&mut h, "Profile");
    let start = on_xy(&h, 0.0, 0.0);
    click_at(&mut h, start);
    let away = on_xy(&h, 30.0, 20.0);
    h.event(Event::PointerMoved(away));
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    // H and V of the end point, typed after a Tab each.
    keys(
        &mut h,
        vec![
            key(Key::Tab),
            text("25"),
            key(Key::Tab),
            text("1"),
            text("0"),
            key(Key::Enter),
        ],
    );
    assert!(!egui::Popup::is_any_open(&h.ctx), "a menu opened");
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some("profile"));
    let sketch = s.cx.active_sketch.unwrap();
    let ends: Vec<_> = (s.cx.doc.sketch(sketch).unwrap().elements.iter())
        .filter_map(|e| match e.curve {
            SketchEntity::Line { b, .. } => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(ends.len(), 1, "{ends:?}");
    assert!((ends[0] - kangal_core::DVec2::new(25.0, 10.0)).length() < 1e-9);
}

#[test]
fn shift_tab_goes_to_the_last_value() {
    let mut h = sketcher();
    press(&mut h, "Circle");
    let back = Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::SHIFT,
    };
    keys(&mut h, vec![back]);
    let at = focus(&h).expect("a field has the keyboard");
    assert!(h.state().bar.rect.contains(at.center()));
    keys(&mut h, vec![key(Key::Tab)]);
    let first = focus(&h).expect("it goes round");
    assert!(first.top() < at.top() && h.state().bar.rect.contains(first.center()));
}

#[test]
fn tab_goes_into_the_open_dialog() {
    let mut h = harness();
    assert!(h.state_mut().session.run("pad"));
    h.run_steps(5);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    for _ in 0..3 {
        keys(&mut h, vec![key(Key::Tab)]);
        let at = focus(&h).expect("the keyboard is somewhere");
        assert!(h.state().dialog_rect.contains(at.center()), "{at:?}");
    }
}

#[test]
fn a_menu_button_gives_the_keyboard_up_when_a_tool_starts() {
    let mut h = sketcher();
    // With no tool running Tab goes through the window as in any program.
    keys(&mut h, vec![key(Key::Tab)]);
    let menu = focus(&h).expect("the first menu");
    assert!(menu.top() < 30.0, "{menu:?}");
    assert!(h.state_mut().session.run("line"));
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.focused()).is_none());
    keys(&mut h, vec![text("-"), text("7")]);
    let at = focus(&h).expect("the first value");
    assert!(h.state().bar.rect.contains(at.center()));
}
