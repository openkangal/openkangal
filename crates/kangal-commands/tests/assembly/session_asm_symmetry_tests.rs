// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetry of components (docs/design/assembly.md, "Symmetry"): a bracket
//! for the left hand and a bolt, mirrored about a face of the bracket.

use super::constraint_tests::{bounds, face, pick, plane};
use crate::command::FieldValue;
use crate::common::products::{bolt, insert, pad, rectangle, Disk};
use crate::product::view_id;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// A plate 60 x 40 x 8 with a post on one corner: it has no mirror image of
/// its own.
fn handed(s: &mut Session) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        8.0,
    );
    pad(s, true, rectangle(DVec2::ZERO, DVec2::new(8.0, 15.0)), 30.0);
}

fn volume(ws: &Workspace, c: u64) -> f64 {
    let shapes = ws.cx.build.shapes.iter();
    let of = shapes.filter(|s| crate::product::component_of(s.feature) == c);
    of.map(|s| s.mesh.volume()).sum()
}

fn image(ws: &mut Workspace, selected: usize) {
    ws.set_field(
        "f_asm_sym_image",
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

#[test]
fn a_handed_bracket_gets_a_mirrored_part_and_a_bolt_is_turned() {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    for (name, make) in [("Bracket", handed as fn(&mut Session)), ("Bolt", bolt)] {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let files = ["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"];
    assert_eq!(insert(&mut ws, &disk, &files), 2);
    let p = ws.active_document().unwrap();
    let ids: Vec<u64> = ws.components(p).iter().map(|c| c.id).collect();
    ws.sync_products();
    ws.click_empty();
    let documents = ws.documents().len();

    // OK of the empty dialog says what is missing.
    assert!(ws.run("asm_symmetry"));
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_sym_pick"));
    ws.error = None;
    // The far side of the plate is the plane; then both components.
    let side = face(&ws, ids[0], plane(DVec3::X, 60.0));
    pick(&mut ws, side);
    for c in [ids[0], ids[1]] {
        ws.click(view_id(c, 0), false);
    }
    // The bracket is not its own image: refused, and nothing is made.
    image(&mut ws, 2);
    ws.ok();
    ws.sync_products();
    assert_eq!(ws.error, Some("err_asm_sym_not_own"));
    assert_eq!(ws.components(p).len(), 2);
    ws.error = None;

    ws.click_empty();
    assert!(ws.run("asm_symmetry"));
    pick(&mut ws, side);
    for c in [ids[0], ids[1]] {
        ws.click(view_id(c, 0), false);
    }
    image(&mut ws, 0);
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    ws.sync_products();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let now: Vec<_> = ws.components(p);
    let names: Vec<&str> = now.iter().map(|c| c.instance.as_str()).collect();
    assert_eq!(
        names,
        ["Bracket.1", "Bolt.1", "Bracket-mirrored.1", "Bolt.2"]
    );
    assert_eq!(ws.documents().len(), documents + 1, "one new part");
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    // Each image fills the mirrored box and has the volume of its original.
    for (from, to) in [(ids[0], now[2].id), (ids[1], now[3].id)] {
        let ((lo, hi), (l, h)) = (bounds(&ws, from), bounds(&ws, to));
        let turned = |v: DVec3| DVec3::new(120.0 - v.x, v.y, v.z);
        assert!(l.distance(turned(hi).min(turned(lo))) < 1e-6, "{l}");
        assert!(h.distance(turned(hi).max(turned(lo))) < 1e-6, "{h}");
        let (a, b) = (volume(&ws, from), volume(&ws, to));
        assert!((a - b).abs() < 1e-6 * a.abs(), "{a} {b}");
    }
    // The post of the image stands on the far corner.
    face(&ws, now[2].id, |e| {
        matches!(*e, crate::asm_constraint::Element::Plane { origin, normal }
            if normal.abs_diff_eq(-DVec3::X, 1e-9) && (origin.x - 112.0).abs() < 1e-6)
    });
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(ws.components(p).len(), 2);
}
