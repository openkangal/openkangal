// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fit All: how much of the view the model fills, and what it keeps clear of.

use super::*;
use crate::viewport::camera::looking;

/// A long flat box, seen from above: 200 along the view's x, 40 across.
const BOX: [(DVec3, DVec3); 1] = [(DVec3::new(100.0, 0.0, 0.0), DVec3::new(300.0, 40.0, 10.0))];

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0))
}

/// Where the box is drawn by the camera `fit_uncovered` gives.
fn drawn(vp: &mut Viewport) -> Rect {
    vp.cam.rot = looking(DVec3::X, DVec3::Y);
    vp.cam = vp.fit_uncovered(&BOX, rect());
    let at = |p| vp.cam.project(rect().center(), p).0;
    Rect::from_two_pos(at(BOX[0].0), at(BOX[0].1))
}

#[test]
fn a_model_fills_the_view_as_it_is_seen() {
    let d = drawn(&mut Viewport::default());
    assert!((d.width() - 800.0).abs() < 1.0, "{d:?}");
    assert!((d.center() - rect().center()).length() < 1.0, "{d:?}");
}

#[test]
fn a_model_stays_clear_of_the_tree_and_an_open_dialog() {
    let tree = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(300.0, 700.0));
    let dialog = Rect::from_min_max(Pos2::new(750.0, 20.0), Pos2::new(980.0, 700.0));
    let mut vp = Viewport::default();
    vp.set_covered(Some(dialog), Some(tree));
    let d = drawn(&mut vp);
    assert!(!d.intersects(tree) && !d.intersects(dialog), "{d:?}");
    // What covers nothing of the model moves nothing.
    let corner = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(300.0, 100.0));
    vp.set_covered(None, Some(corner));
    let d = drawn(&mut vp);
    assert!((d.center() - rect().center()).length() < 1.0, "{d:?}");
}
