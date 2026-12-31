// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Parts in a product (docs/design/standard-parts.md section 6),
//! driven like a user through the workspace: two plates bolted together, a
//! bearing at the shoulder of a shaft, holes made to fit, another size.

use super::asm_tools_tests::product;
use super::constraint_tests::{bounds, close, cylinder, face, pick, plane};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle, shaft, top_face};
use crate::naming::SubRef;
use crate::product::{component_of, ComponentId};
use crate::session::Session;
use crate::standard_part::library;
use crate::standard_part::whole_part;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

const CORNERS: [(f64, f64); 4] = [(15.0, 15.0), (85.0, 15.0), (85.0, 45.0), (15.0, 45.0)];

/// A 100 x 60 plate with a 9 mm hole in every corner, from z = 0 up.
fn plate(s: &mut Session, thickness: f64) {
    let draw = |s: &mut Session| {
        rectangle(DVec2::ZERO, DVec2::new(100.0, 60.0))(s);
        for (x, y) in CORNERS {
            circle(DVec2::new(x, y), 4.5)(s);
        }
    };
    pad(s, false, draw, thickness);
}

fn cover(s: &mut Session) {
    plate(s, 10.0);
}

/// The plate below: from z = 0 down 12 mm.
fn base(s: &mut Session) {
    let draw = |s: &mut Session| {
        rectangle(DVec2::ZERO, DVec2::new(100.0, 60.0))(s);
        for (x, y) in CORNERS {
            circle(DVec2::new(x, y), 4.5)(s);
        }
    };
    pad(s, false, draw, 12.0);
    let made = s.cx.doc.state.features.last().unwrap().id;
    s.activate(made);
    let turned = s.dialog().unwrap().iter().any(|f| f.key == "f_reversed");
    assert!(turned);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

/// A plate with one hole of 8 mm made with Hole.
fn drilled(s: &mut Session) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        10.0,
    );
    let (body, top) = top_face(s);
    assert!(s.run("hole"));
    s.click_sub_at(body, SubRef::Face(top), DVec3::new(30.0, 20.0, 10.0), false);
    s.set_field("f_hole_diameter", FieldValue::Length(8.0));
    s.set_field("f_hole_depth", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
}

fn on(ws: &mut Workspace, key: &str) {
    ws.set_field(key, FieldValue::Bool(true));
}

fn accept(ws: &mut Workspace) {
    ws.ok();
    assert_eq!(ws.error, None);
    ws.sync_products();
    assert_eq!(ws.error, None);
}

/// The parts of the product by part number, with how many of each.
fn listed(ws: &Workspace, p: DocumentId) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for c in ws.components(p) {
        match out.iter_mut().find(|(name, _)| *name == c.reference) {
            Some((_, n)) => *n += 1,
            None => out.push((c.reference, 1)),
        }
    }
    out
}

fn all_hold(ws: &Workspace, p: DocumentId) {
    let list = ws.constraints(p);
    let bad: Vec<_> = list.iter().filter(|k| k.state != "satisfied").collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// Picks the hole of component `c` at (x, y), clicked near height `z`.
fn pick_hole(ws: &mut Workspace, c: ComponentId, r: f64, (x, y): (f64, f64), z: f64) {
    let (shape, sub) = face(ws, c, cylinder(r, x, y));
    ws.click_sub_at(shape, sub, DVec3::new(x + r, y, z), false);
    assert_eq!(ws.error, None);
}

#[test]
fn a_flange_is_bolted_through_its_counterpart() {
    let (mut ws, _disk, p, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Cover", cover)],
        &["Base", "Cover"],
    );
    let documents = ws.documents().len();
    assert!(ws.run("asm_standard_parts"));
    on(&mut ws, "f_stdp_washer");
    on(&mut ws, "f_stdp_nut");
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[0], 9.0);
    on(&mut ws, "f_stdp_alike");
    // Sixteen places of a screw, a washer and a nut: three solids, which the
    // view draws with one mesh each.
    let shown = &ws.preview.as_ref().expect("a preview").exact;
    assert_eq!(shown.len(), 16);
    let solids: std::collections::HashSet<_> =
        (shown.iter().map(|x| std::sync::Arc::as_ptr(&x.solid))).collect();
    assert_eq!(solids.len(), 3);
    let depth = ws.cx.doc.undo_depth();
    accept(&mut ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);

    // 22 mm of plates, two washers, the nut and two turns of the thread:
    // 35 mm is the first length in stock.
    let parts = listed(&ws, p);
    println!("{parts:?}");
    assert_eq!(parts.len(), 5);
    let count = |text: &str| {
        let of = parts.iter().filter(|(name, _)| name.contains(text));
        of.map(|(_, n)| n).sum::<usize>()
    };
    assert_eq!(count("M8 x 35"), 4);
    assert_eq!(parts.iter().map(|(_, n)| n).sum::<usize>(), 2 + 16);
    assert_eq!(ws.documents().len(), documents + 3);
    // Every part of the four sets stands on its hole's axis.
    let [mut top, mut low] = [f64::NEG_INFINITY, f64::INFINITY];
    for c in &ws.components(p)[2..] {
        let (lo, hi) = bounds(&ws, c.id);
        let m = (lo + hi) / 2.0;
        let on_axis = CORNERS
            .iter()
            .any(|(x, y)| (m.x - x).abs() < 0.2 && (m.y - y).abs() < 0.2);
        assert!(on_axis, "{} at {m}", c.instance);
        (top, low) = (top.max(hi.z), low.min(lo.z));
    }
    println!("from {low} to {top}");
    let washer = 1.6;
    assert!(close(low, 10.0 + washer - 35.0));
    all_hold(&ws, p);
    // Update moves nothing: the parts already stand where they are held.
    let before: Vec<_> = ws.components(p).iter().map(|c| bounds(&ws, c.id)).collect();
    assert!(ws.run("asm_update"));
    ws.sync_products();
    for (c, (lo, hi)) in ws.components(p).iter().zip(before) {
        let (l, h) = bounds(&ws, c.id);
        assert!(
            (l - lo).length() + (h - hi).length() < 1e-3,
            "{}",
            c.instance
        );
    }

    // Undo takes them all; the same again needs no new documents.
    let open = ws.documents().len();
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(ws.components(p).len(), 2);
    ws.click_empty();
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[2], 9.0);
    accept(&mut ws);
    // Washer and nut are remembered.
    assert_eq!(ws.components(p).len(), 2 + 4);
    assert_eq!(ws.documents().len(), open);
}

/// Base and cover with a hole in every corner, one of them bolted: the button
/// finds the three left, each once from above, and then none.
#[test]
fn the_empty_holes_of_a_size_are_found_once_each() {
    let (mut ws, _disk, p, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Cover", cover)],
        &["Base", "Cover"],
    );
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[0], 9.0);
    ws.set_field("f_stdp_washer", FieldValue::Bool(false));
    ws.set_field("f_stdp_nut", FieldValue::Bool(false));
    accept(&mut ws);
    assert_eq!(ws.components(p).len(), 2 + 1);

    ws.click_empty();
    assert!(ws.run("asm_standard_parts"));
    // One hole gives the size and is not taken twice.
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[1], 9.0);
    ws.press("f_stdp_empty");
    assert_eq!(ws.error, None);
    let shown = &ws.preview.as_ref().expect("a preview").exact;
    assert_eq!(shown.len(), 3);
    ws.press("f_stdp_empty");
    assert_eq!(ws.error, Some("err_stdp_no_empty"));
    accept(&mut ws);
    let screws = &ws.components(p)[2..];
    assert_eq!(screws.len(), 4);
    // One stands in every corner, its head above the cover.
    for (x, y) in CORNERS {
        let here = screws.iter().filter(|c| {
            let (lo, hi) = bounds(&ws, c.id);
            let m = (lo + hi) / 2.0;
            (m.x - x).abs() < 0.2 && (m.y - y).abs() < 0.2 && hi.z > 10.0
        });
        assert_eq!(here.count(), 1, "{x} {y}");
    }
    all_hold(&ws, p);
}

#[test]
fn a_bearing_sits_at_the_shoulder_of_a_shaft() {
    let (mut ws, _disk, p, ids) = product(&[("Shaft", shaft as fn(&mut Session))], &["Shaft"]);
    assert!(ws.run("asm_standard_parts"));
    ws.set_field_text("f_std_search", "6202");
    // The 10 mm seat gives the 6200.
    pick_hole(&mut ws, ids[0], 5.0, (0.0, 0.0), 80.0);
    ws.set_field(
        "f_stdp_face",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let shoulder = face(&ws, ids[0], plane(DVec3::Z, 5.0));
    pick(&mut ws, shoulder);
    accept(&mut ws);
    let bearing = &ws.components(p)[1];
    println!("{}", bearing.reference);
    assert!(bearing.reference.contains("6200"));
    let (lo, hi) = bounds(&ws, bearing.id);
    assert!(close(lo.z, 5.0) && close(hi.z, 14.0), "{lo} {hi}");
    all_hold(&ws, p);
}

#[test]
fn a_hole_is_made_to_fit_and_another_size_is_the_same_part() {
    let (mut ws, _disk, p, ids) = product(&[("Plate", drilled as fn(&mut Session))], &["Plate"]);
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[0], 4.0, (30.0, 20.0), 9.0);
    ws.set_field_text("f_std_search", "M10x30 hex screw");
    on(&mut ws, "f_stdp_drill");
    accept(&mut ws);
    // 11 mm lets an M10 through.
    face(&ws, ids[0], cylinder(5.5, 30.0, 20.0));
    all_hold(&ws, p);

    let screw = ws.components(p)[1].clone();
    assert!(screw.reference.contains("M10 x 30"), "{}", screw.reference);
    assert!(ws.activate_document(screw.document.unwrap()));
    let (feature, _) = whole_part(&ws.cx.doc).unwrap();
    ws.activate(feature);
    ws.set_field("f_std_length", FieldValue::Length(50.0));
    ws.ok();
    assert_eq!(ws.error, None);
    assert!(ws.activate_document(p));
    ws.sync_products();
    let screw = &ws.components(p)[1];
    assert!(screw.reference.contains("M10 x 50"), "{}", screw.reference);
    let (lo, _) = bounds(&ws, screw.id);
    assert!(close(lo.z, 10.0 - 50.0), "{lo}");
}

/// Holes drawn as circles of a pad follow through their sketch, all in one
/// undo step of their part.
#[test]
fn circles_of_a_sketch_are_made_to_fit() {
    let (mut ws, _disk, p, ids) = product(&[("Cover", cover as fn(&mut Session))], &["Cover"]);
    let part = ws.components(p)[0].document.unwrap();
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[0], 4.5, CORNERS[0], 9.0);
    on(&mut ws, "f_stdp_alike");
    ws.set_field_text("f_std_search", "M10x30 hex screw");
    on(&mut ws, "f_stdp_drill");
    accept(&mut ws);
    for (x, y) in CORNERS {
        face(&ws, ids[0], cylinder(5.5, x, y));
    }
    all_hold(&ws, p);
    assert!(ws.activate_document(part));
    assert_eq!(ws.cx.doc.state.features.last().unwrap().kind.tag(), "Pad");
    assert!(ws.run("undo"));
    assert!(ws.activate_document(p));
    ws.sync_products();
    for (x, y) in CORNERS {
        face(&ws, ids[0], cylinder(4.5, x, y));
    }
}

/// A plate whose hole has a diameter a formula gives.
fn drilled_by_formula(s: &mut Session) {
    drilled(s);
    let name = s.cx.doc.state.features.last().unwrap().name.clone();
    let diameter = s.resolve_param(&format!("{name}\\Diameter")).unwrap();
    s.set_formula(&diameter, "2 * 4mm").unwrap();
}

/// Where the feature cannot be changed its round face is moved.
#[test]
fn a_hole_that_cannot_be_changed_is_widened_on_its_face() {
    let plate = drilled_by_formula as fn(&mut Session);
    let (mut ws, _disk, p, ids) = product(&[("Plate", plate)], &["Plate"]);
    let part = ws.components(p)[0].document.unwrap();
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[0], 4.0, (30.0, 20.0), 9.0);
    ws.set_field_text("f_std_search", "M10x30 hex screw");
    on(&mut ws, "f_stdp_drill");
    accept(&mut ws);
    face(&ws, ids[0], cylinder(5.5, 30.0, 20.0));
    all_hold(&ws, p);
    assert!(ws.activate_document(part));
    let last = ws.cx.doc.state.features.last().unwrap();
    assert_eq!(last.kind.tag(), "Thickness");
}

/// Without a hole one part goes to the origin; what is no round face is
/// refused in words.
#[test]
fn a_part_goes_to_the_origin_without_a_hole() {
    let (mut ws, _disk, p, ids) = product(&[("Cover", cover as fn(&mut Session))], &["Cover"]);
    assert!(ws.run("asm_standard_parts"));
    let top = face(&ws, ids[0], plane(DVec3::Z, 10.0));
    ws.click_sub(top.0, top.1, false);
    assert_eq!(ws.error, Some("err_stdp_round"));
    ws.set_field_text("f_std_search", "ipe 100");
    accept(&mut ws);
    let beam = &ws.components(p)[1];
    let shape = ws.cx.build.shapes.iter();
    let shape = shape.filter(|s| component_of(s.feature) == beam.id);
    assert_eq!(shape.count(), 1);
    // Bought, and described for the bill of material.
    let made = beam.document.unwrap();
    assert!(ws.activate_document(made));
    let of = &ws.cx.doc.state.properties;
    let name = library::catalogue::family("beam_ipe").unwrap().about().name;
    assert_eq!(of.description.as_deref(), Some(name));
    assert_eq!(of.part_number.as_deref(), Some(beam.reference.as_str()));
}

/// A sleeve of the firm: 12 mm high around Z, its seat at the origin.
fn sleeve(s: &mut Session) {
    let rings = |s: &mut Session| {
        circle(DVec2::ZERO, 8.0)(s);
        circle(DVec2::ZERO, 5.0)(s);
    };
    pad(s, false, rings, 12.0);
    s.cx.doc.state.properties.description = Some("Sleeve of bronze".into());
}

/// Files in a folder are rows; one found by its description is placed on
/// two holes as one document, held like a screw.
#[test]
fn own_parts_are_found_and_placed() {
    let parts = [("Cover", cover as fn(&mut Session)), ("SL-12", sleeve)];
    let (mut ws, mut disk, p, ids) = product(&parts, &["Cover"]);
    // The file, not a document that happens to be open.
    let open = ws.documents().into_iter().find(|d| d.name == "SL-12");
    ws.close_document(open.unwrap().id, true).unwrap();
    assert!(ws.run("asm_standard_parts"));
    disk.serve(&mut ws);
    assert!(ws.cx.memory.own_parts.is_empty(), "no folder yet");
    ws.set_field_text("f_std_folder", "/work/parts");
    assert_eq!(ws.error, None);
    disk.serve(&mut ws);
    assert_eq!(ws.cx.memory.own_parts.len(), 2);
    ws.set_field_text("f_std_search", "sleeve bronze");
    let keys: Vec<&str> = ws.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(!keys.contains(&"f_stdp_nut") && !keys.contains(&"f_std_size"));
    pick_hole(&mut ws, ids[0], 4.5, CORNERS[0], 9.0);
    pick_hole(&mut ws, ids[0], 4.5, CORNERS[2], 9.0);
    accept(&mut ws);
    assert_eq!(
        listed(&ws, p),
        [("Cover".to_owned(), 1), ("SL-12".to_owned(), 2)]
    );
    all_hold(&ws, p);
    let sleeves: Vec<_> = ws.components(p)[1..].iter().map(|c| c.document).collect();
    assert_eq!(sleeves[0], sleeves[1]);
    let placed = ws.components(p)[2].id;
    face(&ws, placed, cylinder(8.0, CORNERS[2].0, CORNERS[2].1));
    let (low, high) = bounds(&ws, placed);
    println!("sleeve from {low} to {high}");
    assert!(close(low.z, 10.0) && close(high.z, 22.0));
}

/// The designation is the part number, for the bill of material; the
/// instances have a short name (docs/design/product-tree.md section 3).
#[test]
fn instances_have_a_short_name_and_copies_too() {
    let (mut ws, _disk, p, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Cover", cover)],
        &["Base", "Cover"],
    );
    assert!(ws.run("asm_standard_parts"));
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[0], 9.0);
    on(&mut ws, "f_stdp_alike");
    accept(&mut ws);
    let screws: Vec<_> = ws.components(p).split_off(2);
    assert_eq!(screws.len(), 4);
    for (i, c) in screws.iter().enumerate() {
        println!("{} | {}", c.reference, c.instance);
        assert!(c.reference.contains(" - M8 x "), "{}", c.reference);
        assert!(c.instance.starts_with("M8x"), "{}", c.instance);
        assert!(c.instance.ends_with(&format!(".{}", i + 1)));
    }
    let product = ws.cx.doc.product_mut().unwrap();
    let copy = product
        .copy_component(screws[0].id, crate::product::Placement::IDENTITY)
        .unwrap();
    let copy = product.component(copy).unwrap().instance.clone();
    let (stem, _) = screws[0].instance.rsplit_once('.').unwrap();
    assert_eq!(copy, format!("{stem}.5"));
    // The row says it is a standard part, and its text is as ever.
    let rows = ws.product_tree();
    let row = rows.iter().find(|r| r.component == Some(screws[0].id));
    let row = row.unwrap();
    let names = row.names.as_ref().unwrap();
    assert!(names.standard && names.short.as_deref() == Some(stem));
    let whole = format!("{} ({})", screws[0].reference, screws[0].instance);
    assert_eq!(row.text, whole);
}

/// Four screws with washers and nuts: they touch what they hold, and a screw
/// in its nut is its thread, not a clash.
#[test]
fn screws_in_their_nuts_do_not_clash() {
    let (mut ws, _disk, _, ids) = product(
        &[("Base", base as fn(&mut Session)), ("Cover", cover)],
        &["Base", "Cover"],
    );
    assert!(ws.run("asm_standard_parts"));
    on(&mut ws, "f_stdp_washer");
    on(&mut ws, "f_stdp_nut");
    pick_hole(&mut ws, ids[1], 4.5, CORNERS[0], 9.0);
    on(&mut ws, "f_stdp_alike");
    accept(&mut ws);
    ws.sync_products();
    let press = FieldValue::Button { enabled: true };
    let clashes = |ws: &Workspace| {
        let rows = ws.list_rows("f_clash_results");
        let texts = rows.iter().map(|r| ws.list_row_text(r));
        texts.filter(|t| t.starts_with("Clash: ")).count()
    };
    ws.click_empty();
    assert!(ws.run("asm_clash"));
    ws.set_field("f_clash_apply", press);
    assert_eq!(ws.error, None);
    assert_eq!(clashes(&ws), 0);
    let told = ws.field_text("f_clash_summary");
    assert!(told.ends_with("screws in their threads: 4"), "{told}");
    // As they are drawn, each goes into its nut.
    ws.set_field("f_clash_as_drawn", FieldValue::Bool(true));
    ws.set_field("f_clash_apply", press);
    assert_eq!(clashes(&ws), 4);
}
