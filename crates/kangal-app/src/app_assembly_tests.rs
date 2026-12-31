// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of products (docs/design/assembly.md): File > New Product,
//! Existing Component through the file dialog, the product tree, a click
//! on an instance in the view and a double-click on its tree row; moves:
//! a Manipulation drag, the compass dropped on a part and dragged, Fix
//! Component refusing the next drag; constraints: an Offset made by clicks
//! in the view, its row under Constraints, Update.

use super::harness_parts_tests::double_click;
use super::tests::{harness_with, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::product::{component_of, view_id};
use kangal_core::session::Session;
use kangal_core::workbench::WorkbenchId;
use kangal_core::{DVec2, DVec3};

/// A part made of padded profiles, each on the xy plane: rectangles
/// (two corners) or circles (centre, radius), with their lengths.
pub(super) fn part_text(name: &str, pads: &[(bool, DVec2, DVec2, f64)]) -> String {
    let mut s = Session::new();
    for &(circle, a, b, length) in pads {
        assert!(s.run("sketch"));
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        assert!(s.run(if circle { "circle" } else { "rectangle" }));
        s.point(a, 0.0);
        s.point(b, 0.0);
        assert!(s.run("exit_sketch"));
        assert!(s.run("pad"));
        s.set_field("f_length", FieldValue::Length(length));
        s.ok();
        assert!(s.error.is_none());
    }
    s.saved(format!("/work/{name}.kpart"));
    s.document_text()
}

/// A bracket plate, a shaft and a bolt saved in /work.
pub(super) fn saved_parts(files: &MemoryFiles) {
    let v = DVec2::new;
    let parts = [
        ("Bracket", vec![(false, v(0.0, 0.0), v(60.0, 40.0), 8.0)]),
        ("Shaft", vec![(true, v(30.0, 20.0), v(35.0, 20.0), 80.0)]),
        ("Bolt", vec![(true, v(10.0, 10.0), v(14.0, 10.0), 30.0)]),
    ];
    for (name, pads) in parts {
        let text = part_text(name, &pads);
        files
            .files
            .borrow_mut()
            .insert(format!("/work/{name}.kpart"), text);
    }
}

/// File > New Product, then Existing Component of the three parts (the
/// bolt twice), as a user does it.
pub(super) fn product_by_clicks(
    h: &mut Harness<'static, App>,
    files: &MemoryFiles,
    parts: &[&str],
) {
    menu(h, "File", "New Product");
    h.run_steps(5);
    *files.chosen.borrow_mut() = parts.iter().map(|p| format!("/work/{p}.kpart")).collect();
    press(h, "Existing Component");
    h.run_steps(3);
    // It waits for the product: the tree's top row.
    h.get_by_label("Product1").click();
    h.run_steps(30);
}

#[test]
fn new_product_and_existing_component_by_clicks() {
    let files = MemoryFiles::default();
    saved_parts(&files);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Bolt", "Bolt"]);
    let ws = &h.state().session;
    assert!(ws.is_product());
    assert_eq!(ws.cx.workbench, WorkbenchId::Assembly);
    assert_eq!(ws.cx.doc.state.name, "Product1");
    assert!(
        h.state().title.starts_with("Product1"),
        "{}",
        h.state().title
    );
    // The tree: the product and its four instances.
    for label in [
        "Product1",
        "Bracket (Bracket.1)",
        "Shaft (Shaft.1)",
        "Bolt (Bolt.1)",
        "Bolt (Bolt.2)",
    ] {
        h.get_by_label(label);
    }
    assert_eq!(h.state().session.visible().solids.len(), 4);
    // A click on the shaft's row selects it; a click in the view on the
    // shaft's top selects the shaft too.
    press(&mut h, "Shaft (Shaft.1)");
    let shaft = h.state().session.selected_components();
    assert_eq!(shaft.len(), 1);
    press(&mut h, "Product1");
    assert!(h.state().session.selected_components().is_empty());
    h.state_mut().session.run("fit_all");
    h.run_steps(5);
    let at = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(30.0, 20.0, 80.0));
    super::tests::click_at(&mut h, at);
    let picked = &h.state().session.cx.selection;
    assert!(
        picked.iter().any(|item| match item {
            kangal_core::command::SelItem::Sub { feature, .. } =>
                component_of(*feature) == shaft[0],
            _ => false,
        }),
        "{picked:?}"
    );
    // Undo removes the four instances (one step), Redo brings them back.
    h.state_mut().session.run("undo");
    h.run_steps(3);
    assert!(h.query_by_label("Bolt (Bolt.2)").is_none());
    h.state_mut().session.run("redo");
    h.run_steps(3);
    h.get_by_label("Bolt (Bolt.2)");
    // A double-click on it in the view opens the shaft in the product.
    double_click(&mut h, at);
    let ws = &h.state().session;
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(ws.cx.doc.state.name, "Shaft");
    assert!(ws.in_context());
    assert!(h.state_mut().session.leave_context());
    h.run_steps(5);
    // A double-click on an instance opens its part in Part Design.
    let row = h.get_by_label("Bracket (Bracket.1)").rect().center();
    double_click(&mut h, row);
    let ws = &h.state().session;
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(ws.cx.doc.state.name, "Bracket");
    let _ = view_id(shaft[0], 0);
}

/// The translation of component `c` of the active product.
fn translation(h: &Harness<'static, App>, c: u64) -> [f64; 3] {
    let ws = &h.state().session;
    ws.cx
        .doc
        .product()
        .unwrap()
        .component(c)
        .unwrap()
        .placement
        .translation
}

#[test]
fn manipulation_and_compass_drags_move_components() {
    use crate::viewport::CompassHandle;
    use kangal_core::DVec3;
    let files = MemoryFiles::default();
    saved_parts(&files);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft"]);
    h.state_mut().session.run("fit_all");
    h.run_steps(5);
    let p = h.state().session.active_document().unwrap();
    let ids: Vec<u64> = h
        .state()
        .session
        .components(p)
        .iter()
        .map(|c| c.id)
        .collect();
    let (bracket, shaft) = (ids[0], ids[1]);
    let screen = |h: &Harness<'static, App>, q: DVec3| h.state().viewport.screen_of(q);

    // Manipulation (along X, its first move): the plate dragged 20 mm.
    press(&mut h, "Manipulation");
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("asm_manipulation"));
    let grab = DVec3::new(50.0, 6.0, 8.0);
    let (from, to) = (screen(&h, grab), screen(&h, grab + DVec3::X * 20.0));
    let selected = h.state().session.cx.selection.clone();
    super::tests::drag(&mut h, from, to);
    let t = translation(&h, bracket);
    assert!((t[0] - 20.0).abs() < 0.5, "{t:?}");
    assert_eq!((t[1], t[2]), (0.0, 0.0), "along x only");
    assert_eq!(translation(&h, shaft), [0.0; 3]);
    assert_eq!(
        h.state().session.cx.selection,
        selected,
        "a move, not a trap"
    );
    // One undo step.
    h.state_mut().session.run("undo");
    h.run_steps(3);
    assert_eq!(translation(&h, bracket), [0.0; 3]);
    h.state_mut().session.run("redo");
    h.run_steps(3);
    h.state_mut().session.ok();
    h.run_steps(3);

    // The compass's base dropped on the top of the shaft: placed there.
    let base = h.state().viewport.compass_point(CompassHandle::Base);
    let top = screen(&h, DVec3::new(30.0, 20.0, 80.0));
    super::tests::drag(&mut h, base, top);
    let c = h
        .state()
        .session
        .compass()
        .cloned()
        .expect("the compass is on the shaft");
    assert_eq!(c.on, vec![shaft]);
    assert!((c.origin.z - 80.0).abs() < 1e-6, "{:?}", c.origin);
    // Its U arrow (x, the top face looks up) moves the shaft along x.
    let arrow = h.state().viewport.compass_point(CompassHandle::Axis(0));
    let along = (screen(&h, c.origin + c.axis(0) * 10.0) - screen(&h, c.origin)).normalized();
    super::tests::drag(&mut h, arrow, arrow + along * 40.0);
    let t = translation(&h, shaft);
    assert!(
        t[0] > 5.0 && t[1].abs() < 1e-6 && t[2].abs() < 1e-6,
        "{t:?}"
    );
    let moved = h.state().session.compass().unwrap().origin;
    assert!(
        (moved.x - c.origin.x - t[0]).abs() < 1e-6,
        "the compass goes with it"
    );

    // Fixed (Fix Component on the selected shaft), it still moves;
    // Update All puts it back (a Fix in space).
    press(&mut h, "Shaft (Shaft.1)");
    press(&mut h, "Fix Component");
    h.run_steps(3);
    assert!(h
        .state()
        .session
        .product_tree()
        .iter()
        .any(|r| r.component == Some(shaft) && r.fixed));
    let arrow = h.state().viewport.compass_point(CompassHandle::Axis(0));
    super::tests::drag(&mut h, arrow, arrow + along * 40.0);
    assert_ne!(translation(&h, shaft), t);
    assert_eq!(h.state().session.notice, None, "no message in the way");
    assert!(h.state().session.needs_update());
    press(&mut h, "Update All");
    h.run_steps(3);
    let back = translation(&h, shaft);
    assert!((0..3).all(|i| (back[i] - t[i]).abs() < 1e-6), "{back:?}");
}

#[test]
fn constraints_by_clicks_and_update() {
    use kangal_core::DVec3;
    let files = MemoryFiles::default();
    saved_parts(&files);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft"]);
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    h.run_steps(5);
    let p = h.state().session.active_document().unwrap();
    let ids: Vec<u64> = h
        .state()
        .session
        .components(p)
        .iter()
        .map(|c| c.id)
        .collect();
    let (bracket, shaft) = (ids[0], ids[1]);
    // The plate fixed from its tree row.
    press(&mut h, "Bracket (Bracket.1)");
    press(&mut h, "Fix Component");
    h.run_steps(3);
    // Offset Constraint: its dialog opens at once with two boxes; a click
    // on the plate's top, then one on the shaft's top (the first plane's
    // normal is the positive side).
    h.state_mut().session.click_empty();
    press(&mut h, "Offset Constraint");
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("asm_offset"));
    h.get_by_label("First element");
    h.get_by_label("Second element");
    let screen = |h: &Harness<'static, App>, q: DVec3| h.state().viewport.screen_of(q);
    let plate = screen(&h, DVec3::new(52.0, 34.0, 8.0));
    super::tests::click_at(&mut h, plate);
    let top = screen(&h, DVec3::new(31.0, 21.0, 80.0));
    super::tests::click_at(&mut h, top);
    h.run_steps(3);
    // The value the faces have now: 72 mm.
    let offset = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_asm_offset")
        .unwrap()
        .value;
    assert_eq!(offset, FieldValue::Length(72.0));
    h.state_mut()
        .session
        .set_field("f_asm_offset", FieldValue::Length(100.0));
    h.state_mut().session.ok();
    h.run_steps(5);
    assert!(
        h.state().session.error.is_none(),
        "{:?}",
        h.state().session.error
    );
    // The Constraints node and its rows; nothing moved yet.
    h.get_by_label("Constraints");
    h.get_by_label("Offset.1 (Bracket.1, Shaft.1)");
    h.get_by_label("Fix.1 (Bracket.1)");
    assert_eq!(translation(&h, shaft), [0.0; 3]);
    assert!(h.state().session.needs_update());
    // Update All (the Assembly tab's Update) moves the shaft up by 28 mm,
    // in one step.
    press(&mut h, "Update All");
    h.run_steps(5);
    let t = translation(&h, shaft);
    assert!((t[2] - 28.0).abs() < 1e-6 && t[0].abs() < 1e-9, "{t:?}");
    assert_eq!(translation(&h, bracket), [0.0; 3]);
    assert!(!h.state().session.needs_update());
    let list = h.state().session.constraints(p);
    assert!(list.iter().all(|k| k.state == "satisfied"), "{list:?}");
}

/// The component whose element fills the constraint dialog's box `key`.
fn box_component(h: &Harness<'static, App>, key: &str) -> Option<u64> {
    let row = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == key)
        .unwrap();
    match row.value {
        FieldValue::Slot {
            filled: Some(kangal_core::command::Pick::Feature(f)),
            ..
        } => Some(component_of(f)),
        _ => None,
    }
}

/// Screen pixels from `pos` to the nearest of the world segments `lines`.
fn to_lines(h: &Harness<'static, App>, pos: egui::Pos2, lines: &[(DVec3, DVec3)]) -> f32 {
    let v = &h.state().viewport;
    lines
        .iter()
        .map(|(a, b)| {
            let (a, b) = (v.screen_of(*a), v.screen_of(*b));
            let ab = b - a;
            let t = ((pos - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
            (pos - (a + ab * t)).length()
        })
        .fold(f32::INFINITY, f32::min)
}

/// The edges of the box from `lo` to `hi`.
fn box_edges(lo: DVec3, hi: DVec3) -> Vec<(DVec3, DVec3)> {
    let corner = |i: usize| {
        DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    (0..8)
        .flat_map(|i| [1, 2, 4].map(|bit| (i, i | bit)))
        .filter(|(i, j)| i != j)
        .map(|(i, j)| (corner(i), corner(j)))
        .collect()
}

/// Of `points` (on a face, facing the eye), the first in sight 3 to 5
/// pixels from the outline `lines` in front of it, where the whole pick
/// radius would let the outline take the click, and over 7 pixels from the
/// face's own edges `own`.
fn beside(
    h: &Harness<'static, App>,
    points: &[DVec3],
    lines: &[(DVec3, DVec3)],
    own: &[(DVec3, DVec3)],
) -> DVec3 {
    let v = &h.state().viewport;
    let s = &h.state().session;
    *points
        .iter()
        .find(|q| {
            let pos = v.screen_of(**q);
            (3.0..=5.0).contains(&to_lines(h, pos, lines))
                && to_lines(h, pos, own) > 7.0
                && !v.is_hidden(s, **q)
                && v.shows_face_at(s, **q)
                && !h.state().dialog_rect.contains(pos)
        })
        .expect("a point beside the outline")
}

/// The first of `points` (on a face) whose face is in sight there.
fn in_sight(h: &Harness<'static, App>, points: &[DVec3]) -> DVec3 {
    let v = &h.state().viewport;
    let s = &h.state().session;
    *points
        .iter()
        .find(|q| {
            !v.is_hidden(s, **q)
                && v.shows_face_at(s, **q)
                && !h.state().dialog_rect.contains(v.screen_of(**q))
        })
        .expect("a point in sight")
}

/// A click in the open constraint dialog at the world point `q`.
fn click_world(h: &mut Harness<'static, App>, q: DVec3) {
    let at = h.state().viewport.screen_of(q);
    super::tests::click_at(h, at);
    h.run_steps(3);
}

/// A click on a shaft beside the lifted cover's flange made a Coincidence of
/// the cover, and one on a bracket's base beside the top corner of its wall an
/// Offset of that corner: an outline in front, a few pixels off, took the click
/// though the cursor was on a face. An edge or corner in front of the face
/// under the cursor takes the click only where it is drawn; on the outline
/// itself it still does.
#[test]
fn a_click_on_a_face_beside_an_outline_in_front_takes_the_face() {
    use kangal_core::kernel::transform::Transform;
    let v = DVec2::new;
    let files = MemoryFiles::default();
    saved_parts(&files);
    // A base 100 x 100 x 8 with a post 6 x 6, 50 high, near one corner:
    // in the isometric view its top lies over the base's middle.
    let step = part_text(
        "Step",
        &[
            (false, v(0.0, 0.0), v(100.0, 100.0), 8.0),
            (false, v(70.0, 70.0), v(76.0, 76.0), 50.0),
        ],
    );
    files
        .files
        .borrow_mut()
        .insert("/work/Step.kpart".into(), step);
    let mut h = harness_with(files.clone());
    product_by_clicks(&mut h, &files, &["Bracket", "Shaft", "Step"]);
    let p = h.state().session.active_document().unwrap();
    let ids: Vec<u64> = h
        .state()
        .session
        .components(p)
        .iter()
        .map(|c| c.id)
        .collect();
    let (plate, shaft, step) = (ids[0], ids[1], ids[2]);
    // The plate lifted just over the shaft, as the cover over the gears;
    // the step aside.
    let lift = DVec3::new(0.0, 0.0, 84.0);
    let aside = DVec3::new(0.0, -140.0, 0.0);
    {
        let ws = &mut h.state_mut().session;
        let product = ws.cx.doc.product_mut().unwrap();
        product.set_world(plate, &Transform::translation(lift));
        product.set_world(step, &Transform::translation(aside));
        ws.sync_products();
        ws.run("view_iso");
        ws.run("fit_all");
    }
    // Until the view stands still.
    h.run_steps(60);
    h.state_mut().session.click_empty();
    press(&mut h, "Coincidence Constraint");
    h.run_steps(3);

    // The shaft's side beside the plate's outline.
    let plate_edges = box_edges(lift, lift + DVec3::new(60.0, 40.0, 8.0));
    let on_shaft: Vec<DVec3> = (0..72)
        .flat_map(|k| (4..156).map(move |z| (k, z)))
        .map(|(k, z)| {
            let a = k as f64 * 5f64.to_radians();
            DVec3::new(30.0 + 5.0 * a.cos(), 20.0 + 5.0 * a.sin(), z as f64 * 0.5)
        })
        .collect();
    let q = beside(&h, &on_shaft, &plate_edges, &[]);
    click_world(&mut h, q);
    assert_eq!(box_component(&h, "f_asm_first"), Some(shaft), "{q}");
    // The plate's outline itself still takes it.
    let on_edge = plate_edges
        .iter()
        .flat_map(|(a, b)| (1..20).map(move |k| a.lerp(*b, k as f64 / 20.0)))
        .find(|q| {
            let pos = h.state().viewport.screen_of(*q);
            !h.state().viewport.is_hidden(&h.state().session, *q)
                && !h.state().dialog_rect.contains(pos)
                && to_lines(&h, pos, &plate_edges) < 0.5
        })
        .expect("an edge of the plate in sight");
    click_world(&mut h, on_edge);
    assert_eq!(box_component(&h, "f_asm_second"), Some(plate), "{on_edge}");
    press(&mut h, "Cancel");
    h.run_steps(3);

    // The step's base top beside the top edges of its post: the base is
    // taken, not a corner of the post (the Offset to the plate's top
    // measures 84 from the base, 42 from the post's top).
    h.state_mut().session.click_empty();
    press(&mut h, "Offset Constraint");
    h.run_steps(3);
    let post_top = box_edges(
        aside + DVec3::new(70.0, 70.0, 50.0),
        aside + DVec3::new(76.0, 76.0, 50.0),
    );
    let on_base: Vec<DVec3> = (0..120)
        .flat_map(|i| (0..120).map(move |j| (i, j)))
        .map(|(i, j)| aside + DVec3::new(10.0 + i as f64 * 0.5, 10.0 + j as f64 * 0.5, 8.0))
        .collect();
    // The base top's own edges: its outline and the post's foot.
    let mut own = box_edges(
        aside + DVec3::new(0.0, 0.0, 8.0),
        aside + DVec3::new(100.0, 100.0, 8.0),
    );
    own.extend(box_edges(
        aside + DVec3::new(70.0, 70.0, 8.0),
        aside + DVec3::new(76.0, 76.0, 8.0),
    ));
    let q = beside(&h, &on_base, &post_top, &own);
    click_world(&mut h, q);
    assert_eq!(box_component(&h, "f_asm_first"), Some(step), "{q}");
    // Well inside the plate's top, away from its own edges.
    let plate_top: Vec<DVec3> = (15..45)
        .flat_map(|i| (12..28).map(move |j| lift + DVec3::new(i as f64, j as f64, 8.0)))
        .collect();
    let top = in_sight(&h, &plate_top);
    click_world(&mut h, top);
    assert_eq!(box_component(&h, "f_asm_second"), Some(plate), "{top}");
    let offset = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_asm_offset")
        .map(|f| f.value);
    match offset {
        Some(FieldValue::Length(d)) => assert!((d.abs() - 84.0).abs() < 1e-6, "{d} from {q}"),
        other => panic!("{other:?}"),
    }
    press(&mut h, "Cancel");
}
