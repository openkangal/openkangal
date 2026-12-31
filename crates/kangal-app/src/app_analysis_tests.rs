// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Sketch Analysis: the tool from the ribbon, a click on a list
//! row, a repair button, and the Pad dialog's way into the tool.

use super::tests::{harness, press};
use super::App;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::sketch::SketchEntity;
use kangal_core::sketch_analysis::analyse;
use kangal_core::DVec2;

fn line(a: (f64, f64), b: (f64, f64)) -> SketchEntity {
    SketchEntity::Line {
        a: DVec2::new(a.0, a.1),
        b: DVec2::new(b.0, b.1),
    }
}

/// The Sketcher on a new sketch holding `curves` as drawn.
fn sketch_with(h: &mut Harness<'static, App>, curves: &[SketchEntity]) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    let id = h.state().session.cx.active_sketch.unwrap();
    let sk = h.state_mut().session.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    // Any event refreshes the session; selecting nothing is one.
    h.state_mut().session.click_empty();
    h.run_steps(60);
}

/// An open profile (three sides of a square), a lone line and a closed square.
fn problem_sketch(h: &mut Harness<'static, App>) {
    sketch_with(
        h,
        &[
            line((0.0, 0.0), (20.0, 0.0)),
            line((20.0, 0.0), (20.0, 20.0)),
            line((20.0, 20.0), (0.0, 22.0)),
            line((40.0, 5.0), (55.0, 5.0)),
            line((70.0, 0.0), (90.0, 0.0)),
            line((90.0, 0.0), (90.0, 20.0)),
            line((90.0, 20.0), (70.0, 20.0)),
            line((70.0, 20.0), (70.0, 0.0)),
        ],
    );
}

#[test]
fn the_tool_starts_from_the_ribbon_and_lists_the_problems() {
    let mut h = harness();
    problem_sketch(&mut h);
    press(&mut h, "Sketch Analysis");
    assert_eq!(h.state().session.active_id(), Some("sketch_analysis"));
    h.get_by_label("Problems found.");
    h.get_by_label("Profiles");
    h.get_by_label_contains("Closed profile");
    h.get_by_label_contains("Profile does not close");
    h.get_by_label_contains("Isolated element");
    // Nothing is chosen yet, so the repairs are disabled.
    assert!(h.get_by_label("Delete").accesskit_node().is_disabled());
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn clicking_a_row_highlights_its_elements_and_a_repair_button_works() {
    let mut h = harness();
    problem_sketch(&mut h);
    press(&mut h, "Sketch Analysis");
    h.get_by_label_contains("Profile does not close").click();
    h.run_steps(3);
    let s = &h.state().session;
    let id = s.cx.active_sketch.unwrap();
    assert_eq!(s.cx.selected_elements(id).len(), 3);
    // Close it: the problem leaves the list and the selection is gone.
    press(&mut h, "Close");
    let s = &h.state().session;
    assert!(s.cx.selection.is_empty());
    assert!(h
        .query_by_label_contains("Profile does not close")
        .is_none());
    assert_eq!(analyse(s.cx.doc.sketch(id).unwrap()).closed_profiles(), 2);
    // One undo step brings it back.
    press(&mut h, "Cancel");
    h.state_mut().session.run("undo");
    let sk = h.state().session.cx.doc.sketch(id).unwrap();
    assert_eq!(analyse(sk).closed_profiles(), 1);
}

#[test]
fn pad_explains_a_sketch_without_a_closed_profile_and_leads_into_the_tool() {
    let mut h = harness();
    sketch_with(
        &mut h,
        &[
            line((0.0, 0.0), (20.0, 0.0)),
            line((20.0, 0.0), (20.0, 20.0)),
        ],
    );
    let id = h.state().session.cx.active_sketch.unwrap();
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    h.get_by_label("It holds no closed profile.");
    h.get_by_label("Profile does not close");
    press(&mut h, "Analyse sketch");
    assert_eq!(h.state().session.active_id(), Some("sketch_analysis"));
    assert_eq!(h.state().session.cx.active_sketch, Some(id));
    h.get_by_label("Problems found.");
}
