// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the Sketcher Spline (docs/design/spline.md): started from the
//! ribbon, drawn with the mouse, closed on its first point or ended by a
//! double-click, picked on its curve and at its points.

use super::tests::{click_at, harness, on_xy, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::SelItem;
use kangal_core::sketch::{Part, Ref, SketchEntity};
use kangal_core::DVec2;

fn sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

/// Starts the Spline the way a user can: its button when the ribbon shows
/// it, else its entry in the Profile group's menu (the lower of two widgets
/// with its name).
pub(super) fn start_spline(h: &mut Harness<'static, App>) {
    if h.query_by_label("Spline").is_none() {
        press(
            h,
            kangal_core::i18n::tr(kangal_core::i18n::Lang::En, "tb_profile"),
        );
    }
    let widget = h
        .get_all_by_label("Spline")
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap();
    widget.click();
    h.run_steps(3);
}

fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
    let pos = on_xy(h, x, y);
    click_at(h, pos);
}

/// The points and closedness of the sketch's only element, a spline.
fn the_spline(h: &Harness<'static, App>) -> (Vec<DVec2>, bool) {
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert_eq!(sketch.elements.len(), 1);
    match &sketch.elements[0].curve {
        SketchEntity::Spline { points, closed, .. } => (points.clone(), *closed),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_spline_drawn_by_clicks_closes_on_its_first_point() {
    let mut h = harness();
    sketcher(&mut h);
    start_spline(&mut h);
    assert_eq!(h.state().session.active_id(), Some("spline"));
    // Clicks land on the grid (10 mm): exact.
    let pts = [(10.0, 0.0), (50.0, 10.0), (40.0, 40.0), (0.0, 30.0)];
    for (x, y) in pts {
        click_xy(&mut h, x, y);
    }
    assert_eq!(h.state().session.active_id(), Some("spline"));
    click_xy(&mut h, pts[0].0, pts[0].1);
    assert_eq!(h.state().session.active_id(), None, "closed and ended");
    let (points, closed) = the_spline(&h);
    assert!(closed);
    let want: Vec<DVec2> = pts.iter().map(|&(x, y)| DVec2::new(x, y)).collect();
    assert_eq!(points.len(), 4);
    for (p, q) in points.iter().zip(&want) {
        assert!(p.distance(*q) < 1e-9, "{p} vs {q}");
    }

    // Picked on its curve, away from its points, and at a point.
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let id = h.state().session.cx.doc.sketch(sketch).unwrap().elements[0].id;
    let on_curve = {
        let s = &h.state().session;
        let e = &s.cx.doc.sketch(sketch).unwrap().elements[0];
        let c = e.curve.spline_curve().unwrap();
        let [t0, t1] = c.domain();
        // Half-way between the first two points' parameters.
        c.eval(t0 + 0.12 * (t1 - t0))
    };
    click_xy(&mut h, on_curve.x, on_curve.y);
    assert_eq!(
        h.state().session.cx.selection,
        vec![SelItem::Element { sketch, id }]
    );
    click_xy(&mut h, 40.0, 40.0);
    assert_eq!(
        h.state().session.cx.selection,
        vec![SelItem::Point {
            sketch,
            at: Ref {
                geom: kangal_core::sketch::Geom::Element(id),
                part: Part::Through(2),
            }
        }]
    );
}

#[test]
fn a_double_click_ends_an_open_spline() {
    let mut h = harness();
    sketcher(&mut h);
    start_spline(&mut h);
    click_xy(&mut h, 10.0, 10.0);
    click_xy(&mut h, 40.0, 30.0);
    // Two quick clicks on the same spot add the last point once.
    let pos = on_xy(&h, 70.0, 10.0);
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
    assert_eq!(h.state().session.active_id(), None, "ended");
    let (points, closed) = the_spline(&h);
    assert!(!closed);
    assert_eq!(
        points,
        vec![
            DVec2::new(10.0, 10.0),
            DVec2::new(40.0, 30.0),
            DVec2::new(70.0, 10.0)
        ]
    );
}
