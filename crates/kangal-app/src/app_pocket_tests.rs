// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Pocket and the limit types: the ribbon button, the Type list
//! changing the rows, picking faces of the united solid, the tree highlight of
//! a feature.

use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::naming::{Role, SubName};
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec3;

/// Pad.1 (40 x 20 x 20 on xy) and Sketch.2 (a square on its top), selected.
fn plate_with_sketch(h: &mut Harness<'static, App>) {
    let s = &mut h.state_mut().session;
    for (support, (a, b)) in [
        (None, ((0.0, 0.0), (40.0, 20.0))),
        (Some(()), ((10.0, 5.0), (20.0, 15.0))),
    ] {
        s.click_empty();
        s.run("sketch");
        match support {
            None => {
                let xy = s.cx.doc.state.features[0].id;
                s.click(xy, false);
            }
            Some(()) => {
                let shape = &s.cx.build.shapes[0];
                let top = (0..shape.faces.len())
                    .find(|&f| shape.faces[f].role == Role::EndCap)
                    .unwrap();
                let body = shape.feature;
                s.click_sub(body, kangal_core::naming::SubRef::Face(top), false);
            }
        }
        let sk = s.cx.active_sketch.unwrap();
        let plane = s.cx.sketch_plane(sk).unwrap();
        let z = plane.origin.z;
        let p = |x: f64, y: f64| plane.project(DVec3::new(x, y, z));
        let c = [p(a.0, a.1), p(b.0, a.1), p(b.0, b.1), p(a.0, b.1)];
        for i in 0..4 {
            s.cx.doc.sketch_mut(sk).unwrap().add(SketchEntity::Line {
                a: c[i],
                b: c[(i + 1) % 4],
            });
        }
        s.run("exit_sketch");
        if support.is_none() {
            s.run("pad");
            s.ok();
        }
    }
    h.run_steps(60);
}

#[test]
fn pocket_from_the_ribbon_and_the_type_list_changes_the_rows() {
    let mut h = harness();
    plate_with_sketch(&mut h);
    press(&mut h, "Pocket");
    h.get_by_label("Pocket Definition");
    assert!(h.query_by_label("Length").is_some());
    assert!(h.query_by_label("Offset").is_none());
    // The Type list: Dimension -> Up to last (reported as the combo box
    // reports it: a set_field with the new choice).
    let up_to_last = kangal_core::command::FieldValue::Choice {
        options: kangal_commands::commands::LIMIT_TYPES,
        selected: 2,
    };
    h.state_mut().session.set_field("f_type", up_to_last);
    h.run_steps(3);
    assert!(
        h.query_by_label("Length").is_none(),
        "no Length for Up to last"
    );
    assert!(h.query_by_label("Offset").is_some());
    assert!(h.query_by_label("Mirrored extent").is_none());
    press(&mut h, "OK");
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let volume = s.cx.build.shapes[0].mesh.volume();
    assert!((volume - (16000.0 - 100.0 * 20.0)).abs() < 1e-6, "{volume}");
    h.get_by_label("Pocket.1");
}

#[test]
fn a_click_on_the_united_solid_selects_the_face_and_the_tree_highlights_a_feature() {
    let mut h = harness();
    plate_with_sketch(&mut h);
    h.state_mut().session.run("pocket");
    h.state_mut()
        .session
        .set_field("f_length", kangal_core::command::FieldValue::Length(5.0));
    h.state_mut().session.ok();
    h.state_mut().session.click_empty();
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    // The floor of the pocket, seen from above in the iso view.
    let floor = h.state().viewport.screen_of(DVec3::new(15.0, 10.0, 15.0));
    click_at(&mut h, floor);
    let s = &h.state().session;
    let pocket = s.cx.doc.state.features.last().unwrap().id;
    let picked =
        s.cx.selection
            .first()
            .cloned()
            .expect("something was picked");
    match picked {
        kangal_core::command::SelItem::Sub {
            feature,
            name: SubName::Face(face),
        } => {
            assert_eq!(feature, pocket, "the face belongs to Pocket.1");
            assert_eq!(face.role, Role::EndCap);
        }
        other => panic!("picked {other:?}"),
    }
    assert!(s.cx.involves(pocket));
    // Clicking Pocket.1 in the tree highlights its faces.
    press(&mut h, "Pocket.1");
    let s = &h.state().session;
    let shape = &s.cx.build.shapes[0];
    assert_eq!(s.cx.highlighted_faces(shape), shape.faces_of(pocket));
}
