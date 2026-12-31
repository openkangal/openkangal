// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the Modify toolbar: every command reachable from the ribbon in
//! both languages, Corner and Quick Trim driven with the mouse, a dialog with
//! its selection boxes.

use super::tests::{click_at, harness, on_xy, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::i18n::{tr, Lang};
use kangal_core::sketch::{ConstraintKind, SketchEntity};
use kangal_core::workbench::{workbench, WorkbenchId};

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
    // Inside a family: its flyout; a mode of a mode family (3D Geometry) is
    // started and chosen in the tool's own window.
    if h.query_by_label(name).is_none() && super::tests::reveal_family_command(h, name) {
        return;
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

fn modify_commands() -> &'static [&'static str] {
    workbench(WorkbenchId::Sketcher)
        .groups()
        .iter()
        .find(|t| t.name == "tb_modify")
        .expect("the Sketcher has a MODIFY group")
        .commands
}

fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
    let pos = on_xy(h, x, y);
    click_at(h, pos);
}

fn elements(h: &Harness<'static, App>) -> Vec<SketchEntity> {
    let s = &h.state().session;
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .curves()
}

#[test]
fn every_modify_command_starts_from_the_ribbon() {
    assert!(modify_commands().len() >= 6, "the first six are large");
    for &lang in super::tests::UI_LANGS {
        for id in modify_commands() {
            let mut h = harness();
            h.state_mut().session.lang = lang;
            sketcher(&mut h);
            start_from_ribbon(&mut h, lang, "tb_modify", id);
            assert_eq!(h.state().session.active_id(), Some(*id), "{id} in {lang:?}");
        }
    }
    // The group sits after CREATE.
    let groups: Vec<_> = workbench(WorkbenchId::Sketcher)
        .groups()
        .iter()
        .map(|t| t.name)
        .collect();
    let at = |name| groups.iter().position(|g| *g == name).unwrap();
    assert!(at("tb_profile") < at("tb_modify"));
    assert_eq!(tr(Lang::En, "tb_modify"), "MODIFY");
}

#[test]
fn corner_by_clicks_rounds_the_clicked_corner() {
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Rectangle");
    click_xy(&mut h, 0.0, 0.0);
    click_xy(&mut h, 40.0, 20.0);
    assert_eq!(elements(&h).len(), 4);

    press(&mut h, "Corner");
    h.get_by_label("Select the first element, or the point where two elements meet");
    click_xy(&mut h, 20.0, 0.0);
    h.get_by_label("Select the second element");
    click_xy(&mut h, 40.0, 10.0);
    h.get_by_label("Click to round this corner, or type the radius");
    // The value bar shows the radius the mouse would give.
    let pos = on_xy(&h, 36.0, 4.0);
    h.event(eframe::egui::Event::PointerMoved(pos));
    h.run_steps(3);
    assert_eq!(h.state().session.rubber().len(), 1);
    click_xy(&mut h, 36.0, 4.0);
    assert_eq!(h.state().session.active_id(), None);
    let curves = elements(&h);
    assert_eq!(curves.len(), 5);
    let SketchEntity::Arc { center, start, .. } = curves[4] else {
        panic!("an arc was made: {curves:?}");
    };
    assert!(
        (start.distance(center) - 4.0).abs() < 0.3,
        "the radius follows the mouse: {}",
        start.distance(center)
    );
    // The two sides were cut back and joined to it.
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert_eq!(
        sketch
            .constraints
            .iter()
            .filter(|c| matches!(c.kind, ConstraintKind::Tangent { .. }))
            .count(),
        2
    );
}

#[test]
fn quick_trim_by_clicks_deletes_the_clicked_piece() {
    let mut h = harness();
    sketcher(&mut h);
    for (a, b) in [((-20.0, 0.0), (20.0, 0.0)), ((0.0, -20.0), (0.0, 20.0))] {
        press(&mut h, "Line");
        click_xy(&mut h, a.0, a.1);
        click_xy(&mut h, b.0, b.1);
    }
    press(&mut h, "Quick Trim");
    click_xy(&mut h, 12.0, 0.0);
    assert_eq!(h.state().session.active_id(), None);
    let curves = elements(&h);
    assert_eq!(curves.len(), 2);
    match curves[0] {
        SketchEntity::Line { a, b } => {
            assert!(
                a.distance(kangal_core::DVec2::new(-20.0, 0.0)) < 1e-6,
                "{a:?}"
            );
            assert!(b.distance(kangal_core::DVec2::ZERO) < 1e-6, "{b:?}");
        }
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_modify_dialog_shows_its_selection_boxes_and_takes_the_clicked_elements() {
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Line");
    click_xy(&mut h, 10.0, 10.0);
    click_xy(&mut h, 30.0, 10.0);
    press(&mut h, "Mirror");
    h.get_by_label("Mirror Definition");
    h.get_by_label("Elements");
    h.get_by_label("Mirror line");
    // Nothing is selected, and that is no error.
    assert_eq!(h.state().session.error, None);
    click_xy(&mut h, 20.0, 10.0);
    assert_eq!(
        h.state().session.dialog().unwrap()[0].value,
        kangal_core::command::FieldValue::Slot {
            filled: Some(kangal_core::command::Pick::Sketch(
                kangal_core::sketch::Ref::curve(kangal_core::sketch::ElementId(1))
            )),
            active: false
        }
    );
    press(&mut h, "OK");
    assert_eq!(
        h.state().session.error,
        Some("err_modify_axis"),
        "the axis is still missing"
    );
}

#[test]
fn quick_trim_by_clicks_joins_the_new_end_to_the_cutting_line() {
    use kangal_core::sketch::Ref;
    let mut h = harness();
    sketcher(&mut h);
    for (a, b) in [((-20.0, 5.0), (20.0, 5.0)), ((3.0, -20.0), (3.0, 20.0))] {
        press(&mut h, "Line");
        click_xy(&mut h, a.0, a.1);
        click_xy(&mut h, b.0, b.1);
    }
    press(&mut h, "Quick Trim");
    click_xy(&mut h, 12.0, 5.0);
    assert_eq!(h.state().session.active_id(), None);
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    let (cut, cutter) = (sketch.elements[0].id, sketch.elements[1].id);
    // The trimmed end stays on the vertical line.
    assert!(
        sketch.constraints.iter().any(|c| c.kind
            == ConstraintKind::Coincident {
                a: Ref::end(cut),
                b: Ref::curve(cutter)
            }),
        "{:#?}",
        sketch.constraints
    );
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
}

#[test]
fn pressing_constraint_again_forgets_the_pending_first_pick() {
    let mut h = harness();
    sketcher(&mut h);
    for (a, b) in [
        ((0.0, 0.0), (20.0, 6.0)),
        ((0.0, 20.0), (20.0, 34.0)),
        ((0.0, 40.0), (20.0, 52.0)),
    ] {
        press(&mut h, "Line");
        click_xy(&mut h, a.0, a.1);
        click_xy(&mut h, b.0, b.1);
    }
    let ids: Vec<_> = {
        let s = &h.state().session;
        let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
        sketch.elements.iter().map(|e| e.id).collect()
    };
    press(&mut h, "Constraint");
    click_xy(&mut h, 10.0, 3.0);
    assert_eq!(h.state().session.active_id(), Some("constraint"));
    // Constraint again: the first line is no longer the first pick.
    press(&mut h, "Constraint");
    h.get_by_label("Select the element to constrain");
    assert!(h.state().session.cx.selection.is_empty());
    click_xy(&mut h, 10.0, 27.0);
    assert_eq!(h.state().session.active_id(), Some("constraint"));
    click_xy(&mut h, 10.0, 46.0);
    // Made at the second pick; a click places its value.
    h.get_by_label("Click to place the dimension (Esc leaves it where it is)");
    click_xy(&mut h, 40.0, 60.0);
    assert_eq!(h.state().session.active_id(), None);
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    let made = &sketch.constraints.last().unwrap().kind;
    assert!(
        // Between the two lines, in the order that reads it positive.
        matches!(made, ConstraintKind::Angle { a, b, value }
        if *value >= 0.0 && {
            let mut pair = [a.element(), b.element()];
            pair.sort();
            pair == [Some(ids[1]), Some(ids[2])]
        }),
        "{made:?}"
    );
}

#[test]
fn ok_in_the_constraint_dialog_leaves_nothing_selected() {
    // Two circles clicked in the view, made concentric in the dialog; after OK
    // the selection is empty.
    let mut h = harness();
    sketcher(&mut h);
    for (c, r) in [((30.0, 30.0), 10.0), ((31.0, 31.0), 5.0)] {
        let s = &mut h.state_mut().session;
        s.run("circle");
        s.point(kangal_core::DVec2::new(c.0, c.1), 0.0);
        s.point(kangal_core::DVec2::new(c.0 + r, c.1), 0.0);
    }
    h.run_steps(4);
    let ids: Vec<_> = {
        let s = &h.state().session;
        let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
        sk.elements.iter().map(|e| e.id).collect()
    };
    h.state_mut().session.click_element(ids[0], false);
    h.state_mut().session.click_element(ids[1], true);
    h.run_steps(3);
    press(&mut h, tr(Lang::En, "constraint_dialog"));
    assert_eq!(
        h.state().session.active_id(),
        Some("constraint_dialog"),
        "{:?}",
        h.state().session.notice
    );
    h.get_by_role_and_label(eframe::egui::accesskit::Role::CheckBox, "Concentricity")
        .click();
    h.run_steps(3);
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert!(sk
        .constraints
        .iter()
        .any(|c| matches!(c.kind, ConstraintKind::Concentric { .. })));
    assert!(s.cx.selection.is_empty(), "{:?}", s.cx.selection);
}
