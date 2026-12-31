// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sub-products through the window (docs/design/assembly.md "Flexible
//! sub-assemblies", "The tree while a command runs"): a vice whose slide and
//! jaw are a product of their own, under a cover. By mouse and keyboard only:
//! the cover is hidden from its tree row while an Offset waits for its faces,
//! the jaw moves inside the flexible sub-product, a plane is picked in the
//! tree, and the sub-product is edited in place.

use super::harness_parts_tests::{double_click, pause, right_click, type_into};
use super::harness_vice_product_tests::{
    component, existing, instances, pick3d, saved_part, scrolled_to_row, update_all, value, Step,
};
use super::tests::{click_at, harness_with, menu, press};
use super::App;
use crate::files::MemoryFiles;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::asm_flexible::inner_id;
use kangal_core::{DVec2, DVec3};

type H = Harness<'static, App>;

const BASE: &str = "/work/slide_vice/Base.kpart";
const SLIDE: &str = "/work/slide_vice/Slide.kpart";
const JAW: &str = "/work/slide_vice/Jaw.kpart";
const COVER: &str = "/work/slide_vice/Cover.kpart";

/// Base SV-100: 160 x 60 x 20. Slide SV-210: 200 x 60 x 10, so it stands
/// out of the base's end. Jaw SV-220: 20 x 60 x 40. Cover SV-300: a block
/// 260 x 100 x 100 around everything.
fn parts(files: &MemoryFiles) {
    let v = DVec2::new;
    for (at, number, a, b, height) in [
        (BASE, "SV-100", v(0.0, 0.0), v(160.0, 60.0), 20.0),
        (SLIDE, "SV-210", v(0.0, 0.0), v(200.0, 60.0), 10.0),
        (JAW, "SV-220", v(0.0, 0.0), v(20.0, 60.0), 40.0),
        (COVER, "SV-300", v(-30.0, -20.0), v(230.0, 80.0), 100.0),
    ] {
        saved_part(files, at, number, &[Step::PadRect(a, b, height)]);
    }
}

fn click_row(h: &mut H, row: &str) {
    let at = scrolled_to_row(h, row);
    click_at(h, at);
    h.run_steps(5);
}

/// `label` pressed on the ribbon, or in the menu of its group.
fn press_tool(h: &mut H, group: &str, label: &str) {
    if h.query_all_by_label(label).next().is_none() {
        press(h, group);
    }
    press(h, label);
    h.run_steps(10);
}

/// Hide/Show of the contextual menu of `row`.
fn hide_show(h: &mut H, row: &str) {
    let at = scrolled_to_row(h, row);
    right_click(h, at);
    // The View toolbar has a button of the same name: the menu's entry is
    // the one near the pointer.
    let entry = h
        .get_all_by_label("Hide/Show")
        .map(|n| n.rect().center())
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
        .expect("the menu's entry");
    click_at(h, entry);
    h.run_steps(10);
}

fn constraint_state(h: &H, name: &str) -> &'static str {
    let ws = &h.state().session;
    let p = ws.active_document().unwrap();
    ws.constraints(p)
        .iter()
        .find(|k| k.name == name)
        .unwrap_or_else(|| panic!("no constraint {name}"))
        .state
}

#[test]
fn the_jaw_of_a_flexible_sub_product_is_set_under_its_cover() {
    let files = MemoryFiles::default();
    parts(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE, COVER]);
    h.state_mut().session.click_empty();
    press(&mut h, "New Product");
    pause(&mut h);
    click_row(&mut h, "Product1");
    let vice = "Product2 (Product2.1)";
    existing(&mut h, &files, vice, &[SLIDE, JAW]);
    assert_eq!(instances(&h), ["SV-100.1", "SV-300.1", "Product2.1"]);
    press(&mut h, "Fit All In");
    pause(&mut h);

    // The base is fixed; the sub-product made flexible.
    h.state_mut().session.click_empty();
    click_row(&mut h, "SV-100 (SV-100.1)");
    press(&mut h, "Fix Component");
    h.run_steps(5);
    h.state_mut().session.click_empty();
    click_row(&mut h, vice);
    press_tool(&mut h, "CONSTRAINTS", "Flexible/Rigid Sub-Assembly");
    let holder = component(&h, "Product2.1");
    let product = |h: &H| h.state().session.cx.doc.product().unwrap().clone();
    assert!(product(&h).is_flexible(holder));

    // The cover is in the way of an Offset: hidden while its dialog waits.
    h.state_mut().session.click_empty();
    press(&mut h, "Offset Constraint");
    h.run_steps(5);
    hide_show(&mut h, "SV-300 (SV-300.1)");
    assert_eq!(h.state().session.active_id(), Some("asm_offset"));
    pick3d(&mut h, DVec3::new(20.0, 30.0, 30.0));
    pick3d(&mut h, DVec3::new(160.0, 30.0, 15.0));
    let now = value(&h, "f_asm_offset");
    assert!((now.abs() - 140.0).abs() < 1e-6, "measured {now}");
    type_into(&mut h, "Offset", &format!("{}", 100.0 * now.signum()));
    press(&mut h, "OK");
    h.run_steps(5);
    assert_eq!(constraint_state(&h, "Offset.1"), "not_satisfied");
    update_all(&mut h);
    assert_eq!(constraint_state(&h, "Offset.1"), "satisfied");
    let jaw = product(&h).constraints[1].elements[0].path[0];
    let at = |h: &H, c| product(h).world(inner_id(holder, c)).unwrap().translation;
    let end = at(&h, jaw);
    assert!((end - DVec3::new(40.0, 0.0, 0.0)).length() < 1e-6, "{end}");
    // The slide stayed, and so did the sub-product's own document.
    let slide = product(&h).component(holder).unwrap().inner[0].component;
    assert!(at(&h, slide).length() < 1e-6);

    // The sub-product edited in place: the base dimmed around it, and the
    // jaw where its own document has it. Its row brings the product back.
    let row = scrolled_to_row(&mut h, vice);
    double_click(&mut h, row);
    h.run_steps(30);
    assert!(h.state().session.in_context());
    assert_eq!(instances(&h), ["SV-210.1", "SV-220.1"]);
    let own = product(&h).world(jaw).unwrap().translation;
    assert!(own.length() < 1e-9);
    let row = scrolled_to_row(&mut h, "Product1");
    double_click(&mut h, row);
    h.run_steps(30);
    assert_eq!(instances(&h).len(), 3);

    // The cover shows again.
    hide_show(&mut h, "SV-300 (SV-300.1)");
    let cover = component(&h, "SV-300.1");
    assert!(!product(&h).component(cover).unwrap().hidden);
}

/// Whether component `c` is drawn: the point `p` of it is in the way of
/// what is behind it, and its solids are among those of the picture.
fn drawn(h: &H, c: u64, p: DVec3) -> bool {
    let ws = &h.state().session;
    let solid = ws
        .visible()
        .solids
        .iter()
        .any(|s| kangal_core::product::component_of(s.feature) == c);
    let seen = h.state().viewport.shows_face_at(ws, p);
    assert_eq!(solid, seen, "the picture and the pick agree");
    solid
}

/// The row of a housing clicked, Hide/Show pressed, no command running; what is
/// drawn changes, not only the flag.
#[test]
fn hide_show_on_a_product_row_takes_the_housing_out_of_the_picture() {
    let files = MemoryFiles::default();
    parts(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);
    existing(&mut h, &files, "Product1", &[BASE, JAW, COVER]);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    let cover = component(&h, "SV-300.1");
    let lid = DVec3::new(100.0, 30.0, 100.0);
    assert!(drawn(&h, cover, lid));
    for shown in [false, true] {
        h.state_mut().session.click_empty();
        h.run_steps(3);
        click_row(&mut h, "SV-300 (SV-300.1)");
        press(&mut h, "Hide/Show");
        h.run_steps(5);
        press(&mut h, "Top View");
        pause(&mut h);
        assert_eq!(drawn(&h, cover, lid), shown);
        let row = h.state().session.product_tree();
        let row = row.iter().find(|r| r.component == Some(cover)).unwrap();
        assert_eq!(row.hidden, !shown, "its row is dimmed while hidden");
    }
}
