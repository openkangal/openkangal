// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterns and mirrored components that follow (docs/design/
//! product-features.md): bolts after the holes of a flange, a row with its
//! number changed, a bracket whose mirrored part changes with it.

use super::asm_tools_tests::{fix, flange, product, update};
use super::constraint_tests::{bounds, constrain, cylinder, face, pick, plane};
use crate::command::FieldValue;
use crate::common::products::{bolt, pad, rectangle};
use crate::doc::FeatureKind;
use crate::product::{component_of, constraint_item, view_id, ComponentId};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

fn integer(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn instances(ws: &Workspace, p: DocumentId, start: &str) -> Vec<(ComponentId, String)> {
    let all = ws.components(p).into_iter();
    let of = all.filter(|c| c.instance.starts_with(start));
    of.map(|c| (c.id, c.instance)).collect()
}

/// Opens the pattern in the tree of the product.
fn edit(ws: &mut Workspace) {
    let id = ws.cx.doc.product().unwrap().features[0].id();
    ws.click_empty();
    ws.click(constraint_item(id), false);
    assert!(ws.run("asm_row_edit"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

#[test]
fn bolts_follow_the_holes_of_a_flange() {
    let (mut ws, _disk, p, ids) = product(
        &[("Flange", flange as fn(&mut Session)), ("Bolt", bolt)],
        &["Flange", "Bolt"],
    );
    let (fl, b) = (ids[0], ids[1]);
    fix(&mut ws, fl);
    let shank = face(&ws, b, cylinder(4.0, 0.0, 0.0));
    let hole = face(&ws, fl, cylinder(4.0, 25.0, 0.0));
    constrain(&mut ws, "asm_coincidence", shank, hole, &[]);
    update(&mut ws);
    ws.click_empty();
    assert!(ws.run("asm_reuse_pattern"));
    let hole = face(&ws, fl, cylinder(4.0, 25.0, 0.0));
    pick(&mut ws, hole);
    ws.click(view_id(b, 0), false);
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let four = instances(&ws, p, "Bolt.");
    assert_eq!(four.len(), 4);
    assert!(!ws.needs_update());
    let rows = ws.product_tree();
    assert!(rows.iter().any(|r| r.text == "Pattern.1 (Bolt.1: 4)"));

    // Two more holes: the product waits for Update, then has two more bolts.
    assert!(ws.open_component(fl));
    let pattern = ws.cx.doc.state.features.iter();
    let pattern = pattern
        .filter(|f| matches!(f.kind, FeatureKind::CircPattern(_)))
        .map(|f| f.id)
        .next()
        .unwrap();
    ws.activate(pattern);
    ws.set_field("f_cp_instances", integer(6));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.activate_document(p));
    ws.sync_products();
    assert!(ws.needs_update());
    update(&mut ws);
    let six = instances(&ws, p, "Bolt.");
    assert_eq!(six.len(), 6);
    assert_eq!(&six[..4], &four[..], "those there were stay");
    for (c, name) in &six {
        let (lo, hi) = bounds(&ws, *c);
        let axis = DVec2::new(lo.x + hi.x, lo.y + hi.y) / 2.0;
        assert!((axis.length() - 25.0).abs() < 1e-6, "{name}: {axis}");
        // Six on the circle: every 60 degrees.
        let turn = axis.y.atan2(axis.x).to_degrees() / 60.0;
        assert!((turn - turn.round()).abs() < 1e-6, "{name}: {turn}");
    }
    // The flange is moved: the copies stay on its holes. Along their axes the bolts are
    // free (one coincidence holds the first), so none of them rises.
    let shift = |ws: &Workspace| bounds(ws, six[5].0).0;
    let before = shift(&ws);
    let there = ws.cx.doc.product().unwrap().fix_of(fl).unwrap().id;
    ws.click_empty();
    ws.click(constraint_item(there), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    let to = kangal_kernel::transform::Transform::translation(DVec3::new(7.0, 0.0, 3.0));
    ws.cx.doc.product_mut().unwrap().set_world(fl, &to);
    ws.refresh();
    ws.sync_products();
    update(&mut ws);
    let moved = shift(&ws) - before;
    assert!(moved.distance(DVec3::new(7.0, 0.0, 0.0)) < 1e-6, "{moved}");
}

#[test]
fn a_row_changes_its_number_and_leaves_a_place_out() {
    let (mut ws, _disk, p, ids) = product(&[("Bolt", bolt as fn(&mut Session))], &["Bolt"]);
    ws.click_empty();
    ws.click(view_id(ids[0], 0), false);
    assert!(ws.run("asm_multi_instantiation"));
    ws.set_field("f_asm_mi_count", integer(3));
    ws.set_field("f_asm_mi_spacing", FieldValue::Length(40.0));
    ws.ok();
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let four = instances(&ws, p, "Bolt.");
    assert_eq!(four.len(), 4);

    edit(&mut ws);
    ws.set_field("f_asm_mi_count", integer(4));
    ws.set_field("f_asm_mi_spacing", FieldValue::Length(50.0));
    ws.set_field_text("f_asm_mi_left_out", "3");
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let now = instances(&ws, p, "Bolt.");
    // 1, 2, 4 and 5; the third is gone.
    assert_eq!(now.len(), 4);
    assert!(now.iter().all(|c| c.0 != four[2].0));
    let first = bounds(&ws, ids[0]).0.x;
    let at: Vec<f64> = now.iter().map(|c| bounds(&ws, c.0).0.x - first).collect();
    for (x, want) in at.iter().zip([0.0, 50.0, 150.0, 200.0]) {
        assert!((x - want).abs() < 1e-6, "{at:?}");
    }
    // A copy deleted leaves its place out; the row itself leaves the copies.
    ws.click_empty();
    ws.click(view_id(now[1].0, 0), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    assert!(!ws.needs_update());
    assert_eq!(instances(&ws, p, "Bolt.").len(), 3);
    let id = ws.cx.doc.product().unwrap().features[0].id();
    ws.click(constraint_item(id), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    assert!(ws.cx.doc.product().unwrap().features.is_empty());
    assert_eq!(instances(&ws, p, "Bolt.").len(), 3);
}

/// A plate 60 x 40 x 5 with a lug on one corner: no mirror image of its own.
fn handed(s: &mut Session) {
    let plate = rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0));
    pad(s, false, plate, 5.0);
    let lug = rectangle(DVec2::new(45.0, 25.0), DVec2::new(55.0, 35.0));
    pad(s, true, lug, 25.0);
}

/// Volume and centre of what the view shows of `c`.
fn mass(ws: &Workspace, c: ComponentId) -> (f64, DVec3) {
    let shapes = ws.cx.build.shapes.iter();
    let of = shapes.filter(|s| component_of(s.feature) == c);
    let (mut volume, mut moment) = (0.0, DVec3::ZERO);
    for t in of.flat_map(|s| &s.mesh.tris) {
        let v = t.p[0].dot(t.p[1].cross(t.p[2])) / 6.0;
        volume += v;
        moment += (t.p[0] + t.p[1] + t.p[2]) / 4.0 * v;
    }
    (volume, moment / volume)
}

#[test]
fn a_mirrored_bracket_stays_the_image_of_its_original() {
    let (mut ws, _disk, p, ids) = product(&[("Bracket", handed as fn(&mut Session))], &["Bracket"]);
    let side = face(&ws, ids[0], plane(-DVec3::X, 0.0));
    assert!(ws.run("asm_symmetry"));
    pick(&mut ws, side);
    ws.click(view_id(ids[0], 0), false);
    ws.ok();
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let image = instances(&ws, p, "Bracket-mirrored.")[0].0;
    let mirrored = |v: DVec3| DVec3::new(-v.x, v.y, v.z);
    // 12000 of the plate and 2500 of the lug, 25 high on top of it.
    let (volume, centre) = mass(&ws, ids[0]);
    assert!((volume - 14500.0).abs() < 1e-3, "{volume}");
    let want = DVec3::new(33.448276, 21.724138, 5.086207);
    assert!(centre.distance(want) < 1e-5, "{centre}");
    let (same, other) = mass(&ws, image);
    assert!((same - volume).abs() < 1e-3);
    assert!(other.distance(mirrored(centre)) < 1e-5, "{other}");

    // The lug is made higher: the mirrored part has it too.
    assert!(ws.open_component(ids[0]));
    let pads = ws.cx.doc.state.features.iter();
    let lug = pads
        .filter(|f| matches!(f.kind, FeatureKind::Pad(_)))
        .map(|f| f.id)
        .last()
        .unwrap();
    ws.activate(lug);
    ws.set_field("f_length", FieldValue::Length(45.0));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.activate_document(p));
    ws.sync_products();
    let (volume, centre) = mass(&ws, ids[0]);
    assert!((volume - 16500.0).abs() < 1e-3, "{volume}");
    let (same, other) = mass(&ws, image);
    assert!((same - volume).abs() < 1e-3, "{same}");
    assert!(other.distance(mirrored(centre)) < 1e-5, "{other}");
}
