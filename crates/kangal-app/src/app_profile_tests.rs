// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the Profile toolbar tools: reachable from the ribbon in both
//! languages, arcs drawn and picked with the mouse, Profile ended by a
//! double-click.

use super::tests::{click_at, harness, on_xy, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::SelItem;
use kangal_core::i18n::{tr, Lang};
use kangal_core::sketch::{Ref, SketchEntity};
use kangal_core::DVec2;

/// Tools of the CREATE group, and the Profile options in SKETCH TOOLS.
const TOOLS: &[&str] = &[
    "profile",
    "arc",
    "point",
    "arc_3pt",
    "arc_3pt_limits",
    "circle_3pt",
    "rectangle_centered",
    "rectangle_oriented",
    "elongated_hole",
    "polygon",
    "axis",
];

fn sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

/// Starts `id` the way a user can: its large button, or else its entry in the
/// group menu (the lower of two widgets with its name).
fn start_from_ribbon(h: &mut Harness<'static, App>, lang: Lang, group: &str, id: &str) {
    let name = tr(lang, id);
    if h.query_by_label(name).is_none() {
        // Inside a family: its flyout, or the group menu's sub-menu.
        if super::tests::reveal_family_command(h, name) {
            return;
        }
    }
    if h.query_by_label(name).is_none() {
        press(h, tr(lang, group));
    }
    let widget = h
        .get_all_by_label(name)
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap();
    widget.click();
    h.run_steps(3);
}

#[test]
fn every_new_tool_starts_from_the_ribbon() {
    for &lang in super::tests::UI_LANGS {
        for id in TOOLS {
            let mut h = harness();
            h.state_mut().session.lang = lang;
            sketcher(&mut h);
            start_from_ribbon(&mut h, lang, "tb_profile", id);
            assert_eq!(h.state().session.active_id(), Some(*id), "{id} in {lang:?}");
        }
    }
}

fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
    let pos = on_xy(h, x, y);
    click_at(h, pos);
}

fn the_arc(h: &Harness<'static, App>) -> (DVec2, DVec2, DVec2) {
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    match sketch.elements[0].curve {
        SketchEntity::Arc { center, start, end } => (center, start, end),
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn an_arc_is_drawn_by_clicks_and_its_curve_ends_and_centre_are_picked() {
    let mut h = harness();
    sketcher(&mut h);
    start_from_ribbon(&mut h, Lang::En, "tb_profile", "arc_3pt");
    h.get_by_label("Select a point or click to locate the start point of the arc");
    click_xy(&mut h, 40.0, 0.0);
    click_xy(&mut h, 0.0, 40.0);
    click_xy(&mut h, -40.0, 0.0);
    assert_eq!(h.state().session.active_id(), None);
    let (c, a, b) = the_arc(&h);
    // Clicks land on the grid (10 mm): exact.
    assert!(c.distance(DVec2::ZERO) < 1e-9, "{c}");
    assert!(a.distance(DVec2::new(40.0, 0.0)) < 1e-9);
    assert!(b.distance(DVec2::new(-40.0, 0.0)) < 1e-9);

    let sketch = h.state().session.cx.active_sketch.unwrap();
    let id = h.state().session.cx.doc.sketch(sketch).unwrap().elements[0].id;
    let selected = |h: &Harness<'static, App>| h.state().session.cx.selection.clone();
    // The curve, away from its points.
    let on = 40.0 * std::f64::consts::FRAC_1_SQRT_2;
    click_xy(&mut h, on, on);
    assert_eq!(selected(&h), vec![SelItem::Element { sketch, id }]);
    // Its ends and its centre.
    for (at, r) in [
        ((40.0, 0.0), Ref::start(id)),
        ((-40.0, 0.0), Ref::end(id)),
        ((0.0, 0.0), Ref::center(id)),
    ] {
        click_xy(&mut h, at.0, at.1);
        assert_eq!(
            selected(&h),
            vec![SelItem::Point { sketch, at: r }],
            "{r:?}"
        );
    }
}

#[test]
fn a_double_click_ends_an_open_profile() {
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Profile");
    click_xy(&mut h, 10.0, 10.0);
    click_xy(&mut h, 50.0, 20.0);
    // Two quick clicks on the same spot.
    let pos = on_xy(&h, 80.0, 10.0);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for _ in 0..2 {
        h.event(button(true));
        h.run_steps(1);
        h.event(button(false));
        h.run_steps(1);
    }
    h.run_steps(2);
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "the double-click ended the profile");
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert_eq!(sketch.elements.len(), 2, "two lines, nothing added twice");
}

/// A distance between a line and the H axis is drawn beside the line, not at
/// the sketch origin (the axis's start), and follows its value when the value
/// is dragged.
#[test]
fn a_line_to_axis_distance_is_drawn_beside_the_line() {
    use kangal_core::sketch::ConstraintKind;
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Profile");
    click_xy(&mut h, 60.0, 20.0);
    click_xy(&mut h, 100.0, 20.0);
    h.state_mut().session.double_click();
    h.run_steps(2);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let last = |h: &Harness<'static, App>| {
        let s = &h.state().session;
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .last()
            .unwrap()
            .clone()
    };
    let value_at = |h: &Harness<'static, App>, id| {
        h.state()
            .viewport
            .symbol_position(&h.state().session, id)
            .expect("a value")
    };
    // The quick Constraint: the line, then the H axis (made at once; Esc leaves
    // its value where the view puts it).
    press(&mut h, "Constraint");
    click_xy(&mut h, 80.0, 20.0);
    h.state_mut().session.click_point(Ref::H_AXIS, false);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().session.active_id(), None);
    let c = last(&h);
    assert!(
        matches!(c.kind, ConstraintKind::Distance { value, .. } if (value - 20.0).abs() < 1e-9),
        "{c:?}"
    );
    assert_eq!(c.label, None);
    // Across from the line's middle, between the line and the axis.
    let at = value_at(&h, c.id);
    let (lo, hi) = (on_xy(&h, 60.0, 0.0), on_xy(&h, 100.0, 20.0));
    assert!(
        at.x > lo.x.min(hi.x) && at.x < lo.x.max(hi.x),
        "beside the line: {at:?} between {lo:?} and {hi:?}"
    );
    assert!(
        at.y > lo.y.min(hi.y) - 15.0 && at.y < lo.y.max(hi.y) + 15.0,
        "between the line and the axis: {at:?}"
    );
    // Dragged along the line, the value goes where it was put.
    let to = on_xy(&h, 90.0, 10.0);
    super::tests::drag(&mut h, at, to);
    assert!(last(&h).label.is_some(), "the value was moved");
    let moved = value_at(&h, c.id);
    assert!(moved.distance(to) < 20.0, "{moved:?} vs {to:?}");
}
