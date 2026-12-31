// SPDX-License-Identifier: AGPL-3.0-or-later
//! Selecting (docs/design/selection.md): neighbours in the selection and in
//! the boxes of dialogs, traps with their keys, scope and filters, isolate
//! and the commands that hide or show many objects.

use crate::command::{FieldValue, SelItem};
use crate::common::plates::{id_of, is_cylinder, v};
use crate::common::products::{pad, rectangle};
use crate::doc::FeatureId;
use crate::naming::{SubName, SubRef};
use crate::selecting::SelectOp;
use crate::session::Session;
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;

/// A mounting bracket: a 60 x 40 x 8 plate with a 30 mm wall (Pad.1, Pad.2),
/// two 5 mm holes and one of 8 mm (Pocket.1 to Pocket.3), and a loose
/// sketch on the xy plane.
fn mounting() -> Session {
    let mut s = Session::new();
    pad(&mut s, false, rectangle(v(0.0, 0.0), v(60.0, 40.0)), 8.0);
    pad(&mut s, true, rectangle(v(0.0, 0.0), v(8.0, 40.0)), 30.0);
    for (x, y, r) in [(25.0, 10.0, 5.0), (25.0, 30.0, 5.0), (48.0, 20.0, 8.0)] {
        s.click_empty();
        assert!(s.run("sketch"));
        let xy = id_of(&s, "xy plane");
        s.click(xy, false);
        assert!(s.run("circle"));
        s.point(v(x, y), 0.0);
        s.point(v(x + r, y), 0.0);
        assert!(s.run("exit_sketch"));
        assert!(s.run("pocket"));
        s.set_field("f_length", FieldValue::Length(0.0));
        s.set_field("f_length2", FieldValue::Length(20.0));
        s.ok();
        assert_eq!(s.error, None);
    }
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
    s
}

fn cylinders(s: &Session, radius: f64) -> Vec<usize> {
    s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .enumerate()
        .filter(
            |(_, f)| matches!(&f.surface, Surface::Cylinder(c) if (c.radius - radius).abs() < 1e-6),
        )
        .map(|(i, _)| i)
        .collect()
}

fn owner(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
}

fn count(s: &Session, face: bool) -> usize {
    s.cx.selection
        .iter()
        .filter(|i| {
            matches!(
                i,
                SelItem::Sub {
                    name: SubName::Face(_),
                    ..
                }
            ) == face
                && matches!(i, SelItem::Sub { .. })
        })
        .count()
}

#[test]
fn the_same_radius_finds_every_hole() {
    let mut s = mounting();
    let small = cylinders(&s, 5.0);
    assert!(small.len() >= 2, "{small:?}");
    let owner = owner(&s);
    s.click_sub(owner, SubRef::Face(small[0]), false);
    assert!(s.enabled("select_same_radius"));
    assert!(s.run("select_same_radius"));
    assert_eq!(count(&s, true), small.len(), "the 8 mm hole is left out");
    // Nothing more: a note says so, and the selection stays.
    assert!(s.run("select_same_radius"));
    assert_eq!(count(&s, true), small.len());
}

#[test]
fn the_same_colour_is_selected() {
    let mut s = mounting();
    let holes = cylinders(&s, 5.0);
    let owner = owner(&s);
    // The faces of a body have one colour until some are given another.
    s.click_sub(owner, SubRef::Face(holes[0]), false);
    assert!(s.run("select_same_colour"));
    assert_eq!(count(&s, true), s.cx.build.shapes[0].solid.faces.len());
}

#[test]
fn a_loop_is_taken_face_by_face() {
    let mut s = mounting();
    let hole = cylinders(&s, 8.0)[0];
    let owner = owner(&s);
    s.click_sub(owner, SubRef::Face(hole), false);
    assert!(s.run("select_loop"));
    assert!(count(&s, false) >= 2, "both rims of the hole");

    // One edge: its loop on one face; run again, the loop on the other.
    s.click_empty();
    let shape = &s.cx.build.shapes[0];
    let edge = (0..shape.solid.edges.len())
        .find(|&e| matches!(shape.solid.edges[e].curve, Curve::Line(_)))
        .expect("a straight edge");
    s.click_sub(owner, SubRef::Edge(edge), false);
    assert!(s.run("select_loop"));
    let first = s.cx.selection.clone();
    assert!(first.len() >= 4, "{}", first.len());
    assert!(s.run("select_loop"));
    assert_ne!(s.cx.selection, first);
}

#[test]
fn connected_faces_and_same_type_follow_the_geometry() {
    let mut s = mounting();
    let hole = cylinders(&s, 8.0)[0];
    let owner = owner(&s);
    s.click_sub(owner, SubRef::Face(hole), false);
    assert!(s.run("select_connected"));
    let one = count(&s, true);
    assert!(one >= 3, "the plate's two sides join the hole");
    assert!(s.run("select_connected"));
    assert!(count(&s, true) > one, "one more ring");

    s.click_sub(owner, SubRef::Face(hole), false);
    assert!(s.run("select_same_type"));
    let round = s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .filter(|f| is_cylinder(&f.surface))
        .count();
    assert_eq!(count(&s, true), round);

    s.click_sub(owner, SubRef::Face(hole), false);
    assert!(s.run("select_same_feature"));
    assert_eq!(count(&s, true), cylinders(&s, 8.0).len());
}

#[test]
fn parents_and_children_are_selected() {
    let mut s = mounting();
    let (sketch, first) = (id_of(&s, "Sketch.1"), id_of(&s, "Pad.1"));
    s.click(first, false);
    assert!(s.run("select_parents"));
    assert!(s.cx.is_selected(sketch));
    s.click(sketch, false);
    assert!(s.run("select_children"));
    assert!(s.cx.is_selected(first));
}

#[test]
fn tangent_edges_go_into_the_box_of_edge_fillet() {
    let mut s = Session::new();
    // A plate with one rounded corner: its rim is smooth at two places.
    pad(&mut s, false, rectangle(v(0.0, 0.0), v(60.0, 40.0)), 8.0);
    let upright = {
        let shape = &s.cx.build.shapes[0];
        (0..shape.solid.edges.len())
            .find(|&e| {
                let e = &shape.solid.edges[e];
                let (a, b) = (e.eval(e.t0), e.eval(e.t1));
                (a - b).normalize_or_zero().z.abs() > 0.99
            })
            .expect("an upright edge")
    };
    let body = owner(&s);
    s.click_sub(body, SubRef::Edge(upright), false);
    assert!(s.run("edge_fillet"));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();

    assert!(s.run("edge_fillet"));
    let body = owner(&s);
    let arc = {
        let shape = &s.cx.build.shapes[0];
        (0..shape.solid.edges.len())
            .find(|&e| !matches!(shape.solid.edges[e].curve, Curve::Line(_)))
            .expect("the arc of the rounded corner")
    };
    s.click_sub(body, SubRef::Edge(arc), false);
    assert_eq!(s.held_in_box().len(), 1);
    assert!(s.enabled("select_tangent"));
    assert!(s.run("select_tangent"));
    assert_eq!(s.active_id(), Some("edge_fillet"), "the command goes on");
    assert_eq!(
        s.held_in_box().len(),
        3,
        "the arc and the two straight edges"
    );
    s.cancel();
}

#[test]
fn keys_add_remove_and_toggle_what_a_trap_caught() {
    let mut s = mounting();
    let (a, b, c) = (
        SelItem::Feature(id_of(&s, "Pad.1")),
        SelItem::Feature(id_of(&s, "Pad.2")),
        SelItem::Feature(id_of(&s, "Pocket.1")),
    );
    s.select_items(vec![a.clone(), b.clone()], SelectOp::Replace);
    s.select_items(vec![b.clone(), c.clone()], SelectOp::Add);
    assert_eq!(s.cx.selection, vec![a.clone(), b.clone(), c.clone()]);
    s.select_items(vec![b.clone()], SelectOp::Remove);
    assert_eq!(s.cx.selection, vec![a.clone(), c.clone()]);
    s.select_items(vec![a.clone(), b.clone()], SelectOp::Toggle);
    assert_eq!(s.cx.selection, vec![c, b]);
    assert_eq!(SelectOp::of_keys(false, false), SelectOp::Replace);
    assert_eq!(SelectOp::of_keys(true, false), SelectOp::Add);
    assert_eq!(SelectOp::of_keys(false, true), SelectOp::Remove);
    assert_eq!(SelectOp::of_keys(true, true), SelectOp::Toggle);

    // Preselection is a preference of the session and off changes no pick.
    assert_eq!(s.checked("select_preselection"), Some(true));
    assert!(s.run("select_preselection"));
    assert_eq!(s.checked("select_preselection"), Some(false));
}

#[test]
fn scope_and_filters_limit_select_all() {
    let mut s = mounting();
    assert!(!s.enabled("filter_reset"), "nothing is limited");
    assert!(s.run("select_all"));
    let all = s.cx.selection.len();
    assert!(all >= 5, "{all}");
    let pad = id_of(&s, "Pad.1");
    s.click(pad, false);
    assert!(s.run("select_invert"));
    assert!(!s.cx.is_selected(pad));
    assert_eq!(s.cx.selection.len(), all - 1);

    // A second body in work: only what is in it.
    s.click_empty();
    assert!(s.run("insert_body"));
    assert!(s.run("scope_body"));
    assert!(s.enabled("filter_reset"));
    assert!(s.run("select_all"));
    assert!(s.cx.selection.len() < all);
    assert!(!s.cx.is_selected(pad));
    assert!(s.run("filter_reset"));
    assert_eq!(s.checked("scope_all"), Some(true));
}

#[test]
fn isolate_shows_only_the_selection_and_gives_the_view_back() {
    let mut s = mounting();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    let before = s.cx.doc.state.clone();
    assert!(!s.enabled("isolate"), "nothing is selected");
    let pad = id_of(&s, "Pad.1");
    s.click(pad, false);
    assert!(s.run("isolate"));
    assert_eq!(s.checked("isolate"), Some(true));
    let solid = owner(&s);
    assert!(s.shows_solid(solid), "the body of the pad is seen");
    assert!(!s.is_shown(xy) && !s.is_shown(yz));
    assert_eq!(s.cx.doc.state, before, "no change of the document");
    // On again without a selection.
    s.click_empty();
    assert!(s.enabled("isolate"));
    assert!(s.run("isolate"));
    assert!(s.is_shown(xy) && s.is_shown(yz));
}

#[test]
fn hide_others_show_all_and_swap_are_one_undo_step_each() {
    let mut s = mounting();
    let hidden = |s: &Session| {
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.hidden)
            .map(|f| f.id)
            .collect::<Vec<_>>()
    };
    // A loose sketch beside the body.
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(80.0, 0.0), 0.0);
    s.point(v(90.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    let loose = s.cx.doc.state.features.last().unwrap().id;
    let start = hidden(&s);

    s.click(loose, false);
    assert!(s.run("hide_others"));
    assert!(!s.cx.doc.feature(loose).unwrap().hidden);
    let body = s.cx.doc.body_of(id_of(&s, "Pad.1")).unwrap();
    assert!(hidden(&s).contains(&body));
    assert!(s.run("swap_hidden"));
    assert!(s.cx.doc.feature(loose).unwrap().hidden);
    assert!(!hidden(&s).contains(&body));
    assert!(s.run("show_all"));
    assert!(!s.cx.doc.feature(loose).unwrap().hidden);
    for _ in 0..3 {
        assert!(s.run("undo"));
    }
    assert_eq!(hidden(&s), start);
}

/// The commands switch the user's own settings; the trap rule and the scope
/// are what a session starts with (selection.md §6).
#[test]
fn the_settings_of_selecting_live_in_the_options() {
    use crate::command::TrapMode;
    use crate::options::{Options, RowValue};
    use crate::selecting::{settings, Scope};
    let mut s = Session::new();
    assert!(s.run("select_preselection"));
    let stored = s.take_options_change().expect("a change to store");
    assert!(!stored.flag(&settings::PRESELECTION));
    assert!(s.run("trap_visible_only"));
    assert_eq!(s.checked("trap_visible_only"), Some(true));
    assert!(!s.options().flag(&settings::TRAP_THROUGH));

    let mut o = Options::default();
    o.set(&settings::TRAP_RULE, &RowValue::Choice(1)).unwrap();
    o.set(&settings::SCOPE, &RowValue::Choice(2)).unwrap();
    s.set_options(o);
    assert_eq!(s.cx.trap, TrapMode::Intersecting);
    assert_eq!(s.cx.selecting.scope, Scope::Body);
    // The running session's choice is no change of the setting.
    s.run("scope_all");
    assert_eq!(s.take_options_change(), None);
}
