// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the view shows while a sketch is edited: Cut Part by Sketch Plane.

use super::modify_tests::sketcher;
use crate::session::Session;
use glam::{DVec2, DVec3};

/// The toggle cuts by the plane of the sketch edited, whichever it is, and
/// gives back the section that was set before.
#[test]
fn the_part_is_cut_by_the_sketch_plane_while_the_sketch_is_edited() {
    let mut s = sketcher();
    let own = s.cx.view.section;
    let undo = s.cx.doc.undo_depth();
    assert_eq!(s.checked("cut_part_by_sketch"), Some(false));
    assert!(s.run("cut_part_by_sketch"));
    let keeps = |s: &Session, p: DVec3| s.cx.view.section.keeps(p, 1e-9);
    // The sketch lies in xy: what is above it is in front of it.
    assert!(!keeps(&s, DVec3::new(3.0, 4.0, 5.0)));
    assert!(keeps(&s, DVec3::new(3.0, 4.0, -5.0)));
    assert!(s.cx.view.section.caps);
    assert_eq!(s.cx.doc.undo_depth(), undo, "the part does not change");
    s.run("exit_sketch");
    assert_eq!(s.cx.view.section, own, "back outside the sketch");
    // The next sketch cuts by its own plane.
    assert!(s.run("sketch"));
    let feature = |s: &Session, name: &str| {
        let all = &s.cx.doc.state.features;
        all.iter().find(|f| f.name == name).unwrap().id
    };
    let yz = feature(&s, "yz plane");
    s.click(yz, false);
    let normal =
        s.cx.sketch_plane(s.cx.active_sketch.unwrap())
            .unwrap()
            .normal();
    assert!(!keeps(&s, normal * 5.0) && keeps(&s, normal * -5.0));
    // A section changed by hand is the user's: it stays.
    s.cx.view.section.cuts[0].flip = true;
    let theirs = s.cx.view.section;
    s.click_empty();
    assert_eq!(s.cx.view.section, theirs);
    assert!(s.run("cut_part_by_sketch"));
    assert_eq!(s.cx.view.section, theirs);
}

/// Pale and hidden take each other's place, and hold in the sketch only.
#[test]
fn the_part_is_pale_or_hidden_only_while_a_sketch_is_edited() {
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.point(DVec2::ZERO, 0.0);
    s.point(DVec2::new(40.0, 30.0), 0.0);
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.ok();
    assert_eq!(s.error, None);
    let opacity = |s: &Session| {
        let v = s.visible();
        v.solid_looks.first().map(|l| l[0].opacity)
    };
    assert_eq!(opacity(&s), Some(100));
    let sketch = |s: &Session| {
        let all = &s.cx.doc.state.features;
        all.iter().find(|f| f.name == "Sketch.1").unwrap().id
    };
    let sketch = sketch(&s);
    s.activate(sketch);
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("pale_part_in_sketch"));
    assert_eq!(opacity(&s), Some(25));
    assert!(s.run("hide_part_in_sketch"));
    assert_eq!(s.checked("pale_part_in_sketch"), Some(false));
    assert_eq!(opacity(&s), None);
    assert_eq!(s.cx.doc.undo_depth(), undo, "the part does not change");
    s.run("exit_sketch");
    assert_eq!(opacity(&s), Some(100), "back outside the sketch");
}
